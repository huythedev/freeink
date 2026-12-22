use crate::state::{doc_stem, new_id, FreeInkApp};
use egui::{Color32, RichText, Stroke};
use freeink_core::{duplicate_page, tr, Language, Page, PageTemplate};
use freeink_ink::SmoothingLevel;

pub fn draw_topbar(app: &mut FreeInkApp, ctx: &egui::Context) {
    let lang = app.lang;
    egui::TopBottomPanel::top("freeink_topbar")
        .exact_height(46.0)
        .show(ctx, |ui| {
            ui.horizontal_centered(|ui| {
                if ui.button("☰").on_hover_text(app.t("My notes")).clicked() {
                    app.sidebar_open = !app.sidebar_open;
                }
                ui.label(
                    RichText::new("f.")
                        .strong()
                        .italics()
                        .color(Color32::from_rgb(0x28, 0x6a, 0xc4))
                        .size(18.0),
                );
                ui.strong("FreeInk");
                ui.label(
                    RichText::new(format!("v{} · Rust", crate::updater::CURRENT_VERSION))
                        .size(10.5)
                        .color(Color32::GRAY),
                );
                ui.separator();

                if ui.button("+").on_hover_text(app.t("New note")).clicked() {
                    app.new_note_modal.title = app.t("Untitled note");
                    app.new_note_modal.open = true;
                }

                // Save menu button
                ui.menu_button(app.t("Save"), |ui| {
                    let link_name = app
                        .current_link()
                        .and_then(|l| l.path.file_name())
                        .and_then(|s| s.to_str())
                        .map(String::from);
                    let primary_label = match &link_name {
                        Some(name) => format!("Save to {name} (Ctrl+S)"),
                        None => format!("{} (Ctrl+S)", app.t("Save now")),
                    };
                    if ui.button(primary_label).clicked() {
                        app.smart_save();
                        ui.close_menu();
                    }
                    let copy_label = if link_name.is_some() {
                        app.t("Save a copy as…")
                    } else {
                        app.t("Save to .freeink file…")
                    };
                    if ui.button(format!("{copy_label} (Ctrl+Shift+S)")).clicked() {
                        let is_linked = link_name.is_some();
                        app.save_as_freeink(!is_linked);
                        ui.close_menu();
                    }
                    if let Some(link) = app.current_link().cloned() {
                        if ui.button(app.t("Show in folder")).clicked() {
                            let _ = opener::reveal(&link.path);
                            ui.close_menu();
                        }
                        if ui.button(app.t("Unlink file")).clicked() {
                            if let Some(id) = app.current_note().id.clone() {
                                app.linked_files.remove(&id);
                                app.persist_current_note();
                            }
                            app.show_toast(
                                app.t("File unlinked · note remains saved in FreeInk"),
                                None,
                                None,
                            );
                            ui.close_menu();
                        }
                    }
                    ui.separator();
                    if ui
                        .button(format!("{} (Ctrl+O)", app.t("Open .freeink file…")))
                        .clicked()
                    {
                        app.open_file_dialog();
                        ui.close_menu();
                    }
                    if ui.button(app.t("Back up all notes…")).clicked() {
                        app.backup_all_notes();
                        ui.close_menu();
                    }
                });

                if ui
                    .add_enabled(app.history.can_undo(), egui::Button::new("↶"))
                    .on_hover_text(app.t("Undo"))
                    .clicked()
                {
                    app.undo();
                }
                if ui
                    .add_enabled(app.history.can_redo(), egui::Button::new("↷"))
                    .on_hover_text(app.t("Redo"))
                    .clicked()
                {
                    app.redo();
                }

                ui.separator();
                let mut title = app.current_note().title.clone();
                let title_resp =
                    ui.add(egui::TextEdit::singleline(&mut title).desired_width(190.0));
                if title_resp.changed() {
                    app.current_note_mut().title = title;
                    app.touch_current();
                    app.export_modal.filename = doc_stem(&app.current_note().title);
                }
                if title_resp.lost_focus() {
                    app.save_pending();
                }

                // Status indicator pill
                let (dot_col, status_label, clickable) = if app.save_error.is_some() {
                    (
                        Color32::from_rgb(0xd9, 0x4b, 0x54),
                        app.t("Save failed"),
                        true,
                    )
                } else if let Some(link) = app.current_link() {
                    let name = link
                        .path
                        .file_name()
                        .and_then(|s| s.to_str())
                        .unwrap_or("file.freeink");
                    if link.dirty {
                        (
                            Color32::from_rgb(0xe7, 0x9b, 0x24),
                            format!("Unsaved · {name}"),
                            true,
                        )
                    } else {
                        (
                            Color32::from_rgb(0x4c, 0xbb, 0x9b),
                            format!("Saved · {name}"),
                            false,
                        )
                    }
                } else if !app.unsaved.is_empty() {
                    (Color32::GRAY, app.t("Saving…"), false)
                } else {
                    (Color32::from_rgb(0x4c, 0xbb, 0x9b), app.t("Saved"), false)
                };
                let mut pill_resp = ui.add(
                    egui::Button::new(
                        RichText::new(format!("● {status_label}"))
                            .size(11.5)
                            .color(dot_col),
                    )
                    .fill(Color32::TRANSPARENT)
                    .stroke(Stroke::NONE),
                );
                if let Some(e) = &app.save_error {
                    pill_resp = pill_resp.on_hover_text(e);
                }
                if clickable && pill_resp.clicked() {
                    app.smart_save();
                }

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.menu_button("⋯", |ui| {
                        let sm_text = match app.smoothing {
                            SmoothingLevel::Off => {
                                format!("{}: {}", app.t("Ink smoothing"), app.t("Off"))
                            }
                            SmoothingLevel::Natural => {
                                format!("{}: {}", app.t("Ink smoothing"), app.t("Natural"))
                            }
                            SmoothingLevel::Smooth => {
                                format!("{}: {}", app.t("Ink smoothing"), app.t("Smooth"))
                            }
                        };
                        if ui.button(sm_text).clicked() {
                            app.smoothing = match app.smoothing {
                                SmoothingLevel::Natural => SmoothingLevel::Smooth,
                                SmoothingLevel::Smooth => SmoothingLevel::Off,
                                SmoothingLevel::Off => SmoothingLevel::Natural,
                            };
                            ui.close_menu();
                        }
                        ui.separator();
                        if ui.button(app.t("Duplicate page")).clicked() {
                            app.commit_text_edit();
                            app.push_history();
                            let copy = duplicate_page(app.current_page(), new_id);
                            let ins = app.current_page_idx + 1;
                            app.current_note_mut().pages.insert(ins, copy);
                            app.current_page_idx = ins;
                            app.mark_changed();
                            app.rebuild_page();
                            ui.close_menu();
                        }
                        if ui.button(app.t("Clear page")).clicked() {
                            app.commit_text_edit();
                            app.push_history();
                            app.current_page_mut().items.clear();
                            app.selection.clear();
                            app.mark_changed();
                            app.rebuild_page();
                            ui.close_menu();
                        }
                        if ui.button(app.t("Delete page")).clicked() {
                            app.commit_text_edit();
                            if app.current_note().pages.len() > 1 {
                                app.push_history();
                                let idx = app.current_page_idx;
                                app.current_note_mut().pages.remove(idx);
                                app.current_page_idx = idx.min(app.current_note().pages.len() - 1);
                                app.mark_changed();
                                app.rebuild_page();
                            }
                            ui.close_menu();
                        }
                        ui.separator();
                        ui.checkbox(&mut app.show_hud, tr(lang, "Performance HUD"));
                        if ui.button(app.t("Keyboard shortcuts")).clicked() {
                            app.show_shortcuts = true;
                            ui.close_menu();
                        }
                    });

                    let export_btn = egui::Button::new(
                        RichText::new(app.t("Export"))
                            .color(Color32::WHITE)
                            .strong(),
                    )
                    .fill(Color32::from_rgb(0x2b, 0x70, 0xd2));
                    if ui.add(export_btn).on_hover_text("Ctrl+E").clicked() {
                        app.open_export_modal();
                    }

                    if ui.button(app.t("Import")).clicked() {
                        app.open_file_dialog();
                    }

                    let (upd_label, upd_fill, upd_text, upd_tip, upd_enabled) =
                        match &app.updater.stage {
                            crate::updater::UpdateStage::Idle
                            | crate::updater::UpdateStage::UpToDate => (
                                tr(lang, "Updates"),
                                None,
                                None,
                                format!(
                                    "FreeInk v{} · {}",
                                    crate::updater::CURRENT_VERSION,
                                    tr(lang, "Updates")
                                ),
                                true,
                            ),
                            crate::updater::UpdateStage::Checking => (
                                tr(lang, "Checking…"),
                                None,
                                None,
                                format!("FreeInk v{}", crate::updater::CURRENT_VERSION),
                                false,
                            ),
                            crate::updater::UpdateStage::Available(offer) => (
                                format!("⬇ v{}", offer.version),
                                Some(Color32::from_rgb(0x28, 0x6a, 0xc4)),
                                Some(Color32::WHITE),
                                format!("{} · v{}", tr(lang, "Download update"), offer.version),
                                true,
                            ),
                            crate::updater::UpdateStage::Downloading { percent, .. } => (
                                format!("{} {percent}%", tr(lang, "Downloading…")),
                                None,
                                None,
                                format!("{} {percent}%", tr(lang, "Downloading…")),
                                false,
                            ),
                            crate::updater::UpdateStage::ReadyToInstall { offer, .. } => (
                                tr(lang, "Restart to update"),
                                Some(Color32::from_rgb(0x2e, 0x8b, 0x57)),
                                Some(Color32::WHITE),
                                format!("FreeInk v{}", offer.version),
                                true,
                            ),
                            crate::updater::UpdateStage::Installing => (
                                tr(lang, "Restart to update"),
                                None,
                                None,
                                tr(lang, "Restart to update"),
                                false,
                            ),
                            crate::updater::UpdateStage::Error(msg) => (
                                tr(lang, "Updates"),
                                None,
                                Some(Color32::from_rgb(0xd9, 0x4b, 0x54)),
                                format!("{}: {msg}", tr(lang, "Update failed")),
                                true,
                            ),
                        };
                    let mut rt = RichText::new(upd_label);
                    if let Some(c) = upd_text {
                        rt = rt.color(c).strong();
                    }
                    let mut upd_btn = egui::Button::new(rt);
                    if let Some(fill) = upd_fill {
                        upd_btn = upd_btn.fill(fill);
                    }
                    if ui
                        .add_enabled(upd_enabled, upd_btn)
                        .on_hover_text(upd_tip)
                        .clicked()
                    {
                        app.handle_update_click();
                    }

                    egui::ComboBox::from_id_salt("lang_sel")
                        .width(46.0)
                        .selected_text(app.lang.code().to_uppercase())
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut app.lang, Language::En, "EN");
                            ui.selectable_value(&mut app.lang, Language::Vi, "VI");
                        });

                    if ui.button(app.t("Add page")).clicked() {
                        app.commit_text_edit();
                        app.push_history();
                        let tpl = app.current_page().template;
                        let n = app.current_note_mut();
                        n.pages.push(Page::new(tpl));
                        app.current_page_idx = n.pages.len() - 1;
                        app.mark_changed();
                        app.rebuild_page();
                    }

                    let _ = PageTemplate::Ruled;
                });
            });
        });
}
