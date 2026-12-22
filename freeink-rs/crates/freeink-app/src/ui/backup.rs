//! The dialog about the copies that the app makes by itself.

use crate::state::FreeInkApp;
use crate::ui::{modals::dialog, muted, secondary};
use egui::RichText;

pub fn draw_backup(app: &mut FreeInkApp, ctx: &egui::Context) {
    if !app.backup.dialog_open {
        return;
    }
    let mut done = false;
    let close = dialog(ctx, app.t("Automatic backup"), 520., |ui| {
        let small = |ui: &mut egui::Ui, text: String| {
            ui.label(RichText::new(text).size(12.5).color(muted(ui)));
        };
        ui.label(app.t("FreeInk copies all notes once a day and keeps up to three copies. If your notes are damaged, it opens the newest good copy."));
        ui.add_space(14.);
        let Some(report) = app.backup.report.take() else {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(app.t("Checking…"));
            });
            return;
        };
        let names = ["On this computer", "In a second folder"];
        for (name, folder) in names.iter().zip(&report.folders) {
            ui.horizontal(|ui| {
                ui.strong(app.t(name));
                let button = egui::Button::new(app.t("Show in folder")).small();
                if ui.add(button).clicked() {
                    let copy = folder.newest.as_ref().map(|(copy, _)| copy);
                    let _ = opener::reveal(copy.unwrap_or(&folder.path));
                }
            });
            ui.label(match &folder.newest {
                Some((_, day)) => {
                    let size = (folder.bytes as f64 / 1e6).ceil();
                    format!("{} · {size} MB", app.tf("Newest copy: {day}", "day", day))
                }
                None => app.t("No copy yet"),
            });
            small(ui, folder.path.display().to_string());
            ui.add_space(10.);
        }
        let has_second = report.folders.len() > 1;
        if !has_second {
            ui.strong(app.t("In a second folder"));
            small(ui, app.t("Choose a USB drive or a cloud folder, so that your notes survive a broken disk."));
            ui.add_space(4.);
        }
        if let Some(error) = &report.error {
            let error = freeink_core::tr_message(app.lang, error);
            ui.colored_label(ui.visuals().error_fg_color, error);
            ui.add_space(4.);
        }
        app.backup.report = Some(report);
        ui.horizontal(|ui| {
            let choose = if has_second {
                app.t("Change folder…")
            } else {
                app.t("Choose folder…")
            };
            if ui.button(choose).clicked() {
                app.choose_second_folder();
            }
            if has_second && ui.button(app.t("Stop using it")).clicked() {
                app.set_second_folder(None);
            }
        });
        ui.add_space(18.);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            done = ui.add(secondary(app.t("Close"))).clicked();
        });
    });
    if close || done {
        app.backup.dialog_open = false;
    }
}
