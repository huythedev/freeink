use crate::state::{new_id, now_ms, FreeInkApp};
use egui::{Color32, RichText};
use freeink_core::{duplicate_page, tr};

pub fn draw_sidebar(app: &mut FreeInkApp, ctx: &egui::Context) {
    if !app.sidebar_open {
        return;
    }
    let lang = app.lang;
    egui::SidePanel::left("freeink_sidebar")
        .default_width(250.0)
        .resizable(true)
        .show(ctx, |ui| {
            ui.add_space(6.0);
            ui.label(
                RichText::new(app.t("YOUR WORKSPACE"))
                    .size(10.0)
                    .color(Color32::GRAY),
            );
            ui.heading(app.t("My notes"));
            ui.add_space(6.0);

            if ui
                .add_sized(
                    [ui.available_width(), 32.0],
                    egui::Button::new(format!("+ {}", app.t("New note"))),
                )
                .clicked()
            {
                app.new_note_modal.title = app.t("Untitled note");
                app.new_note_modal.open = true;
            }
            ui.add_space(6.0);
            ui.add(
                egui::TextEdit::singleline(&mut app.search_query)
                    .hint_text(tr(lang, "Search notes…"))
                    .desired_width(f32::INFINITY),
            );
            ui.add_space(8.0);

            let q = app.search_query.to_lowercase();
            let mut action: Option<SidebarAction> = None;

            egui::ScrollArea::vertical().show(ui, |ui| {
                let mut found = 0usize;
                for i in 0..app.notes.len() {
                    let note = &app.notes[i];
                    if !q.is_empty() && !note.title.to_lowercase().contains(&q) {
                        continue;
                    }
                    found += 1;
                    let selected = i == app.current_note_idx;
                    let page_count = note.pages.len();
                    ui.horizontal(|ui| {
                        let btn = ui
                            .selectable_label(selected, format!("{} ({page_count}p)", note.title));
                        if btn.clicked() {
                            action = Some(SidebarAction::Switch(i));
                        }
                        btn.context_menu(|ui| {
                            if ui.button(app.t("Export")).clicked() {
                                action = Some(SidebarAction::Export(i));
                                ui.close_menu();
                            }
                            if ui.button(app.t("Duplicate")).clicked() {
                                action = Some(SidebarAction::Duplicate(i));
                                ui.close_menu();
                            }
                            if ui.button(app.t("Rename")).clicked() {
                                action = Some(SidebarAction::Rename(i));
                                ui.close_menu();
                            }
                            if ui.button(app.t("Delete")).clicked() {
                                action = Some(SidebarAction::Delete(i));
                                ui.close_menu();
                            }
                        });
                    });
                }
                if found == 0 {
                    ui.label(RichText::new(app.t("No matching notes")).color(Color32::GRAY));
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
                        let mut clone = app.notes[i].clone();
                        clone.id = Some(new_id());
                        clone.title = format!("{} (copy)", clone.title);
                        clone.created = now_ms();
                        clone.modified = now_ms();
                        clone.pages = clone
                            .pages
                            .iter()
                            .map(|p| duplicate_page(p, new_id))
                            .collect();
                        app.notes.insert(0, clone);
                        app.switch_note(0);
                        app.persist_current_note();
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

            ui.with_layout(egui::Layout::bottom_up(egui::Align::LEFT), |ui| {
                ui.add_space(4.0);
                ui.label(
                    RichText::new(format!(
                        "FreeInk v{} · Rust Native",
                        crate::updater::CURRENT_VERSION
                    ))
                    .size(10.0)
                    .color(Color32::GRAY),
                );
                ui.label(
                    RichText::new(app.t("Free forever · No account needed"))
                        .size(10.0)
                        .color(Color32::GRAY),
                );
                ui.label(
                    RichText::new(app.t("Saved locally on this device"))
                        .size(10.5)
                        .color(Color32::from_rgb(0x4c, 0xbb, 0x9b)),
                );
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
