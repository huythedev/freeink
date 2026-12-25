//! The pages on screen: their pictures, scrolling and zoom.

use eframe::egui::{self, TextureHandle, Vec2};
use freeink_core::{Item, Page, PAGE_W};
use freeink_render::{DirtyRect, Missing, WetDrySurface};
use std::borrow::Cow;
use std::sync::Arc;
use std::time::{Duration, Instant};

use super::{is_selected, new_id, FreeInkApp};

pub struct PageView {
    pub surface: WetDrySurface,
    pub texture: Option<TextureHandle>,
    pub(super) stale: bool,
    /// The part of a Word page that ink was added to, which is not on screen yet.
    pub(super) changed: Option<DirtyRect>,
    /// The PDF behind the page is still being drawn.
    pub waiting: bool,
    /// Pictures of a Word page that are being drawn: their numbers and scales, and the ink that
    /// belongs above them.
    pub(super) orders: Vec<(u64, f32, Vec<Arc<Item>>)>,
}

/// The way to another page, `way` from its end at `to`.
pub struct PageTurn {
    to: f32,
    way: f32,
    since: Option<f64>,
    /// Where it left the page: anything else moved it when it is not there any more.
    pan: f32,
}

impl PageView {
    pub(super) fn new(scale: f32) -> Self {
        Self {
            surface: WetDrySurface::new(scale),
            texture: None,
            stale: true,
            changed: None,
            waiting: false,
            orders: Vec::new(),
        }
    }

    #[cfg(test)]
    pub fn is_waiting(&self) -> bool {
        self.stale || !self.orders.is_empty()
    }

    pub fn upload(&mut self, ctx: &egui::Context, rect: DirtyRect) {
        let rgba = self.surface.composite_rgba_patch(rect);
        // Paper is opaque, so nothing has to be multiplied.
        let (dots, _) = rgba.as_chunks::<4>();
        let img = egui::ColorImage {
            size: [rect.w as usize, rect.h as usize],
            pixels: dots
                .iter()
                .map(|&[r, g, b, a]| egui::Color32::from_rgba_premultiplied(r, g, b, a))
                .collect(),
        };
        let options = egui::TextureOptions::LINEAR;
        match &mut self.texture {
            Some(tex) if rect == self.surface.full_rect() => tex.set(img, options),
            Some(tex) => tex.set_partial([rect.x as usize, rect.y as usize], img, options),
            None => self.texture = Some(ctx.load_texture("freeink_page", img, options)),
        }
    }
}

/// Space above the first page and below the last one, in screen points.
pub const PAGE_MARGIN: f32 = 22.0;

const PAGE_GAP: f32 = 24.0;

/// Scrolling this far past the last page adds one: three steps of a mouse wheel.
const PULL_FOR_PAGE: f32 = 120.0;

impl FreeInkApp {
    /// Bring the current page up to date before it is next shown.
    pub fn rebuild_page(&mut self) {
        if let Some(view) = self.views.get_mut(&self.current_page_idx) {
            view.stale = true;
        }
    }

    /// Redraw every page: the note or the page order changed.
    pub fn rebuild_all_pages(&mut self) {
        for view in self.views.values_mut() {
            view.stale = true;
        }
    }

    /// The width and height of a page of the open note or Word file.
    pub fn page_size(&self, idx: usize) -> (f64, f64) {
        match self.word.as_ref().and_then(|w| w.session.view()) {
            Some(view) => view.page_size(idx),
            None => (PAGE_W, self.current_note().pages[idx].height()),
        }
    }

    /// One texture pixel per screen pixel, or pages look soft on scaled displays.
    pub(super) fn page_scale(&self, ctx: &egui::Context, idx: usize) -> f32 {
        let (width, height) = self.page_size(idx);
        let gpu_limit = ctx.input(|i| i.max_texture_side) as f32 / height.max(width) as f32;
        let scale = self.zoom * ctx.pixels_per_point();
        scale.min(gpu_limit).clamp(0.4, 4.0)
    }

    /// Render the page if needed. Returns whether it had to.
    pub fn prepare_page(&mut self, ctx: &egui::Context, idx: usize) -> bool {
        self.prepare_page_until(ctx, idx, None)
    }

    /// For a page that is not in view yet: works on it only for a moment, or scrolling would
    /// stop at every full page.
    pub fn prepare_spare_page(&mut self, ctx: &egui::Context, idx: usize) -> bool {
        self.prepare_page_until(ctx, idx, Some(Instant::now() + Duration::from_millis(4)))
    }

    fn prepare_page_until(
        &mut self,
        ctx: &egui::Context,
        idx: usize,
        until: Option<Instant>,
    ) -> bool {
        if self.word.is_some() {
            return self.prepare_word_page(ctx, idx);
        }
        let page = &self.notes[self.current_note_idx].pages[idx];
        let scale = self.page_scale(ctx, idx);
        let settle = Duration::from_millis(150).saturating_sub(self.zoomed_at.elapsed());
        let view = self
            .views
            .entry(idx)
            .or_insert_with(|| PageView::new(scale));
        if !view.stale {
            if view.surface.scale == scale {
                return false;
            }
            if !settle.is_zero() {
                ctx.request_repaint_after(settle); // stretch the old picture meanwhile
                return false;
            }
        }
        view.surface.resize(scale, (PAGE_W, page.height()));
        // Finished pictures are not shown while the pen is down, so do not start one then.
        let wait = self.drawing.is_some();
        // What is being moved or typed is shown above the page.
        let dragged = self.drag.as_ref().is_some_and(|d| d.moved);
        let typed = self.text_edit.as_ref().map(|t| t.item_id.as_str());
        let mut page = Cow::Borrowed(page);
        if idx == self.current_page_idx && (dragged || typed.is_some()) {
            page.to_mut().items.retain(|it| {
                !(dragged && is_selected(&self.selection, it))
                    && (typed.is_none() || it.id() != typed)
            });
        }
        let (part, missing) = view.surface.update(&page, &mut self.resources, wait, until);
        view.stale = missing == Missing::Items;
        view.waiting = missing == Missing::Pdf;
        if view.texture.is_none() && !view.stale {
            view.upload(ctx, view.surface.full_rect());
        } else if let (Some(part), Some(_)) = (part, &view.texture) {
            view.upload(ctx, part);
        }
        true
    }

    /// Show PDF pages that were drawn in the background.
    pub fn receive_pdf_pages(&mut self) {
        // Never swap the page picture under a moving pen.
        if self.drawing.is_none() && self.resources.pdfs.receive() {
            for view in self.views.values_mut().filter(|v| v.waiting) {
                view.stale = true;
            }
        }
    }

    /// Distance from the top of the first page to the top of another, in screen points.
    /// One past the last page is allowed.
    pub fn page_top(&self, idx: usize) -> f32 {
        let height = |i| self.page_size(i).1 as f32 + PAGE_GAP;
        (0..idx).map(height).sum::<f32>() * self.zoom
    }

    /// Page at a vertical position measured from the top of the canvas.
    pub fn page_at(&self, y: f32) -> usize {
        let pages = self.current_note().pages.len();
        let mut bottom = PAGE_MARGIN + self.pan.y;
        let below = |&idx: &usize| {
            bottom += (self.page_size(idx).1 as f32 + PAGE_GAP) * self.zoom;
            y < bottom
        };
        (0..pages).find(below).unwrap_or(pages - 1)
    }

    /// Make a page current without scrolling.
    pub fn select_page(&mut self, idx: usize) {
        if idx != self.current_page_idx {
            self.commit_text_edit();
            self.selection.clear();
            self.current_page_idx = idx;
        }
    }

    pub fn go_to_page(&mut self, idx: usize) {
        self.select_page(idx);
        self.pan.y = -self.page_top(idx);
    }

    /// Go to a page as if its paper was pulled into view.
    pub fn turn_to_page(&mut self, idx: usize) {
        let from = self.pan.y;
        self.go_to_page(idx);
        self.clamp_pan();
        // At most from one screen away: every page on the way has to be drawn.
        let way = (from - self.pan.y).clamp(-self.view_size.y, self.view_size.y);
        self.page_turn = Some(PageTurn {
            to: self.pan.y,
            way,
            since: None,
            pan: self.pan.y,
        });
    }

    /// Move a page that is being turned. It stops where it is when the user does something else.
    pub fn move_page_turn(&mut self, ctx: &egui::Context, busy: bool) {
        let Some(turn) = &mut self.page_turn else {
            return;
        };
        if busy || turn.pan != self.pan.y {
            self.page_turn = None;
            return;
        }
        let since = *turn.since.get_or_insert(ctx.input(|i| i.time));
        let done = crate::ui::motion::progress(ctx, since);
        self.pan.y = turn.to + turn.way * (1. - done);
        turn.pan = self.pan.y;
        if done == 1. {
            self.page_turn = None;
        }
    }

    /// Add a page with the same paper at the end of the note.
    pub fn add_page(&mut self) {
        self.commit_text_edit();
        self.push_history();
        let paper = self.current_page().template;
        self.current_note_mut().pages.push(Page::new(paper));
        self.mark_changed();
    }

    /// The reader scrolled, `past` points of it beyond the last page. After enough of that the
    /// note gets another page, but never a second empty one.
    pub fn pull_past_end(&mut self, past: f32) {
        let last = self.current_note().pages.last();
        let is_blank = last.is_some_and(|p| p.items.is_empty() && p.pdf.is_none());
        let busy = self.word.is_some() || self.drawing.is_some() || self.text_edit.is_some();
        let counts = past > 0. && !is_blank && !busy;
        self.pulled = if counts { self.pulled + past } else { 0. };
        if self.pulled >= PULL_FOR_PAGE {
            self.pulled = 0.;
            self.add_page();
        }
    }

    pub fn duplicate_page(&mut self) {
        self.commit_text_edit();
        self.push_history();
        let copy = freeink_core::duplicate_page(self.current_page(), new_id);
        let place = self.current_page_idx + 1;
        self.current_note_mut().pages.insert(place, copy);
        self.go_to_page(place);
        self.mark_changed();
        self.rebuild_all_pages();
    }

    pub fn clear_page(&mut self) {
        self.commit_text_edit();
        self.push_history();
        // A locked picture is the paper: an old PDF page.
        self.current_page_mut().items.retain(|it| it.is_locked());
        self.selection.clear();
        self.mark_changed();
        self.rebuild_page();
    }

    /// Delete the current page. A note always keeps one.
    pub fn delete_page(&mut self) {
        let idx = self.current_page_idx;
        let last = self.current_note().pages.len() - 1;
        if last == 0 {
            return;
        }
        self.commit_text_edit();
        self.push_history();
        self.current_note_mut().pages.remove(idx);
        self.selection.clear();
        self.go_to_page(idx.min(last - 1));
        self.mark_changed();
        self.rebuild_all_pages();
    }

    /// Keep the pages in reach of the viewport.
    pub fn clamp_pan(&mut self) {
        let pages = self.current_note().pages.len();
        let mut end = self.page_top(pages) - PAGE_GAP * self.zoom;
        if let Some(text) = &self.text_edit {
            // A long text may go on below the last page.
            let top = self.page_top(self.current_page_idx) + text.y as f32 * self.zoom;
            end = end.max(top + text.rect.height());
        }
        let height = end + PAGE_MARGIN * 2.0;
        let widest = (0..pages).map(|i| self.page_size(i).0).fold(0.0, f64::max);
        let width = widest as f32 * self.zoom + PAGE_MARGIN * 2.0;
        let extra = (Vec2::new(width, height) - self.view_size).max(Vec2::ZERO);
        self.pan.x = self.pan.x.clamp(-extra.x / 2.0, extra.x / 2.0);
        self.pan.y = self.pan.y.clamp(-extra.y, 0.0);
    }

    /// Zoom around the middle of the canvas.
    pub fn set_zoom(&mut self, next: f32) {
        self.zoom_at(next, self.view_size / 2.0);
    }

    /// Zoom while keeping the point under `anchor` (from the canvas top left) in place.
    pub fn zoom_at(&mut self, next: f32, anchor: Vec2) {
        let clamped = next.clamp(0.25, 3.0);
        // Two fingers on one point make a zoom of 0 / 0 or 1 / 0.
        if next.is_finite() && clamped != self.zoom {
            let from_origin = anchor - Vec2::new(self.view_size.x / 2.0, PAGE_MARGIN);
            self.pan = from_origin - (from_origin - self.pan) * (clamped / self.zoom);
            self.zoom = clamped;
            self.zoomed_at = Instant::now();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::tests::app;
    use freeink_core::PageTemplate;
    use freeink_io::IoError;
    use std::sync::Arc;

    #[test]
    fn pdf_pages_open_draw_and_come_back() {
        // A tall page and a slide.
        let mut doc = lopdf::Document::with_version("1.4");
        let tree = doc.new_object_id();
        let kids: Vec<lopdf::Object> = [[0, 0, 595, 842], [0, 0, 960, 540]]
            .into_iter()
            .map(|size| {
                let red =
                    lopdf::Stream::new(Default::default(), b"1 0 0 rg 0 0 9999 9999 re f".into());
                let red = doc.add_object(red);
                let mut page = lopdf::Dictionary::new();
                page.set("Type", "Page");
                page.set("Parent", tree);
                page.set("MediaBox", size.map(lopdf::Object::from).to_vec());
                page.set("Contents", red);
                doc.add_object(page).into()
            })
            .collect();
        let mut pages = lopdf::Dictionary::new();
        pages.set("Type", "Pages");
        pages.set("Count", 2);
        pages.set("Kids", kids);
        doc.set_object(tree, pages);
        let mut catalog = lopdf::Dictionary::new();
        catalog.set("Type", "Catalog");
        catalog.set("Pages", tree);
        let catalog = doc.add_object(catalog);
        doc.trailer.set("Root", catalog);
        let path = std::env::temp_dir().join(format!("{}.pdf", new_id()));
        doc.save(&path).unwrap();

        let mut app = app();
        app.resources.pdfs.wake = Some(Arc::new(|| {}));
        app.import_path(&path);
        std::fs::remove_file(&path).unwrap(); // the note has its own copy
        assert_eq!(app.current_note().pages.len(), 2);
        app.zoom = 0.5;
        let first = app.current_page().height() as f32;
        assert!((first - 816. * 842. / 595.).abs() < 0.1);
        assert_eq!(app.page_top(1), (first + PAGE_GAP) * 0.5);
        assert_eq!(app.page_at(PAGE_MARGIN + app.page_top(1) - 1.), 0);
        assert_eq!(app.page_at(PAGE_MARGIN + app.page_top(1) + 1.), 1);
        assert_eq!(app.page_at(1e6), 1);

        let ctx = egui::Context::default();
        let red = |app: &mut FreeInkApp, ctx: &egui::Context, idx: usize| {
            for _ in 0..500 {
                app.receive_pdf_pages();
                app.prepare_page(ctx, idx);
                if !app.views[&idx].waiting {
                    break;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            let dry = &app.views[&idx].surface.dry;
            let p = dry.pixel(dry.width() / 2, dry.height() - 2).unwrap();
            (p.red(), p.green()) == (255, 0)
        };
        let frame = |app: &mut FreeInkApp, idx| {
            let mut ok = false;
            let _ = ctx.run(Default::default(), |ctx| ok = red(app, ctx, idx));
            ok
        };
        assert!(frame(&mut app, 0) && frame(&mut app, 1));

        // Undo keeps the original page, and so does closing the app or the note.
        app.push_history();
        app.current_page_mut().items.clear();
        app.undo();
        app.save_pending();
        let mut app = FreeInkApp::with_store(app.store.map_err(IoError::Invalid), vec![]);
        assert!(frame(&mut app, 0));
        app.create_note("other".into(), PageTemplate::Ruled);
        assert!(app.notes[1].files().is_empty());
        assert_eq!(app.complete_note(1).unwrap().files().len(), 1);
        app.switch_note(1);
        assert!(frame(&mut app, 1));
    }
}
