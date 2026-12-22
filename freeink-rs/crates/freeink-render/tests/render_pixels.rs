use freeink_core::{ErasureMask, Item, MaskPoint, Page, PageTemplate, ShapeKind};
use freeink_ink::{InkTool, RawSample, SmoothingLevel, StrokeStyle};
use freeink_render::{
    draw_item, draw_paper_template, draw_stroke_on_pixmap, render_page_export, ExportBackground,
    ExportImageFormat, PageRenderer, RenderResources, WetDrySurface,
};
use tiny_skia::Pixmap;

fn pixel_rgb(pm: &Pixmap, x: u32, y: u32) -> [u8; 3] {
    let p = pm.pixel(x, y).expect("pixel in bounds");
    [p.red(), p.green(), p.blue()]
}

#[test]
fn straight_40px_pen_stroke_covers_expected_pixels() {
    let mut pm = Pixmap::new(816, 1056).unwrap();
    draw_paper_template(&mut pm, PageTemplate::Blank, 1.0);
    let pts = vec![
        RawSample::new(50.0, 100.0, 0.5),
        RawSample::new(300.0, 100.0, 0.5),
    ];
    draw_stroke_on_pixmap(
        &mut pm,
        &pts,
        StrokeStyle {
            tool: InkTool::Pen,
            width: 40.0,
            smoothing: SmoothingLevel::Natural,
        },
        "#000000",
        PageTemplate::Blank,
        1.0,
        &[],
    );
    assert_eq!(pixel_rgb(&pm, 150, 100), [0, 0, 0]);
    assert_eq!(pixel_rgb(&pm, 150, 118), [0, 0, 0]);
    assert_eq!(pixel_rgb(&pm, 150, 125), [255, 255, 255]);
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
    surface.rebuild_dry(&page);
    let pts = vec![
        RawSample::new(100.0, 100.0, 0.5),
        RawSample::new(140.0, 120.0, 0.5),
        RawSample::new(180.0, 105.0, 0.5),
    ];
    let style = StrokeStyle {
        tool: InkTool::Pen,
        width: 4.0,
        smoothing: SmoothingLevel::Natural,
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
        erasures: Vec::new(),
    };
    let committed = surface.commit_stroke(&item, PageTemplate::Ruled).unwrap();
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
        erasures: Vec::new(),
    };
    for template in [PageTemplate::Ruled, PageTemplate::Dark] {
        for tool in [InkTool::Pen, InkTool::Pencil, InkTool::Highlighter] {
            let mut surface = WetDrySurface::new(1.5);
            let mut page = Page::new(template);
            page.items = vec![stroke(InkTool::Pen, "#1260a5", 130.0).into()];
            surface.rebuild_dry(&page);
            let item = stroke(tool, "#f0a829", 100.0);
            let Item::Stroke { points, .. } = &item else {
                unreachable!()
            };
            let style = StrokeStyle {
                tool,
                width: 6.0,
                smoothing: SmoothingLevel::Natural,
            };
            surface.paint_wet(points, style, "#f0a829", template);
            let wet = surface.composite_rgba_patch(surface.full_rect());
            surface.commit_stroke(&item, template);
            let dry = surface.composite_rgba_patch(surface.full_rect());
            let diff = wet.iter().zip(&dry).map(|(a, b)| a.abs_diff(*b)).max();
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
        },
        "#000000",
        PageTemplate::Blank,
        1.0,
        &[],
    );
    draw_stroke_on_pixmap(
        &mut pm,
        &ink,
        StrokeStyle {
            tool: InkTool::Highlighter,
            width: 6.0,
            smoothing: SmoothingLevel::Natural,
        },
        "#f0a829",
        PageTemplate::Blank,
        1.0,
        &[],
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
    surface.rebuild_dry_with_resources(&page, &mut resources, false);
    let rgba = surface.composite_rgba_patch(surface.full_rect());
    for x in 102..268 {
        let gray = rgba[(180 * 816 + x) * 4];
        assert!((120..=136).contains(&gray), "column {x}: {gray}");
    }
}
