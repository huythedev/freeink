//! The first start of the app from the Microsoft Store takes a copy of the notes that an installed
//! FreeInk has on this computer. `store.rs` in `freeink-io` does the work and says why.

use freeink_core::{tr, tr_message};
use freeink_io::{FirstNotes, NotebookStore};
use rfd::{MessageButtons, MessageDialog, MessageDialogResult};
use std::time::{Duration, Instant};

use super::settings::system_language;
use super::FreeInkApp;

/// How many notes were copied, or `None` if the user does not want to start now. There is no
/// window yet, so questions are message boxes.
pub fn copy_first_notes() -> Option<usize> {
    let (Some(from), Ok(to)) = (
        NotebookStore::installed_path(),
        NotebookStore::default_path(),
    ) else {
        return Some(0);
    };
    let lang = system_language();
    loop {
        let (text, start_without) = match freeink_io::copy_first_notes(&from, &to) {
            Ok(FirstNotes::Nothing) => return Some(0),
            Ok(FirstNotes::Copied(count)) => return Some(count),
            Ok(FirstNotes::InUse) => (
                tr(lang, "The other FreeInk on this computer is open. Close it, then press OK to copy your notes to this one."),
                false,
            ),
            Err(e) => (
                format!(
                    "{}\n\n{}",
                    tr(lang, "The notes of the other FreeInk on this computer could not be copied. They are still there. Start without them?"),
                    tr_message(lang, &e.to_string())
                ),
                true,
            ),
        };
        let answer = MessageDialog::new()
            .set_title("FreeInk")
            .set_buttons(MessageButtons::OkCancel)
            .set_description(text)
            .show();
        if answer != MessageDialogResult::Ok {
            return None;
        }
        if start_without {
            return Some(0);
        }
    }
}

impl FreeInkApp {
    pub fn tell_first_notes(&mut self, count: usize) {
        let text = "{count} notes copied from the other FreeInk on this computer. What you write from now on is only here.";
        self.show_toast(self.tf(text, "count", count), None, None);
        if let Some(toast) = &mut self.toast {
            toast.expires_at = Instant::now() + Duration::from_secs(20);
        }
    }
}
