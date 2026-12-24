//! The frame and handles around what is selected, and its buttons.

use crate::state::{is_selected, FreeInkApp};
use egui::{Color32, Pos2, Rect, Stroke, Vec2};
use freeink_core::{move_item, BoxRect};
use freeink_render::render_items;
use std::sync::Arc;

/// Around what is selected.
pub(super) const SELECTED: Color32 = Color32::from_rgb(0x34, 0x85, 0xed);

impl FreeInkApp {
    pub(super) fn draw_selection(
        &mut self,
        ctx: &egui::Context,
        painter: &egui::Painter,
        page: Rect,
    ) {
        let Some(bounds) = self.selection_bounds() else {
            return;
        };
        let zoom = self.zoom;
        let at = |x: f64, y: f64| page.min + Vec2::new(x as f32, y as f32) * zoom;
        let on_screen = |b: BoxRect| Rect::from_min_max(at(b.x, b.y), at(b.x + b.w, b.y + b.h));
        let line = Stroke::new(1.5_f32, SELECTED);
        let outline = |b| painter.rect_stroke(on_screen(b), 0.0, line, egui::StrokeKind::Outside);

        let mut shown = bounds;
        let template = self.current_page().template;
        let (width, height) = self.page_size(self.current_page_idx);
        if let Some(drag) = self.drag.as_ref().filter(|d| d.moved) {
            let text = drag.text().and_then(|_| drag.resized()?.pop());
            shown = drag.target();
            if let Some(mut item) = text {
                // Its lines may break elsewhere, which a stretched picture cannot show.
                shown = self.bounds(&item);
                let (x, y) = (shown.x.max(0.0), shown.y.max(0.0));
                let right = (shown.x + shown.w).min(width);
                let bottom = (shown.y + shown.h).min(height);
                move_item(&mut item, -x, -y);
                let scale = self.views[&self.current_page_idx].surface.scale;
                let size = ((right - x).max(1.0), (bottom - y).max(1.0));
                let items = [Arc::new(item)];
                let picture = render_items(&items, template, size, scale, &mut self.resources);
                if let Some(p) = picture {
                    let dots = [p.width() as usize, p.height() as usize];
                    let size = Vec2::new(p.width() as f32, p.height() as f32) * zoom / scale;
                    let img = egui::ColorImage::from_rgba_premultiplied(dots, p.data());
                    let tex = ctx.load_texture("freeink_text", img, egui::TextureOptions::LINEAR);
                    let whole = Rect::from_min_max(Pos2::ZERO, Pos2::new(1., 1.));
                    let place = Rect::from_min_size(at(x, y), size);
                    painter.image(tex.id(), place, whole, Color32::WHITE);
                    if let Some(drag) = &mut self.drag {
                        drag.picture = Some(tex); // until this frame is on screen
                    }
                }
            } else if drag.picture.is_none() {
                let mut items = self.current_page().items.clone();
                items.retain(|it| is_selected(&self.selection, it));
                let scale = self.views[&self.current_page_idx].surface.scale;
                let picture = render_items(
                    &items,
                    template,
                    (width, height),
                    scale,
                    &mut self.resources,
                );
                let picture = picture.map(|p| {
                    let size = [p.width() as usize, p.height() as usize];
                    let img = egui::ColorImage::from_rgba_premultiplied(size, p.data());
                    ctx.load_texture("freeink_drag", img, egui::TextureOptions::LINEAR)
                });
                if let Some(drag) = &mut self.drag {
                    drag.picture = picture;
                }
            }
            let moved = self.drag.as_ref().filter(|d| d.text().is_none());
            if let Some(tex) = moved.and_then(|d| d.picture.as_ref()) {
                let uv = |x: f64, y: f64| Pos2::new((x / width) as f32, (y / height) as f32);
                let b = bounds;
                let uv = Rect::from_min_max(uv(b.x, b.y), uv(b.x + b.w, b.y + b.h));
                painter.image(tex.id(), on_screen(shown), uv, Color32::WHITE);
            }
        }
        let items = self.selected_items();
        let moved = self.drag.as_ref().is_some_and(|d| d.moved);
        if items.len() > 1 && !moved {
            let thin = Stroke::new(1_f32, SELECTED.gamma_multiply(0.6));
            for it in &items {
                let b = on_screen(self.bounds(it));
                painter.rect_stroke(b, 0.0, thin, egui::StrokeKind::Outside);
            }
        }
        shown = self.frame_of(&items, shown);
        outline(shown);
        for (_, x, y) in self.selection_handles(shown) {
            painter.circle(at(x, y), 5.0, Color32::WHITE, line);
        }
        if self.drawing.is_some() {
            return;
        }

        let clip = painter.clip_rect();
        let anchor = on_screen(shown);
        // Clear of the handles, and below what is at the top.
        let above = match anchor.top() - 62. {
            y if y < clip.top() + 8. => anchor.bottom() + 12.,
            y => y,
        };
        let pos = Pos2::new(
            anchor.left().clamp(
                clip.left() + 8.,
                (clip.right() - 420.).max(clip.left() + 8.),
            ),
            above.clamp(clip.top() + 8., (clip.bottom() - 52.).max(clip.top() + 8.)),
        );
        egui::Area::new(egui::Id::new("selection_actions"))
            .fixed_pos(pos)
            .show(ctx, |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        if self.word.is_none() {
                            if ui.button(self.t("To front")).clicked() {
                                self.layer_selection(true);
                            }
                            if ui.button(self.t("To back")).clicked() {
                                self.layer_selection(false);
                            }
                        }
                        if ui.button(self.t("Copy")).clicked() {
                            self.copy_selection();
                        }
                        if ui.button(self.t("Duplicate")).clicked() {
                            self.duplicate_selection();
                        }
                        if ui.button(self.t("Delete")).clicked() {
                            self.delete_selection();
                        }
                    });
                });
            });
    }
}
