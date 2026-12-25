//! The tour of the features: one part of the window stays bright, the rest goes dark, and a card
//! beside it tells what it does.

use crate::state::FreeInkApp;
use crate::ui::{bold, motion, muted, primary};
use egui::{vec2, Color32, Id, Key, Modifiers, Order, Pos2, Rect, RichText, Stroke, Vec2};
use freeink_core::tr;

/// The parts that are bright, by the names given to `mark`, then the title and the text.
const STEPS: [(&[&str], &str, &str); 12] = [
    (
        &["Page"],
        "Write on the page",
        "Write with the pen: press harder for a wider line. Two fingers, or the wheel with Ctrl, move and zoom the page. Hold Space to drag it.",
    ),
    (
        &["Pen", "Highlighter"],
        "Pen, pencil and highlighter",
        "Each one remembers its own color and width. The highlighter follows the text under it, or click it again to draw freely. The keys are P, K and H.",
    ),
    (
        &["Colors"],
        "Color and width",
        "Press + for any other color. The keys [ and ] make the line thinner or thicker.",
    ),
    (
        &["Eraser"],
        "Two erasers",
        "Click the eraser to choose: one removes whole strokes, the other only what it touches. The eraser end of a pen works, too.",
    ),
    (
        &["Lasso"],
        "Move what you wrote",
        "Draw a loop around ink, text or pictures. Then move, resize, copy or delete them.",
    ),
    (
        &["Shapes"],
        "Shapes and straight lines",
        "Lines, arrows, rectangles, ellipses and triangles. The ruler at the end of this row makes every pen draw straight.",
    ),
    (
        &["Text"],
        "Make room to solve homework",
        "Click a line of a PDF or a Word file with this tool, then press Enter: the text below moves down and leaves space to write by hand. On other pages it types text.",
    ),
    (
        &["Import"],
        "Open your files",
        "PDFs, Word files, pictures and .freeink notes. You can also drop them on the window. PDFs stay as sharp as the original.",
    ),
    (
        &["Save", "Export"],
        "Save, print and share",
        "Notes save themselves. Under Save you can print, keep a file of your own and set up automatic backups. Export makes a PDF in full quality or a picture.",
    ),
    (
        &["Pages"],
        "Pages and paper",
        "Turn and add pages, choose lined, graph, dotted or music paper, and zoom.",
    ),
    (
        &["Notes"],
        "All your notes",
        "New notes, search and the list are here. The button at the top hides and shows it.",
    ),
    (
        &["Help"],
        "Stuck? Click Help",
        "Steps for everything, answers to common problems, and a way to write to the developer. You can also see this tour again.",
    ),
];

const CARD: f32 = 340.;
const GAP: f32 = 14.;
const ROUND: f32 = 10.;

/// Remembers where a part of the window is, for the step that shows it.
pub fn mark(ui: &egui::Ui, name: &'static str, rect: Rect) {
    ui.data_mut(|d| d.insert_temp(Id::new(("tour", name)), rect));
}

fn bright_part(ctx: &egui::Context, names: &[&'static str]) -> Option<Rect> {
    let find = |name| ctx.data(|d| d.get_temp::<Rect>(Id::new(("tour", name))));
    let parts = names.iter().copied().filter_map(find);
    let all = parts.reduce(|a, b| a.union(b))?;
    Some(all.expand(4.).intersect(ctx.screen_rect().shrink(3.)))
}

/// Darkens the window except for `inner`, whose corners are round.
fn all_but(inner: Rect, outer: Rect) -> egui::Mesh {
    let dark = Color32::from_black_alpha(165);
    let mut mesh = egui::Mesh::default();
    for (min, max) in [
        (outer.min, Pos2::new(outer.right(), inner.top())),
        (Pos2::new(outer.left(), inner.bottom()), outer.max),
        (Pos2::new(outer.left(), inner.top()), inner.left_bottom()),
        (inner.right_top(), Pos2::new(outer.right(), inner.bottom())),
    ] {
        mesh.add_colored_rect(Rect::from_min_max(min, max), dark);
    }
    // Between each corner and its arc.
    let round = inner.shrink(ROUND);
    for (corner, center, turn) in [
        (inner.right_bottom(), round.right_bottom(), 0.),
        (inner.left_bottom(), round.left_bottom(), 1.),
        (inner.left_top(), round.left_top(), 2.),
        (inner.right_top(), round.right_top(), 3.),
    ] {
        let first = mesh.vertices.len() as u32;
        mesh.colored_vertex(corner, dark);
        for i in 0..=8 {
            let angle = (turn + i as f32 / 8.) * std::f32::consts::FRAC_PI_2;
            mesh.colored_vertex(center + ROUND * Vec2::angled(angle), dark);
            if i > 0 {
                mesh.add_triangle(first, first + i, first + i + 1);
            }
        }
    }
    mesh
}

/// Below the bright part, else above, right or left of it, else in its middle.
fn card_place(bright: Rect, card: Vec2, screen: Rect) -> Pos2 {
    let screen = screen.shrink(GAP);
    let (below, right) = (bright.bottom() + GAP, bright.right() + GAP);
    let (above, left) = (bright.top() - GAP - card.y, bright.left() - GAP - card.x);
    let middle = bright.center() - card / 2.;
    let place = if below + card.y <= screen.bottom() {
        Pos2::new(middle.x, below)
    } else if above >= screen.top() {
        Pos2::new(middle.x, above)
    } else if right + card.x <= screen.right() {
        Pos2::new(right, middle.y)
    } else if left >= screen.left() {
        Pos2::new(left, middle.y)
    } else {
        middle
    };
    place.clamp(screen.min, (screen.max - card).max(screen.min))
}

pub fn draw_tour(app: &mut FreeInkApp, ctx: &egui::Context) {
    let Some(step) = app.tour else { return };
    let lang = app.lang;
    let (names, title, text) = STEPS[step];
    let screen = ctx.screen_rect();
    let bright =
        bright_part(ctx, names).unwrap_or(Rect::from_center_size(screen.center(), Vec2::ZERO));
    let place = |size| Rect::from_min_size(card_place(bright, size, screen), size);

    // Under the card, over everything else.
    let shade = ctx.layer_painter(egui::LayerId::new(Order::Middle, Id::new("tour_shade")));
    let light = motion::glide(ctx, Id::new("tour_light"), bright);
    shade.add(all_but(light, screen));
    let edge = Stroke::new(2_f32, Color32::from_rgb(137, 185, 255));
    shade.rect_stroke(light, ROUND, edge, egui::StrokeKind::Middle);

    let id = Id::new("tour_card");
    let size = egui::AreaState::load(ctx, id).and_then(|a| a.size);
    let size = size.unwrap_or(vec2(CARD, 200.));
    let area = egui::Modal::default_area(id).anchor(
        egui::Align2::LEFT_TOP,
        motion::glide(ctx, id, place(size)).min.to_vec2(),
    );
    let last = step + 1 == STEPS.len();
    let mut go = 0;
    let mut close = false;
    let card = egui::Modal::new(id)
        .area(area)
        .backdrop_color(Color32::TRANSPARENT)
        .frame(egui::Frame::window(&ctx.style()).inner_margin(20))
        .show(ctx, |ui| {
            ui.set_width(CARD - 40.);
            let count = format!("{} / {}", step + 1, STEPS.len());
            ui.label(RichText::new(count).size(12.5).color(muted(ui)));
            ui.label(RichText::new(tr(lang, title)).font(bold(18.)));
            ui.label(tr(lang, text));
            ui.add_space(8.);
            ui.horizontal(|ui| {
                if !last {
                    close = ui.button(tr(lang, "Skip")).clicked();
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let next = tr(lang, if last { "Start writing" } else { "Next" });
                    if ui.add(primary(next)).clicked() {
                        go = 1;
                    }
                    if step > 0 && ui.button(tr(lang, "Back")).clicked() {
                        go = -1;
                    }
                });
            });
        });
    if card.response.rect.size() != size {
        ctx.request_discard("the card of the tour got another size");
    }
    let free = ctx.memory(|m| m.focused().is_none());
    ctx.input_mut(|i| {
        let mut key = |key| i.consume_key(Modifiers::NONE, key);
        close |= key(Key::Escape);
        if key(Key::ArrowRight) || free && key(Key::Enter) {
            go = 1;
        } else if key(Key::ArrowLeft) {
            go = -1;
        }
    });
    let to = step.checked_add_signed(go).unwrap_or(0);
    app.tour = (!close && to < STEPS.len()).then_some(to);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::tests::app;

    /// Goes through the tour with the keyboard and returns where the bright parts were.
    fn walk(app: &mut FreeInkApp, size: Vec2) -> Vec<Rect> {
        let ctx = egui::Context::default();
        crate::ui::configure(&ctx, &app.resources);
        let screen = Rect::from_min_size(Pos2::ZERO, size);
        let frame = |app: &mut FreeInkApp, key| {
            let event = |key| egui::Event::Key {
                key,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::NONE,
            };
            let input = egui::RawInput {
                screen_rect: Some(screen),
                events: Option::map(key, event).into_iter().collect(),
                ..Default::default()
            };
            let _ = ctx.run(input, |ctx| app.frame(ctx));
        };
        frame(app, None);
        app.tour = Some(0);
        let mut parts = Vec::new();
        for (step, (names, ..)) in STEPS.iter().enumerate() {
            for _ in 0..15 {
                frame(app, None); // the light and the card move there
            }
            assert_eq!(app.tour, Some(step));
            assert!(app.is_dialog_open());
            for name in *names {
                let part = bright_part(&ctx, &[name]);
                assert!(part.is_some_and(|r| r.is_positive()), "{name} is not shown");
            }
            let bright = bright_part(&ctx, names).unwrap();
            assert!(screen.contains_rect(bright), "{names:?} at {bright:?}");
            let card = egui::AreaState::load(&ctx, Id::new("tour_card")).unwrap();
            assert!(
                screen.contains_rect(card.rect()),
                "{names:?} {:?}",
                card.rect()
            );
            let page = names.contains(&"Page");
            assert!(
                page || !card.rect().intersects(bright),
                "{names:?} is covered"
            );
            parts.push(bright);
            let key = if step % 2 == 0 {
                Key::Enter
            } else {
                Key::ArrowRight
            };
            frame(app, Some(key));
        }
        assert_eq!(app.tour, None);
        // Esc ends it at any step, and the arrow goes back.
        app.tour = Some(3);
        frame(app, Some(Key::ArrowLeft));
        assert_eq!(app.tour, Some(2));
        frame(app, Some(Key::Escape));
        assert_eq!(app.tour, None);
        parts
    }

    #[test]
    fn every_step_shows_its_part_beside_the_card() {
        for lang in [freeink_core::Language::En, freeink_core::Language::Vi] {
            let mut app = app();
            app.lang = lang;
            let wide = walk(&mut app, vec2(1420., 920.));
            app.views.clear(); // as at the start: a small window begins without the sidebar
            let small = walk(&mut app, vec2(760., 440.));
            assert_ne!(wide, small);
            for (_, title, text) in STEPS {
                assert_eq!(lang == freeink_core::Language::En, tr(lang, title) == title);
                assert_eq!(lang == freeink_core::Language::En, tr(lang, text) == text);
            }
        }
    }
}
