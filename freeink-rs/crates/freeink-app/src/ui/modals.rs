use crate::state::{ExportTab, FreeInkApp, FreeInkScope, ImageScope, PdfScope};
use crate::ui::{
    checkbox, choices, field, hint, motion, muted, paper_preview, primary, secondary, PAPERS,
};
use crate::updater::UpdateStage;
use egui::{Color32, RichText};
use freeink_core::tr;
use freeink_render::{ExportBackground, ExportImageFormat};

pub fn dialog(
    ctx: &egui::Context,
    title: String,
    width: f32,
    contents: impl FnOnce(&mut egui::Ui),
) -> bool {
    let id = egui::Id::new(&title);
    let below = 16. * (1. - motion::appear(ctx, id));
    let place = egui::Modal::default_area(id).anchor(egui::Align2::CENTER_CENTER, [0., below]);
    let response = egui::Modal::new(id)
        .area(place)
        .backdrop_color(Color32::from_black_alpha(78))
        .frame(egui::Frame::window(&ctx.style()).inner_margin(24))
        .show(ctx, |ui| {
            ui.set_width(width);
            ui.label(RichText::new(title).font(crate::ui::bold(21.)));
            ui.add_space(12.);
            contents(ui);
        });
    response.should_close()
}

/// The only text field of a dialog. Returns whether Enter was pressed in it.
fn title_input(ui: &mut egui::Ui, title: &mut String, hint: String, secret: bool) -> bool {
    let id = ui.id().with("title");
    let first = ui.ctx().read_response(id).is_none();
    let hint = crate::ui::hint(ui, hint);
    let edit = egui::TextEdit::singleline(title).id(id).hint_text(hint);
    let edit = edit.password(secret).char_limit(freeink_core::LIMITS.title);
    let input = field(ui, edit.desired_width(f32::INFINITY));
    if input.changed() {
        // A pasted text may have more than one line.
        *title = title.lines().collect::<Vec<_>>().join(" ");
    }
    if first {
        input.request_focus();
    }
    let enter = input.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
    if enter {
        input.request_focus(); // for another try, if the dialog stays
    }
    enter
}

type Keys = &'static [(&'static str, &'static str)];
const SHORTCUTS: &[(&str, Keys)] = &[
    (
        "Tools",
        &[
            ("P / K / H", "Pen / Pencil / Highlighter"),
            ("E / Shift+E", "Eraser / Pixel eraser"),
            ("L / S / T / V", "Lasso / Shapes / Text / Pan"),
            ("R", "Ruler: draw straight lines"),
            ("[ / ]", "Thinner / Thicker"),
        ],
    ),
    (
        "Page",
        &[
            ("Space", "Pan canvas"),
            ("Page Up / Page Down", "Previous page / Next page"),
            ("Home / End", "First page / Last page"),
            ("Ctrl + + / − / 0", "Zoom in / Zoom out / 100%"),
        ],
    ),
    (
        "Edit",
        &[
            ("Ctrl + Z / Ctrl + Shift + Z", "Undo / Redo"),
            ("Ctrl + A / Ctrl + D", "Select all / Duplicate"),
            ("Ctrl + C / X / V", "Copy / Cut / Paste"),
            ("Delete", "Delete selection"),
            ("Esc", "Deselect"),
        ],
    ),
    (
        "Text tool",
        &[
            ("Enter / Delete", "Leave room in a PDF / Take it back"),
            ("Ctrl + B / I / U", "Bold / Italic / Underline (Word)"),
            ("Ctrl + Enter", "Finish typing"),
        ],
    ),
    (
        "Files",
        &[
            ("Ctrl + N", "New note"),
            ("Ctrl + O", "Open .freeink / PDF / DOCX / Image"),
            ("Ctrl + S", "Save"),
            ("Ctrl + Shift + S", "Save as .freeink"),
            ("Ctrl + E", "Export dialog"),
            ("Ctrl + P", "Print"),
            ("F1", "Help"),
        ],
    ),
];

/// The rows of the export dialog: a name, then its choices.
fn export_options(app: &mut FreeInkApp, ui: &mut egui::Ui) {
    let lang = app.lang;
    let total = app.current_note().pages.len();
    let current = format!("{} ({})", app.t("Current page"), app.current_page_idx + 1);
    let modal = &mut app.export_modal;
    let ext = match modal.tab {
        ExportTab::Pdf => ".pdf",
        ExportTab::Image if modal.img_format == ExportImageFormat::Jpeg => ".jpg",
        ExportTab::Image => ".png",
        ExportTab::FreeInk => ".freeink",
    };
    ui.label(tr(lang, "File name"));
    ui.horizontal(|ui| {
        let edit = egui::TextEdit::singleline(&mut modal.filename);
        field(ui, edit.desired_width(290.));
        ui.label(RichText::new(ext).color(muted(ui)));
    });
    ui.end_row();

    match modal.tab {
        ExportTab::Pdf => {
            if total > 1 {
                ui.label(tr(lang, "Pages"));
                let scopes = [
                    (
                        PdfScope::All,
                        format!("{} (1–{total})", tr(lang, "All pages")),
                    ),
                    (PdfScope::Current, current),
                    (PdfScope::Custom, tr(lang, "Custom range")),
                ];
                choices(ui, &mut modal.pdf_scope, scopes);
                ui.end_row();
                if modal.pdf_scope == PdfScope::Custom {
                    ui.label("");
                    ui.vertical(|ui| {
                        let hint = hint(ui, "1-3, 5".into());
                        let edit = egui::TextEdit::singleline(&mut modal.pdf_range).hint_text(hint);
                        field(ui, edit.desired_width(290.));
                        if !modal.pdf_range_error.is_empty() {
                            ui.colored_label(ui.visuals().error_fg_color, &modal.pdf_range_error);
                        }
                    });
                    ui.end_row();
                }
            }
            ui.label(tr(lang, "Background"));
            let text = tr(lang, "Include paper lines & background");
            checkbox(ui, &mut modal.pdf_include_bg, text);
            ui.end_row();
        }
        ExportTab::Image => {
            if total > 1 {
                ui.label(tr(lang, "Pages"));
                let scopes = [
                    (ImageScope::Current, current),
                    (
                        ImageScope::All,
                        format!("{} ({total})", tr(lang, "All pages")),
                    ),
                ];
                choices(ui, &mut modal.img_scope, scopes);
                ui.end_row();
            }
            ui.label(tr(lang, "Format"));
            let formats = [
                (ExportImageFormat::Png, "PNG".into()),
                (ExportImageFormat::Jpeg, "JPEG".into()),
            ];
            choices(ui, &mut modal.img_format, formats);
            ui.end_row();
            ui.label(tr(lang, "Resolution"));
            let scales = [(1.0, "1×".into()), (2.0, "2×".into()), (3.0, "3×".into())];
            choices(ui, &mut modal.img_scale, scales);
            ui.end_row();
            ui.label(tr(lang, "Background"));
            let mut backgrounds = vec![
                (ExportBackground::Paper, tr(lang, "Paper style")),
                (ExportBackground::White, tr(lang, "White")),
            ];
            if modal.img_format == ExportImageFormat::Png {
                backgrounds.push((ExportBackground::Transparent, tr(lang, "Transparent")));
            } else if modal.img_bg == ExportBackground::Transparent {
                modal.img_bg = ExportBackground::White;
            }
            choices(ui, &mut modal.img_bg, backgrounds);
            ui.end_row();
        }
        ExportTab::FreeInk => {
            ui.label(tr(lang, "Pages"));
            let all = format!("{} ({})", tr(lang, "All notes backup"), app.notes.len());
            let scopes = [
                (FreeInkScope::Current, tr(lang, "Current note (.freeink)")),
                (FreeInkScope::AllNotes, all),
            ];
            choices(ui, &mut modal.freeink_scope, scopes);
            ui.end_row();
        }
    }
}

pub fn draw_modals(app: &mut FreeInkApp, ctx: &egui::Context) {
    let lang = app.lang;
    if app.export_modal.open {
        let close = dialog(ctx, app.t("Export note"), 520., |ui| {
            let tabs = [
                (ExportTab::Pdf, "PDF".into()),
                (ExportTab::Image, tr(lang, "Image (PNG/JPG)")),
                (ExportTab::FreeInk, "FreeInk (.freeink)".into()),
            ];
            choices(ui, &mut app.export_modal.tab, tabs);
            ui.add_space(10.);
            egui::Grid::new("export_options")
                .num_columns(2)
                .min_col_width(92.)
                .spacing([16., 12.])
                .show(ui, |ui| export_options(app, ui));
            if app.export_modal.tab == ExportTab::FreeInk {
                ui.add_space(4.);
                let note = app.t(
                    "Keeps every stroke, shape, text box, image, and eraser mask fully editable.",
                );
                ui.label(RichText::new(note).size(12.5).color(muted(ui)));
            }

            ui.add_space(18.);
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
                    if ui.add(secondary(app.t("Cancel"))).clicked() {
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
            let enter = title_input(
                ui,
                &mut app.new_note_modal.title,
                tr(lang, "Untitled note"),
                false,
            );
            ui.add_space(10.);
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
            ui.add_space(18.);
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
                if ui.add(secondary(app.t("Cancel"))).clicked() {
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
            let enter = title_input(
                ui,
                &mut app.rename_modal.title,
                tr(lang, "Untitled note"),
                false,
            );
            ui.add_space(18.);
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
                if ui.add(secondary(app.t("Cancel"))).clicked() {
                    app.rename_modal.open = false;
                }
            });
        });
        if close {
            app.rename_modal.open = false;
        }
    }

    if let Some(path) = app.password_modal.files.last() {
        let file = path.file_name().unwrap_or_default().to_string_lossy();
        let text = app.tf("\"{file}\" opens only with its password.", "file", file);
        let close = dialog(ctx, app.t("Protected PDF"), 380., |ui| {
            ui.label(text);
            ui.add_space(10.);
            let modal = &mut app.password_modal;
            let enter = title_input(ui, &mut modal.password, tr(lang, "Password"), true);
            if modal.wrong {
                let wrong = RichText::new(tr(lang, "This password is wrong."));
                ui.label(wrong.color(ui.visuals().error_fg_color));
            }
            ui.add_space(6.);
            let about = "The note keeps a copy of the PDF without the password.";
            ui.label(RichText::new(tr(lang, about)).color(muted(ui)));
            ui.add_space(18.);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let typed = !app.password_modal.password.is_empty();
                let open = ui.add_enabled(typed, primary(app.t("Open")));
                if open.clicked() || enter && typed {
                    app.unlock_pdf();
                } else if ui.add(secondary(app.t("Cancel"))).clicked() {
                    app.password_modal.files.pop();
                    app.password_modal.password.clear();
                }
            });
        });
        if close {
            app.password_modal.files.pop();
            app.password_modal.password.clear();
        }
    }

    crate::ui::backup::draw_backup(app, ctx);
    crate::ui::cloud::draw_cloud(app, ctx);
    crate::ui::help::draw_help(app, ctx);
    crate::ui::report::draw_report(app, ctx);
    crate::ui::print::draw_print(app, ctx);
    crate::ui::print::draw_print_backs(app, ctx);

    // Shortcuts Modal
    if app.show_shortcuts {
        let close = dialog(ctx, app.t("Keyboard shortcuts"), 460., |ui| {
            let height = (ctx.screen_rect().height() - 170.).max(120.);
            let list = egui::ScrollArea::vertical().max_height(height);
            list.show(ui, |ui| {
                egui::Grid::new("shortcuts_grid")
                    .min_row_height(19.)
                    .spacing([18.0, 4.0])
                    .show(ui, |ui| {
                        for (group, keys) in SHORTCUTS {
                            ui.label(RichText::new(app.t(group)).font(crate::ui::bold(14.)));
                            ui.end_row();
                            for (k, d) in *keys {
                                let k = k.replace("Ctrl", crate::ui::topbar::MOD);
                                ui.colored_label(muted(ui), k);
                                ui.label(app.t(d));
                                ui.end_row();
                            }
                        }
                    });
            });
            ui.add_space(14.);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.add(secondary(app.t("Close"))).clicked() {
                    app.show_shortcuts = false;
                }
            });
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
            // It comes up from below, and fades away at the end.
            let id = egui::Id::new("freeink_toast");
            let below = 24. * (1. - motion::appear(ctx, id.with(&toast.message)));
            let opacity = left.as_secs_f32() / ctx.style().animation_time;
            if opacity < 1. {
                ctx.request_repaint();
            }
            egui::Area::new(id)
                .order(egui::Order::Tooltip) // above an open dialog
                .anchor(egui::Align2::CENTER_BOTTOM, [0.0, below - 64.0])
                .show(ctx, |ui| {
                    ui.multiply_opacity(opacity.min(1.));
                    egui::Frame::popup(ui.style())
                        .fill(Color32::from_rgb(0x26, 0x39, 0x52))
                        .inner_margin(egui::Margin::symmetric(14, 8))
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
                                if toast.update {
                                    let in_store =
                                        matches!(app.updater.stage, UpdateStage::InStore);
                                    let text = if in_store {
                                        "Open the Store to update"
                                    } else {
                                        "Restart to update"
                                    };
                                    if ui.button(app.t(text)).clicked() {
                                        app.handle_update_click();
                                        dismiss = in_store || app.should_close_for_update;
                                    }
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
