//! The copies of all notes that the app makes by itself.

use eframe::egui;
use freeink_io::BackupFolder;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, TryRecvError};
use std::time::{Duration, Instant};

use super::FreeInkApp;

/// The folder on this computer and the second one, and what went wrong last.
pub struct BackupReport {
    pub folders: Vec<BackupFolder>,
    pub error: Option<String>,
}

pub struct Backup {
    /// When to look again whether today has a copy.
    next: Instant,
    working: Option<Receiver<BackupReport>>,
    pub report: Option<BackupReport>,
    pub dialog_open: bool,
}

impl Backup {
    pub fn new() -> Self {
        Self {
            // Not while the app still opens.
            next: Instant::now() + Duration::from_secs(10),
            working: None,
            report: None,
            dialog_open: false,
        }
    }
}

impl FreeInkApp {
    /// Copy the notes once a day, also when the app stays open for weeks.
    pub fn back_up_daily(&mut self, ctx: &egui::Context) {
        match self.backup.working.as_ref().map(|w| w.try_recv()) {
            Some(Err(TryRecvError::Empty)) => return,
            Some(Ok(report)) => {
                // The next hour tries again, but the same problem is told only once.
                let last = self.backup.report.take().and_then(|r| r.error);
                if let Some(error) = report.error.clone().filter(|e| Some(e) != last.as_ref()) {
                    self.show_toast(error, None, None);
                }
                self.backup.report = Some(report);
                self.backup.working = None;
            }
            Some(Err(TryRecvError::Disconnected)) => self.backup.working = None,
            None => {}
        }
        let wait = self.backup.next.saturating_duration_since(Instant::now());
        if !wait.is_zero() {
            ctx.request_repaint_after(wait);
            return;
        }
        self.backup.next = Instant::now() + Duration::from_secs(60 * 60);
        let Some(library) = self.library_path() else {
            return;
        };
        let (done, working) = std::sync::mpsc::channel();
        self.backup.working = Some(working);
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let here = freeink_io::back_up_daily(&library)
                .map_err(|e| format!("The automatic backup failed: {e}"));
            let second = freeink_io::copy_to_second_folder(&library)
                .map_err(|e| format!("The backup to the second folder failed: {e}"));
            let _ = done.send(BackupReport {
                folders: freeink_io::backup_folders(&library),
                error: here.and(second).err(),
            });
            ctx.request_repaint();
        });
    }

    /// The file with all notes, unless they are not being saved.
    pub fn library_path(&self) -> Option<PathBuf> {
        self.store.as_ref().ok()?.path()
    }

    pub fn open_backup_dialog(&mut self) {
        self.backup.dialog_open = true;
        self.backup.next = Instant::now();
    }

    pub fn choose_second_folder(&mut self) {
        if let Some(parent) = rfd::FileDialog::new().pick_folder() {
            self.set_second_folder(Some(parent));
        }
    }

    pub fn set_second_folder(&mut self, parent: Option<PathBuf>) {
        let Some(library) = self.library_path() else {
            return;
        };
        if let Err(e) = freeink_io::set_second_folder(&library, parent.as_deref()) {
            self.show_toast(format!("Could not use this folder: {e}"), None, None);
        }
        self.backup.report = None;
        self.backup.next = Instant::now();
    }

    pub(super) fn tell_replaced(&mut self, day: String, damaged: Option<PathBuf>) {
        let text = match damaged {
            Some(_) => "Your notes were damaged, so FreeInk opened its backup of {day}. The damaged file was kept.",
            None => "The file with your notes was lost, so FreeInk opened its backup of {day}.",
        };
        self.show_toast(self.tf(text, "day", day), damaged, None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_lost_library_is_not_called_damaged() {
        let dir = std::env::temp_dir().join(format!("freeink-app-lost-{}", super::super::new_id()));
        std::fs::create_dir(&dir).unwrap();
        let library = dir.join("freeink.db");
        let start = || FreeInkApp::with_library(freeink_io::open_library(&library), Vec::new());
        drop(start());
        freeink_io::back_up_daily(&library).unwrap();
        for (damage, text) in [("", "was lost"), ("damaged", "damaged file was kept")] {
            std::fs::write(&library, damage).unwrap();
            let toast = start().toast.unwrap();
            assert!(toast.message.contains(text), "{}", toast.message);
            assert_eq!(toast.reveal_path.is_some(), !damage.is_empty());
        }
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_backup_problem_is_told_once_until_it_is_solved() {
        let dir =
            std::env::temp_dir().join(format!("freeink-app-backup-{}", super::super::new_id()));
        let drive = dir.join("drive");
        std::fs::create_dir_all(&drive).unwrap();
        let store = freeink_io::NotebookStore::open_path(dir.join("freeink.db"));
        let mut app = FreeInkApp::with_store(store, Vec::new());
        let ctx = egui::Context::default();
        let back_up = |app: &mut FreeInkApp| {
            app.toast = None;
            app.backup.next = Instant::now();
            app.back_up_daily(&ctx);
            while app.backup.working.is_some() {
                app.back_up_daily(&ctx);
            }
            let report = app.backup.report.as_ref().unwrap();
            (report.folders.len(), app.toast.is_some())
        };
        assert_eq!(back_up(&mut app), (1, false));
        app.set_second_folder(Some(drive.clone()));
        assert_eq!(back_up(&mut app), (2, false));
        assert!(app.backup.report.as_ref().unwrap().folders[1]
            .newest
            .is_some());
        std::fs::remove_dir_all(&drive).unwrap();
        assert_eq!(back_up(&mut app), (2, true));
        assert_eq!(back_up(&mut app), (2, false), "once");
        app.set_second_folder(None);
        assert_eq!(back_up(&mut app), (1, false));
        drop(app);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
