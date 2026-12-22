use crate::state::{new_id, now_ms, FreeInkApp};
use crate::ui::{muted, paper_preview, primary};
use egui::{vec2, Align, Color32, Layout, RichText};
use freeink_core::{duplicate_page, tr};

pub fn draw_sidebar(app: &mut FreeInkApp, ctx: &egui::Context) {
    if !app.sidebar_open {
        return;
    }
    let lang = app.lang;
    egui::SidePanel::left("freeink_sidebar")
        .default_width(248.)
        .width_range(212.0..=(ctx.screen_rect().width() - 500.).clamp(212., 380.))
        .frame(
            egui::Frame::NONE
                .fill(ctx.style().visuals.panel_fill)
                .inner_margin(14),
        )
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(app.t("My notes")).font(crate::ui::bold(19.)));
                ui.label(RichText::new(app.notes.len().to_string()).color(muted(ui)));
            });
            ui.add_space(6.);
            if ui
                .add_sized(
                    [ui.available_width(), 38.],
                    primary(format!("+   {}", app.t("New note"))),
                )
                .clicked()
            {
                app.new_note_modal.title.clear();
                app.new_note_modal.open = true;
            }
            ui.add(
                egui::TextEdit::singleline(&mut app.search_query)
                    .margin(egui::Margin::symmetric(10, 9))
                    .hint_text(tr(lang, "Search notes…"))
                    .desired_width(f32::INFINITY),
            );
            ui.add_space(6.);
            let q = app.search_query.trim().to_lowercase();
            let mut action = None;
            egui::ScrollArea::vertical()
                .max_height((ui.available_height() - 82.).max(60.))
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    let mut found = false;
                    for (i, note) in app.notes.iter().enumerate() {
                        if !q.is_empty() && !note.title.to_lowercase().contains(&q) {
                            continue;
                        }
                        found = true;
                        let selected = i == app.current_note_idx;
                        let count = note.pages.len();
                        let title = if note.title.trim().is_empty() {
                            app.t("Untitled note")
                        } else {
                            note.title.clone()
                        };
                        ui.push_id(&note.id, |ui| {
                            let (row, response) = ui.allocate_exact_size(
                                vec2(ui.available_width(), 62.),
                                egui::Sense::click(),
                            );
                            if response.gained_focus() {
                                response.scroll_to_me(None);
                            }
                            if !ui.is_rect_visible(row) {
                                return;
                            }
                            response.widget_info(|| {
                                egui::WidgetInfo::selected(
                                    egui::WidgetType::SelectableLabel,
                                    true,
                                    selected,
                                    &title,
                                )
                            });
                            if selected || response.hovered() {
                                ui.painter().rect_filled(
                                    row,
                                    9.,
                                    if selected {
                                        ui.visuals().selection.bg_fill
                                    } else {
                                        ui.visuals().extreme_bg_color
                                    },
                                );
                            }
                            let preview = egui::Rect::from_center_size(
                                row.left_center() + vec2(23., 0.),
                                vec2(25., 34.),
                            );
                            if let Some(page) = note.pages.first() {
                                paper_preview(ui, preview, page.template);
                            }
                            let text_rect = egui::Rect::from_min_max(
                                row.min + vec2(46., 10.),
                                row.max - vec2(34., 6.),
                            );
                            let color = if selected {
                                ui.visuals().hyperlink_color
                            } else {
                                ui.visuals().text_color()
                            };
                            ui.scope_builder(egui::UiBuilder::new().max_rect(text_rect), |ui| {
                                ui.spacing_mut().item_spacing.y = 4.;
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(&title)
                                            .color(color)
                                            .font(crate::ui::bold(14.)),
                                    )
                                    .truncate()
                                    .selectable(false)
                                    .sense(egui::Sense::hover()),
                                );
                                let pages = app.t(if count == 1 { "page" } else { "pages" });
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(format!("{count} {pages}"))
                                            .size(12.)
                                            .color(muted(ui)),
                                    )
                                    .selectable(false),
                                );
                            });
                            let mut actions = |ui: &mut egui::Ui| {
                                for (name, act) in [
                                    ("Rename", SidebarAction::Rename(i)),
                                    ("Duplicate", SidebarAction::Duplicate(i)),
                                    ("Export", SidebarAction::Export(i)),
                                ] {
                                    if ui.button(app.t(name)).clicked() {
                                        action = Some(act);
                                        ui.close_menu();
                                    }
                                }
                                ui.separator();
                                ui.menu_button(
                                    RichText::new(app.t("Delete"))
                                        .color(ui.visuals().error_fg_color),
                                    |ui| {
                                        ui.label(app.t("Delete this note permanently?"));
                                        if ui
                                            .add(
                                                egui::Button::new(
                                                    RichText::new(app.t("Delete"))
                                                        .color(Color32::WHITE),
                                                )
                                                .fill(Color32::from_rgb(187, 52, 63)),
                                            )
                                            .clicked()
                                        {
                                            action = Some(SidebarAction::Delete(i));
                                            ui.close_menu();
                                        }
                                    },
                                );
                            };
                            response.context_menu(&mut actions);
                            let menu_rect = egui::Rect::from_center_size(
                                row.right_center() - vec2(18., 0.),
                                vec2(32., 32.),
                            );
                            ui.scope_builder(
                                egui::UiBuilder::new().max_rect(menu_rect).layout(
                                    Layout::centered_and_justified(egui::Direction::TopDown),
                                ),
                                |ui| {
                                    ui.spacing_mut().button_padding.x = 4.;
                                    egui::menu::menu_custom_button(
                                        ui,
                                        egui::Button::new("•••")
                                            .fill(Color32::TRANSPARENT)
                                            .stroke(egui::Stroke::NONE)
                                            .min_size(menu_rect.size()),
                                        &mut actions,
                                    )
                                    .response
                                    .on_hover_text(app.t("Options"));
                                },
                            );
                            if response
                                .on_hover_cursor(egui::CursorIcon::PointingHand)
                                .on_hover_text(&title)
                                .clicked()
                                && !selected
                            {
                                action = Some(SidebarAction::Switch(i));
                            }
                        });
                    }
                    if !found {
                        ui.colored_label(muted(ui), app.t("No matching notes"));
                    }
                });
            if let Some(act) = action {
                match act {
                    SidebarAction::Switch(i) => app.switch_note(i),
                    SidebarAction::Export(i) => {
                        app.switch_note(i);
                        app.open_export_modal();
                    }
                    SidebarAction::Duplicate(i) => {
                        app.commit_text_edit();
                        let mut clone = app.complete_note(i);
                        clone.id = Some(new_id());
                        clone.title = format!("{} ({})", clone.title, app.t("copy"));
                        clone.created = now_ms();
                        clone.modified = now_ms();
                        clone.pages = clone
                            .pages
                            .iter()
                            .map(|p| duplicate_page(p, new_id))
                            .collect();
                        app.add_note(clone);
                        app.show_toast(app.t("Note duplicated"), None, None);
                    }
                    SidebarAction::Rename(i) => {
                        if let Some(id) = app.notes[i].id.clone() {
                            app.rename_modal.note_id = id;
                            app.rename_modal.title = app.notes[i].title.clone();
                            app.rename_modal.open = true;
                        }
                    }
                    SidebarAction::Delete(i) => app.delete_note(i),
                }
            }

            ui.with_layout(Layout::bottom_up(Align::LEFT), |ui| {
                if app.store.is_ok() && app.save_error.is_none() {
                    ui.label(
                        RichText::new(app.t("Saved locally on this device"))
                            .size(12.)
                            .color(muted(ui)),
                    );
                }
                if ui.button(app.t("Keyboard shortcuts")).clicked() {
                    app.show_shortcuts = true;
                }
                ui.separator();
            });
        });
}

enum SidebarAction {
    Switch(usize),
    Export(usize),
    Duplicate(usize),
    Rename(usize),
    Delete(usize),
}
