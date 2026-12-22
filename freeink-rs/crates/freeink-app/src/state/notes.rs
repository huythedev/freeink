//! The notes in the library: open, add, delete, undo and save them.

use eframe::egui::{self, Vec2};
use freeink_core::{HistorySnapshot, Note, Page, PageSnapshot, PageTemplate};
use std::time::{Duration, Instant};

use super::{new_id, now_ms, FreeInkApp};

impl FreeInkApp {
    pub fn snapshot(&self) -> HistorySnapshot {
        let n = self.current_note();
        HistorySnapshot {
            pages: n
                .pages
                .iter()
                .map(|p| PageSnapshot {
                    template: p.template,
                    items: p.items.clone(),
                    pdf: p.pdf.clone(),
                })
                .collect(),
        }
    }

    pub fn push_history(&mut self) {
        let snap = self.snapshot();
        self.history.push(snap);
    }

    pub fn undo(&mut self) {
        self.commit_text_edit();
        let cur = self.snapshot();
        if let Some(prev) = self.history.undo(cur) {
            self.restore_snapshot(prev);
        }
    }

    pub fn redo(&mut self) {
        self.commit_text_edit();
        let cur = self.snapshot();
        if let Some(next) = self.history.redo(cur) {
            self.restore_snapshot(next);
        }
    }

    fn restore_snapshot(&mut self, snap: HistorySnapshot) {
        let n = self.current_note_mut();
        n.pages = snap
            .pages
            .into_iter()
            .map(|p| Page {
                id: None,
                template: p.template,
                items: p.items,
                pdf: p.pdf,
            })
            .collect();
        if self.current_page_idx >= self.current_note().pages.len() {
            self.current_page_idx = self.current_note().pages.len().saturating_sub(1);
        }
        self.selection.clear();
        self.mark_changed();
        self.rebuild_all_pages();
    }

    /// Record an edit. `autosave` writes it 1 s after the last one, or 10 s after the first.
    pub fn touch_note(&mut self, id: &str) {
        if let Some(n) = self.notes.iter_mut().find(|n| n.id.as_deref() == Some(id)) {
            n.modified = now_ms();
        }
        if let Some(link) = self.linked_files.get_mut(id) {
            link.dirty = true;
        }
        self.unsaved.insert(id.to_string());
        let now = Instant::now();
        let since = *self.unsaved_since.get_or_insert(now);
        self.save_due = Some((now + Duration::from_secs(1)).min(since + Duration::from_secs(10)));
    }

    /// Write recent edits once the user pauses, so saving never interrupts writing.
    pub fn autosave(&mut self, ctx: &egui::Context) {
        let Some(due) = self.save_due.filter(|_| self.drawing.is_none()) else {
            return;
        };
        let wait = due.saturating_duration_since(Instant::now());
        if wait.is_zero() || !ctx.input(|i| i.focused) {
            self.save_pending();
        } else {
            ctx.request_repaint_after(wait);
        }
    }

    pub fn touch_current(&mut self) {
        if let Some(id) = self.current_note().id.clone() {
            self.touch_note(&id);
        }
    }

    pub fn mark_changed(&mut self) {
        self.touch_current();
    }

    pub fn persist_current_note(&mut self) {
        self.unsaved.extend(self.current_note().id.clone());
        self.save_pending();
    }

    /// Write every unsaved note, including ones whose earlier save failed.
    pub fn save_pending(&mut self) {
        let links = self.linked_files.iter();
        let changed: Vec<_> = links.filter(|(_, l)| l.dirty).map(|(id, _)| id).collect();
        if let (Ok(st), Ok(json)) = (&self.store, serde_json::to_string(&changed)) {
            let _ = st.set_meta("changed_links", &json);
        }
        let mut error = None;
        for note in &self.notes {
            let Some(id) = note.id.as_deref().filter(|id| self.unsaved.contains(*id)) else {
                continue;
            };
            let link = self.linked_files.get(id).map(|l| l.path.as_path());
            let result = match &self.store {
                Ok(st) => st.save_note(note, link).map_err(|e| e.to_string()),
                Err(e) => Err(e.clone()),
            };
            match result {
                Ok(()) => {
                    self.unsaved.remove(id);
                }
                Err(e) => error = Some(e),
            }
        }
        self.unsaved_since = None;
        // A failed save is tried again, but not on every frame.
        self.save_due = error
            .as_ref()
            .map(|_| Instant::now() + Duration::from_secs(5));
        self.save_error = error;
    }

    /// Finish typing and save while the current indices still point at the edited note.
    /// Call before adding, removing or switching notes.
    pub(super) fn finish_edits(&mut self) {
        if self.drawing.is_some() {
            self.discard_gesture(); // or its ink would land in the next note
        }
        self.commit_text_edit();
        self.save_pending();
    }

    /// Insert a note at the top, open it and save it.
    pub fn add_note(&mut self, note: Note) {
        self.finish_edits();
        self.notes.insert(0, note);
        self.activate_note(0);
        self.persist_current_note();
    }

    pub fn switch_note(&mut self, idx: usize) {
        if idx >= self.notes.len() {
            return;
        }
        self.finish_edits();
        self.activate_note(idx);
    }

    /// Keep PDFs in memory for the open note, and for notes that are not saved yet.
    pub(super) fn load_current_pdfs(&mut self) {
        let Ok(st) = &self.store else {
            return;
        };
        for (i, note) in self.notes.iter_mut().enumerate() {
            let saved = note.id.as_ref().is_none_or(|id| !self.unsaved.contains(id));
            if i != self.current_note_idx && saved {
                note.set_pdf_files(&Default::default());
            }
        }
        let note = &mut self.notes[self.current_note_idx];
        if let Err(e) = st.load_pdfs(note) {
            self.show_toast(e.to_string(), None, None);
        }
    }

    /// A copy of a note with its PDFs, which are not in memory while it is closed.
    pub fn complete_note(&self, idx: usize) -> Note {
        let mut note = self.notes[idx].clone();
        if let Ok(st) = &self.store {
            // Saving a note without its PDF is refused later, so nothing is lost silently.
            let _ = st.load_pdfs(&mut note);
        }
        note
    }

    pub(super) fn activate_note(&mut self, idx: usize) {
        self.current_note_idx = idx;
        self.current_page_idx = 0;
        self.history.clear();
        self.selection.clear();
        self.resources.images.clear();
        self.resources.pdfs.clear();
        self.pan = Vec2::ZERO;
        self.load_current_pdfs();
        if let (Ok(st), Some(id)) = (&self.store, &self.notes[idx].id) {
            let _ = st.set_meta("current_note_id", id);
        }
        self.rebuild_all_pages();
    }

    pub fn create_note(&mut self, title: String, template: PageTemplate) {
        let note = Note::new(
            new_id(),
            if title.trim().is_empty() {
                "Untitled note".into()
            } else {
                title
            },
            template,
            now_ms(),
        );
        self.add_note(note);
        self.show_toast(self.t("New note created"), None, None);
    }

    pub fn delete_note(&mut self, idx: usize) {
        if idx >= self.notes.len() {
            return;
        }
        self.finish_edits();
        if let (Ok(st), Some(id)) = (&self.store, &self.notes[idx].id) {
            if let Err(e) = st.delete_note(id) {
                self.show_toast(e.to_string(), None, None);
                return; // or it would come back at the next start
            }
        }
        if let Some(id) = self.notes.remove(idx).id {
            self.linked_files.remove(&id);
            self.unsaved.remove(&id);
        }
        if idx != self.current_note_idx {
            // Another note stays open where it was.
            self.current_note_idx -= usize::from(idx < self.current_note_idx);
            self.show_toast(self.t("Note deleted"), None, None);
            return;
        }
        if self.notes.is_empty() {
            self.notes.push(Note::new(
                new_id(),
                "Untitled note",
                PageTemplate::Ruled,
                now_ms(),
            ));
        }
        self.activate_note(0);
        self.persist_current_note();
        self.show_toast(self.t("Note deleted"), None, None);
    }

    /// Save before the window closes. If that fails, ask before anything is lost.
    pub fn may_close(&mut self) -> bool {
        self.commit_text_edit();
        self.save_pending();
        if self.save_error.is_none() {
            return true;
        }
        let answer = rfd::MessageDialog::new()
            .set_level(rfd::MessageLevel::Warning)
            .set_title("FreeInk")
            .set_description(
                self.t("Your latest changes could not be saved. Close anyway and lose them?"),
            )
            .set_buttons(rfd::MessageButtons::YesNo)
            .show();
        answer == rfd::MessageDialogResult::Yes
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::tests::{app, has_text, typing};
    use freeink_input::InputSource;
    use freeink_io::IoError;
    use std::sync::Arc;

    #[test]
    fn edits_are_saved_after_a_pause_and_undo_shares_items() {
        let ctx = egui::Context::default();
        let _ = ctx.run(Default::default(), |_| {}); // starts out unfocused
        let mut app = app();
        let text = |app: &FreeInkApp| {
            let (note, _) = &app.store.as_ref().unwrap().load_all().unwrap().notes[0];
            has_text(note, "new")
        };
        let before = app.current_page().items.clone();
        app.text_edit = typing(None, "new");
        app.commit_text_edit();
        app.autosave(&ctx);
        assert!(!text(&app) && !app.unsaved.is_empty(), "not while editing");

        app.drawing = Some(InputSource::Pen);
        app.save_due = Some(Instant::now());
        app.autosave(&ctx);
        assert!(!text(&app), "never while the pen is down");
        app.drawing = None;
        app.autosave(&ctx);
        assert!(text(&app) && app.unsaved.is_empty() && app.save_due.is_none());

        // Writing without a pause still saves within 10 s of the first change.
        app.mark_changed();
        app.unsaved_since = Instant::now().checked_sub(Duration::from_secs(10));
        app.mark_changed();
        assert!(app.save_due.unwrap() <= Instant::now());

        app.undo();
        let after = &app.current_page().items;
        assert!(before.iter().zip(after).all(|(a, b)| Arc::ptr_eq(a, b)));
    }

    #[test]
    fn unusable_database_is_never_reported_as_saved() {
        let mut app = FreeInkApp::with_store(Err(IoError::Invalid("locked".into())), Vec::new());
        assert!(app.save_error.is_some() && app.toast.is_some());
        app.mark_changed();
        assert!(app.save_error.is_some() && !app.unsaved.is_empty());
    }

    #[test]
    fn earlier_failed_note_is_retried() {
        let mut app = app();
        let store = std::mem::replace(&mut app.store, Err("disk full".into()));
        app.mark_changed();
        let first = app.current_note().id.clone().unwrap();
        app.create_note("second".into(), PageTemplate::Blank);
        assert!(app.save_error.is_some());
        app.store = store;
        app.mark_changed();
        app.save_pending();
        assert!(app.save_error.is_none() && app.unsaved.is_empty());
        let saved = app.store.as_ref().unwrap().load_all().unwrap().notes;
        assert!(saved.iter().any(|(n, _)| n.id.as_ref() == Some(&first)));
        assert_eq!(saved.len(), 2);
    }

    #[test]
    fn typed_text_stays_in_its_note() {
        let mut app = app();
        app.text_edit = typing(None, "from create");
        app.create_note("second".into(), PageTemplate::Blank);
        assert!(!has_text(&app.notes[0], "from create"));
        assert!(has_text(&app.notes[1], "from create"));

        // Deleting another note shifts indices; the text must still land in "second".
        app.text_edit = typing(None, "from delete");
        app.delete_note(1);
        assert!(has_text(&app.notes[0], "from delete"));

        app.text_edit = typing(None, "from switch");
        app.add_note(Note::new(new_id(), "third", PageTemplate::Blank, 1));
        assert!(has_text(&app.notes[1], "from switch"));
        let saved = app.store.as_ref().unwrap().load_all().unwrap().notes;
        assert!(saved.iter().any(|(n, _)| has_text(n, "from switch")));
    }

    #[test]
    fn undo_keeps_a_new_title_and_looking_at_text_changes_nothing() {
        let mut app = app();
        app.text_edit = typing(None, "words");
        app.commit_text_edit();
        app.current_note_mut().title = "renamed".into();
        app.undo();
        assert_eq!(app.current_note().title, "renamed");
        assert!(!has_text(app.current_note(), "words"));

        app.redo();
        app.save_pending();
        let id = app.current_page().items.last().unwrap().id();
        let id = id.map(String::from);
        app.text_edit = typing(id, "words");
        app.commit_text_edit();
        assert!(app.unsaved.is_empty());
    }

    #[test]
    fn deleting_another_note_keeps_the_open_one() {
        let mut app = app();
        for title in ["c", "b", "a"] {
            app.create_note(title.into(), PageTemplate::Blank);
        }
        app.switch_note(1);
        app.delete_note(0);
        assert_eq!(app.current_note().title, "b");
        app.delete_note(1);
        assert_eq!(app.current_note().title, "b");
        app.delete_note(0);
        assert_eq!(app.notes.len(), 1);
        let saved = app.store.as_ref().unwrap().load_all().unwrap().notes;
        assert_eq!(saved.len(), 1);
    }
}
