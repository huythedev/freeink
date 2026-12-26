//! FreeInk Cloud, as far as the open window is concerned: when to look for changes, and what they
//! do to the notes in memory. `cloud.rs` does the work.

use eframe::egui;
use freeink_core::{Language, Note, WordFile};
use freeink_sync::client::Report;
use freeink_sync::wire::{self, Problem};
use freeink_sync::Error;
use std::sync::mpsc::{Receiver, TryRecvError};
use std::sync::Arc;
use std::time::{Duration, Instant};

use super::FreeInkApp;
use crate::cloud::{self, Account, Changed, Entry, Job, News, Question, Working, Written};

/// So long an open Word file waits: the whole file is sent after every change.
const WORD_WAIT: Duration = Duration::from_secs(60 * 60);

pub struct Cloud {
    /// `None` while the cloud is off.
    pub account: Option<Account>,
    pub dialog_open: bool,
    pub entry: Entry,
    /// Why the last thing in the dialog did not work.
    pub error: Option<String>,
    /// The recovery code of a new account, until it is written down.
    pub code: Option<String>,
    /// The space and the devices, once the server told them.
    pub details: Option<wire::Account>,
    asking: Option<Receiver<Answer>>,

    working: Option<Working>,
    /// The thread wants to write into the open note, and somebody is writing there now.
    question: Option<Question>,
    /// The closed note that the thread writes now.
    writing: Option<(String, Receiver<Written>)>,
    /// Closed notes that are not like those in the list any more.
    old: Vec<String>,

    /// When the first and the last change were saved that are not sent.
    unsent: Option<(Instant, Instant)>,
    /// The open Word file, and since when it has changes that are not sent.
    word: Option<(String, Instant)>,
    /// When somebody last did something in this window.
    used: Instant,
    last_try: Option<Instant>,
    failures: u32,
    /// Everything was the same here and there.
    was_same: bool,
    pub problems: Vec<String>,
}

enum Answer {
    Entered(Result<(Account, Option<String>), Error>),
    Details(Result<wire::Account, Error>),
    Off(Result<(), Error>),
}

impl Cloud {
    pub fn new(account: Option<Account>) -> Self {
        Self {
            account,
            dialog_open: false,
            entry: Entry::default(),
            error: None,
            code: None,
            details: None,
            asking: None,
            working: None,
            question: None,
            writing: None,
            old: Vec::new(),
            unsent: None,
            word: None,
            used: Instant::now(),
            last_try: None,
            failures: 0,
            was_same: false,
            problems: Vec::new(),
        }
    }

    pub fn is_on(&self) -> bool {
        self.account.as_ref().is_some_and(|a| a.token.is_some())
    }

    pub fn is_working(&self) -> bool {
        self.working.is_some()
    }

    pub fn is_asking(&self) -> bool {
        self.asking.is_some()
    }

    pub fn has_unsent(&self) -> bool {
        self.is_on() && (self.unsent.is_some() || self.word.is_some())
    }

    /// Whether everything that is here is in the cloud, too.
    pub fn is_up_to_date(&self) -> bool {
        let is_fine = self.was_same && self.problems.is_empty() && !self.has_failed();
        self.is_on() && is_fine && !self.has_unsent()
    }

    pub fn has_failed(&self) -> bool {
        self.failures > 0
    }

    /// The app ends in the middle of something.
    #[cfg(test)]
    pub fn crash(&mut self) {
        self.question = None;
        self.writing = None;
        if let Some(working) = self.working.take() {
            let _ = working.stop().join();
        }
    }

    /// Look again at once.
    pub fn hurry(&mut self) {
        self.last_try = None;
        self.failures = 0;
    }

    /// A note was saved, and `word` is the open one if it is a Word file.
    pub(super) fn saved(&mut self, word: Option<String>) {
        if !self.is_on() {
            return;
        }
        let now = Instant::now();
        self.unsent = Some((self.unsent.map_or(now, |(first, _)| first), now));
        if let Some(id) = word {
            if self.word.as_ref().is_none_or(|(old, _)| *old != id) {
                self.word = Some((id, now));
            }
        }
    }

    /// When to send changes from here and to ask for others.
    fn due(&self) -> Instant {
        let seconds = Duration::from_secs;
        let Some(last) = self.last_try else {
            return Instant::now();
        };
        if self.failures > 0 {
            return last + seconds(60 << (self.failures - 1).min(4)).min(seconds(600));
        }
        match self.unsent {
            // After a pause, and in between when somebody writes for a long time.
            Some((first, last)) => (last + seconds(30)).min(first + seconds(120)),
            None if self.used.elapsed() < seconds(300) => last + seconds(60),
            None => last + seconds(600),
        }
    }
}

impl FreeInkApp {
    pub fn poll_cloud(&mut self, ctx: &egui::Context) {
        self.take_cloud_answer();
        self.take_cloud_news();
        // A new version must not change the library before it was seen to work.
        if !self.cloud.is_on() || self.starting.is_some() {
            return;
        }
        if ctx.input(|i| i.focused && !i.events.is_empty()) {
            self.cloud.used = Instant::now();
        }
        if self.cloud.is_working() {
            if self.cloud.question.is_some() {
                ctx.request_repaint_after(Duration::from_secs(1));
            }
            return;
        }
        let wait = self.cloud.due().saturating_duration_since(Instant::now());
        if wait.is_zero() {
            self.start_cloud(false);
        } else {
            ctx.request_repaint_after(wait);
        }
    }

    fn wake(&self) -> cloud::Wake {
        let wake = self.resources.pdfs.wake.clone();
        wake.unwrap_or_else(|| Arc::new(|| {}))
    }

    fn start_cloud(&mut self, closing: bool) {
        let (Some(account), Some(library)) = (self.cloud.account.clone(), self.library_path())
        else {
            return;
        };
        self.cloud.last_try = Some(Instant::now());
        self.cloud.unsent = None;
        let word = self.word.as_ref().and(self.library_note().id.clone());
        let waits = |(id, since): &(String, Instant)| {
            !closing && word.as_ref() == Some(id) && since.elapsed() < WORD_WAIT
        };
        self.cloud.word = self.cloud.word.take().filter(waits);
        let id = |note: &Note| note.id.as_ref()?.parse().ok();
        let is_untouched = |note: &&Note| {
            let welcome = |lang| freeink_core::tr(lang, "Welcome to FreeInk");
            note.created == note.modified
                && [Language::En, Language::Vi]
                    .map(welcome)
                    .contains(&note.title)
        };
        let job = Job {
            library,
            account,
            known: self.notes.iter().filter_map(id).collect(),
            leave_out: (self.notes.iter().filter(is_untouched))
                .filter_map(id)
                .collect(),
            later: (self.cloud.word.iter())
                .filter_map(|(id, _)| id.parse().ok())
                .collect(),
            other_version: self.t("other version"),
        };
        self.cloud.working = Some(job.start(self.wake()));
    }

    /// Sends the last changes before the app ends, if that is quick. Otherwise the next start does.
    pub fn finish_cloud(&mut self) {
        let until = Instant::now() + Duration::from_secs(10);
        while self.cloud.failures == 0 && Instant::now() < until {
            if !self.cloud.is_working() {
                if !self.cloud.has_unsent() {
                    break;
                }
                self.start_cloud(true);
            }
            self.take_cloud_news();
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    fn take_cloud_news(&mut self) {
        let mut look = false;
        loop {
            if let Some((id, written)) = self.cloud.writing.take() {
                match written.try_recv() {
                    Ok(_) => self.cloud.old.push(id),
                    Err(TryRecvError::Disconnected) => {}
                    Err(TryRecvError::Empty) => {
                        self.cloud.writing = Some((id, written));
                        break;
                    }
                }
                look = true;
            }
            if let Some(question) = self.cloud.question.take() {
                if !self.let_write(question) {
                    break;
                }
                look = true;
            }
            let Some(working) = &self.cloud.working else {
                break;
            };
            match working.news.try_recv() {
                Ok(News::MayWrite(question)) => self.cloud.question = Some(question),
                Ok(News::New) => look = true,
                Ok(News::Done(done)) => self.cloud_done(done),
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    self.cloud_done(Err(Error::Library("It stopped".into())));
                }
            }
        }
        if look {
            self.list_changes();
        }
    }

    /// Whether what somebody does now could be lost if the open note changed.
    fn is_in_use(&self) -> bool {
        self.drawing.is_some()
            || self.before_erasing.is_some()
            || self.text_edit.is_some()
            || (self.word.as_ref()).is_some_and(|w| w.dirty || w.ink_due.is_some())
    }

    /// Lets the thread write a note, and takes over what it wrote if the note is open. Returns false
    /// if that has to wait.
    fn let_write(&mut self, question: Question) -> bool {
        let id = &question.note;
        let is_this = |note: &Note| note.id.as_ref() == Some(id);
        let is_open = is_this(self.library_note());
        if is_open && self.is_in_use() {
            self.cloud.question = Some(question);
            return false;
        }
        if self.unsaved.contains(id) {
            self.save_pending();
            if self.unsaved.contains(id) {
                return true; // no answer is a no
            }
        }
        if !is_open {
            // Its last save may have failed, and it stayed in memory.
            let note = self.notes.iter_mut().find(|n| is_this(n));
            if let (Ok(st), Some(note)) = (&self.store, note.filter(|n| !n.pages.is_empty())) {
                st.close_note(note);
            }
            let _ = question.is_open.send(false);
            self.cloud.writing = Some((question.note, question.written));
        } else if question.is_open.send(true).is_ok() {
            // A few milliseconds, and the note must not change until then.
            if let Ok(written) = question.written.recv() {
                self.take_over(written);
            }
        }
        true
    }

    /// Waits until the thread has written the closed note that it has in its hands. Call this before
    /// a note is opened, deleted or copied.
    pub(super) fn finish_writing(&mut self) {
        if let Some((id, written)) = self.cloud.writing.take() {
            if written.recv().is_ok() {
                self.cloud.old.push(id);
                self.renew_closed();
            }
        }
    }

    pub(super) fn is_writing(&self, id: &str) -> bool {
        (self.cloud.writing.as_ref()).is_some_and(|(writing, _)| writing == id)
    }

    /// Reads closed notes again that were changed. All notes stay in their places, and those that
    /// are left in `old` are not in the library any more. Returns false if it cannot be read.
    fn renew_closed(&mut self) -> bool {
        let old = &mut self.cloud.old;
        let list = self.store.as_ref().ok();
        let list = list.and_then(|st| st.list_some(|id| old.iter().any(|old| old == id)).ok());
        let Some(list) = list else {
            return false;
        };
        for (new, _) in list.notes {
            let Some(note) = self.notes.iter_mut().find(|n| n.id == new.id) else {
                continue;
            };
            old.retain(|id| Some(id) != new.id.as_ref());
            note.created = new.created;
            if !new.id.is_some_and(|id| self.unsaved.contains(&id)) {
                note.title = new.title;
                note.modified = new.modified;
            }
            if note.pages.is_empty() {
                note.word = new.word;
                note.closed = new.closed;
            }
        }
        true
    }

    /// Puts new notes into the list, and takes away those that were deleted.
    fn list_changes(&mut self) {
        if !self.renew_closed() {
            return;
        }
        for id in std::mem::take(&mut self.cloud.old) {
            if let Some(idx) = self.notes.iter().position(|n| n.id.as_ref() == Some(&id)) {
                self.forget_note(idx);
            }
        }
        let known = |id: &str| self.notes.iter().any(|n| n.id.as_deref() == Some(id));
        let list = self.store.as_ref().ok();
        let list = list.and_then(|st| st.list_some(|id| !known(id)).ok());
        for (note, _) in list.map(|list| list.notes).unwrap_or_default() {
            let newer = |n: &Note| n.modified > note.modified;
            let at = self.notes.iter().take_while(|n| newer(n)).count();
            self.notes.insert(at, note);
            self.current_note_idx += usize::from(at <= self.current_note_idx);
        }
    }

    /// Another device changed the open note, and the library has that already.
    fn take_over(&mut self, written: Written) {
        let idx = self.current_note_idx;
        let changed = match written {
            Written::All => return self.read_open_note_again(),
            Written::Changed(changed) => changed,
            Written::Deleted => {
                let text = "\"{title}\" was deleted on another device.";
                let text = self.tf(text, "title", &self.notes[idx].title);
                self.forget_note(idx);
                return self.show_toast(text, None, None);
            }
        };
        let before = self.notes[idx].clone();
        if let Some(link) = before
            .id
            .as_ref()
            .and_then(|id| self.linked_files.get_mut(id))
        {
            link.dirty = true;
        }
        let note = &mut self.notes[idx];
        let Some(moved) = put_into(note, changed) else {
            return self.read_open_note_again();
        };
        let loaded = self.store.as_ref().is_ok_and(|st| {
            let loaded = st.load_files(note).is_ok();
            st.now_on_disk(note);
            loaded
        });
        let word = |note: &Note| note.word.as_ref().map(|w| w.file.clone());
        if !loaded || word(&before) != word(note) {
            return self.read_open_note_again();
        }
        if self.word.is_some() {
            return;
        }
        // What is in view stays where it is.
        let after = std::mem::replace(&mut self.notes[idx].pages, before.pages);
        let here = self.current_page_idx.min(moved.len() - 1);
        let top = self.page_top(here);
        let before = std::mem::replace(&mut self.notes[idx].pages, after);
        let pages = &self.notes[idx].pages;
        self.history.carry(&before, pages);
        self.current_page_idx = moved[here].unwrap_or(here).min(pages.len() - 1);
        self.pan.y -= self.page_top(self.current_page_idx) - top;
        let items = &self.current_page().items;
        let here: Vec<_> = items.iter().filter_map(|i| i.id()).collect();
        let selection = self
            .selection
            .iter()
            .filter(|id| here.contains(&id.as_str()));
        self.selection = selection.cloned().collect();
        self.rebuild_all_pages();
    }

    fn read_open_note_again(&mut self) {
        let (idx, page, pan) = (self.current_note_idx, self.current_page_idx, self.pan);
        let note = &mut self.notes[idx];
        let id = note.id.clone();
        // Before it is read: a full note takes hundreds of MB.
        self.history.clear();
        if let Ok(st) = &self.store {
            st.close_note(note);
        }
        self.activate_note(idx);
        if self.library_note().id == id {
            self.current_page_idx = page.min(self.current_note().pages.len() - 1);
            self.pan = pan;
        }
    }

    fn cloud_done(&mut self, done: Result<Report, Error>) {
        self.cloud.working = None;
        let before = std::mem::take(&mut self.cloud.problems);
        let mut news = Vec::new();
        match done {
            Ok(report) => {
                self.cloud.failures = 0;
                self.cloud.was_same = true;
                for id in report.conflicts {
                    let id = id.to_string();
                    let note = self.notes.iter().find(|n| n.id.as_ref() == Some(&id));
                    let text = "Two devices changed the same place in \"{title}\". What you wrote is still there, but please check how it looks.";
                    news.extend(note.map(|note| self.tf(text, "title", &note.title)));
                }
                for (notes, text) in [
                    (
                        report.too_new,
                        "{count} notes need a newer FreeInk. Update it to see their changes.",
                    ),
                    (
                        report.damaged,
                        "{count} notes are damaged in the cloud. Here they stay as they are.",
                    ),
                ] {
                    if !notes.is_empty() {
                        let text = self.tf(text, "count", notes.len());
                        self.cloud.problems.push(text);
                    }
                }
                let problem = report.problem.map(|e| self.cloud_error(&e));
                self.cloud.problems.extend(problem);
            }
            Err(Error::Offline(_)) => self.cloud.failures += 1,
            Err(error) => {
                self.cloud.failures += 1;
                let text = if matches!(error, Error::Refused(Problem::SignIn, ..)) {
                    let library = self.library_path();
                    if let Some(account) = &mut self.cloud.account {
                        account.token = None;
                        let _ = library.map(|library| account.save(&library));
                    }
                    self.t("Sign in to FreeInk Cloud again. Your notes are safe on this computer.")
                } else {
                    self.cloud_error(&error)
                };
                self.cloud.problems.push(text);
            }
        }
        // The same problem is told once.
        let problems = self.cloud.problems.iter();
        news.extend(problems.filter(|p| !before.contains(p)).cloned());
        if !news.is_empty() {
            self.show_toast(news.join(" "), None, None);
        }
    }

    /// What to tell about a problem with the cloud.
    fn cloud_error(&self, error: &Error) -> String {
        let text = match error {
            Error::Offline(_) => {
                "The server cannot be reached. Check the address and the internet connection."
            }
            Error::Refused(Problem::QuotaExceeded, ..) => {
                "Your space in the cloud is full. New changes stay on this computer."
            }
            Error::Refused(Problem::UpdateRequired, ..) => {
                "This FreeInk and the server do not fit together. Update both."
            }
            Error::Refused(_, message, _) => message,
            Error::Damaged("the recovery code") => "The password or the code is wrong",
            Error::Library(message) => return format!("FreeInk Cloud: {}", self.t(message)),
            error => return format!("FreeInk Cloud: {error}"),
        };
        self.t(text)
    }

    fn ask_cloud(&mut self, work: impl FnOnce() -> Answer + Send + 'static) {
        let (done, asking) = std::sync::mpsc::channel();
        self.cloud.asking = Some(asking);
        self.cloud.error = None;
        let wake = self.wake();
        std::thread::spawn(move || {
            let _ = done.send(work());
            wake();
        });
    }

    fn take_cloud_answer(&mut self) {
        let answer = match self.cloud.asking.as_ref().map(|a| a.try_recv()) {
            None | Some(Err(TryRecvError::Empty)) => return,
            Some(Ok(answer)) => answer,
            Some(Err(TryRecvError::Disconnected)) => {
                Answer::Off(Err(Error::Library("It stopped".into())))
            }
        };
        self.cloud.asking = None;
        let error = match answer {
            Answer::Entered(Ok((account, code))) => {
                let entry = Entry::default();
                self.cloud = Cloud {
                    dialog_open: self.cloud.dialog_open,
                    entry,
                    code,
                    ..Cloud::new(Some(account))
                };
                self.ask_details();
                return;
            }
            Answer::Details(Ok(details)) => return self.cloud.details = Some(details),
            Answer::Off(Ok(())) => return,
            Answer::Entered(Err(e)) | Answer::Details(Err(e)) | Answer::Off(Err(e)) => e,
        };
        self.cloud.error = Some(self.cloud_error(&error));
    }

    pub fn open_cloud_dialog(&mut self) {
        self.cloud.dialog_open = true;
        if self.cloud.is_on() {
            self.ask_details();
        } else if let Some(account) = &self.cloud.account {
            // The session ended.
            self.cloud.entry.server = account.server.clone();
            self.cloud.entry.user = account.user.clone();
        }
    }

    pub fn enter_cloud(&mut self) {
        let Some(library) = self.library_path() else {
            return;
        };
        let entry = self.cloud.entry.clone();
        self.ask_cloud(move || Answer::Entered(cloud::enter(&entry, &library)));
    }

    pub fn ask_details(&mut self) {
        if let Some(account) = self.cloud.account.clone() {
            self.ask_cloud(move || Answer::Details(cloud::ask(&account)));
        }
    }

    pub fn sign_out_device(&mut self, session: i64) {
        if let Some(account) = self.cloud.account.clone() {
            self.ask_cloud(move || Answer::Details(cloud::sign_out(&account, session)));
        }
    }

    pub fn turn_cloud_off(&mut self) {
        let (Some(account), Some(library)) = (self.cloud.account.take(), self.library_path())
        else {
            return;
        };
        self.cloud.question = None;
        self.finish_writing();
        self.list_changes();
        let thread = self.cloud.working.take().map(Working::stop);
        self.cloud = Cloud {
            dialog_open: self.cloud.dialog_open,
            ..Cloud::new(None)
        };
        self.ask_cloud(move || {
            if let Some(thread) = thread {
                let _ = thread.join();
            }
            Answer::Off(cloud::turn_off(&account, &library))
        });
    }
}

/// Makes a note like the one that another device wrote. Returns where each page went, or nothing if
/// a page is missing.
fn put_into(note: &mut Note, changed: Changed) -> Option<Vec<Option<usize>>> {
    let files = note.files();
    let mut pages = Vec::new();
    for (id, page) in changed.pages {
        let old = || note.pages.iter().find(|p| p.id.as_ref() == Some(&id));
        pages.push(page.or_else(|| old().cloned())?);
    }
    let place = |id| pages.iter().position(|p| p.id == id);
    let moved = note.pages.iter().map(|p| place(p.id.clone())).collect();
    note.title = changed.title;
    note.created = changed.created;
    note.modified = changed.modified;
    note.pages = pages;
    note.word = changed.word.map(|file| WordFile { file, data: None });
    note.set_files(&files);
    Some(moved)
}

#[cfg(test)]
pub mod tests;
