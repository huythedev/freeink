//! Everything on a page: select, move, erase, type and insert.

use eframe::egui::TextureHandle;
use freeink_core::{
    hit_item, ink_distance, item_bounds, move_item, resize_box, split_ink, BoxRect, ErasureMask,
    Item, ResizeHandle, PAGE_W,
};
use freeink_ink::RawSample;
use freeink_io::{import_image_rgba, ImportedImage};
use std::sync::Arc;

use super::{new_id, ActiveTool, FreeInkApp, PAGE_MARGIN};

pub struct TextEditSession {
    pub item_id: Option<String>,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub size: f64,
    pub weight: u16,
    pub color: String,
    pub text: String,
}

/// The selection being moved or resized. The page changes once, when the drag ends; until
/// then the items are hidden on it and shown as a picture above it.
pub struct Drag {
    /// `None` moves the selection.
    pub handle: Option<ResizeHandle>,
    /// Bounds of the selection when the drag began.
    pub start: BoxRect,
    pub from: (f64, f64),
    pub to: (f64, f64),
    pub keep_aspect: bool,
    pub page_height: f64,
    pub moved: bool,
    pub picture: Option<TextureHandle>,
}

impl Drag {
    pub fn target(&self) -> BoxRect {
        let (dx, dy) = (self.to.0 - self.from.0, self.to.1 - self.from.1);
        let b = self.start;
        match self.handle {
            Some(h) => resize_box(
                b,
                h,
                dx,
                dy,
                PAGE_W,
                self.page_height,
                self.keep_aspect,
                24.0,
            ),
            // Its middle stays on the page, so it can always be grabbed again.
            None => BoxRect {
                x: (b.x + dx).clamp(-b.w / 2.0, PAGE_W - b.w / 2.0),
                y: (b.y + dy).clamp(-b.h / 2.0, self.page_height - b.h / 2.0),
                ..b
            },
        }
    }
}

pub fn is_selected(selection: &[String], item: &Item) -> bool {
    item.id()
        .is_some_and(|id| selection.iter().any(|s| s == id))
}

/// Resize handles of a box: corners first, they win on small images.
pub fn handles(b: BoxRect) -> [(ResizeHandle, f64, f64); 8] {
    use ResizeHandle::*;
    let (r, m) = (b.x + b.w, b.x + b.w / 2.0);
    let (d, c) = (b.y + b.h, b.y + b.h / 2.0);
    [
        (Nw, b.x, b.y),
        (Ne, r, b.y),
        (Se, r, d),
        (Sw, b.x, d),
        (N, m, b.y),
        (E, r, c),
        (S, m, d),
        (W, b.x, c),
    ]
}

impl FreeInkApp {
    pub fn bounds(&self, item: &Item) -> BoxRect {
        item_bounds(item, &|t, w, s, b| {
            self.resources.text.borrow_mut().height(t, w, s, b)
        })
    }

    pub fn hits(&self, item: &Item, x: f64, y: f64) -> bool {
        hit_item(item, x, y, &|t, w, s, b| {
            self.resources.text.borrow_mut().height(t, w, s, b)
        })
    }

    /// The item to take of those that are `hit` at a place: the top one or, among ink, the
    /// closest.
    pub fn item_at(&self, hit: impl Fn(&Item) -> bool, x: f64, y: f64) -> Option<usize> {
        let items = &self.current_page().items;
        let top = items.iter().rposition(|it| hit(it))?;
        let ink = |i: &usize| matches!(*items[*i], Item::Stroke { .. });
        if !ink(&top) {
            return Some(top);
        }
        let near = |i: &usize| ink_distance(&items[*i], x, y).unwrap_or(f64::INFINITY);
        let hits = (0..=top).rev().filter(ink).filter(|i| hit(&items[*i]));
        hits.min_by(|a, b| near(a).total_cmp(&near(b)))
    }

    /// Take away what the object eraser is on. A tap may miss the ink a little, but a swipe
    /// takes only what it touches.
    pub fn erase_object(&mut self, (x, y): (f64, f64), swipe: bool) {
        let hit = |app: &Self, it: &Item| {
            app.hits(it, x, y) && (!swipe || ink_distance(it, x, y).is_none_or(|d| d < 3.0))
        };
        self.part_ink(hit);
        let Some(idx) = self.item_at(|it| hit(self, it), x, y) else {
            return;
        };
        // One undo brings back everything a swipe took.
        if !std::mem::replace(&mut self.erased, true) {
            self.push_history();
        }
        self.current_page_mut().items.remove(idx);
        self.mark_changed();
        self.rebuild_page();
    }

    /// Cut the `touched` lines where the pixel eraser went through them. The page looks the
    /// same, but its parts can now be taken one by one.
    pub fn part_ink(&mut self, touched: impl Fn(&Self, &Item) -> bool) {
        let mut items = Vec::new();
        let mut parted = false;
        for it in &self.current_page().items {
            let erased = !it.erasures().is_empty() && touched(self, it);
            match erased.then(|| split_ink(it, new_id)).flatten() {
                Some(parts) => {
                    parted = true;
                    items.extend(parts.into_iter().map(Arc::new));
                }
                None => items.push(it.clone()),
            }
        }
        if parted {
            self.current_page_mut().items = items;
        }
    }

    pub fn apply_pixel_eraser(&mut self, pts: Vec<RawSample>) {
        if pts.is_empty() {
            return;
        }
        let mask = ErasureMask {
            width: self.eraser_width,
            points: pts
                .into_iter()
                .map(RawSample::rounded)
                .map(|p| freeink_core::model::MaskPoint { x: p.x, y: p.y })
                .collect(),
            aspect: None,
            even: true,
        };
        let items = &self.current_page().items;
        let (items, changed) = freeink_core::erase_items(items, mask.clone(), |it| self.bounds(it));
        if changed {
            self.push_history();
            self.current_page_mut().items = items;
            self.part_ink(|_, it| it.erasures().last() == Some(&mask));
            self.mark_changed();
            self.rebuild_page();
        }
    }

    /// Bounds around the selected items.
    pub fn selection_bounds(&self) -> Option<BoxRect> {
        let items = self.current_page().items.iter();
        items
            .filter(|it| is_selected(&self.selection, it))
            .map(|it| self.bounds(it))
            .reduce(|a, b| {
                let (x, y) = (a.x.min(b.x), a.y.min(b.y));
                BoxRect {
                    x,
                    y,
                    w: (a.x + a.w).max(b.x + b.w) - x,
                    h: (a.y + a.h).max(b.y + b.h) - y,
                }
            })
    }

    /// The selection is a single image, which can be resized.
    pub fn image_selected(&self) -> bool {
        let mut items = self.current_page().items.iter();
        self.selection.len() == 1
            && items
                .any(|it| matches!(**it, Item::Image { .. }) && is_selected(&self.selection, it))
    }

    /// Grab the selection at a page point: a resize handle within `reach`, or an item.
    pub fn start_drag(&mut self, p: (f64, f64), reach: f64) -> bool {
        let Some(start) = self.selection_bounds() else {
            return false;
        };
        let near = |&(_, x, y): &(ResizeHandle, f64, f64)| (x - p.0).hypot(y - p.1) <= reach;
        let handle = self
            .image_selected()
            .then(|| handles(start).into_iter().find(near))
            .flatten()
            .map(|(h, ..)| h);
        let mut items = self.current_page().items.iter();
        // Anywhere in the box that is shown around a selected item.
        let inside =
            |b: BoxRect| (b.x..=b.x + b.w).contains(&p.0) && (b.y..=b.y + b.h).contains(&p.1);
        if handle.is_none()
            && !items.any(|it| is_selected(&self.selection, it) && inside(self.bounds(it)))
        {
            return false;
        }
        self.drag = Some(Drag {
            handle,
            start,
            from: p,
            to: p,
            keep_aspect: true,
            page_height: self.current_page().height(),
            moved: false,
            picture: None,
        });
        true
    }

    pub fn finish_drag(&mut self) {
        let Some(drag) = self.drag.take().filter(|d| d.moved) else {
            return;
        };
        self.push_history();
        let next = drag.target();
        let sel = self.selection.clone();
        for it in &mut self.current_page_mut().items {
            if !is_selected(&sel, it) {
                continue;
            }
            match Arc::make_mut(it) {
                Item::Image {
                    x,
                    y,
                    w,
                    h,
                    erasures,
                    ..
                } if drag.handle.is_some() => {
                    let mut b = drag.start;
                    freeink_core::transform_image(&mut b, erasures, next);
                    (*x, *y, *w, *h) = (b.x, b.y, b.w, b.h);
                }
                item => move_item(item, next.x - drag.start.x, next.y - drag.start.y),
            }
        }
        self.mark_changed();
        self.rebuild_page();
    }

    pub fn delete_selection(&mut self) {
        if self.selection.is_empty() {
            return;
        }
        self.push_history();
        let sel = std::mem::take(&mut self.selection);
        self.current_page_mut()
            .items
            .retain(|it| !is_selected(&sel, it));
        self.mark_changed();
        self.rebuild_page();
    }

    pub fn select_all(&mut self) {
        self.commit_text_edit();
        self.tool = ActiveTool::Lasso;
        let items = self.current_page().items.iter();
        let ids = items.filter(|it| !it.is_locked()).filter_map(|it| it.id());
        self.selection = ids.map(String::from).collect();
    }

    /// Copy the selection next to itself and select the copy.
    pub fn duplicate_selection(&mut self) {
        let Some(b) = self.selection_bounds() else {
            return;
        };
        let page = self.current_page();
        // Back into the page at its edges.
        let step = |end: f64, limit: f64| if end + 18.0 > limit { -18.0 } else { 18.0 };
        let (dx, dy) = (step(b.x + b.w, PAGE_W), step(b.y + b.h, page.height()));
        let selected = page.items.iter();
        let copies: Vec<Item> = selected
            .filter(|it| is_selected(&self.selection, it))
            .map(|it| {
                let mut copy = Item::clone(it);
                copy.set_id(Some(new_id()));
                move_item(&mut copy, dx, dy);
                copy
            })
            .collect();
        self.push_history();
        let ids = copies.iter().filter_map(|it| it.id());
        self.selection = ids.map(String::from).collect();
        let copies = copies.into_iter().map(Arc::new);
        self.current_page_mut().items.extend(copies);
        self.mark_changed();
        self.rebuild_page();
    }

    /// Put the selection above or below everything else on the page.
    pub fn layer_selection(&mut self, front: bool) {
        self.push_history();
        let sel = self.selection.clone();
        // A stable sort keeps the order within the groups. Locked pictures are the paper.
        self.current_page_mut()
            .items
            .sort_by_key(|it| (!it.is_locked(), is_selected(&sel, it) == front));
        self.mark_changed();
        self.rebuild_page();
    }

    /// Place an image in the middle of the visible part of the page, ready to move or resize.
    pub fn insert_image(&mut self, img: ImportedImage) {
        self.commit_text_edit();
        let zoom = self.zoom as f64;
        let top = -(self.pan.y + PAGE_MARGIN) as f64 / zoom
            - self.page_top(self.current_page_idx) as f64 / zoom;
        let page_height = self.current_page().height();
        let bottom = (top + self.view_size.y as f64 / zoom).min(page_height);
        let top = top.max(0.0);
        let view = BoxRect {
            x: 0.0,
            y: top,
            w: PAGE_W,
            h: if bottom > top {
                bottom - top
            } else {
                page_height
            },
        };
        let place = |n| freeink_core::place_image(img.w as f64, img.h as f64, view, page_height, n);
        let mut rect = place(0.0);
        // Not exactly on top of an earlier one.
        let taken = |r: &BoxRect| {
            self.current_page().items.iter().any(
                |it| matches!(**it, Item::Image { x, y, .. } if (x - r.x).hypot(y - r.y) < 1.0),
            )
        };
        for n in 1..20 {
            if !taken(&rect) {
                break;
            }
            rect = place(n as f64 * 20.0);
        }
        self.push_history();
        let id = new_id();
        self.current_page_mut().items.push(Arc::new(Item::Image {
            id: Some(id.clone()),
            src: img.data_url.into(),
            x: rect.x,
            y: rect.y,
            w: rect.w,
            h: rect.h,
            locked: false,
            erasures: Vec::new(),
        }));
        self.selection = vec![id];
        self.tool = ActiveTool::Lasso;
        self.mark_changed();
        self.rebuild_page();
        self.show_toast(self.t("Image inserted"), None, None);
    }

    /// Insert the picture, or the copied picture files, on the clipboard.
    pub fn paste_image(&mut self) {
        let Ok(mut clipboard) = arboard::Clipboard::new() else {
            return;
        };
        if let Ok(files) = clipboard.get().file_list() {
            for path in files {
                self.import_path(&path);
            }
            return;
        }
        match clipboard.get_image() {
            Ok(img) => match import_image_rgba(img.width, img.height, img.bytes.into_owned()) {
                Ok(img) => self.insert_image(img),
                Err(e) => self.show_toast(e.to_string(), None, None),
            },
            Err(_) => self.show_toast(self.t("There is no picture to paste"), None, None),
        }
    }

    pub fn commit_text_edit(&mut self) {
        let Some(sess) = self.text_edit.take() else {
            return;
        };
        self.rebuild_page();
        let trimmed = sess.text.trim();
        let same = |it: &Arc<Item>| {
            it.id() == sess.item_id.as_deref()
                && matches!(&**it, Item::Text { text, size, color, .. }
                    if *text == sess.text && *size == sess.size && *color == sess.color)
        };
        if sess.item_id.is_some() && self.current_page().items.iter().any(same) {
            return; // opened and closed without a change
        }
        if let Some(existing_id) = sess.item_id {
            self.push_history();
            let page = self.current_page_mut();
            if trimmed.is_empty() {
                page.items
                    .retain(|it| it.id() != Some(existing_id.as_str()));
            } else if let Some(Item::Text {
                text,
                w,
                size,
                color,
                ..
            }) = page
                .items
                .iter_mut()
                .find(|it| it.id() == Some(existing_id.as_str()))
                .map(Arc::make_mut)
            {
                *text = sess.text;
                *w = sess.w;
                *size = sess.size;
                *color = sess.color;
            }
            self.mark_changed();
            self.rebuild_page();
        } else if !trimmed.is_empty() {
            self.push_history();
            self.current_page_mut().items.push(Arc::new(Item::Text {
                id: Some(new_id()),
                text: sess.text,
                x: sess.x,
                y: sess.y,
                w: sess.w,
                size: sess.size,
                weight: sess.weight,
                color: sess.color,
                erasures: Vec::new(),
            }));
            self.mark_changed();
            self.rebuild_page();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::tests::app;
    use freeink_core::{Note, PageTemplate, ShapeKind};
    use freeink_ink::InkTool;
    use freeink_input::{InputSource, PointerEvent};

    #[test]
    fn a_line_parted_by_the_pixel_eraser_is_taken_part_by_part() {
        let mut app = app();
        app.add_note(Note::new("n".into(), "parts", PageTemplate::Blank, 1));
        let stroke = |id: &str, y: f64| {
            let points = (0..=80).map(|i| RawSample::new(100.0 + f64::from(i) * 5.0, y, 0.5));
            Item::Stroke {
                id: Some(id.into()),
                ink_version: 2,
                tool: InkTool::Pen,
                color: "#000000".into(),
                width: 3.0,
                smoothing: None,
                points: points.collect(),
                cut: [0.0; 2],
                erasures: Vec::new(),
            }
        };
        let frame = Item::Shape {
            id: Some("frame".into()),
            shape: ShapeKind::Rect,
            x: 50.0,
            y: 50.0,
            x2: 700.0,
            y2: 900.0,
            width: 3.0,
            color: "#000000".into(),
            erasures: Vec::new(),
        };
        let page = app.current_page_mut();
        page.items = vec![stroke("a", 200.0).into(), frame.into()];
        let erase = |app: &mut FreeInkApp, line: [(f64, f64); 2]| {
            app.apply_pixel_eraser(line.map(|(x, y)| RawSample::new(x, y, 0.5)).to_vec());
        };
        // Nothing is there, although the frame goes around it.
        erase(&mut app, [(300.0, 400.0), (300.0, 500.0)]);
        assert!(!app.history.can_undo());

        erase(&mut app, [(300.0, 150.0), (300.0, 250.0)]);
        let items = &app.current_page().items;
        assert_eq!(items.len(), 3, "two halves and the frame");
        assert!(items[2].erasures().is_empty());
        // The right half goes, the left one stays. Undo brings the right one back.
        let mouse = |phase, x, y| PointerEvent {
            pointer_id: 0,
            source: InputSource::Mouse,
            phase,
            x,
            y,
            pressure: 0.5,
            tilt_x: 0.0,
            tilt_y: 0.0,
            twist: 0.0,
            eraser_tip: false,
            time_ms: 0.0,
        };
        app.gesture_tool = ActiveTool::ObjectEraser;
        app.tool_sample(mouse(freeink_input::PointerPhase::Down, 312.0, 200.0));
        let left = app.bounds(&app.current_page().items[0]);
        assert_eq!(app.current_page().items.len(), 2);
        assert!(left.x < 110.0 && left.x + left.w < 310.0, "{left:?}");
        app.undo();
        assert_eq!(app.current_page().items.len(), 3);

        // A quick swipe jumps over a line, and takes it all the same. One that only passes by
        // leaves the line alone, and a shaking hand takes one thing.
        let phase = freeink_input::PointerPhase::Move;
        app.current_page_mut().items = vec![stroke("a", 200.0).into(), stroke("b", 208.0).into()];
        app.tool_sample(mouse(freeink_input::PointerPhase::Down, 312.0, 199.0));
        app.tool_sample(mouse(phase, 313.0, 201.0));
        assert_eq!(app.current_page().items.len(), 1);
        app.current_page_mut().items = vec![stroke("a", 200.0).into(), stroke("b", 300.0).into()];
        app.tool_sample(mouse(freeink_input::PointerPhase::Down, 312.0, 100.0));
        app.tool_sample(mouse(phase, 312.0, 250.0));
        app.tool_sample(mouse(phase, 330.0, 291.0));
        assert_eq!(app.current_page().items[0].id(), Some("b"));
        assert_eq!(app.current_page().items.len(), 1);

        // The same for ink that an older version erased, here with the lasso.
        let mut old = stroke("old", 600.0);
        old.erasures_mut().push(ErasureMask {
            width: 20.0,
            points: vec![freeink_core::MaskPoint { x: 300.0, y: 600.0 }],
            aspect: None,
            even: false,
        });
        app.current_page_mut().items = vec![old.into()];
        app.live_lasso = vec![(80.0, 580.0), (200.0, 580.0), (200.0, 620.0), (80.0, 620.0)];
        app.finish_gesture(&egui::Context::default());
        assert_eq!(app.current_page().items.len(), 2);
        assert_eq!(app.selection, ["old"]);
        app.delete_selection();
        let right = app.bounds(&app.current_page().items[0]);
        assert!(right.x > 290.0, "{right:?}");

        // A ruled line has only its two ends, but is caught in the middle, too.
        let mut ruled = stroke("ruled", 300.0);
        if let Item::Stroke { points, .. } = &mut ruled {
            points.drain(1..80);
        }
        let kept = std::mem::replace(&mut app.current_page_mut().items, vec![ruled.into()]);
        app.live_lasso = vec![
            (280.0, 280.0),
            (320.0, 280.0),
            (320.0, 320.0),
            (280.0, 320.0),
        ];
        app.finish_gesture(&egui::Context::default());
        assert_eq!(app.selection, ["ruled"]);
        app.current_page_mut().items = kept;

        // Ink that is all gone leaves nothing behind.
        erase(&mut app, [(280.0, 600.0), (520.0, 600.0)]);
        assert!(app.current_page().items.is_empty());
    }

    #[test]
    fn everything_but_the_paper_is_selected_and_copied() {
        let mut app = app();
        app.add_note(Note::new("n".into(), "all", PageTemplate::Blank, 1));
        let image = |id: &str, locked, y| Item::Image {
            id: Some(id.into()),
            src: "".into(),
            x: 0.0,
            y,
            w: 200.0,
            h: 100.0,
            locked,
            erasures: Vec::new(),
        };
        let bottom = app.current_page().height() - 100.0;
        app.current_page_mut().items = vec![
            image("paper", true, 0.0).into(),
            image("a", false, 10.0).into(),
            image("b", false, bottom).into(),
        ];
        let ids = |app: &FreeInkApp| -> Vec<String> {
            let items = app.current_page().items.iter();
            items.map(|it| it.id().unwrap().to_string()).collect()
        };
        app.select_all();
        assert_eq!(app.selection, ["a", "b"]);
        app.duplicate_selection();
        let now = ids(&app);
        assert_eq!((now.len(), &app.selection[..]), (5, &now[3..]));
        let copy = app.bounds(&app.current_page().items[4]);
        assert_eq!((copy.x, copy.y), (18.0, bottom - 18.0), "stays on the page");

        app.layer_selection(false);
        assert_eq!(ids(&app)[0], "paper");
        app.apply_pixel_eraser(vec![RawSample::new(100.0, 50.0, 0.5)]);
        let items = &app.current_page().items;
        assert!(items[0].erasures().is_empty(), "the paper cannot be erased");
        assert!(items.iter().any(|it| !it.erasures().is_empty()));
    }
    #[test]
    fn a_picture_lands_where_the_eyes_are_on_a_page_of_any_height() {
        for height in [459.0, 3000.0] {
            let mut app = app();
            app.add_note(Note::new("n".into(), "tall", PageTemplate::Blank, 1));
            app.current_page_mut().pdf = Some(freeink_core::PdfPage {
                file: String::new(),
                page: 0,
                height,
                data: None,
            });
            app.zoom = 1.0;
            app.view_size = eframe::egui::vec2(1000.0, 400.0);
            app.pan.y = 400.0 - PAGE_MARGIN - height as f32; // the end of the page
            for _ in 0..5 {
                app.insert_image(ImportedImage {
                    data_url: "data:image/png;base64,".into(),
                    w: 100,
                    h: 100,
                });
                let b = app.selection_bounds().unwrap();
                assert!(b.y >= height - 400.0 && b.y + b.h <= height, "{b:?}");
            }
        }
    }
}
