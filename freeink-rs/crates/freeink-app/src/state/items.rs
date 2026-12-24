//! Everything on a page: select, move, erase, type and insert.

use eframe::egui::{Rect, TextureHandle};
use freeink_core::{
    hit_item, ink_distance, item_bounds, move_item, resize_box, split_ink, stroke_bounds, BoxRect,
    ErasureMask, Item, ResizeHandle,
};
use freeink_ink::{InkTool, RawSample};
use freeink_io::ImportedImage;
use std::collections::HashSet;
use std::sync::Arc;

use super::room::RoomCaret;
use super::{new_id, ActiveTool, FreeInkApp, PAGE_MARGIN};

pub struct TextEditSession {
    /// A new text has its id from the start, so every save writes the same item.
    pub item_id: String,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub size: f64,
    pub weight: u16,
    pub color: String,
    pub text: String,
    /// Where the box was last shown, in screen points.
    pub rect: Rect,
    /// The linked file has everything but this text.
    pub link_was_saved: bool,
    /// On a page of a PDF, as long as nothing is typed: Enter makes room there.
    pub room: Option<RoomCaret>,
    /// It moved, so bring its caret into view.
    pub follow: bool,
}

impl TextEditSession {
    /// Put the typed text among the items of its page. Returns whether that changed them.
    pub fn write_to(&self, items: &mut Vec<Arc<Item>>) -> bool {
        let empty = self.text.trim().is_empty();
        let Some(i) = items.iter().position(|it| it.id() == Some(&self.item_id)) else {
            if !empty {
                items.push(Arc::new(Item::Text {
                    id: Some(self.item_id.clone()),
                    text: self.text.clone(),
                    x: self.x,
                    y: self.y,
                    w: self.w,
                    size: self.size,
                    weight: self.weight,
                    color: self.color.clone(),
                    erasures: Vec::new(),
                }));
            }
            return !empty;
        };
        if matches!(&*items[i], Item::Text { text, size, color, .. }
            if *text == self.text && *size == self.size && *color == self.color)
        {
            return false; // opened and closed without a change
        }
        if empty {
            items.remove(i);
        } else if let Item::Text {
            text,
            w,
            size,
            color,
            ..
        } = Arc::make_mut(&mut items[i])
        {
            text.clone_from(&self.text);
            color.clone_from(&self.color);
            (*w, *size) = (self.w, self.size);
        }
        true
    }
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
    /// Width and height.
    pub page: (f64, f64),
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
                self.page.0,
                self.page.1,
                self.keep_aspect,
                24.0,
            ),
            None => BoxRect {
                x: keep_near(b.x + dx, b.w, self.page.0),
                y: keep_near(b.y + dy, b.h, self.page.1),
                ..b
            },
        }
    }
}

/// Half of a moved box, or of the page when the box is larger, stays on the page. So it can
/// always be grabbed again.
fn keep_near(start: f64, size: f64, page: f64) -> f64 {
    let stays = size.min(page) / 2.0;
    start.clamp(stays - size, page - stays)
}

pub fn is_selected(selection: &HashSet<String>, item: &Item) -> bool {
    item.id().is_some_and(|id| selection.contains(id))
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
        if self.before_erasing.is_none() {
            self.before_erasing = Some(self.snapshot());
        }
        let gone = self.current_page_mut().items.remove(idx);
        self.mark_changed();
        self.rebuild_around(self.bounds(&gone));
    }

    /// Cut the `touched` lines where the pixel eraser went through them. The page looks the
    /// same, but its parts can now be taken one by one.
    pub fn part_ink(&mut self, touched: impl Fn(&Self, &Item) -> bool) {
        let mut items = Vec::new();
        let mut parted = Vec::new();
        for it in &self.current_page().items {
            let erased = !it.erasures().is_empty() && touched(self, it);
            let parts = match &self.word {
                Some(_) => erased.then(|| super::word::cut_line(it)).flatten(),
                None => erased.then(|| split_ink(it, new_id)).flatten(),
            };
            match parts {
                Some(parts) => {
                    parted.push(self.bounds(it));
                    items.extend(parts.into_iter().map(Arc::new));
                }
                None => items.push(it.clone()),
            }
        }
        if !parted.is_empty() {
            self.current_page_mut().items = items;
        }
        for bounds in parted {
            self.rebuild_around(bounds); // the ends may look a little different
        }
    }

    pub fn apply_pixel_eraser(&mut self, pts: Vec<RawSample>) {
        if pts.is_empty() {
            return;
        }
        let area = stroke_bounds(&pts, self.eraser_width, InkTool::Pen);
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
            self.rebuild_around(area);
        }
    }

    /// Bounds around the selected items.
    pub fn selection_bounds(&self) -> Option<BoxRect> {
        self.bounds_of(&self.selected_items())
    }

    pub fn selected_items(&self) -> Vec<Arc<Item>> {
        let items = self.current_page().items.iter();
        let selected = items.filter(|it| is_selected(&self.selection, it));
        selected.cloned().collect()
    }

    /// Bounds around several items.
    pub fn bounds_of(&self, items: &[Arc<Item>]) -> Option<BoxRect> {
        let boxes = items.iter().map(|it| self.bounds(it));
        boxes.reduce(|a, b| {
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
            page: self.page_size(self.current_page_idx),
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
        let (dx, dy) = self.next_to(b);
        self.add_copies(&self.selected_items(), dx, dy);
    }

    /// How far a copy goes from the box it was in: a little, and back into the page at its edges.
    pub fn next_to(&self, b: BoxRect) -> (f64, f64) {
        let step = |end: f64, limit: f64| if end + 18.0 > limit { -18.0 } else { 18.0 };
        let (width, height) = self.page_size(self.current_page_idx);
        (step(b.x + b.w, width), step(b.y + b.h, height))
    }

    /// Put copies of these items on the page, moved by `dx` and `dy`, and select them.
    pub fn add_copies(&mut self, items: &[Arc<Item>], dx: f64, dy: f64) {
        let copy = |it: &Arc<Item>| {
            let mut copy = Item::clone(it);
            copy.set_id(Some(new_id()));
            move_item(&mut copy, dx, dy);
            copy
        };
        let copies: Vec<Item> = items.iter().map(copy).collect();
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

    /// The part of the current page that is on screen, over its whole width.
    pub fn visible_part(&self) -> BoxRect {
        let zoom = self.zoom as f64;
        let top = -(self.pan.y + PAGE_MARGIN) as f64 / zoom
            - self.page_top(self.current_page_idx) as f64 / zoom;
        let (width, page_height) = self.page_size(self.current_page_idx);
        let bottom = (top + self.view_size.y as f64 / zoom).min(page_height);
        let top = top.max(0.0);
        BoxRect {
            x: 0.0,
            y: top,
            w: width,
            h: if bottom > top {
                bottom - top
            } else {
                page_height
            },
        }
    }

    /// Place an image in the middle of the visible part of the page, ready to move or resize.
    pub fn insert_image(&mut self, img: ImportedImage) {
        if self.word.is_some() {
            return self.show_toast(self.t("A Word file takes only ink here"), None, None);
        }
        self.commit_text_edit();
        let page_height = self.current_page().height();
        let view = self.visible_part();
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
        self.selection = [id].into();
        self.tool = ActiveTool::Lasso;
        self.mark_changed();
        self.rebuild_page();
        self.show_toast(self.t("Image inserted"), None, None);
    }

    pub fn commit_text_edit(&mut self) {
        let Some(sess) = self.text_edit.take() else {
            return;
        };
        self.rebuild_page();
        let mut items = self.current_page().items.clone();
        if sess.write_to(&mut items) {
            self.push_history();
            self.current_page_mut().items = items;
            self.mark_changed();
        } else if sess.link_was_saved && self.current_link().is_some_and(|l| l.dirty) {
            // The text was typed and taken away again.
            let id = self.current_note().id.clone();
            if let Some(link) = id.and_then(|id| self.linked_files.get_mut(&id)) {
                link.dirty = false;
            }
            self.save_pending();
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

    fn set(ids: &[impl ToString]) -> HashSet<String> {
        ids.iter().map(ToString::to_string).collect()
    }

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
        app.finish_gesture(&egui::Context::default());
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
        assert_eq!(app.selection, set(&["old"]));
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
        assert_eq!(app.selection, set(&["ruled"]));
        app.current_page_mut().items = kept;

        // Ink that is all gone leaves nothing behind.
        erase(&mut app, [(280.0, 600.0), (520.0, 600.0)]);
        assert!(app.current_page().items.is_empty());
    }

    #[test]
    fn a_swipe_of_the_eraser_that_two_fingers_take_back_leaves_undo_and_redo_alone() {
        let mut app = app();
        app.create_note("n".into(), PageTemplate::Blank);
        app.text_edit = crate::state::tests::typing(None, "words");
        app.commit_text_edit();
        app.duplicate_page();
        app.go_to_page(0);
        app.undo();
        let before = app.current_page().items.clone();
        for keep in [false, true] {
            app.gesture_tool = ActiveTool::ObjectEraser;
            app.drawing = Some(InputSource::Touch);
            app.erase_object((15.0, 20.0), false);
            assert!(app.current_page().items.is_empty());
            if keep {
                app.finish_gesture(&egui::Context::default());
                assert!(!app.history.can_redo());
                app.undo();
            } else {
                app.discard_gesture();
                assert!(app.history.can_redo(), "the page can still come back");
                app.redo();
                assert_eq!(app.current_note().pages.len(), 2);
                app.undo();
            }
            assert_eq!(app.current_page().items, before);
        }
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
        assert_eq!(app.selection, set(&["a", "b"]));
        app.duplicate_selection();
        let now = ids(&app);
        assert_eq!((now.len(), &app.selection), (5, &set(&now[3..])));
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
    fn a_text_longer_than_the_page_moves_with_the_pen_and_still_opens() {
        let mut app = app();
        app.add_note(Note::new("n".into(), "long", PageTemplate::Blank, 1));
        let text = Item::Text {
            id: Some("long".into()),
            text: "word\n".repeat(1500),
            x: 100.0,
            y: 20.0,
            w: 280.0,
            size: 22.0,
            weight: 400,
            color: "#000000".into(),
            erasures: Vec::new(),
        };
        app.current_page_mut().items = vec![text.into()];
        app.selection = ["long".into()].into();
        let mut drag = |by: f64| {
            assert!(app.start_drag((120.0, 500.0), 1.0));
            let drag = app.drag.as_mut().unwrap();
            (drag.to.1, drag.moved) = (500.0 + by, true);
            app.finish_drag();
            let y = app.selection_bounds().unwrap().y;
            let note = serde_json::to_value(app.current_page()).unwrap();
            assert!(freeink_core::validate_page(&note).is_ok(), "opens at {y}");
            y
        };
        let (start, next) = (drag(10.0), drag(10.0));
        assert_eq!(next, start + 10.0);
        let end = drag(-1e6);
        assert!(
            end < -20_000.0,
            "its end can be brought into the page: {end}"
        );
    }

    #[test]
    fn a_picture_at_the_edge_of_the_page_keeps_its_size_when_it_is_taken_by_a_handle() {
        for (x, y) in [(-200.0, 500.0), (616.0, 500.0), (100.0, -100.0)] {
            let picture = BoxRect {
                x,
                y,
                w: 400.0,
                h: 200.0,
            };
            for (handle, ..) in handles(picture) {
                for keep_aspect in [true, false] {
                    let drag = Drag {
                        handle: Some(handle),
                        start: picture,
                        from: (0.0, 0.0),
                        to: (0.0, 0.0),
                        keep_aspect,
                        page: (816.0, 1056.0),
                        moved: true,
                        picture: None,
                    };
                    assert_eq!(drag.target(), picture, "{handle:?} {keep_aspect}");
                }
            }
        }
    }

    #[test]
    fn a_picture_opens_again_after_it_was_moved_and_resized_a_lot() {
        // Up to 1.5.0 a picture could be saved without a size.
        let sizes = [
            (0.0, 50.0),
            (50.0, 0.0),
            (0.0, 0.0),
            (400.0, 300.0),
            (300.0, 12_000.0),
        ];
        for ((w, h), handle, keep_aspect) in sizes
            .into_iter()
            .flat_map(|size| (0..8).map(move |handle| (size, handle)))
            .flat_map(|(size, handle)| [true, false].map(|keep| (size, handle, keep)))
        {
            let mut app = app();
            let (x, y) = (100.0, 100.0);
            let picture = Item::Image {
                id: Some("p".into()),
                src: "data:image/png;base64,".into(),
                x,
                y,
                w,
                h,
                locked: false,
                erasures: vec![ErasureMask {
                    width: 20.0,
                    points: vec![freeink_core::MaskPoint { x: 101.0, y: 101.0 }],
                    aspect: None,
                    even: true,
                }],
            };
            app.current_page_mut().items = vec![picture.into()];
            app.selection = ["p".into()].into();
            for round in 0..30 {
                let start = app.selection_bounds().unwrap();
                let (handle, x, y) = handles(start)[handle];
                let (middle_x, middle_y) = (start.x + start.w / 2.0, start.y + start.h / 2.0);
                let out = ((x - middle_x).signum() * 5e3, (y - middle_y).signum() * 5e3);
                // Larger, and then half out of the page, which makes room to grow again.
                for (handle, (dx, dy)) in [(Some(handle), out), (None, (-out.0, -out.1))] {
                    app.drag = Some(Drag {
                        handle,
                        start: app.selection_bounds().unwrap(),
                        from: (0.0, 0.0),
                        to: (dx, dy),
                        keep_aspect,
                        page: (816.0, 1056.0),
                        moved: true,
                        picture: None,
                    });
                    app.finish_drag();
                    let b = app.selection_bounds().unwrap();
                    let page = serde_json::to_value(app.current_page()).unwrap();
                    let opens = freeink_core::validate_page(&page).is_ok();
                    let how = format!("{w} x {h}, {handle:?}, {keep_aspect}, {round}: {b:?}");
                    assert!(opens && b.w >= 1.0 && b.h >= 1.0, "{how}");
                }
            }
        }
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
                parts: Vec::new(),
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
