use crate::state::{ExportTab, FreeInkApp, FreeInkScope, ImageScope, PdfScope};
use crate::ui::{paper_preview, primary, PAPERS};
use egui::{Color32, RichText};
use freeink_core::tr;
use freeink_render::{ExportBackground, ExportImageFormat};

fn dialog(
    ctx: &egui::Context,
    title: String,
    width: f32,
    contents: impl FnOnce(&mut egui::Ui),
) -> bool {
    let response = egui::Modal::new(egui::Id::new(&title))
        .backdrop_color(Color32::from_black_alpha(78))
        .frame(egui::Frame::window(&ctx.style()).inner_margin(22))
        .show(ctx, |ui| {
            ui.set_width(width);
            ui.label(RichText::new(title).font(crate::ui::bold(21.)));
            ui.add_space(8.);
            contents(ui);
        });
    response.should_close()
}

fn title_input(ui: &mut egui::Ui, title: &mut String, hint: String) -> bool {
    let id = ui.id().with("title");
    let first = ui.ctx().read_response(id).is_none();
    let input = ui.add(
        egui::TextEdit::singleline(title)
            .id(id)
            .hint_text(hint)
            .margin(egui::Margin::symmetric(10, 9))
            .desired_width(f32::INFINITY),
    );
    if first {
        input.request_focus();
    }
    input.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter))
}

pub fn draw_modals(app: &mut FreeInkApp, ctx: &egui::Context) {
    let lang = app.lang;
    if app.export_modal.open {
        let total = app.current_note().pages.len();
        let cur_page = app.current_page_idx + 1;
        let close = dialog(ctx, app.t("Export note"), 490., |ui| {
            ui.horizontal(|ui| {
                ui.selectable_value(&mut app.export_modal.tab, ExportTab::Pdf, "PDF");
                ui.selectable_value(
                    &mut app.export_modal.tab,
                    ExportTab::Image,
                    tr(lang, "Image (PNG/JPG)"),
                );
                ui.selectable_value(
                    &mut app.export_modal.tab,
                    ExportTab::FreeInk,
                    "FreeInk (.freeink)",
                );
            });
            ui.separator();

            let ext = match app.export_modal.tab {
                ExportTab::Pdf => ".pdf",
                ExportTab::Image => {
                    if app.export_modal.img_format == ExportImageFormat::Jpeg {
                        ".jpg"
                    } else {
                        ".png"
                    }
                }
                ExportTab::FreeInk => ".freeink",
            };
            ui.horizontal(|ui| {
                ui.label(app.t("File name"));
                ui.add(
                    egui::TextEdit::singleline(&mut app.export_modal.filename)
                        .margin(egui::Margin::symmetric(9, 8))
                        .desired_width(290.0),
                );
                ui.strong(ext);
            });
            ui.add_space(8.0);

            match app.export_modal.tab {
                ExportTab::Pdf => {
                    if total > 1 {
                        ui.label(app.t("Pages"));
                        ui.horizontal(|ui| {
                            ui.selectable_value(
                                &mut app.export_modal.pdf_scope,
                                PdfScope::All,
                                format!("{} (1–{total})", tr(lang, "All pages")),
                            );
                            ui.selectable_value(
                                &mut app.export_modal.pdf_scope,
                                PdfScope::Current,
                                format!("{} ({cur_page})", tr(lang, "Current page")),
                            );
                            ui.selectable_value(
                                &mut app.export_modal.pdf_scope,
                                PdfScope::Custom,
                                tr(lang, "Custom range"),
                            );
                        });
                        if app.export_modal.pdf_scope == PdfScope::Custom {
                            ui.add(
                                egui::TextEdit::singleline(&mut app.export_modal.pdf_range)
                                    .hint_text("1-3, 5"),
                            );
                            if !app.export_modal.pdf_range_error.is_empty() {
                                ui.label(
                                    RichText::new(&app.export_modal.pdf_range_error)
                                        .color(Color32::from_rgb(0xc9, 0x3d, 0x47)),
                                );
                            }
                        }
                    }
                    ui.checkbox(
                        &mut app.export_modal.pdf_include_bg,
                        tr(lang, "Include paper lines & background"),
                    );
                }
                ExportTab::Image => {
                    if total > 1 {
                        ui.label(tr(lang, "Pages"));
                        ui.horizontal(|ui| {
                            ui.selectable_value(
                                &mut app.export_modal.img_scope,
                                ImageScope::Current,
                                format!("{} ({cur_page})", tr(lang, "Current page")),
                            );
                            ui.selectable_value(
                                &mut app.export_modal.img_scope,
                                ImageScope::All,
                                format!("{} ({total})", tr(lang, "All pages")),
                            );
                        });
                    }
                    ui.horizontal(|ui| {
                        ui.label(tr(lang, "Format"));
                        ui.selectable_value(
                            &mut app.export_modal.img_format,
                            ExportImageFormat::Png,
                            "PNG",
                        );
                        ui.selectable_value(
                            &mut app.export_modal.img_format,
                            ExportImageFormat::Jpeg,
                            "JPEG",
                        );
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
                        ui.selectable_value(
                            &mut app.export_modal.img_bg,
                            ExportBackground::Paper,
                            tr(lang, "Paper style"),
                        );
                        ui.selectable_value(
                            &mut app.export_modal.img_bg,
                            ExportBackground::White,
                            tr(lang, "White"),
                        );
                        ui.add_enabled_ui(
                            app.export_modal.img_format == ExportImageFormat::Png,
                            |ui| {
                                ui.selectable_value(
                                    &mut app.export_modal.img_bg,
                                    ExportBackground::Transparent,
                                    tr(lang, "Transparent"),
                                );
                            },
                        );
                    });
                }
                ExportTab::FreeInk => {
                    ui.label(tr(lang, "Pages"));
                    ui.horizontal(|ui| {
                        ui.selectable_value(
                            &mut app.export_modal.freeink_scope,
                            FreeInkScope::Current,
                            tr(lang, "Current note (.freeink)"),
                        );
                        ui.selectable_value(
                            &mut app.export_modal.freeink_scope,
                            FreeInkScope::AllNotes,
                            format!("{} ({})", tr(lang, "All notes backup"), app.notes.len()),
                        );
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
                        ExportTab::Image
                            if app.export_modal.img_format == ExportImageFormat::Jpeg =>
                        {
                            app.t("Export JPG")
                        }
                        ExportTab::Image => app.t("Export PNG"),
                        ExportTab::FreeInk
                            if app.export_modal.freeink_scope == FreeInkScope::AllNotes =>
                        {
                            app.t("Save backup")
                        }
                        ExportTab::FreeInk => app.t("Save .freeink"),
                    };
                    if ui.add(primary(cta)).clicked() {
                        app.run_export_modal();
                    }
                    if ui.button(app.t("Cancel")).clicked() {
                        app.export_modal.open = false;
                    }
                });
            });
        });
        if close {
            app.export_modal.open = false;
        }
    }

    // New Note Modal
    if app.new_note_modal.open {
        let close = dialog(ctx, app.t("New note"), 406., |ui| {
            let enter = title_input(ui, &mut app.new_note_modal.title, tr(lang, "Untitled note"));
            ui.add_space(4.);
            ui.label(RichText::new(app.t("Paper")).font(crate::ui::bold(14.)));
            egui::Grid::new("paper_choices")
                .num_columns(3)
                .spacing([8., 8.])
                .show(ui, |ui| {
                    for (i, (tpl, name)) in PAPERS.into_iter().enumerate() {
                        let label = tr(lang, name);
                        let selected = app.new_note_modal.template == tpl;
                        let resp = ui.add(
                            egui::Button::new("")
                                .selected(selected)
                                .corner_radius(9)
                                .min_size(egui::vec2(130., 88.)),
                        );
                        resp.widget_info(|| {
                            egui::WidgetInfo::selected(
                                egui::WidgetType::SelectableLabel,
                                true,
                                selected,
                                &label,
                            )
                        });
                        let center = resp.rect.center();
                        paper_preview(
                            ui,
                            egui::Rect::from_center_size(
                                center - egui::vec2(0., 11.),
                                egui::vec2(40., 46.),
                            ),
                            tpl,
                        );
                        ui.painter().text(
                            center + egui::vec2(0., 26.),
                            egui::Align2::CENTER_CENTER,
                            label,
                            egui::FontId::proportional(13.),
                            ui.visuals().text_color(),
                        );
                        if resp.clicked() {
                            app.new_note_modal.template = tpl;
                        }
                        if i % 3 == 2 {
                            ui.end_row();
                        }
                    }
                });
            ui.add_space(10.);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.add(primary(app.t("Create note"))).clicked() || enter {
                    let title = app.new_note_modal.title.clone();
                    let tpl = app.new_note_modal.template;
                    app.search_query.clear();
                    app.create_note(
                        if title.trim().is_empty() {
                            app.t("Untitled note")
                        } else {
                            title
                        },
                        tpl,
                    );
                    app.new_note_modal.open = false;
                }
                if ui.button(app.t("Cancel")).clicked() {
                    app.new_note_modal.open = false;
                }
            });
        });
        if close {
            app.new_note_modal.open = false;
        }
    }

    // Rename Modal
    if app.rename_modal.open {
        let close = dialog(ctx, app.t("Rename"), 340., |ui| {
            let enter = title_input(ui, &mut app.rename_modal.title, tr(lang, "Untitled note"));
            ui.add_space(8.0);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui
                    .add_enabled(
                        !app.rename_modal.title.trim().is_empty(),
                        primary(app.t("Rename")),
                    )
                    .clicked()
                    || enter
                {
                    let target_id = app.rename_modal.note_id.clone();
                    let new_title = app.rename_modal.title.trim().to_string();
                    if !new_title.is_empty() {
                        if let Some(n) = app
                            .notes
                            .iter_mut()
                            .find(|n| n.id.as_deref() == Some(target_id.as_str()))
                        {
                            n.title = new_title;
                            app.touch_note(&target_id);
                            app.save_pending();
                        }
                    }
                    app.rename_modal.open = false;
                }
                if ui.button(app.t("Cancel")).clicked() {
                    app.rename_modal.open = false;
                }
            });
        });
        if close {
            app.rename_modal.open = false;
        }
    }

    // Shortcuts Modal
    if app.show_shortcuts {
        let close = dialog(ctx, app.t("Keyboard shortcuts"), 420., |ui| {
            let height = (ctx.screen_rect().height() - 170.).max(120.);
            let list = egui::ScrollArea::vertical().max_height(height);
            list.show(ui, |ui| {
                egui::Grid::new("shortcuts_grid")
                    .min_row_height(23.)
                    .spacing([18.0, 6.0])
                    .show(ui, |ui| {
                        for (k, d) in [
                            ("P / K / H", "Pen / Pencil / Highlighter"),
                            ("E / Shift+E", "Eraser / Pixel eraser"),
                            ("L / S / T / V", "Lasso / Shapes / Text / Pan"),
                            ("Space", "Pan canvas"),
                            ("Ctrl + + / − / 0", "Zoom in / Zoom out / 100%"),
                            ("Page Up / Page Down", "Previous page / Next page"),
                            ("Home / End", "First page / Last page"),
                            ("Ctrl + S", "Save / sync linked .freeink"),
                            ("Ctrl + Shift + S", "Save as .freeink"),
                            ("Ctrl + O", "Open .freeink / PDF / DOCX / Image"),
                            ("Ctrl + E", "Export dialog"),
                            ("Ctrl + Z / Ctrl + Shift + Z", "Undo / Redo"),
                            ("Ctrl + V", "Paste picture"),
                            ("Ctrl + Enter", "Finish typing"),
                            ("Ctrl + N", "New note"),
                            ("Delete", "Delete selection"),
                        ] {
                            ui.monospace(k.replace("Ctrl", crate::ui_topbar::MOD));
                            ui.label(app.t(d));
                            ui.end_row();
                        }
                    });
            });
            ui.add_space(6.);
            if ui.button(app.t("Close")).clicked() {
                app.show_shortcuts = false;
            }
        });
        if close {
            app.show_shortcuts = false;
        }
    }

    // Actionable Toast Notification
    if let Some(toast) = app.toast.clone() {
        let left = toast
            .expires_at
            .saturating_duration_since(std::time::Instant::now());
        if left.is_zero() {
            app.toast = None;
        } else {
            ctx.request_repaint_after(left);
            let mut dismiss = false;
            egui::Area::new(egui::Id::new("freeink_toast"))
                .order(egui::Order::Tooltip) // above an open dialog
                .anchor(egui::Align2::CENTER_BOTTOM, [0.0, -48.0])
                .show(ctx, |ui| {
                    egui::Frame::popup(ui.style())
                        .fill(Color32::from_rgb(0x26, 0x39, 0x52))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                let text = RichText::new(&toast.message).color(Color32::WHITE);
                                let width = ctx.screen_rect().width() - 320.;
                                let size = ui.painter().layout_no_wrap(
                                    toast.message.clone(),
                                    egui::TextStyle::Body.resolve(ui.style()),
                                    Color32::WHITE,
                                );
                                ui.scope(|ui| {
                                    ui.set_max_width(size.size().x.min(width).ceil() + 1.);
                                    ui.add(egui::Label::new(text).wrap());
                                });
                                if toast.update && ui.button(app.t("Restart to update")).clicked() {
                                    app.handle_update_click();
                                    dismiss = app.should_close_for_update;
                                }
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
