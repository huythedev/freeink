//! FreeInk v1.0.0 — Native Rust Desktop Handwriting Application.

mod canvas;
mod state;
mod ui;
mod ui_modals;
mod ui_ribbon;
mod ui_sidebar;
mod ui_topbar;
mod updater;

use state::{ActiveTool, FreeInkApp};
use std::path::PathBuf;
use std::time::Instant;

impl eframe::App for FreeInkApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let now = Instant::now();
        self.frame_ms = now.duration_since(self.last_frame_at).as_secs_f64() * 1000.0;
        self.last_frame_at = now;
        let win_dt = now.duration_since(self.input_window_start).as_secs_f64();
        if win_dt >= 0.5 {
            self.input_hz = self.input_count_window as f64 / win_dt;
            self.input_count_window = 0;
            self.input_window_start = now;
        }

        let dialog_open = self.new_note_modal.open
            || self.rename_modal.open
            || self.export_modal.open
            || self.show_shortcuts;
        // Global shortcuts (skipped while typing in a text widget)
        let wants_kb = ctx.wants_keyboard_input();
        ctx.input(|i| {
            if dialog_open {
                return;
            }
            if i.modifiers.command && i.key_pressed(egui::Key::S) {
                if i.modifiers.shift {
                    self.save_as_freeink(true);
                } else {
                    self.smart_save();
                }
                return;
            }
            if i.modifiers.command && i.key_pressed(egui::Key::O) {
                self.open_file_dialog();
                return;
            }
            if i.modifiers.command && i.key_pressed(egui::Key::E) {
                self.open_export_modal();
                return;
            }
            if i.modifiers.command && i.key_pressed(egui::Key::N) {
                self.new_note_modal.title.clear();
                self.new_note_modal.open = true;
                return;
            }
            if wants_kb {
                return;
            }
            if i.modifiers.command && i.key_pressed(egui::Key::Z) {
                if i.modifiers.shift {
                    self.redo()
                } else {
                    self.undo()
                }
            } else if i.modifiers.command && i.key_pressed(egui::Key::Y) {
                self.redo();
            } else if i.key_pressed(egui::Key::Delete) || i.key_pressed(egui::Key::Backspace) {
                if !self.selection.is_empty() {
                    self.push_history();
                    let sel = self.selection.clone();
                    self.current_page_mut()
                        .items
                        .retain(|it| !it.id().is_some_and(|id| sel.iter().any(|s| s == id)));
                    self.selection.clear();
                    self.mark_changed();
                    self.rebuild_page();
                }
            } else if i.key_pressed(egui::Key::P) {
                self.tool = ActiveTool::Pen;
            } else if i.key_pressed(egui::Key::K) {
                self.tool = ActiveTool::Pencil;
            } else if i.key_pressed(egui::Key::H) {
                self.tool = ActiveTool::Highlighter;
            } else if i.key_pressed(egui::Key::E) {
                if i.modifiers.shift {
                    self.last_eraser = ActiveTool::PixelEraser;
                    self.tool = ActiveTool::PixelEraser;
                } else {
                    self.tool = self.last_eraser;
                }
            } else if i.key_pressed(egui::Key::L) {
                self.tool = ActiveTool::Lasso;
            } else if i.key_pressed(egui::Key::S) {
                self.tool = ActiveTool::Shape;
            } else if i.key_pressed(egui::Key::T) {
                self.tool = ActiveTool::Text;
            } else if i.key_pressed(egui::Key::V) {
                self.tool = ActiveTool::Hand;
            } else if i.key_pressed(egui::Key::Escape) {
                self.commit_text_edit();
                self.selection.clear();
                self.export_modal.open = false;
            }
        });

        self.poll_updater(ctx);
        if self.should_close_for_update {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }

        self.draw_workspace(ctx);
        self.autosave(ctx);
    }

    fn on_exit(&mut self) {
        self.commit_text_edit();
        self.persist_current_note();
    }
}

impl FreeInkApp {
    fn draw_workspace(&mut self, ctx: &egui::Context) {
        if self.views.is_empty() {
            self.sidebar_open = ctx.screen_rect().width() >= 1100.;
        }
        ui_topbar::draw_topbar(self, ctx);
        ui_sidebar::draw_sidebar(self, ctx);
        ui_ribbon::draw_ribbon(self, ctx);
        if self.views.is_empty() {
            self.set_zoom(
                ((ctx.available_rect().width() - 44.) / freeink_core::PAGE_W as f32).min(1.),
            );
        }
        canvas::draw_canvas_and_status(self, ctx);
        ui_modals::draw_modals(self, ctx);
    }
}

fn main() -> eframe::Result<()> {
    let startup_files: Vec<PathBuf> = std::env::args_os()
        .skip(1)
        .map(PathBuf::from)
        .filter(|p| {
            p.extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| e.eq_ignore_ascii_case("freeink"))
        })
        .collect();

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(concat!("FreeInk ", env!("CARGO_PKG_VERSION")))
            .with_inner_size([1420.0, 920.0])
            .with_min_inner_size([760.0, 530.0]),
        renderer: eframe::Renderer::Wgpu,
        ..Default::default()
    };

    eframe::run_native(
        "FreeInk",
        options,
        Box::new(|cc| Ok(Box::new(FreeInkApp::new(cc, startup_files)))),
    )
}
