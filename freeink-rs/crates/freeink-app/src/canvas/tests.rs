//! Draws, erases and scrolls with made-up pen and mouse events, as in the running app.

use super::*;
use crate::state::new_id;
use crate::state::tests::{app, typing};
use freeink_core::{Item, Note, Page, PageTemplate, PAGE_W};
use freeink_io::{import_image_rgba, save_note_file};
use std::time::Duration;

#[test]
fn long_notes_scroll_through_every_page() {
    use egui::{Event, MouseWheelUnit, PointerButton, RawInput, Rect};
    let path = std::env::temp_dir().join(format!("freeink-15p-{}.freeink", new_id()));
    let mut note = Note::new("n".into(), "15 pages", PageTemplate::Ruled, 1);
    note.pages = vec![Page::new(PageTemplate::Ruled); 15];
    save_note_file(&path, &note).unwrap();
    let mut app = app();
    app.import_path(&path);
    let _ = std::fs::remove_file(&path);
    assert_eq!(app.current_note().pages.len(), 15);

    let ctx = egui::Context::default();
    crate::ui::configure(&ctx, &app.resources);
    let screen = Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(1420., 920.));
    let frame = |app: &mut FreeInkApp, events| {
        let input = RawInput {
            screen_rect: Some(screen),
            events,
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| app.draw_workspace(ctx));
    };
    let over_page = egui::pos2(830., 500.);
    frame(&mut app, vec![Event::PointerMoved(over_page)]);
    let mut seen = vec![app.current_page_idx];
    for _ in 0..80 {
        let wheel = Event::MouseWheel {
            unit: MouseWheelUnit::Point,
            delta: Vec2::new(0., -250.),
            modifiers: Default::default(),
        };
        frame(&mut app, vec![wheel]);
        assert!(app.views.contains_key(&app.current_page_idx));
        assert!(app.views.len() <= 5, "off-screen pages must be freed");
        seen.push(app.current_page_idx);
    }
    seen.dedup();
    assert_eq!(seen, (0..15).collect::<Vec<_>>());

    // Pages match the screen pixels, also right after zooming settles.
    assert_eq!(app.views[&app.current_page_idx].surface.scale, app.zoom);
    // A page that is turned to comes into view from one screen away, then stays.
    let turn = |app: &mut FreeInkApp, page| {
        app.turn_to_page(page);
        let end = app.pan.y;
        frame(app, vec![]);
        let away = (app.pan.y - end).abs();
        assert!(away > 50. && away <= app.view_size.y, "{away}");
        end
    };
    let end = turn(&mut app, 2);
    (0..15).for_each(|_| frame(&mut app, vec![]));
    assert_eq!((app.pan.y, app.current_page_idx), (end, 2));
    // Something else that moves the page ends the turn.
    turn(&mut app, 12);
    app.go_to_page(9);
    let end = app.pan.y;
    (0..3).for_each(|_| frame(&mut app, vec![]));
    assert_eq!(app.pan.y, end);
    // Zooming keeps the reader on the same page.
    app.set_zoom(2.0);
    frame(&mut app, vec![]);
    assert_eq!(app.page_at(app.view_size.y / 2.0), 9);
    app.zoomed_at -= Duration::from_secs(1);
    frame(&mut app, vec![]);
    // egui's default limit is 2048 pixels; larger textures panic.
    let height = app.views[&9].surface.full_rect().h;
    assert!((2040..=2048).contains(&height), "{height}");

    // Ink lands on the page under the pen, not on the page last used.
    app.set_zoom(0.4);
    app.go_to_page(3);
    frame(&mut app, vec![]);
    let canvas_top = screen.bottom() - 50. - app.view_size.y;
    let y = canvas_top + PAGE_MARGIN + app.pan.y + 4.5 * app.page_top(1);
    let press = |pos, pressed| Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Default::default(),
    };
    let at = |dx| egui::pos2(830. + dx, y);
    frame(&mut app, vec![Event::PointerMoved(at(0.))]);
    frame(&mut app, vec![press(at(0.), true)]);
    for i in 1..6 {
        frame(&mut app, vec![Event::PointerMoved(at(i as f32 * 8.))]);
    }
    frame(&mut app, vec![press(at(40.), false)]);
    let inked: Vec<usize> = (0..15)
        .filter(|&i| !app.current_note().pages[i].items.is_empty())
        .collect();
    assert_eq!(inked, [4]);

    // Scrolling on after the last page adds one, but not after an empty page.
    let scroll = |app: &mut FreeInkApp, y| {
        let wheel = Event::MouseWheel {
            unit: MouseWheelUnit::Point,
            delta: Vec2::new(0., y),
            modifiers: Default::default(),
        };
        frame(app, vec![wheel]);
        app.current_note().pages.len()
    };
    app.go_to_page(14);
    (0..9).for_each(|_| assert_eq!(scroll(&mut app, -50.), 15));
    let ink = app.current_note().pages[4].items.clone();
    app.current_note_mut().pages[14].items = ink;
    let counts: Vec<usize> = (0..9).map(|_| scroll(&mut app, -50.)).collect();
    assert_eq!(counts, [15, 15, 16, 16, 16, 16, 16, 16, 16]);
    app.undo();
    assert_eq!(app.current_note().pages.len(), 15);
}

#[test]
fn dots_slow_strokes_and_fast_taps_are_all_drawn() {
    use egui::{pos2, Event, PointerButton, Pos2, RawInput, Rect};
    let mut app = app();
    app.add_note(Note::new("n".into(), "ink", PageTemplate::Blank, 1));
    let ctx = egui::Context::default();
    crate::ui::configure(&ctx, &app.resources);
    let frame = |app: &mut FreeInkApp, events| {
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1420., 920.))),
            events,
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| app.draw_workspace(ctx));
    };
    let button = |pos, pressed| Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Default::default(),
    };
    let strokes = |app: &FreeInkApp| -> Vec<Vec<(f64, f64)>> {
        app.current_page()
            .items
            .iter()
            .map(|it| match &**it {
                Item::Stroke { points, .. } => points.iter().map(|p| (p.x, p.y)).collect(),
                other => panic!("unexpected {other:?}"),
            })
            .collect()
    };
    let a = pos2(800., 500.);
    frame(&mut app, vec![Event::PointerMoved(a)]);

    // Ink shows while the pen creeps less than egui's 6 point drag threshold.
    frame(&mut app, vec![button(a, true)]);
    assert!(app.live_stroke.is_some(), "ink must start on contact");
    for i in 1..=8 {
        let pos = a + Vec2::new(i as f32 * 0.5, 0.);
        frame(&mut app, vec![Event::PointerMoved(pos)]);
    }
    assert!(app.live_stroke.as_ref().unwrap().points.len() >= 9);
    frame(&mut app, vec![button(a + Vec2::new(4., 0.), false)]);
    let slow = strokes(&app).remove(0);
    assert!((slow.last().unwrap().0 - slow[0].0 - 4.0 / app.zoom as f64).abs() < 0.01);

    // A dot, a tap within one frame, and a lift plus new press within one frame.
    frame(&mut app, vec![button(a, true)]);
    frame(&mut app, vec![button(a, false)]);
    assert_eq!(strokes(&app).len(), 2);
    frame(&mut app, vec![button(a, true), button(a, false)]);
    assert_eq!(strokes(&app).len(), 3);
    frame(&mut app, vec![button(a, true)]);
    frame(&mut app, vec![button(a, false), button(a, true)]);
    assert_eq!(strokes(&app).len(), 4);
    frame(&mut app, vec![button(a, false)]);
    assert_eq!(strokes(&app).len(), 5);

    // One eraser tap removes one of the stacked dots.
    app.tool = ActiveTool::ObjectEraser;
    frame(&mut app, vec![button(a, true)]);
    frame(&mut app, vec![button(a, false)]);
    assert_eq!(strokes(&app).len(), 4);
    app.tool = ActiveTool::Pen;

    // Hovering, or pressing outside the canvas, draws nothing.
    let toolbar = pos2(800., 30.);
    frame(&mut app, vec![Event::PointerMoved(toolbar)]);
    frame(&mut app, vec![button(toolbar, true)]);
    frame(&mut app, vec![Event::PointerMoved(a)]);
    frame(&mut app, vec![button(a, false)]);
    // Neither does the click that closes a dialog.
    app.new_note_modal.open = true;
    frame(&mut app, vec![]);
    frame(&mut app, vec![]);
    let outside = pos2(500., 800.);
    frame(&mut app, vec![Event::PointerMoved(outside)]);
    frame(&mut app, vec![button(outside, true)]);
    frame(&mut app, vec![button(outside, false)]);
    assert!(app.live_stroke.is_none());
    assert_eq!(strokes(&app).len(), 4);
}

#[test]
fn pen_pressure_eraser_and_palm() {
    use egui::{pos2, Event, PointerButton, Pos2, RawInput, Rect, TouchPhase};
    use freeink_input::PointerPhase::{self, *};
    let mut app = app();
    app.add_note(Note::new("n".into(), "pen", PageTemplate::Blank, 1));
    let ctx = egui::Context::default();
    crate::ui::configure(&ctx, &app.resources);
    let ppp = 1.5;
    let mut time = 0.0;
    // One frame. `pen` is (phase, x, pressure, eraser); egui repeats it as a touch.
    let mut frame = |app: &mut FreeInkApp,
                     pen: &[(PointerPhase, f64, f64, bool)],
                     palm: &[(TouchPhase, f32)]| {
        let mut events = Vec::new();
        let mut touch = |phase, x| {
            let pos = pos2(x, 500.);
            events.push(Event::Touch {
                device_id: egui::TouchDeviceId(0),
                id: egui::TouchId(0),
                phase,
                pos,
                force: None,
            });
            events.push(Event::PointerMoved(pos));
            if phase != TouchPhase::Move {
                events.push(Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed: phase == TouchPhase::Start,
                    modifiers: Default::default(),
                });
            }
        };
        for &(phase, x, pressure, eraser_tip) in pen {
            app.pen_queue.lock().unwrap().push(PointerEvent {
                pointer_id: 7,
                source: InputSource::Pen,
                phase,
                x: x * ppp,
                y: 500. * ppp,
                pressure,
                tilt_x: 20.,
                tilt_y: -10.,
                twist: 0.,
                eraser_tip,
                time_ms: 0.,
            });
            let phase = match phase {
                Down => TouchPhase::Start,
                Up => TouchPhase::End,
                _ => TouchPhase::Move,
            };
            touch(phase, x as f32);
        }
        for &(phase, x) in palm {
            touch(phase, x);
        }
        time += 0.016;
        let mut input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1420., 920.))),
            time: Some(time),
            events,
            ..Default::default()
        };
        input
            .viewports
            .get_mut(&egui::ViewportId::ROOT)
            .unwrap()
            .native_pixels_per_point = Some(ppp as f32);
        let _ = ctx.run(input, |ctx| app.draw_workspace(ctx));
    };
    frame(&mut app, &[], &[]);

    // Every sample keeps its own pressure and tilt, once, at the right place.
    frame(&mut app, &[(Hover, 700., 0., false)], &[]);
    frame(&mut app, &[(Down, 700., 0.1, false)], &[]);
    let batch = [(Move, 720., 0.4, false), (Move, 740., 0.9, false)];
    frame(&mut app, &batch, &[]);
    frame(&mut app, &[(Up, 750., 0., false)], &[]);
    let Item::Stroke { points, .. } = &*app.current_page().items[0] else {
        panic!("expected a stroke");
    };
    let pressures: Vec<f64> = points.iter().map(|p| p.p).collect();
    assert_eq!(pressures, [0.1, 0.4, 0.9, 0.9]);
    assert!(points.iter().take(3).all(|p| (p.tx, p.ty) == (20., -10.)));
    let length = points[3].x - points[0].x;
    assert!((length - 50. / app.zoom as f64).abs() < 0.01, "{length}");

    let sharp = &app.views[&0].surface;
    assert_eq!(sharp.scale, app.zoom * ppp as f32, "150% display");

    // A palm resting next to the pen draws nothing.
    use TouchPhase::{End, Move as Slide, Start};
    frame(&mut app, &[(Hover, 700., 0., false)], &[(Start, 900.)]);
    frame(&mut app, &[], &[(Slide, 950.)]);
    frame(&mut app, &[], &[(End, 950.)]);
    assert_eq!(app.current_page().items.len(), 1);

    // A palm that lands first is dropped when the pen touches.
    for _ in 0..40 {
        frame(&mut app, &[], &[]);
    }
    frame(&mut app, &[], &[(Start, 900.)]);
    assert_eq!(app.drawing, Some(InputSource::Touch));
    frame(&mut app, &[(Down, 600., 0.5, false)], &[(Slide, 950.)]);
    frame(&mut app, &[(Up, 610., 0., false)], &[(End, 950.)]);
    assert_eq!(app.current_page().items.len(), 2);

    // The eraser end erases with any tool selected, and the tool stays selected.
    frame(&mut app, &[(Down, 720., 0.5, true)], &[]);
    frame(&mut app, &[(Up, 720., 0., true)], &[]);
    assert_eq!(app.current_page().items.len(), 1);
    assert_eq!(app.tool, ActiveTool::Pen);

    // Opening another note mid-stroke does not carry the ink over.
    frame(&mut app, &[(Down, 700., 0.5, false)], &[]);
    app.switch_note(1);
    let count = app.current_page().items.len();
    frame(&mut app, &[(Up, 740., 0., false)], &[]);
    assert_eq!(app.current_page().items.len(), count);
    app.switch_note(0);

    // Fingers still draw when no pen is around.
    for _ in 0..40 {
        frame(&mut app, &[], &[]);
    }
    frame(&mut app, &[], &[(Start, 900.)]);
    frame(&mut app, &[], &[(End, 920.)]);
    assert_eq!(app.current_page().items.len(), 2);
}

#[test]
fn two_fingers_move_and_zoom_the_page_and_a_palm_does_not() {
    use egui::{pos2, vec2, Event, MouseWheelUnit, PointerButton, Pos2, RawInput, Rect};
    use egui::{TouchDeviceId, TouchId, TouchPhase, TouchPhase::*};
    let mut app = app();
    let mut note = Note::new("n".into(), "touch", PageTemplate::Blank, 1);
    note.pages = vec![Page::new(PageTemplate::Blank); 5];
    app.add_note(note);
    app.set_zoom(1.0);
    let ctx = egui::Context::default();
    crate::ui::configure(&ctx, &app.resources);
    let mut time = 10.0;
    let mut frame = |app: &mut FreeInkApp, seconds: f64, events: Vec<Event>| {
        time += seconds;
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1420., 920.))),
            time: Some(time),
            modifiers: match events[..] {
                [Event::MouseWheel { modifiers, .. }] => modifiers,
                _ => Default::default(),
            },
            events,
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| app.draw_workspace(ctx));
    };
    // The first finger is the pointer, too.
    let finger = |id: u64, phase: TouchPhase, x: f32, y: f32| {
        let pos = pos2(x, y);
        let mut events = vec![Event::Touch {
            device_id: TouchDeviceId(0),
            id: TouchId(id),
            phase,
            pos,
            force: None,
        }];
        if id == 0 {
            events.push(Event::PointerMoved(pos));
            if phase != Move {
                events.push(Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed: phase == Start,
                    modifiers: Default::default(),
                });
            }
        }
        events
    };
    let both = |phase, a: (f32, f32), b: (f32, f32)| {
        [finger(0, phase, a.0, a.1), finger(1, phase, b.0, b.1)].concat()
    };
    let lift = |app: &mut FreeInkApp, frame: &mut dyn FnMut(&mut FreeInkApp, f64, Vec<Event>)| {
        frame(app, 0.016, both(End, (800., 500.), (900., 500.)));
        frame(app, 1.0, vec![]);
    };
    frame(&mut app, 0.016, vec![]);

    // The first finger lands alone and begins to draw.
    frame(&mut app, 0.016, finger(0, Start, 800., 500.));
    frame(&mut app, 0.016, finger(0, Move, 801., 500.));
    assert_eq!(app.drawing, Some(InputSource::Touch));
    frame(&mut app, 0.016, finger(1, Start, 900., 500.));
    let (pan, middle) = (app.pan, app.view_size.x / 2.0);
    let left = 1420.0 - app.view_size.x;
    let on_page = |app: &FreeInkApp, x: f32| (x - left - middle - app.pan.x) / app.zoom;
    let under = on_page(&app, 850.5);
    frame(&mut app, 0.016, both(Move, (750., 500.), (949., 500.)));
    assert!((app.zoom - 199. / 99.).abs() < 0.01, "{}", app.zoom);
    assert!((on_page(&app, 849.5) - under).abs() < 0.6);
    let zoom = app.zoom;
    frame(&mut app, 0.016, both(Move, (750., 450.), (949., 450.)));
    assert_eq!(app.zoom, zoom, "both moved the same way");
    assert!(app.pan.y < pan.y - 40.0);
    // Fingers that touch are no distance apart.
    let zoom = app.zoom;
    frame(&mut app, 0.016, both(Move, (800., 450.), (800., 450.)));
    frame(&mut app, 0.016, both(Move, (800., 450.), (800., 450.)));
    frame(&mut app, 0.016, both(Move, (750., 450.), (949., 450.)));
    assert!((0.25..=3.0).contains(&app.zoom), "{}", app.zoom);
    app.zoom = zoom;
    // One finger that stays does not draw.
    frame(&mut app, 0.016, finger(1, End, 949., 450.));
    frame(&mut app, 0.016, finger(0, Move, 700., 480.));
    lift(&mut app, &mut frame);
    assert!(app.current_note().pages.iter().all(|p| p.items.is_empty()));

    // A hand that comes down during a long stroke neither ends it nor moves the page.
    let view = (app.pan, app.zoom);
    frame(&mut app, 0.016, finger(0, Start, 800., 500.));
    frame(&mut app, 0.5, finger(0, Move, 820., 500.));
    frame(&mut app, 0.016, finger(1, Start, 900., 600.));
    frame(&mut app, 0.016, both(Move, (840., 500.), (930., 640.)));
    lift(&mut app, &mut frame);
    assert_eq!((app.pan, app.zoom), view);
    assert_eq!(app.current_page().items.len(), 1);

    // What the first finger erased comes back.
    app.tool = ActiveTool::ObjectEraser;
    frame(&mut app, 0.016, finger(0, Start, 820., 500.));
    assert!(app.current_page().items.is_empty());
    frame(&mut app, 0.016, finger(1, Start, 900., 500.));
    lift(&mut app, &mut frame);
    assert_eq!(app.current_page().items.len(), 1);
    app.tool = ActiveTool::Pen;
    assert_eq!((app.pan, app.zoom), view);

    // Nor does one that rests beside a pen, also after the pen has gone.
    let pen = |phase| PointerEvent {
        pointer_id: 7,
        source: InputSource::Pen,
        phase,
        x: 700.,
        y: 500.,
        pressure: 0.5,
        tilt_x: 0.,
        tilt_y: 0.,
        twist: 0.,
        eraser_tip: false,
        time_ms: 0.,
    };
    frame(&mut app, 0.016, both(Start, (800., 500.), (900., 500.)));
    app.pen_queue.lock().unwrap().push(pen(PointerPhase::Hover));
    frame(&mut app, 0.016, vec![]);
    frame(&mut app, 2.0, both(Move, (780., 560.), (930., 580.)));
    lift(&mut app, &mut frame);
    assert_eq!((app.pan, app.zoom), view);
    assert_eq!(app.current_page().items.len(), 1);

    // A touchpad reports zooming by itself (Mac), or as a wheel with Ctrl (Windows).
    frame(&mut app, 0.016, vec![Event::PointerMoved(pos2(850., 500.))]);
    app.set_zoom(1.0);
    for _ in 0..10 {
        frame(&mut app, 0.016, vec![Event::Zoom(1.002)]);
    }
    assert!((app.zoom - 1.02).abs() < 0.001, "{}", app.zoom);
    let before = app.pan;
    let wheel = Event::MouseWheel {
        unit: MouseWheelUnit::Line,
        delta: vec2(0., 1.),
        modifiers: egui::Modifiers::CTRL,
    };
    frame(&mut app, 0.016, vec![wheel]);
    for _ in 0..30 {
        frame(&mut app, 0.016, vec![]);
    }
    assert!((1.15..1.35).contains(&app.zoom), "{}", app.zoom);
    assert!(app.pan.y < before.y, "zooms at the pointer");
}

#[test]
fn erasers_reach_wrapped_lines_and_one_undo_brings_back_a_swipe() {
    use egui::{pos2, vec2, Event, PointerButton, Pos2, RawInput, Rect};
    let mut app = app();
    app.add_note(Note::new("n".into(), "erase", PageTemplate::Blank, 1));
    for y in [100.0, 400.0] {
        app.text_edit = typing(None, &"many words ".repeat(12));
        let text = app.text_edit.as_mut().unwrap();
        // Wide enough that the first ends above the second with any system's font.
        (text.y, text.w) = (y, 400.0);
        app.commit_text_edit();
    }
    let box_ = app.bounds(&app.current_page().items[0]);
    assert!((60.0..280.0).contains(&box_.h), "{} high", box_.h);
    let low = box_.y + box_.h - 15.0;
    app.apply_pixel_eraser(vec![RawSample::new(50.0, low, 0.5)]);
    assert_eq!(app.current_page().items[0].erasures().len(), 1);
    assert_eq!(app.current_page().items[1].erasures().len(), 0);
    app.undo();

    let ctx = egui::Context::default();
    crate::ui::configure(&ctx, &app.resources);
    let screen = Rect::from_min_size(Pos2::ZERO, vec2(1420., 920.));
    let frame = |app: &mut FreeInkApp, events| {
        let input = RawInput {
            screen_rect: Some(screen),
            events,
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| app.draw_workspace(ctx));
    };
    app.tool = ActiveTool::ObjectEraser;
    frame(&mut app, vec![]);
    let canvas = pos2(
        screen.right() - app.view_size.x / 2. - PAGE_W as f32 * app.zoom / 2.,
        screen.bottom() - 50. - app.view_size.y + PAGE_MARGIN,
    );
    let at = |y: f64| canvas + vec2(50., y as f32) * app.zoom;
    let button = |pos, pressed| Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Default::default(),
    };
    let (a, b) = (at(low), at(415.0));
    frame(&mut app, vec![Event::PointerMoved(a), button(a, true)]);
    frame(&mut app, vec![Event::PointerMoved(b)]);
    frame(&mut app, vec![button(b, false)]);
    assert_eq!(app.current_page().items.len(), 0);
    app.undo();
    assert_eq!(app.current_page().items.len(), 2);
}

#[test]
fn images_move_resize_layer_and_undo() {
    use egui::{pos2, vec2, Event, PointerButton, Pos2, RawInput, Rect};
    let mut app = app();
    app.add_note(Note::new("n".into(), "img", PageTemplate::Blank, 1));
    let ctx = egui::Context::default();
    crate::ui::configure(&ctx, &app.resources);
    let screen = Rect::from_min_size(Pos2::ZERO, vec2(1420., 920.));
    let mut time = 0.0;
    let mut frame = |app: &mut FreeInkApp, events| {
        time += 0.016;
        let input = RawInput {
            screen_rect: Some(screen),
            time: Some(time),
            events,
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| app.draw_workspace(ctx));
    };
    frame(&mut app, vec![]);
    // Drag between two page points, checking that nothing changes before the release.
    let mut drag = |app: &mut FreeInkApp, from: (f64, f64), to: (f64, f64)| {
        let canvas = pos2(
            screen.right() - app.view_size.x,
            screen.bottom() - 50. - app.view_size.y,
        );
        let left = canvas.x + (app.view_size.x - PAGE_W as f32 * app.zoom) / 2.;
        let top = canvas.y + PAGE_MARGIN + app.pan.y;
        let at = |p: (f64, f64)| pos2(left, top) + vec2(p.0 as f32, p.1 as f32) * app.zoom;
        let (a, b) = (at(from), at(to));
        let button = |pos, pressed| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        let before = app.current_page().items.clone();
        frame(app, vec![Event::PointerMoved(a), button(a, true)]);
        frame(app, vec![Event::PointerMoved(a + (b - a) / 2.)]);
        frame(app, vec![Event::PointerMoved(b)]);
        assert_eq!(app.current_page().items, before);
        frame(app, vec![button(b, false)]);
    };
    let image_box = |app: &FreeInkApp| {
        let mut items = app.current_page().items.iter();
        items
            .find(|it| matches!(***it, Item::Image { .. }))
            .map(|it| app.bounds(it))
            .unwrap()
    };
    let near = |a: f64, b: f64| assert!((a - b).abs() < 1.0, "{a} is not {b}");

    let img = import_image_rgba(200, 100, vec![200; 200 * 100 * 4]).unwrap();
    app.insert_image(img.clone());
    assert!(app.selection.len() == 1 && app.tool == ActiveTool::Lasso);
    let b = image_box(&app);
    near(b.x + b.w / 2., PAGE_W / 2.);
    assert!(b.y >= 0. && b.y + b.h < app.view_size.y as f64 / app.zoom as f64);

    // Move it, then pull its bottom right corner: the shape is kept.
    let mid = (b.x + b.w / 2., b.y + b.h / 2.);
    drag(&mut app, mid, (mid.0 - 100., mid.1 + 40.));
    let m = image_box(&app);
    near(m.x, b.x - 100.);
    near(m.y, b.y + 40.);
    near(m.w, b.w);
    let corner = (m.x + m.w, m.y + m.h);
    drag(&mut app, corner, (corner.0 + 100., corner.1 + 50.));
    let r = image_box(&app);
    near(r.w, m.w + 100.);
    near(r.w / r.h, 2.);
    near(r.x, m.x);
    // One undo per drag.
    app.undo();
    near(image_box(&app).w, m.w);
    app.undo();
    near(image_box(&app).x, b.x);
    app.redo();
    app.redo();
    near(image_box(&app).w, r.w);

    // A tap selects, a second image goes elsewhere, layers swap and Delete removes.
    app.selection.clear();
    let inside = (r.x + 20., r.y + 20.);
    drag(&mut app, inside, inside);
    assert!(app.selection.len() == 1);
    let first = app.selection.clone();
    app.insert_image(img.clone());
    app.insert_image(img);
    let boxes: Vec<_> = app
        .current_page()
        .items
        .iter()
        .map(|i| app.bounds(i))
        .collect();
    assert!(boxes[1].x != boxes[2].x);
    app.selection = first.clone();
    app.layer_selection(true);
    assert!(crate::state::is_selected(
        &first,
        &app.current_page().items[2]
    ));
    app.layer_selection(false);
    assert!(crate::state::is_selected(
        &first,
        &app.current_page().items[0]
    ));
    app.delete_selection();
    assert_eq!(app.current_page().items.len(), 2);
}

#[test]
fn text_boxes_near_the_right_edge_are_wide_enough() {
    use egui::{Event, PointerButton, RawInput, Rect};
    let mut app = app();
    app.tool = ActiveTool::Text;
    let ctx = egui::Context::default();
    crate::ui::configure(&ctx, &app.resources);
    let screen = Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(1420., 920.));
    let frame = |app: &mut FreeInkApp, events| {
        let input = RawInput {
            screen_rect: Some(screen),
            events,
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| app.draw_workspace(ctx));
    };
    frame(&mut app, vec![]);
    frame(&mut app, vec![]);
    // The page is 816 wide in the middle of the canvas, right of the sidebar.
    let canvas = Rect::from_min_max(egui::pos2(1420. - app.view_size.x, 136.), screen.max);
    let pos = canvas.center() + Vec2::new(PAGE_W as f32 / 2. * app.zoom - 6., 0.);
    for pressed in [true, false] {
        let click = Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        frame(&mut app, vec![Event::PointerMoved(pos), click]);
    }
    let text = app.text_edit.as_ref().expect("a click starts a text box");
    assert!(text.w >= 180. && text.x + text.w <= PAGE_W);
}

#[test]
fn a_finger_taken_away_by_the_system_draws_nothing_and_closing_keeps_the_stroke() {
    use egui::{pos2, vec2, Event, PointerButton, RawInput, Rect, TouchPhase};
    let mut app = app();
    let ctx = egui::Context::default();
    crate::ui::configure(&ctx, &app.resources);
    let frame = |app: &mut FreeInkApp, events| {
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1420., 920.))),
            events,
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| app.draw_workspace(ctx));
    };
    frame(&mut app, vec![]);
    frame(&mut app, vec![]);
    let before = app.current_page().items.len();
    let (from, to) = (pos2(800., 600.), pos2(860., 620.));
    let touch = |phase, pos| Event::Touch {
        device_id: egui::TouchDeviceId(0),
        id: egui::TouchId(0),
        phase,
        pos,
        force: None,
    };
    let button = |pos, pressed| Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Default::default(),
    };
    let draw = |app: &mut FreeInkApp| {
        let start = vec![
            touch(TouchPhase::Start, from),
            Event::PointerMoved(from),
            button(from, true),
        ];
        frame(app, start);
        let next = vec![touch(TouchPhase::Move, to), Event::PointerMoved(to)];
        frame(app, next);
        assert!(app.drawing.is_some());
    };
    draw(&mut app);
    let cancel = vec![touch(TouchPhase::Cancel, to), Event::PointerGone];
    frame(&mut app, cancel);
    assert!(app.drawing.is_none(), "saving and shortcuts go on");
    assert_eq!(app.current_page().items.len(), before);

    // A normal lift also ends with the pointer gone.
    draw(&mut app);
    let lift = vec![
        touch(TouchPhase::End, to),
        button(to, false),
        Event::PointerGone,
    ];
    frame(&mut app, lift);
    assert_eq!(app.current_page().items.len(), before + 1);

    draw(&mut app);
    assert!(app.may_close(&ctx));
    let saved = app.store.as_ref().unwrap().load_all().unwrap().notes;
    assert_eq!(saved[0].0.pages[0].items.len(), before + 2);
}
