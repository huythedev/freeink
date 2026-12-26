//! What the user sees of updates. `updater.rs` does the work.

use eframe::egui::{self};
use std::time::{Duration, Instant};

use super::FreeInkApp;
use crate::updater;
use freeink_core::tr_message;

impl FreeInkApp {
    /// The newer version did not work, and this one is back.
    pub fn tell_came_back(&mut self, version: &str) {
        let text = "FreeInk {version} did not start here. Your previous version is back.";
        self.show_toast(self.tf(text, "version", version), None, None);
        if let Some(toast) = &mut self.toast {
            toast.expires_at = Instant::now() + Duration::from_secs(20);
        }
    }

    pub fn poll_updater(&mut self, ctx: &egui::Context) {
        let notices = self.updater.poll();
        for notice in notices {
            match notice {
                updater::UpdaterNotification::Available { offer, quiet } => {
                    if !quiet {
                        self.show_toast(
                            self.tf("FreeInk {version} is available", "version", offer.version),
                            None,
                            None,
                        );
                    }
                }
                updater::UpdaterNotification::UpToDate { quiet } => {
                    if !quiet {
                        self.show_toast(self.t("You have the latest FreeInk version."), None, None);
                    }
                }
                updater::UpdaterNotification::Ready(offer) => {
                    let text = if self.updater.for_everybody {
                        "FreeInk {version} is ready. Windows asks for an administrator to install it."
                    } else {
                        "FreeInk {version} is ready. It installs when you close the app."
                    };
                    self.show_toast(self.tf(text, "version", offer.version), None, None);
                    if let Some(toast) = &mut self.toast {
                        toast.update = true;
                        toast.expires_at = Instant::now() + Duration::from_secs(15);
                    }
                }
                updater::UpdaterNotification::InStore => {
                    self.show_toast(
                        self.t("There is a new FreeInk in the Microsoft Store."),
                        None,
                        None,
                    );
                    if let Some(toast) = &mut self.toast {
                        toast.update = true;
                        toast.expires_at = Instant::now() + Duration::from_secs(15);
                    }
                }
                updater::UpdaterNotification::Error { message, quiet } => {
                    if !quiet {
                        self.show_toast(
                            tr_message(self.lang, &format!("Update failed: {message}")),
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
            updater::UpdateStage::Idle
            | updater::UpdateStage::UpToDate
            | updater::UpdateStage::Error(_) => {
                self.updater.start_check(false);
            }
            updater::UpdateStage::InStore => {
                if let Err(e) = opener::open(updater::store_page()) {
                    self.show_toast(e.to_string(), None, None);
                }
            }
            updater::UpdateStage::ReadyToInstall { .. } => {
                self.commit_text_edit();
                self.persist_current_note();
                if self.save_error.is_some() {
                    self.show_toast(self.t("Could not save notes before updating"), None, None);
                    return;
                }
                match self.updater.apply_and_restart() {
                    Ok(updater::ApplyOutcome::Restarting) => {
                        self.should_close_for_update = true;
                    }
                    Ok(updater::ApplyOutcome::Asking) => {}
                    Ok(updater::ApplyOutcome::OpenedExternally(path)) => {
                        let reveal = if path.exists() { Some(path) } else { None };
                        self.show_toast(self.t("Update ready to install"), reveal, None);
                    }
                    Err(e) => {
                        let text = tr_message(self.lang, &format!("Update failed: {e}"));
                        self.show_toast(text, None, None);
                    }
                }
            }
            updater::UpdateStage::Checking
            | updater::UpdateStage::Downloading { .. }
            | updater::UpdateStage::Installing => {}
        }
    }
}
