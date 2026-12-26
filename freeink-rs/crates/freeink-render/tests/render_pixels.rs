use freeink_core::{split_ink, ErasureMask, Item, MaskPoint, Page, PageTemplate, ShapeKind};
use freeink_ink::{InkTool, RawSample, SmoothingLevel, StrokeStyle};
use freeink_render::{
    draw_item, draw_paper_template, draw_stroke_on_pixmap, render_page_export, ExportBackground,
    ExportImageFormat, Missing, RenderResources, WetDrySurface,
};
use tiny_skia::Pixmap;

fn pixel_rgb(pm: &Pixmap, x: u32, y: u32) -> [u8; 3] {
    let p = pm.pixel(x, y).expect("pixel in bounds");
    [p.red(), p.green(), p.blue()]
}

#[test]
fn pixel_eraser_mask_cuts_middle_of_wide_stroke_and_shape() {
    let mut pm = Pixmap::new(816, 1056).unwrap();
    draw_paper_template(&mut pm, PageTemplate::Blank, 1.0);
    let wide = Item::Stroke {
        id: None,
        ink_version: 2,
        tool: InkTool::Pen,
        color: "#000000".into(),
        width: 40.0,
        smoothing: None,
        points: vec![
            RawSample::new(50.0, 100.0, 0.5),
            RawSample::new(300.0, 100.0, 0.5),
        ],
        cut: [0.0; 2],
        erasures: vec![ErasureMask {
            width: 8.0,
            points: vec![
                MaskPoint { x: 90.0, y: 100.0 },
                MaskPoint { x: 210.0, y: 100.0 },
            ],
            aspect: None,
            even: false,
        }],
    };
    draw_item(&mut pm, &wide, PageTemplate::Blank, 1.0);
    assert_eq!(
        pixel_rgb(&pm, 150, 100),
        [255, 255, 255],
        "erased strip reveals paper"
    );
    assert_eq!(
        pixel_rgb(&pm, 150, 112),
        [0, 0, 0],
        "outer edge of wide stroke survives"
    );
    assert_eq!(pixel_rgb(&pm, 150, 118), [0, 0, 0], "as wide as it says");
    assert_eq!(pixel_rgb(&pm, 150, 125), [255, 255, 255]);

    let shape = Item::Shape {
        id: None,
        shape: ShapeKind::Rect,
        x: 50.0,
        y: 350.0,
        x2: 300.0,
        y2: 450.0,
        width: 10.0,
        color: "#000000".into(),
        erasures: vec![ErasureMask {
            width: 24.0,
            points: vec![
                MaskPoint { x: 150.0, y: 330.0 },
                MaskPoint { x: 150.0, y: 370.0 },
            ],
            aspect: None,
            even: false,
        }],
    };
    draw_item(&mut pm, &shape, PageTemplate::Blank, 1.0);
    assert_eq!(pixel_rgb(&pm, 150, 350), [255, 255, 255]);
    assert_eq!(pixel_rgb(&pm, 80, 350), [0, 0, 0]);
}

#[test]
fn wet_dry_surface_tracks_tight_dirty_rect_and_clears_on_commit() {
    let mut surface = WetDrySurface::new(1.0);
    let page = Page::new(PageTemplate::Ruled);
    surface.rebuild_dry(&page, &mut RenderResources::new(), true);
    let pts = vec![
        RawSample::new(100.0, 100.0, 0.5),
        RawSample::new(140.0, 120.0, 0.5),
        RawSample::new(180.0, 105.0, 0.5),
    ];
    let style = StrokeStyle {
        tool: InkTool::Pen,
        width: 4.0,
        smoothing: SmoothingLevel::Natural,
        ..StrokeStyle::default()
    };
    let dirty = surface
        .paint_wet(&pts, style, "#262e3a", PageTemplate::Ruled)
        .unwrap();
    assert!(dirty.w < 200 && dirty.h < 200);
    assert!(surface.last_wet_dirty.is_some());

    let item = Item::Stroke {
        id: None,
        ink_version: 2,
        tool: InkTool::Pen,
        color: "#262e3a".into(),
        width: 4.0,
        smoothing: Some(SmoothingLevel::Natural),
        points: pts,
        cut: [0.0; 2],
        erasures: Vec::new(),
    };
    let committed = surface
        .commit_stroke(&item.clone().into(), PageTemplate::Ruled)
        .unwrap();
    assert!(committed.w > 0 && committed.h > 0);
    assert!(surface.last_wet_dirty.is_none());
}

#[test]
fn ink_looks_the_same_before_and_after_the_pen_lifts() {
    let stroke = |tool, color: &str, y| Item::Stroke {
        id: None,
        ink_version: 2,
        tool,
        color: color.into(),
        width: 6.0,
        smoothing: Some(SmoothingLevel::Natural),
        points: vec![
            RawSample::new(100.0, 100.0, 0.5),
            RawSample::new(200.0, y, 0.5),
        ],
        cut: [0.0; 2],
        erasures: Vec::new(),
    };
    for template in [PageTemplate::Ruled, PageTemplate::Dark] {
        for tool in [InkTool::Pen, InkTool::Pencil, InkTool::Highlighter] {
            let mut surface = WetDrySurface::new(1.5);
            let mut page = Page::new(template);
            page.items = vec![stroke(InkTool::Pen, "#1260a5", 130.0).into()];
            surface.rebuild_dry(&page, &mut RenderResources::new(), true);
            let item = stroke(tool, "#f0a829", 100.0);
            let Item::Stroke { points, .. } = &item else {
                unreachable!()
            };
            let style = StrokeStyle {
                tool,
                width: 6.0,
                smoothing: SmoothingLevel::Natural,
                ..StrokeStyle::default()
            };
            surface.paint_wet(points, style, "#f0a829", template);
            let wet = surface.composite_rgba_patch(surface.full_rect(), |p| p);
            surface.commit_stroke(&item.clone().into(), template);
            let dry = surface.composite_rgba_patch(surface.full_rect(), |p| p);
            let diff = wet
                .as_flattened()
                .iter()
                .zip(dry.as_flattened())
                .map(|(a, b)| a.abs_diff(*b))
                .max();
            assert!(diff.unwrap() <= 2, "{tool:?} on {template:?}: {diff:?}");
        }
    }
}

#[test]
fn highlighter_multiply_preserves_black_ink_underneath() {
    let mut pm = Pixmap::new(816, 1056).unwrap();
    draw_paper_template(&mut pm, PageTemplate::Blank, 1.0);
    let ink = vec![
        RawSample::new(100.0, 100.0, 0.5),
        RawSample::new(200.0, 100.0, 0.5),
    ];
    draw_stroke_on_pixmap(
        &mut pm,
        &ink,
        StrokeStyle {
            tool: InkTool::Pen,
            width: 6.0,
            smoothing: SmoothingLevel::Natural,
            ..StrokeStyle::default()
        },
        "#000000",
        PageTemplate::Blank,
        1.0,
    );
    draw_stroke_on_pixmap(
        &mut pm,
        &ink,
        StrokeStyle {
            tool: InkTool::Highlighter,
            width: 6.0,
            smoothing: SmoothingLevel::Natural,
            ..StrokeStyle::default()
        },
        "#f0a829",
        PageTemplate::Blank,
        1.0,
    );
    assert_eq!(pixel_rgb(&pm, 150, 100), [0, 0, 0]);
    assert_ne!(pixel_rgb(&pm, 150, 110), [255, 255, 255]);
}

#[test]
fn exports_transparent_png_and_jpeg() {
    let page = Page::new(PageTemplate::Ruled);
    let mut res = RenderResources::new();
    let png = render_page_export(
        &page,
        1.0,
        ExportBackground::Transparent,
        ExportImageFormat::Png,
        &mut res,
    )
    .unwrap();
    assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
    let jpg = render_page_export(
        &page,
        1.0,
        ExportBackground::Transparent,
        ExportImageFormat::Jpeg,
        &mut res,
    )
    .unwrap();
    assert_eq!(&jpg[..3], &[0xff, 0xd8, 0xff]);
}

#[test]
fn a_big_picture_is_shrunk_smoothly() {
    use base64::Engine as _;
    // Black and white columns one pixel wide come out as even gray.
    let img = image::GrayImage::from_fn(1200, 1200, |x, _| image::Luma([(x % 2) as u8 * 255]));
    let mut png = std::io::Cursor::new(Vec::new());
    img.write_to(&mut png, image::ImageFormat::Png).unwrap();
    let data = base64::engine::general_purpose::STANDARD.encode(png.into_inner());
    let mut page = Page::new(PageTemplate::Blank);
    page.items.push(
        Item::Image {
            id: None,
            src: format!("data:image/png;base64,{data}").into(),
            x: 100.0,
            y: 100.0,
            w: 170.0,
            h: 170.0,
            locked: false,
            erasures: Vec::new(),
        }
        .into(),
    );
    let mut surface = WetDrySurface::new(1.0);
    let mut resources = freeink_render::RenderResources::new();
    surface.rebuild_dry(&page, &mut resources, false);
    let rgba = surface.composite_rgba_patch(surface.full_rect(), |p| p);
    for x in 102..268 {
        let gray = rgba[180 * 816 + x][0];
        assert!((120..=136).contains(&gray), "column {x}: {gray}");
    }
}

/// Cutting erased ink into parts must not change how the page looks.
#[test]
fn parts_of_erased_ink_look_like_the_whole() {
    let mark = |width: f64, points: &[(f64, f64)]| ErasureMask {
        width,
        points: points.iter().map(|&(x, y)| MaskPoint { x, y }).collect(),
        aspect: None,
        even: true,
    };
    let ink = |tool, width, smoothing, erasures: Vec<ErasureMask>| {
        let points = (0..160).map(|i| {
            let t = f64::from(i) / 9.0;
            let p = 0.45 + 0.35 * (t * 0.8).sin();
            RawSample {
                tx: 20.0,
                ty: 10.0,
                ..RawSample::new(60.0 + f64::from(i) * 4.0, 300.0 + 40.0 * t.sin(), p)
            }
        });
        Item::Stroke {
            id: Some("ink".into()),
            ink_version: 2,
            tool,
            color: "#102030".into(),
            width,
            smoothing: Some(smoothing),
            points: points.collect(),
            cut: [0.0; 2],
            erasures,
        }
    };
    let shape = |shape, width, erasures| Item::Shape {
        id: Some("shape".into()),
        shape,
        x: 100.0,
        y: 200.0,
        x2: 500.0,
        y2: 420.0,
        width,
        color: "#102030".into(),
        erasures,
    };
    let across = |x: f64, width| mark(width, &[(x, 100.0), (x + 3.0, 500.0)]);
    let two = || vec![across(200.0, 20.0), across(400.0, 12.0)];
    let end = || {
        vec![
            across(150.0, 20.0),
            mark(30.0, &[(560.0, 300.0), (700.0, 300.0)]),
        ]
    };
    let nicked = vec![mark(6.0, &[(150.0, 200.0), (300.0, 200.0)])];
    let (pen, light) = (InkTool::Pen, InkTool::Highlighter);
    let (off, natural, smooth) = (
        SmoothingLevel::Off,
        SmoothingLevel::Natural,
        SmoothingLevel::Smooth,
    );
    let cases = [
        ("pen", ink(pen, 3.0, natural, two()), 3),
        ("smooth pen", ink(pen, 6.0, smooth, two()), 3),
        ("raw pen", ink(pen, 3.0, off, two()), 3),
        ("pencil", ink(InkTool::Pencil, 4.0, natural, two()), 3),
        (
            "wide light",
            ink(
                light,
                4.0,
                natural,
                vec![across(200.0, 20.0), across(400.0, 20.0)],
            ),
            3,
        ),
        ("short", ink(pen, 3.0, natural, end()), 3),
        ("line", shape(ShapeKind::Line, 9.0, two()), 3),
        ("arrow", shape(ShapeKind::Arrow, 5.0, two()), 3),
        ("frame", shape(ShapeKind::Rect, 9.0, two()), 4),
        ("ellipse", shape(ShapeKind::Ellipse, 4.0, two()), 4),
        ("nicked", shape(ShapeKind::Rect, 9.0, nicked), 1),
        (
            "one gap",
            shape(ShapeKind::Rect, 9.0, vec![mark(20.0, &[(100.0, 300.0)])]),
            1,
        ),
    ];
    let mut n = 0;
    for (name, item, count) in cases {
        let draw = |items: &[Item]| {
            let mut pm = Pixmap::new(816, 700).unwrap();
            draw_paper_template(&mut pm, PageTemplate::Blank, 1.0);
            for item in items {
                draw_item(&mut pm, item, PageTemplate::Blank, 1.0);
            }
            pm
        };
        let before = draw(std::slice::from_ref(&item));
        let parts = split_ink(&item, || {
            n += 1;
            format!("part{n}")
        });
        let parts = parts.unwrap_or_else(|| vec![item]);
        let after = draw(&parts);
        let diff = before.data().iter().zip(after.data());
        let diff: Vec<u8> = diff.map(|(a, b)| a.abs_diff(*b)).collect();
        let worst = diff.iter().max().unwrap();
        assert!(*worst < 120, "{name} looks different: {worst}");
        assert_eq!(parts.len(), count, "{name}");
        assert!(
            parts.iter().all(|p| split_ink(p, String::new).is_none()),
            "{name}: again"
        );
    }
}

#[test]
fn an_erased_item_looks_the_same_where_nothing_was_erased() {
    let mut resources = RenderResources::new();
    let (x, y, color) = (61.0, 90.0, String::from("#112233"));
    let shape = |shape, x2, y2| Item::Shape {
        id: None,
        shape,
        x,
        y,
        x2,
        y2,
        width: 9.0,
        color: color.clone(),
        erasures: Vec::new(),
    };
    let text = Item::Text {
        id: None,
        text: "Một dòng chữ dài, ẤỆ jgy".into(),
        x,
        y,
        w: 130.0,
        size: 41.0,
        weight: 400,
        font: String::new(),
        color: color.clone(),
        erasures: Vec::new(),
    };
    for item in [
        shape(ShapeKind::Rect, 300.0, 200.0),
        shape(ShapeKind::Arrow, 66.0, 88.0),
        shape(ShapeKind::Ellipse, -40.0, -30.0),
        text,
    ] {
        let mut erased = item.clone();
        // Far away, so nothing of the item goes.
        erased.erasures_mut().push(ErasureMask {
            width: 4.0,
            points: vec![MaskPoint { x: 700.0, y: 900.0 }],
            aspect: None,
            even: true,
        });
        let mut draw = |item: &Item| {
            let mut page = Page::new(PageTemplate::Blank);
            page.items.push(item.clone().into());
            let mut surface = WetDrySurface::new(1.5);
            surface.rebuild_dry(&page, &mut resources, true);
            surface.dry
        };
        let (whole, erased) = (draw(&item), draw(&erased));
        assert!(whole.data().iter().any(|v| *v < 100), "{item:?} is drawn");
        let same = |(a, b): (&u8, &u8)| a.abs_diff(*b) <= 2;
        assert!(whole.data().iter().zip(erased.data()).all(same), "{item:?}");
    }
}

#[test]
fn a_part_drawn_again_looks_like_the_whole_page_drawn_again() {
    let line = |tool, y: f64| Item::Stroke {
        id: None,
        ink_version: 2,
        tool,
        color: "#c02040".into(),
        width: 6.0,
        smoothing: None,
        points: (0..60)
            .map(|i| RawSample::new(80.0 + 9.0 * f64::from(i), y + f64::from(i % 7), 0.5))
            .collect(),
        cut: [0.0; 2],
        erasures: Vec::new(),
    };
    let arrow = Item::Shape {
        id: None,
        shape: ShapeKind::Arrow,
        x: 300.0,
        y: 500.0,
        x2: 310.0,
        y2: 230.0,
        width: 8.0,
        color: "#208040".into(),
        erasures: Vec::new(),
    };
    let text = Item::Text {
        id: None,
        text: "Many words that reach under the ink ".repeat(6),
        x: 90.0,
        y: 150.0,
        w: 300.0,
        size: 24.0,
        weight: 400,
        font: String::new(),
        color: "#203040".into(),
        erasures: Vec::new(),
    };
    let mut page = Page::new(PageTemplate::Ruled);
    let far = line(InkTool::Pen, 900.0);
    let gone = line(InkTool::Pen, 200.0);
    let items = [text, gone, line(InkTool::Highlighter, 210.0), arrow, far];
    page.items = items.map(std::sync::Arc::new).into();
    let mut resources = RenderResources::new();

    // Letters that are drawn larger than they are, because they would be too small.
    let mut tiny = page.items[0].clone();
    if let Item::Text { text, w, size, .. } = std::sync::Arc::make_mut(&mut tiny) {
        (*text, *w, *size) = ("tiny words\n".repeat(120), 30.0, 2.6);
    }
    let mut small = Page::new(PageTemplate::Ruled);
    for scale in [0.3, 0.6, 1.0] {
        let mut part = WetDrySurface::new(scale);
        part.rebuild_dry(&small, &mut resources, true);
        let empty = part.dry.clone();
        small.items.push(tiny.clone());
        part.update(&small, &mut resources, true, None);
        small.items.pop();
        part.update(&small, &mut resources, true, None);
        assert!(part.dry.data() == empty.data(), "at {scale}");
    }

    for scale in [0.9, 1.6] {
        let mut page = page.clone();
        let mut part = WetDrySurface::new(scale);
        part.rebuild_dry(&page, &mut resources, true);
        let before = part.dry.clone();
        let full = part.full_rect();
        assert_eq!(
            part.update(&page, &mut resources, true, None),
            (None, Missing::Nothing)
        );
        let mut check = |page: &Page, is_part: bool| {
            let (rect, missing) = part.update(page, &mut resources, true, None);
            assert_eq!(missing, Missing::Nothing);
            assert_eq!(rect.unwrap() != full, is_part, "{rect:?}");
            let mut whole = WetDrySurface::new(scale);
            whole.rebuild_dry(page, &mut resources, true);
            assert!(part.dry.data() == whole.dry.data(), "at {scale}");
        };
        let gone = page.items.remove(1);
        check(&page, true);
        // It comes back in its place, another one moves, and one goes to the top.
        page.items.insert(1, gone);
        check(&page, true);
        freeink_core::move_item(std::sync::Arc::make_mut(&mut page.items[3]), -40.0, 25.0);
        check(&page, true);
        let first = page.items.remove(0);
        page.items.push(first);
        check(&page, true);
        // Letters that are wider than the line they are in.
        let words = std::sync::Arc::make_mut(page.items.last_mut().unwrap());
        if let Item::Text { text, w, size, .. } = words {
            (*text, *w, *size) = ("WMW".into(), 6.0, 60.0);
        }
        check(&page, true);
        page.items.pop();
        check(&page, true);
        page.template = PageTemplate::Dots;
        check(&page, false);
        assert!(part.dry.data() != before.data());

        // Without time, a call draws only the paper, and the next one goes on from there.
        let mut slow = WetDrySurface::new(scale);
        let past = Some(std::time::Instant::now());
        let (rect, missing) = slow.update(&page, &mut resources, true, past);
        assert_eq!((rect, missing), (Some(full), Missing::Items));
        let (rect, missing) = slow.update(&page, &mut resources, true, None);
        assert_eq!(missing, Missing::Nothing);
        assert!(rect.unwrap() != full, "only what came on top");
        assert!(slow.dry.data() == part.dry.data());
    }
}

#[test]
fn many_strokes_at_once_look_like_one_after_the_other() {
    let mut page = Page::new(PageTemplate::Graph);
    let mark = ErasureMask {
        width: 24.0,
        points: [(0.0, 200.0), (800.0, 700.0)]
            .map(|(x, y)| MaskPoint { x, y })
            .into(),
        aspect: None,
        even: true,
    };
    for i in 0..230 {
        let (at, up) = (f64::from(i), f64::from(i % 60) * 17.0);
        let stroke = Item::Stroke {
            id: None,
            ink_version: 2,
            // Other tools and erased ink lie between the others, and blend with what is below.
            tool: match i % 20 {
                7 => InkTool::Highlighter,
                13 => InkTool::Pencil,
                _ => InkTool::Pen,
            },
            color: ["#c02040", "#2040c0", "#208040"][i as usize % 3].into(),
            width: 1.0 + at % 9.0,
            smoothing: None,
            points: (0..40)
                .map(|n| {
                    let n = f64::from(n);
                    RawSample::new(20.0 + at + 14.0 * n, up + 90.0 * (n * 0.4 + at).sin(), 0.5)
                })
                .collect(),
            cut: [0.0; 2],
            erasures: if i % 9 == 4 {
                vec![mark.clone()]
            } else {
                Vec::new()
            },
        };
        page.items.push(std::sync::Arc::new(stroke));
    }
    let mut resources = RenderResources::new();
    for scale in [0.7, 1.6] {
        let mut together = WetDrySurface::new(scale);
        together.rebuild_dry(&page, &mut resources, true);
        let mut single = Pixmap::new(together.dry.width(), together.dry.height()).unwrap();
        draw_paper_template(&mut single, page.template, scale);
        for item in &page.items {
            draw_item(&mut single, item, page.template, scale);
        }
        // A curve that is cut at the edge of a band is rounded a little differently.
        let pairs = together.dry.data().iter().zip(single.data());
        let off: Vec<_> = pairs
            .map(|(a, b)| a.abs_diff(*b))
            .filter(|d| *d > 2)
            .collect();
        assert!(
            off.len() * 1000 < single.data().len(),
            "{} at {scale}",
            off.len()
        );
        assert!(
            off.iter().all(|d| *d < 80),
            "a seam or a lost stroke at {scale}"
        );
        // Another note with as much ink is not drawn at once when there is no time.
        let mut other = page.clone();
        for item in &mut other.items {
            *item = std::sync::Arc::new((**item).clone());
        }
        let past = Some(std::time::Instant::now());
        let (_, missing) = together.update(&other, &mut resources, true, past);
        assert_eq!(missing, Missing::Items);
    }
}

#[test]
fn partial_rebuild_matches_full_rebuild_across_templates() {
    let mut resources = RenderResources::new();
    for template in [
        PageTemplate::Ruled,
        PageTemplate::Graph,
        PageTemplate::Dots,
        PageTemplate::Dark,
    ] {
        let mut page = Page::new(template);
        let kept_stroke = std::sync::Arc::new(Item::Stroke {
            id: Some("s1".into()),
            ink_version: 2,
            tool: InkTool::Pen,
            color: "#1e40af".into(),
            width: 4.0,
            smoothing: Some(SmoothingLevel::Natural),
            points: vec![
                RawSample::new(100.0, 120.0, 0.5),
                RawSample::new(260.0, 180.0, 0.7),
                RawSample::new(340.0, 260.0, 0.4),
            ],
            cut: [0.0; 2],
            erasures: vec![freeink_core::ErasureMask {
                width: 16.0,
                points: vec![
                    freeink_core::model::MaskPoint { x: 180.0, y: 140.0 },
                    freeink_core::model::MaskPoint { x: 200.0, y: 170.0 },
                ],
                aspect: None,
                even: true,
            }],
        });
        let removed_stroke = std::sync::Arc::new(Item::Stroke {
            id: Some("s2".into()),
            ink_version: 2,
            tool: InkTool::Highlighter,
            color: "#fde047".into(),
            width: 5.0,
            smoothing: Some(SmoothingLevel::Off),
            points: vec![
                RawSample::new(140.0, 150.0, 0.5),
                RawSample::new(300.0, 150.0, 0.5),
            ],
            cut: [0.0; 2],
            erasures: Vec::new(),
        });
        let shape = std::sync::Arc::new(Item::Shape {
            id: Some("sh1".into()),
            shape: ShapeKind::Rect,
            x: 150.0,
            y: 130.0,
            x2: 280.0,
            y2: 240.0,
            width: 3.0,
            color: "#dc2626".into(),
            erasures: Vec::new(),
        });
        page.items = vec![kept_stroke, removed_stroke, shape];

        for scale in [0.9, 1.5] {
            let mut partial = WetDrySurface::new(scale);
            partial.rebuild_dry(&page, &mut resources, true);

            // Remove the middle item to trigger `rebuild_part` on its dirty rect.
            let mut updated = page.clone();
            updated.items.remove(1);
            let (dirty, missing) = partial.update(&updated, &mut resources, true, None);
            assert!(dirty.is_some());
            assert_eq!(missing, Missing::Nothing);

            let mut full = WetDrySurface::new(scale);
            full.rebuild_dry(&updated, &mut resources, true);
            assert_eq!(
                partial.dry.data(),
                full.dry.data(),
                "partial rebuild must match full rebuild for {template:?} at {scale}"
            );
        }
    }
}
