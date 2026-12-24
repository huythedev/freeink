//! What is selected on a page: its frame, and moving and resizing it.

use eframe::egui::TextureHandle;
use freeink_core::{move_item, resize_box, stretch_item, BoxRect, Item, ResizeHandle};
use std::collections::HashSet;
use std::sync::Arc;

use super::settings::TEXT_SIZES;
use super::{ActiveTool, FreeInkApp};

/// What the toolbar changes in the selection.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Restyle {
    pub color: bool,
    /// The size of letters or the width of lines.
    pub size: bool,
    pub font: bool,
}

/// The selection being moved or resized. The page changes once, when the drag ends; until
/// then the items are hidden on it and shown as a picture above it.
pub struct Drag {
    /// The handle to resize by. `None` moves the selection.
    pub resize: Option<ResizeHandle>,
    /// What was selected when the drag began.
    pub items: Vec<Arc<Item>>,
    /// Bounds of the selection when the drag began.
    pub start: BoxRect,
    pub from: (f64, f64),
    pub to: (f64, f64),
    /// Shift is held: a picture need not keep its shape.
    pub free: bool,
    /// Width and height.
    pub page: (f64, f64),
    pub moved: bool,
    pub picture: Option<TextureHandle>,
}

impl Drag {
    pub fn target(&self) -> BoxRect {
        let (dx, dy) = (self.to.0 - self.from.0, self.to.1 - self.from.1);
        let b = self.start;
        match &self.resize {
            Some(h) => {
                let texts = self.items.iter().any(|it| is_text(it));
                let keep_aspect = h.is_corner() && (texts || !self.free);
                resize_box(b, *h, dx, dy, self.page.0, self.page.1, keep_aspect, 24.0)
            }
            None => BoxRect {
                x: keep_near(b.x + dx, b.w, self.page.0),
                y: keep_near(b.y + dy, b.h, self.page.1),
                ..b
            },
        }
    }

    /// The text that is resized, if it is one.
    pub fn text(&self) -> Option<&Arc<Item>> {
        self.resize.and_then(|_| one_text(&self.items))
    }

    /// The items with their new size. `None` when they are moved.
    pub fn resized(&self) -> Option<Vec<Item>> {
        let handle = self.resize?;
        let (b, mut next) = (self.start, self.target());
        if let Some(text) = self.text() {
            return Some(vec![resize_text(text, handle, b, next)]);
        }
        if b.w < 1.0 || b.h < 1.0 {
            // Up to 1.5.0 a picture could be saved without a size.
            (next.w, next.h) = (next.w.max(1.0), next.h.max(1.0));
        }
        let stretched = self.items.iter().map(|it| {
            let mut item = Item::clone(it);
            stretch_item(&mut item, b, next);
            item
        });
        Some(stretched.collect())
    }
}

/// A corner changes the size of the letters, a side the length of the lines.
fn resize_text(text: &Item, handle: ResizeHandle, b: BoxRect, next: BoxRect) -> Item {
    let mut item = text.clone();
    let Item::Text { x, y, w, size, .. } = &mut item else {
        return item;
    };
    if !handle.is_corner() {
        // At least one letter wide.
        let wanted = (*w + next.w - b.w).max(size.min(*w));
        if next.x != b.x {
            *x += *w - wanted;
        }
        *w = wanted;
        return item;
    }
    // Sizes that the toolbar can show.
    let (least, most) = TEXT_SIZES.into_inner();
    let wanted = (*size * next.w / b.w * 10.0).round() / 10.0;
    let wanted = wanted.clamp(least.min(*size), most.max(*size));
    let scale = wanted / *size;
    // The corner across stays where it is.
    let left = if next.x == b.x { *x } else { *x + *w };
    let top = if next.y == b.y { *y } else { b.y + b.h };
    let scaled = BoxRect {
        x: left + (b.x - left) * scale,
        y: top + (b.y - top) * scale,
        w: b.w * scale,
        h: b.h * scale,
    };
    stretch_item(&mut item, b, scaled);
    if let Item::Text { size, .. } = &mut item {
        *size = wanted;
    }
    item
}

/// The text, if there is nothing else.
fn one_text(items: &[Arc<Item>]) -> Option<&Arc<Item>> {
    match items {
        [one] if is_text(one) => Some(one),
        _ => None,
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

pub fn is_text(item: &Item) -> bool {
    matches!(item, Item::Text { .. })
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

    /// The selected text, if nothing else is selected.
    pub fn selected_text_item(&self) -> Option<Arc<Item>> {
        one_text(&self.selected_items()).cloned()
    }

    /// The frame around these items, for their box. It leaves letters and thin lines free.
    pub fn frame_of(&self, items: &[Arc<Item>], b: BoxRect) -> BoxRect {
        let picture = matches!(items, [one] if matches!(**one, Item::Image { .. }));
        let gap = if picture { 0.0 } else { 7.0 } / f64::from(self.zoom);
        BoxRect {
            x: b.x - gap,
            y: b.y - gap / 2.0,
            w: b.w + gap * 2.0,
            h: b.h + gap,
        }
    }

    /// The handles of the selection on this frame around it.
    pub fn selection_handles(&self, frame: BoxRect) -> Vec<(ResizeHandle, f64, f64)> {
        if self.word.is_some() {
            return Vec::new(); // the ink of a document can only be moved
        }
        let items = self.selected_items();
        let texts = items.iter().any(|it| is_text(it));
        let mut handles = handles(frame).to_vec();
        handles.retain(|(h, ..)| match items.len() {
            _ if !texts => true,
            // The height of a text comes from its lines.
            1 => !matches!(h, ResizeHandle::N | ResizeHandle::S),
            _ => h.is_corner(),
        });
        handles
    }

    /// The handle of the selection within `reach` of a page point.
    pub fn handle_at(&self, p: (f64, f64), reach: f64) -> Option<ResizeHandle> {
        let items = self.selected_items();
        let b = self.bounds_of(&items)?;
        // Something small could not be moved any more if the handles took all of it.
        let inside = p.0 > b.x && p.0 < b.x + b.w && p.1 > b.y && p.1 < b.y + b.h;
        if inside && b.w.min(b.h) < reach * 4.0 {
            return None;
        }
        let handles = self.selection_handles(self.frame_of(&items, b));
        let mut handles = handles.into_iter();
        let near = handles.find(|(_, x, y)| (x - p.0).hypot(y - p.1) <= reach);
        near.map(|(handle, ..)| handle)
    }

    /// Grab the selection at a page point: a resize handle within `reach`, or an item.
    pub fn start_drag(&mut self, p: (f64, f64), reach: f64) -> bool {
        let handle = self.handle_at(p, reach);
        let mut items = self.current_page().items.iter();
        // Anywhere in the box that is shown around a selected item.
        let inside =
            |b: BoxRect| (b.x..=b.x + b.w).contains(&p.0) && (b.y..=b.y + b.h).contains(&p.1);
        if handle.is_none()
            && !items.any(|it| is_selected(&self.selection, it) && inside(self.bounds(it)))
        {
            return false;
        }
        self.take_hold(handle, p);
        true
    }

    /// Move the selection from this page point on, or resize it by a handle.
    pub fn take_hold(&mut self, handle: Option<ResizeHandle>, p: (f64, f64)) {
        let items = self.selected_items();
        let Some(start) = self.bounds_of(&items) else {
            return;
        };
        self.drag = Some(Drag {
            resize: handle,
            items,
            start,
            from: p,
            to: p,
            free: false,
            page: self.page_size(self.current_page_idx),
            moved: false,
            picture: None,
        });
    }

    pub fn finish_drag(&mut self) {
        let Some(drag) = self.drag.take().filter(|d| d.moved) else {
            return;
        };
        self.push_history();
        let (next, resized) = (drag.target(), drag.resized());
        if let (Some([Item::Text { size, .. }]), ActiveTool::Text) = (resized.as_deref(), self.tool)
        {
            self.width = *size;
        }
        let mut resized = resized.map(Vec::into_iter);
        let sel = self.selection.clone();
        for it in &mut self.current_page_mut().items {
            if !is_selected(&sel, it) {
                continue;
            }
            let item = Arc::make_mut(it);
            match resized.as_mut().and_then(Iterator::next) {
                Some(resized) => *item = resized,
                None => move_item(item, next.x - drag.start.x, next.y - drag.start.y),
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

    /// Gives what is selected the color or width that was chosen in the toolbar.
    pub fn restyle_selection(&mut self) {
        let restyle = std::mem::take(&mut self.restyle);
        if self.word.is_some() || restyle == Restyle::default() {
            return;
        }
        let mut items = self.current_page().items.clone();
        for it in items
            .iter_mut()
            .filter(|it| is_selected(&self.selection, it))
        {
            // The Text tool has sizes of letters, the others have widths of lines.
            let resize = restyle.size && is_text(it) == (self.tool == ActiveTool::Text);
            if let Item::Stroke { color, width, .. }
            | Item::Shape { color, width, .. }
            | Item::Text {
                color, size: width, ..
            } = Arc::make_mut(it)
            {
                if restyle.color {
                    color.clone_from(&self.color);
                }
                if resize {
                    *width = self.width;
                }
            }
            if let Item::Text { font, .. } = Arc::make_mut(it) {
                if restyle.font {
                    font.clone_from(&self.font);
                }
            }
        }
        if items != self.current_page().items {
            self.push_history();
            self.current_page_mut().items = items;
            self.mark_changed();
            self.rebuild_page();
        }
    }

    pub fn select_all(&mut self) {
        self.commit_text_edit();
        self.tool = ActiveTool::Lasso;
        let items = self.current_page().items.iter();
        let ids = items.filter(|it| !it.is_locked()).filter_map(|it| it.id());
        self.selection = ids.map(String::from).collect();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::new_id;
    use crate::state::tests::app;
    use freeink_core::{ErasureMask, Note, PageTemplate, ShapeKind};

    #[test]
    fn ink_shapes_and_texts_are_resized_together() {
        let mut app = app();
        app.zoom = 1.0;
        let page = r##"{"items": [
            {"kind": "stroke", "width": 3, "points": [{"x": 100, "y": 100}, {"x": 200, "y": 150}]},
            {"kind": "shape", "shape": "rect", "x": 120, "y": 200, "x2": 220, "y2": 260},
            {"kind": "text", "text": "word", "x": 100, "y": 280, "w": 100, "size": 20}
        ]}"##;
        let page = freeink_core::validate_page(&serde_json::from_str(page).unwrap()).unwrap();
        *app.current_page_mut() = page;
        app.current_note_mut().ensure_item_ids(new_id);
        app.select_all();
        let corner = |app: &mut FreeInkApp| {
            let start = app.selection_bounds().unwrap();
            let frame = app.frame_of(&app.selected_items(), start);
            let p = (frame.x + frame.w, frame.y + frame.h);
            assert_eq!(app.handle_at(p, 5.0), Some(ResizeHandle::Se));
            assert!(app.start_drag(p, 5.0));
            let drag = app.drag.as_mut().unwrap();
            (drag.to, drag.moved) = ((p.0 + start.w, p.1 + start.h), true);
            app.finish_drag();
            (start, app.selection_bounds().unwrap())
        };
        let (start, now) = corner(&mut app);
        let close = |a: f64, b: f64| assert!((a - b).abs() < 20.0, "{a} is not {b}");
        close(now.x, start.x);
        close(now.w, start.w * 2.0);
        close(now.h, start.h * 2.0);
        let sizes = |app: &FreeInkApp| match app.selected_items().as_slice() {
            [a, b, c] => match (&**a, &**b, &**c) {
                (
                    Item::Stroke { width, .. },
                    Item::Shape { width: line, .. },
                    Item::Text { size, .. },
                ) => [*width, *line, *size].map(f64::round),
                _ => unreachable!(),
            },
            _ => unreachable!(),
        };
        assert_eq!(sizes(&app), [6.0, 3.0, 40.0]);
        // A small thing can still be taken in its middle, to move it.
        let dot = Item::Shape {
            id: Some("dot".into()),
            shape: ShapeKind::Rect,
            x: 400.0,
            y: 100.0,
            x2: 406.0,
            y2: 106.0,
            width: 3.0,
            color: "#000000".into(),
            erasures: Vec::new(),
        };
        app.current_page_mut().items.push(dot.into());
        app.selection = ["dot".into()].into();
        assert!(app.start_drag((405.0, 105.0), 12.0));
        assert!(app.drag.as_ref().unwrap().resize.is_none());
    }

    #[test]
    fn a_picture_at_the_edge_of_the_page_keeps_its_size_when_it_is_taken_by_a_handle() {
        for (x, y) in [(-200.0, 500.0), (616.0, 500.0), (100.0, -100.0)] {
            let (w, h) = (400.0, 200.0);
            let picture = BoxRect { x, y, w, h };
            let item = Arc::new(Item::Image {
                id: None,
                src: "".into(),
                x,
                y,
                w,
                h,
                locked: false,
                erasures: Vec::new(),
            });
            for (handle, ..) in handles(picture) {
                for free in [true, false] {
                    let drag = Drag {
                        resize: Some(handle),
                        items: vec![item.clone()],
                        start: picture,
                        from: (0.0, 0.0),
                        to: (0.0, 0.0),
                        free,
                        page: (816.0, 1056.0),
                        moved: true,
                        picture: None,
                    };
                    let same = drag.resized().unwrap();
                    assert_eq!(same, [Item::clone(&item)], "{handle:?} {free}");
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
        for ((w, h), handle, free) in sizes
            .into_iter()
            .flat_map(|size| (0..8).map(move |handle| (size, handle)))
            .flat_map(|(size, handle)| [true, false].map(|free| (size, handle, free)))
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
                    let item = app.current_page().items[0].clone();
                    app.drag = Some(Drag {
                        resize: handle,
                        items: vec![item],
                        start: app.selection_bounds().unwrap(),
                        from: (0.0, 0.0),
                        to: (dx, dy),
                        free,
                        page: (816.0, 1056.0),
                        moved: true,
                        picture: None,
                    });
                    app.finish_drag();
                    let b = app.selection_bounds().unwrap();
                    let page = serde_json::to_value(app.current_page()).unwrap();
                    let opens = freeink_core::validate_page(&page).is_ok();
                    let how = format!("{w} x {h}, {handle:?}, {free}, {round}: {b:?}");
                    assert!(opens && b.w >= 1.0 && b.h >= 1.0, "{how}");
                }
            }
        }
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
            font: String::new(),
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
}
