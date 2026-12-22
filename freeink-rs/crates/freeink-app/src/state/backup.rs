//! The copies of all notes that the app makes by itself.

use eframe::egui;
use freeink_io::backups;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use super::FreeInkApp;

/// The day in a name such as `freeink-2026-12-23.db`.
fn day(copy: &Path) -> String {
    let name = copy.file_stem().unwrap_or_default().to_string_lossy();
    name.trim_start_matches("freeink-").into()
}

impl FreeInkApp {
    /// Copy the notes once a day, also when the app stays open for weeks.
    pub fn back_up_daily(&mut self, ctx: &egui::Context) {
        let wait = self.next_backup.saturating_duration_since(Instant::now());
        if !wait.is_zero() {
            ctx.request_repaint_after(wait);
            return;
        }
        self.next_backup = Instant::now() + Duration::from_secs(60 * 60);
        if let Some(library) = self.store.as_ref().ok().and_then(|st| st.path()) {
            // If it fails, the menu shows the day of an older copy, and the next hour tries again.
            std::thread::spawn(move || freeink_io::back_up_daily(&library));
        }
    }

    pub fn newest_backup(&self) -> Option<(PathBuf, String)> {
        let library = self.store.as_ref().ok()?.path()?;
        let copy = backups(&library).into_iter().next()?;
        let day = day(&copy);
        Some((copy, day))
    }

    pub(super) fn tell_replaced(&mut self, copy: &Path, damaged: PathBuf) {
        let text = "Your notes were damaged, so FreeInk opened its backup of {day}. The damaged file was kept.";
        self.show_toast(self.tf(text, "day", day(copy)), Some(damaged), None);
    }
}
