//! What the user sees of updates. `updater.rs` does the work.

use eframe::egui::{self};
use std::time::{Duration, Instant};

use super::FreeInkApp;

impl FreeInkApp {
    pub fn poll_updater(&mut self, ctx: &egui::Context) {
        let notices = self.updater.poll();
        for notice in notices {
            match notice {
                crate::updater::UpdaterNotification::Available { offer, quiet } => {
                    if !quiet {
                        self.show_toast(
                            self.tf("FreeInk {version} is available", "version", offer.version),
                            None,
                            None,
                        );
                    }
                }
                crate::updater::UpdaterNotification::UpToDate { quiet } => {
                    if !quiet {
                        self.show_toast(self.t("You have the latest FreeInk version."), None, None);
                    }
                }
                crate::updater::UpdaterNotification::Ready(offer) => {
                    let text = "FreeInk {version} is ready. It installs when you close the app.";
                    self.show_toast(self.tf(text, "version", offer.version), None, None);
                    if let Some(toast) = &mut self.toast {
                        toast.update = true;
                        toast.expires_at = Instant::now() + Duration::from_secs(15);
                    }
                }
                crate::updater::UpdaterNotification::Error { message, quiet } => {
                    if !quiet {
                        self.show_toast(
                            format!("{}: {message}", self.t("Update failed")),
                            None,
                            None,
                        );
                    }
                }
            }
        }
        if self.updater.is_busy() {
            ctx.request_repaint_after(Duration::from_millis(120));
        } else if let Some(wait) = self.updater.next_check_in() {
            ctx.request_repaint_after(wait);
        }
    }

    pub fn handle_update_click(&mut self) {
        match &self.updater.stage {
            crate::updater::UpdateStage::Idle
            | crate::updater::UpdateStage::UpToDate
            | crate::updater::UpdateStage::Error(_) => {
                self.updater.start_check(false);
            }
            crate::updater::UpdateStage::Available(_) => {
                self.updater.start_download();
            }
            crate::updater::UpdateStage::ReadyToInstall { .. } => {
                self.commit_text_edit();
                self.persist_current_note();
                if self.save_error.is_some() {
                    self.show_toast(self.t("Could not save notes before updating"), None, None);
                    return;
                }
                match self.updater.apply_and_restart() {
                    Ok(crate::updater::ApplyOutcome::Restarting) => {
                        self.should_close_for_update = true;
                    }
                    Ok(crate::updater::ApplyOutcome::OpenedExternally(path)) => {
                        let reveal = if path.exists() { Some(path) } else { None };
                        self.show_toast(self.t("Update ready to install"), reveal, None);
                    }
                    Err(e) => {
                        self.show_toast(format!("{}: {e}", self.t("Update failed")), None, None);
                    }
                }
            }
            crate::updater::UpdateStage::Checking
            | crate::updater::UpdateStage::Downloading { .. }
            | crate::updater::UpdateStage::Installing => {}
        }
    }
}
