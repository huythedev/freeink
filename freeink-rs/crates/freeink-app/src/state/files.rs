//! Open files, and save notes as `.freeink` files.

use freeink_core::{Item, Note, Page, ValidatedBackup};
use freeink_io::{
    import_docx_file, import_image_file, import_pdf_file, load_backup, load_freeink_file,
    save_library_backup, save_note_file,
};
use std::path::Path;
use std::sync::Arc;

use super::{doc_stem, new_id, now_ms, FreeInkApp, LinkedFile, OLD_LIBRARY};

impl FreeInkApp {
    pub fn smart_save(&mut self) {
        self.commit_text_edit();
        self.persist_current_note();
        if let Some(id) = self.current_note().id.clone() {
            if let Some(path) = self.linked_files.get(&id).map(|l| l.path.clone()) {
                let note = self.current_note().clone();
                match save_note_file(&path, &note) {
                    Ok(()) => {
                        if let Some(link) = self.linked_files.get_mut(&id) {
                            link.dirty = false;
                        }
                        self.persist_current_note();
                        let name = path
                            .file_name()
                            .and_then(|s| s.to_str())
                            .unwrap_or("file.freeink");
                        self.show_toast(self.tf("Saved to {file}", "file", name), Some(path), None);
                    }
                    Err(e) => self.show_toast(format!("Save failed: {e}"), None, None),
                }
                return;
            }
        }
        if let Some(e) = &self.save_error {
            let message = format!("{}: {e}", self.t("Save failed"));
            self.show_toast(message, None, None);
            return;
        }
        self.show_toast(
            self.tf(
                "Saved in FreeInk · {mod}+Shift+S to save as .freeink",
                "mod",
                crate::ui::topbar::MOD,
            ),
            None,
            None,
        );
    }

    pub fn save_as_freeink(&mut self, link: bool) {
        self.commit_text_edit();
        let default_name = format!("{}.freeink", doc_stem(&self.current_note().title));
        let Some(path) = rfd::FileDialog::new()
            .set_file_name(&default_name)
            .add_filter(self.t("FreeInk Notebook"), &["freeink"])
            .save_file()
        else {
            return;
        };
        let note = self.current_note().clone();
        match save_note_file(&path, &note) {
            Ok(()) => {
                if link {
                    if let Some(id) = note.id.clone() {
                        self.linked_files.insert(
                            id,
                            LinkedFile {
                                path: path.clone(),
                                dirty: false,
                            },
                        );
                    }
                }
                self.persist_current_note();
                let name = path
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or("file.freeink");
                self.show_toast(self.tf("Saved \"{file}\"", "file", name), Some(path), None);
            }
            Err(e) => self.show_toast(format!("Save failed: {e}"), None, None),
        }
    }

    pub fn backup_all_notes(&mut self) {
        self.commit_text_edit();
        let default_name = format!("FreeInk-Backup-{}.freeink", now_ms() / 1000);
        let Some(path) = rfd::FileDialog::new()
            .set_file_name(&default_name)
            .add_filter(self.t("FreeInk Backup"), &["freeink"])
            .save_file()
        else {
            return;
        };
        // One damaged note must not stop the others from being backed up.
        let notes: Vec<Note> = (0..self.notes.len())
            .filter_map(|i| self.complete_note(i).ok())
            .collect();
        let damaged = self.notes.len() - notes.len();
        match save_library_backup(&path, &notes) {
            Ok(()) => {
                let mut message = self.tf("Backed up {count} notes", "count", notes.len());
                if damaged > 0 {
                    let left_out = "{count} damaged notes were left out";
                    message = format!("{message} · {}", self.tf(left_out, "count", damaged));
                }
                self.show_toast(message, Some(path), None);
            }
            Err(e) => self.show_toast(format!("Backup failed: {e}"), None, None),
        }
    }

    pub fn open_file_dialog(&mut self) {
        let Some(path) = rfd::FileDialog::new()
            .add_filter(
                self.t("FreeInk / PDF / DOCX / Image"),
                &[
                    "freeink", "json", "db", "pdf", "docx", "png", "jpg", "jpeg", "webp", "gif",
                ],
            )
            .pick_file()
        else {
            return;
        };
        self.import_path(&path);
    }

    pub fn import_path(&mut self, path: &Path) {
        self.commit_text_edit();
        if path.join(OLD_LIBRARY).is_file() {
            self.import_old_notes(path);
            return;
        }
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        match ext.as_str() {
            "freeink" | "json" | "db" => {
                if let Some((idx, _)) = self.notes.iter().enumerate().find(|(_, n)| {
                    n.id.as_deref()
                        .and_then(|id| self.linked_files.get(id))
                        .is_some_and(|l| l.path == path)
                }) {
                    if !self.switch_note(idx) {
                        return;
                    }
                    self.reload_linked(path);
                    let title = self.notes[idx].title.clone();
                    self.show_toast(
                        self.tf("Switched to open note \"{title}\"", "title", title),
                        None,
                        None,
                    );
                    return;
                }
                // The app makes copies of its library by itself.
                let loaded = if ext == "db" {
                    load_backup(path).map(ValidatedBackup::LibraryBackup)
                } else {
                    load_freeink_file(path)
                };
                match loaded {
                    Ok(ValidatedBackup::Note(mut note)) => {
                        let id = new_id();
                        note.id = Some(id.clone());
                        note.created = now_ms();
                        note.modified = now_ms();
                        if ext == "freeink" {
                            self.linked_files.insert(
                                id,
                                LinkedFile {
                                    path: path.to_path_buf(),
                                    dirty: false,
                                },
                            );
                        }
                        self.add_note(note);
                        self.show_toast(self.t("Editable note imported"), None, None);
                    }
                    Ok(ValidatedBackup::LibraryBackup(restored)) => {
                        let count = restored.len();
                        self.finish_edits();
                        for mut n in restored.into_iter().rev() {
                            n.id = Some(new_id());
                            n.created = now_ms();
                            n.modified = now_ms();
                            self.unsaved.extend(n.id.clone());
                            self.notes.insert(0, n);
                        }
                        self.save_pending();
                        self.activate_note(0);
                        self.show_toast(
                            self.tf("Restored {count} notes from backup", "count", count),
                            None,
                            None,
                        );
                    }
                    Err(e) => self.show_toast(e.to_string(), None, None),
                }
            }
            "pdf" => match import_pdf_file(path) {
                Ok(mut note) => {
                    note.created = now_ms();
                    note.modified = now_ms();
                    self.add_note(note);
                    self.show_toast(
                        self.t("PDF opened, the original file stays as it is"),
                        None,
                        None,
                    );
                }
                Err(e) => self.show_toast(e.to_string(), None, None),
            },
            "docx" => match import_docx_file(path, self.resources.text.get_mut()) {
                Ok(note) => {
                    self.add_note(note);
                    self.show_toast("DOCX imported", None, None);
                }
                Err(e) => self.show_toast(e.to_string(), None, None),
            },
            "png" | "jpg" | "jpeg" | "webp" | "gif" => match import_image_file(path) {
                Ok(img) => self.insert_image(img),
                Err(e) => self.show_toast(e.to_string(), None, None),
            },
            _ => self.show_toast(
                "Supported: .freeink, .pdf, .docx, PNG, JPG, WebP, GIF",
                None,
                None,
            ),
        }
    }

    /// Another PC may have changed the file of the open note since. Unsaved changes here win.
    fn reload_linked(&mut self, path: &Path) {
        if self.current_link().is_none_or(|l| l.dirty) {
            return;
        }
        let Ok(ValidatedBackup::Note(file)) = load_freeink_file(path) else {
            return;
        };
        // Ids are made up while loading.
        let content = |pages: &[Page]| -> Vec<Page> {
            let bare = |it: &Arc<Item>| {
                let mut it = Item::clone(it);
                it.set_id(None);
                Arc::new(it)
            };
            let pages = pages.iter().map(|p| Page {
                id: None,
                items: p.items.iter().map(bare).collect(),
                ..p.clone()
            });
            pages.collect()
        };
        let note = self.current_note();
        if note.title == file.title && content(&note.pages) == content(&file.pages) {
            return;
        }
        self.push_history();
        let note = self.current_note_mut();
        (note.title, note.pages) = (file.title, file.pages);
        note.modified = now_ms();
        self.current_page_idx = self
            .current_page_idx
            .min(self.current_note().pages.len() - 1);
        self.selection.clear();
        self.rebuild_all_pages();
        self.persist_current_note();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::tests::{app, has_text, typing};
    use freeink_io::IoError;

    #[test]
    fn linked_file_changes_are_remembered_after_restart() {
        let mut app = app();
        let id = app.current_note().id.clone().unwrap();
        let path = std::env::temp_dir().join(format!("{id}.freeink"));
        let link = LinkedFile {
            path: path.clone(),
            dirty: false,
        };
        app.linked_files.insert(id, link);
        app.persist_current_note();
        let restart =
            |app: FreeInkApp| FreeInkApp::with_store(app.store.map_err(IoError::Invalid), vec![]);

        let mut app = restart(app);
        assert!(!app.current_link().unwrap().dirty);
        app.mark_changed();
        app.save_pending();
        let mut app = restart(app);
        assert!(app.current_link().unwrap().dirty);
        app.smart_save();
        let mut app = restart(app);
        assert!(!app.current_link().unwrap().dirty);

        // Another PC changed the file: opening it again shows that, but keeps edits made here.
        let mut other = app.current_note().clone();
        app.import_path(&path);
        assert!(!app.history.can_undo(), "nothing new in the file");
        other.title = "elsewhere".into();
        other.pages[0].items.clear();
        save_note_file(&path, &other).unwrap();
        app.mark_changed();
        app.import_path(&path);
        assert_ne!(app.current_note().title, "elsewhere");
        let id = app.current_note().id.clone().unwrap();
        app.linked_files.get_mut(&id).unwrap().dirty = false;
        app.import_path(&path);
        assert_eq!(app.current_note().title, "elsewhere");
        assert!(app.current_page().items.is_empty() && !app.current_link().unwrap().dirty);
        app.undo();
        assert!(!app.current_page().items.is_empty());
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn imported_text_is_edited_in_place() {
        let path = std::env::temp_dir().join(format!("freeink-app-{}.freeink", new_id()));
        save_note_file(&path, &Note::welcome("w".into(), 1)).unwrap();
        let mut app = app();
        app.import_path(&path);
        let _ = std::fs::remove_file(&path);

        let count = app.current_page().items.len();
        let id = app.current_page().items[0].id().map(String::from);
        assert!(id.is_some());
        app.text_edit = typing(id, "edited");
        app.commit_text_edit();
        assert_eq!(app.current_page().items.len(), count);
        assert!(has_text(app.current_note(), "edited"));
    }
}
