use crate::state::{ExportTab, FreeInkApp, FreeInkScope, ImageScope, PdfScope};
use egui::{Color32, RichText};
use freeink_core::{tr, PageTemplate};
use freeink_render::{ExportBackground, ExportImageFormat};

pub fn draw_modals(app: &mut FreeInkApp, ctx: &egui::Context) {
    let lang = app.lang;
    // Redesigned Export Modal
    if app.export_modal.open {
        let mut keep = true;
        let total = app.current_note().pages.len();
        let cur_page = app.current_page_idx + 1;
        egui::Window::new(app.t("Export note"))
            .open(&mut keep)
            .collapsible(false)
            .resizable(false)
            .default_width(470.0)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.selectable_value(&mut app.export_modal.tab, ExportTab::Pdf, "PDF");
                    ui.selectable_value(&mut app.export_modal.tab, ExportTab::Image, "Image (PNG/JPG)");
                    ui.selectable_value(&mut app.export_modal.tab, ExportTab::FreeInk, "FreeInk (.freeink)");
                });
                ui.separator();

                let ext = match app.export_modal.tab {
                    ExportTab::Pdf => ".pdf",
                    ExportTab::Image => {
                        if app.export_modal.img_format == ExportImageFormat::Jpeg { ".jpg" } else { ".png" }
                    }
                    ExportTab::FreeInk => ".freeink",
                };
                ui.horizontal(|ui| {
                    ui.label(app.t("File name"));
                    ui.add(egui::TextEdit::singleline(&mut app.export_modal.filename).desired_width(260.0));
                    ui.strong(ext);
                });
                ui.add_space(8.0);

                match app.export_modal.tab {
                    ExportTab::Pdf => {
                        if total > 1 {
                            ui.label(app.t("Pages"));
                            ui.horizontal(|ui| {
                                ui.selectable_value(&mut app.export_modal.pdf_scope, PdfScope::All, format!("{} (1–{total})", tr(lang, "All pages")));
                                ui.selectable_value(&mut app.export_modal.pdf_scope, PdfScope::Current, format!("{} ({cur_page})", tr(lang, "Current page")));
                                ui.selectable_value(&mut app.export_modal.pdf_scope, PdfScope::Custom, tr(lang, "Custom range"));
                            });
                            if app.export_modal.pdf_scope == PdfScope::Custom {
                                ui.add(egui::TextEdit::singleline(&mut app.export_modal.pdf_range).hint_text("1-3, 5"));
                                if !app.export_modal.pdf_range_error.is_empty() {
                                    ui.label(RichText::new(&app.export_modal.pdf_range_error).color(Color32::from_rgb(0xc9, 0x3d, 0x47)));
                                }
                            }
                        }
                        ui.checkbox(&mut app.export_modal.pdf_include_bg, tr(lang, "Include paper lines & background"));
                    }
                    ExportTab::Image => {
                        if total > 1 {
                            ui.label(tr(lang, "Pages"));
                            ui.horizontal(|ui| {
                                ui.selectable_value(&mut app.export_modal.img_scope, ImageScope::Current, format!("{} ({cur_page})", tr(lang, "Current page")));
                                ui.selectable_value(&mut app.export_modal.img_scope, ImageScope::All, format!("{} ({total})", tr(lang, "All pages")));
                            });
                        }
                        ui.horizontal(|ui| {
                            ui.label(tr(lang, "Format"));
                            ui.selectable_value(&mut app.export_modal.img_format, ExportImageFormat::Png, "PNG");
                            ui.selectable_value(&mut app.export_modal.img_format, ExportImageFormat::Jpeg, "JPEG");
                        });
                        if app.export_modal.img_format == ExportImageFormat::Jpeg
                            && app.export_modal.img_bg == ExportBackground::Transparent
                        {
                            app.export_modal.img_bg = ExportBackground::White;
                        }
                        ui.horizontal(|ui| {
                            ui.label(tr(lang, "Resolution"));
                            ui.selectable_value(&mut app.export_modal.img_scale, 1.0, "1×");
                            ui.selectable_value(&mut app.export_modal.img_scale, 2.0, "2×");
                            ui.selectable_value(&mut app.export_modal.img_scale, 3.0, "3×");
                        });
                        ui.horizontal(|ui| {
                            ui.label(tr(lang, "Background"));
                            ui.selectable_value(&mut app.export_modal.img_bg, ExportBackground::Paper, tr(lang, "Paper style"));
                            ui.selectable_value(&mut app.export_modal.img_bg, ExportBackground::White, tr(lang, "White"));
                            ui.add_enabled_ui(app.export_modal.img_format == ExportImageFormat::Png, |ui| {
                                ui.selectable_value(&mut app.export_modal.img_bg, ExportBackground::Transparent, tr(lang, "Transparent"));
                            });
                        });
                    }
                    ExportTab::FreeInk => {
                        ui.label(tr(lang, "Pages"));
                        ui.horizontal(|ui| {
                            ui.selectable_value(&mut app.export_modal.freeink_scope, FreeInkScope::Current, tr(lang, "Current note (.freeink)"));
                            ui.selectable_value(&mut app.export_modal.freeink_scope, FreeInkScope::AllNotes, format!("{} ({})", tr(lang, "All notes backup"), app.notes.len()));
                        });
                        ui.label(RichText::new(app.t("Keeps every stroke, shape, text box, image, and eraser mask fully editable.")).size(11.5).color(Color32::GRAY));
                    }
                }

                ui.add_space(12.0);
                ui.separator();
                ui.horizontal(|ui| {
                    if app.export_modal.tab == ExportTab::Image
                        && app.export_modal.img_scope == ImageScope::Current
                        && ui.button(app.t("Copy image")).clicked()
                    {
                        app.copy_current_page_image();
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let cta = match app.export_modal.tab {
                            ExportTab::Pdf => app.t("Export PDF"),
                            ExportTab::Image if app.export_modal.img_format == ExportImageFormat::Jpeg => app.t("Export JPG"),
                            ExportTab::Image => app.t("Export PNG"),
                            ExportTab::FreeInk if app.export_modal.freeink_scope == FreeInkScope::AllNotes => app.t("Save backup"),
                            ExportTab::FreeInk => app.t("Save .freeink"),
                        };
                        let primary = egui::Button::new(RichText::new(cta).color(Color32::WHITE).strong())
                            .fill(Color32::from_rgb(0x2b, 0x70, 0xd2));
                        if ui.add(primary).clicked() {
                            app.run_export_modal();
                        }
                        if ui.button(app.t("Cancel")).clicked() {
                            app.export_modal.open = false;
                        }
                    });
                });
            });
        if !keep {
            app.export_modal.open = false;
        }
    }

    // New Note Modal
    if app.new_note_modal.open {
        let mut keep = true;
        egui::Window::new(app.t("New note"))
            .open(&mut keep)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.text_edit_singleline(&mut app.new_note_modal.title);
                ui.add_space(8.0);
                ui.horizontal_wrapped(|ui| {
                    for (tpl, name) in [
                        (PageTemplate::Ruled, "Ruled paper"),
                        (PageTemplate::Blank, "Blank paper"),
                        (PageTemplate::Graph, "Graph paper"),
                        (PageTemplate::Dots, "Dot grid"),
                        (PageTemplate::Dark, "Blackboard"),
                        (PageTemplate::Music, "Music staff"),
                    ] {
                        ui.selectable_value(&mut app.new_note_modal.template, tpl, tr(lang, name));
                    }
                });
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    if ui.button(app.t("Create note")).clicked() {
                        let title = app.new_note_modal.title.clone();
                        let tpl = app.new_note_modal.template;
                        app.create_note(title, tpl);
                        app.new_note_modal.open = false;
                    }
                    if ui.button(app.t("Cancel")).clicked() {
                        app.new_note_modal.open = false;
                    }
                });
            });
        if !keep {
            app.new_note_modal.open = false;
        }
    }

    // Rename Modal
    if app.rename_modal.open {
        let mut keep = true;
        egui::Window::new(app.t("Rename"))
            .open(&mut keep)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.text_edit_singleline(&mut app.rename_modal.title);
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui.button(app.t("Rename")).clicked() {
                        let target_id = app.rename_modal.note_id.clone();
                        let new_title = app.rename_modal.title.trim().to_string();
                        if !new_title.is_empty() {
                            if let Some(n) = app
                                .notes
                                .iter_mut()
                                .find(|n| n.id.as_deref() == Some(target_id.as_str()))
                            {
                                n.title = new_title;
                                let clone = n.clone();
                                if let Some(st) = &app.store {
                                    let link = clone
                                        .id
                                        .as_deref()
                                        .and_then(|id| app.linked_files.get(id))
                                        .map(|l| l.path.as_path());
                                    let _ = st.save_note(&clone, link);
                                }
                            }
                        }
                        app.rename_modal.open = false;
                    }
                    if ui.button(app.t("Cancel")).clicked() {
                        app.rename_modal.open = false;
                    }
                });
            });
        if !keep {
            app.rename_modal.open = false;
        }
    }

    // Shortcuts Modal
    if app.show_shortcuts {
        let mut keep = true;
        egui::Window::new(app.t("Keyboard shortcuts"))
            .open(&mut keep)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.label(
                    RichText::new(format!(
                        "FreeInk v{} · Rust Native",
                        crate::updater::CURRENT_VERSION
                    ))
                    .strong(),
                );
                ui.separator();
                egui::Grid::new("shortcuts_grid")
                    .spacing([18.0, 6.0])
                    .show(ui, |ui| {
                        for (k, d) in [
                            ("P / K / H", "Pen / Pencil / Highlighter"),
                            ("E / Shift+E", "Object / Pixel eraser"),
                            ("L / S / T / V", "Lasso / Shapes / Text / Pan"),
                            ("Space (hold)", "Pan canvas"),
                            ("Ctrl + S", "Save / sync linked .freeink"),
                            ("Ctrl + Shift + S", "Save as .freeink"),
                            ("Ctrl + O", "Open .freeink / DOCX / Image"),
                            ("Ctrl + E", "Export dialog"),
                            ("Ctrl + Z / Y", "Undo / Redo"),
                            ("Ctrl + N", "New note"),
                            ("Delete", "Delete selection"),
                        ] {
                            ui.monospace(k);
                            ui.label(d);
                            ui.end_row();
                        }
                    });
            });
        if !keep {
            app.show_shortcuts = false;
        }
    }

    // Actionable Toast Notification
    if let Some(toast) = app.toast.clone() {
        if std::time::Instant::now() > toast.expires_at {
            app.toast = None;
        } else {
            let mut dismiss = false;
            egui::Area::new(egui::Id::new("freeink_toast"))
                .anchor(egui::Align2::CENTER_BOTTOM, [0.0, -48.0])
                .show(ctx, |ui| {
                    egui::Frame::popup(ui.style())
                        .fill(Color32::from_rgb(0x26, 0x39, 0x52))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(&toast.message).color(Color32::WHITE));
                                if let Some(path) = &toast.reveal_path {
                                    if ui.button(app.t("Show in folder")).clicked() {
                                        let _ = opener::reveal(path);
                                        dismiss = true;
                                    }
                                }
                                if let Some(path) = &toast.open_path {
                                    if ui.button(app.t("Open")).clicked() {
                                        let _ = opener::open(path);
                                        dismiss = true;
                                    }
                                }
                            });
                        });
                });
            if dismiss {
                app.toast = None;
            }
        }
    }
}
