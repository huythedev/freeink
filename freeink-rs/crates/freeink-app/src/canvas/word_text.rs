//! The text of an open Word file: the caret, the selection, typing and formatting.

use crate::state::{Edit, FreeInkApp, PAGE_MARGIN};
use egui::{pos2, vec2, Event, Key, Modifiers, Pos2, Rect};
use freeink_word::{Change, Move, Place, Session, Style, WordError};

/// The widget that has the keyboard while text is typed.
pub fn word_text_id() -> egui::Id {
    egui::Id::new("word_text")
}

pub struct WordText {
    /// Where the selection began. Without one it is where the caret is.
    from: Place,
    caret: Place,
    /// How far from the left up and down move.
    goal: Option<f64>,
    /// How the letters that are typed next look, when that was chosen without a selection.
    next: Vec<Change>,
    pub style: Style,
    /// Where the letters begin that the input method has not finished.
    draft: Option<Place>,
    /// The last press: when, where, and how many there were in a row.
    pressed: (f64, Pos2, u32),
    /// The caret does not blink right after it moved.
    moved_at: f64,
    /// Scroll to the caret.
    follow: bool,
    /// Ask for the keyboard: the caret was just put here.
    take_keys: bool,
}

/// Up and down with the Page keys.
const PAGE_LINES: usize = 20;
const BLINK: f64 = 0.53;

fn set(style: &mut Style, change: &Change) {
    match change {
        Change::Bold(on) => style.bold = *on,
        Change::Italic(on) => style.italic = *on,
        Change::Underline(on) => style.underline = *on,
        Change::Size(size) => style.size = Some(*size),
        Change::Color(color) => style.color = Some(color.clone()),
        Change::Font(font) => style.font = Some(font.clone()),
        Change::Highlight(color) => style.highlight.clone_from(color),
        Change::Align(side) => style.align = side,
    }
}

/// What makes text that looks like `from` look like `to`.
fn changes(from: &Style, to: &Style) -> Vec<Change> {
    let size = to.size.filter(|_| from.size != to.size);
    let color = to.color.clone().filter(|_| from.color != to.color);
    let font = to.font.clone().filter(|_| from.font != to.font);
    let all = [
        (from.bold != to.bold).then_some(Change::Bold(to.bold)),
        (from.italic != to.italic).then_some(Change::Italic(to.italic)),
        (from.underline != to.underline).then_some(Change::Underline(to.underline)),
        size.map(Change::Size),
        color.map(Change::Color),
        font.map(Change::Font),
    ];
    all.into_iter().flatten().collect()
}

/// Deletes what is selected, and returns where the caret is then.
fn clear(session: &Session, from: &Place, caret: &Place) -> Result<Place, WordError> {
    let (start, end) = session.in_order(from, caret).ok_or(WordError::Damaged)?;
    if start == end {
        return Ok(start);
    }
    session.delete(&start, &end)
}

impl WordText {
    fn is_selection(&self) -> bool {
        self.from != self.caret
    }

    /// The places that it knows, in the order of `move_places`.
    pub fn places(&self) -> Vec<Place> {
        let all = [Some(&self.from), Some(&self.caret), self.draft.as_ref()];
        all.into_iter().flatten().cloned().collect()
    }

    pub fn move_places(&mut self, to: impl Fn(usize, &Place) -> Option<Place>) {
        let all = [
            Some(&mut self.from),
            Some(&mut self.caret),
            self.draft.as_mut(),
        ];
        for (i, place) in all.into_iter().flatten().enumerate() {
            *place = to(i, place).unwrap_or_else(|| place.clone());
        }
    }
}

impl FreeInkApp {
    fn word_text(&mut self) -> Option<&mut WordText> {
        self.word.as_mut()?.text.as_mut()
    }

    /// Puts the caret somewhere. With `select` the selection grows or shrinks to there.
    fn move_caret(&mut self, to: Place, select: bool) {
        let Some(word) = &mut self.word else {
            return;
        };
        let old = word.text.as_ref();
        let from = match old.filter(|_| select) {
            // A selection stays inside of a cell.
            Some(old) if old.from.story != to.story => return,
            Some(old) => old.from.clone(),
            None => to.clone(),
        };
        let pressed = old.map_or((f64::MIN, Pos2::ZERO, 0), |old| old.pressed);
        word.end_step();
        word.text = Some(WordText {
            from,
            caret: to,
            goal: None,
            next: Vec::new(),
            style: Style::default(),
            draft: None,
            pressed,
            moved_at: f64::MAX,
            follow: true,
            take_keys: true,
        });
        self.read_word_style();
    }

    fn read_word_style(&mut self) {
        let Some(word) = &mut self.word else {
            return;
        };
        let Some(text) = &mut word.text else {
            return;
        };
        let ends = word.session.in_order(&text.from, &text.caret);
        let style = ends.and_then(|(from, to)| word.session.style(&from, &to).ok());
        text.style = style.unwrap_or_default();
        for change in &text.next {
            set(&mut text.style, change);
        }
    }

    /// After an undo: the caret goes to what changed, or at least its page is shown.
    pub(crate) fn show_undone(&mut self, place: Option<Place>) {
        let Some(place) = place else {
            return self.keep_word_caret(); // only the look changed
        };
        if self.word_text().is_some() {
            return self.move_caret(place, false);
        }
        let view = self.word.as_ref().and_then(|w| w.session.view());
        let page = view.and_then(|v| v.page_of(&place));
        let in_view = self.page_at(0.0)..=self.page_at(self.view_size.y);
        if let Some(page) = page.filter(|p| !in_view.contains(p)) {
            self.go_to_page(page);
        }
    }

    /// The caret stays, but its paragraph may be gone or shorter.
    fn keep_word_caret(&mut self) {
        let Some(word) = &mut self.word else {
            return;
        };
        let Some(text) = &mut word.text else {
            return;
        };
        let lines = word.session.paragraphs(&text.caret.story);
        let line = lines.ok().and_then(|all| {
            let mut all = all.into_iter();
            all.find(|l| l.id == text.caret.paragraph)
        });
        match line {
            Some(line) => {
                let offset = text.caret.offset.clamp(line.start, line.end);
                let caret = Place {
                    offset,
                    ..text.caret.clone()
                };
                self.move_caret(caret, false);
            }
            None => word.text = None,
        }
    }

    /// The page at a place of the current one, which may be another page, the place on it, and
    /// where that is in the text.
    pub(super) fn word_place(&self, (x, y): (f64, f64)) -> Option<(usize, (f64, f64), Place)> {
        let here = self.current_page_idx;
        let zoom = f64::from(self.zoom);
        let top = f64::from(self.page_top(here));
        let on_canvas = f64::from(PAGE_MARGIN + self.pan.y) + top + y * zoom;
        let page = self.page_at(on_canvas as f32);
        let y = y + (top - f64::from(self.page_top(page))) / zoom;
        let x = x + (self.page_size(page).0 - self.page_size(here).0) / 2.0;
        let place = self.word.as_ref()?.session.view()?.place_at(page, x, y)?;
        Some((page, (x, y), place))
    }

    /// The pointer with the text tool, in dots of the current page.
    pub(super) fn word_pointer(&mut self, at: (f64, f64), down: bool, time: f64, shift: bool) {
        let Some((_, (x, y), place)) = self.word_place(at) else {
            return;
        };
        let Some(word) = &self.word else {
            return;
        };
        let at = pos2(x as f32, y as f32);
        let last = word.text.as_ref().map(|t| t.pressed);
        if !down {
            // Whole words stay selected while the hand shakes.
            if last.is_none_or(|(_, from, count)| count > 1 || from.distance(at) * self.zoom < 3.0)
            {
                return;
            }
            let same = word.text.as_ref().is_some_and(|t| t.caret == place);
            if !same {
                self.move_caret(place, true);
            }
            return;
        }
        let again = last.filter(|(when, from, _)| {
            time - when < 400.0 && from.distance(at) * self.zoom < 6.0 && !shift
        });
        let count = again.map_or(1, |(.., count)| count + 1);
        let word_ends = match count {
            1 => None,
            2 => word.session.word(&place).ok(),
            _ => {
                let lines = word.session.paragraphs(&place.story).ok();
                let line = lines.into_iter().flatten();
                let mut line = line.filter(|l| l.id == place.paragraph);
                line.next().map(|line| {
                    let to = |offset| Place {
                        offset,
                        ..place.clone()
                    };
                    (to(line.start), to(line.end))
                })
            }
        };
        match word_ends {
            Some((from, to)) => {
                self.move_caret(from, false);
                self.move_caret(to, true);
            }
            None => self.move_caret(place, shift),
        }
        if let Some(text) = self.word_text() {
            text.pressed = (time, at, count);
        }
    }

    /// Changes the text at the caret. `change` gets the ends of the selection, and returns where
    /// the caret is then.
    fn change_text(
        &mut self,
        kind: Edit,
        change: impl FnOnce(&Session, &Place, &Place, &[Change]) -> Result<Place, WordError>,
    ) -> bool {
        self.write_drawn_ink(); // first, it can move the caret
        let Some(text) = self.word_text() else {
            return false;
        };
        let (from, caret) = (text.from.clone(), text.caret.clone());
        let next = std::mem::take(&mut text.next);
        let done = self.edit_word(kind, |session| change(session, &from, &caret, &next));
        let ok = done.is_some();
        let kept = if ok { Vec::new() } else { next };
        if let Some(text) = self.word_text() {
            if let Some(place) = done {
                (text.from, text.caret) = (place.clone(), place);
            }
            text.next = kept;
            text.goal = None;
            text.moved_at = f64::MAX;
            text.follow = true;
        }
        if ok {
            self.read_word_style();
        } else {
            self.keep_word_caret();
        }
        ok
    }

    /// Puts letters in the place of what is selected. They look the same, or as chosen before.
    fn replace_text(&mut self, letters: &str) -> bool {
        let text = self.word_text().filter(|t| t.is_selection());
        let look = text.map(|t| t.style.clone());
        self.change_text(Edit::Typing, |session, from, caret, next| {
            let start = clear(session, from, caret)?;
            let end = session.insert_text(&start, letters)?;
            if start.paragraph != end.paragraph {
                return Ok(end);
            }
            let next = match &look {
                Some(look) => changes(&session.style(&start, &end)?, look),
                None => next.to_vec(),
            };
            for change in &next {
                session.format(&start, &end, change)?;
            }
            Ok(end)
        })
    }

    pub(crate) fn type_text(&mut self, letters: &str) {
        let Some(text) = self.word_text() else {
            return;
        };
        // One undo takes a word, not everything that was typed. What can fail halfway is on its own.
        let ends_step = text.is_selection()
            || letters.starts_with(char::is_whitespace)
            || letters.contains(['\n', '\r']);
        let only_break = letters.chars().all(|c| c == '\n');
        let next = text.next.clone();
        if let Some(word) = self.word.as_mut().filter(|_| ends_step) {
            word.end_step();
        }
        let typed = self.replace_text(letters);
        // A new line goes on with what was chosen for the letters.
        if let Some(text) = self.word_text().filter(|_| typed && only_break) {
            text.next = next;
        }
    }

    /// The letters that an input method shows, and may still change.
    fn draft_text(&mut self, letters: &str, finished: bool) {
        let Some(text) = self.word_text() else {
            return;
        };
        if let Some(start) = text.draft.take() {
            text.from = start;
        } else if letters.is_empty() {
            return;
        } else if let Some(word) = &mut self.word {
            word.end_step(); // one undo takes a word
        }
        let start = self.word_text().map(|t| t.from.clone());
        let place = self.word.as_ref().and_then(|w| {
            let text = w.text.as_ref()?;
            w.session.in_order(&start?, &text.caret)
        });
        let done = if letters.is_empty() {
            let shown = self.word_text().is_some_and(|t| t.is_selection());
            shown && self.erase_text(true, false)
        } else {
            self.replace_text(letters)
        };
        if let Some(text) = self.word_text().filter(|_| done && !finished) {
            text.draft = place
                .map(|(start, _)| start)
                .filter(|_| !letters.is_empty());
        }
    }

    fn erase_text(&mut self, back: bool, whole_word: bool) -> bool {
        let mut look = None;
        let done = self.change_text(Edit::Typing, |session, from, caret, _| {
            if from.paragraph == caret.paragraph {
                look = Some((caret.paragraph.clone(), session.style(from, caret)?));
            }
            if from == caret {
                session.erase(caret, back, whole_word)
            } else {
                clear(session, from, caret)
            }
        });
        // What is typed there next looks like what was erased. Typing accents erases letters, too.
        let text = self.word_text().filter(|_| done);
        if let Some((text, (paragraph, look))) = text.zip(look) {
            if text.caret.paragraph == paragraph {
                text.next = changes(&text.style, &look);
                self.read_word_style();
            }
        }
        done
    }

    /// Formats what is selected, or what is typed next.
    pub fn format_word(&mut self, change: Change) {
        self.write_drawn_ink(); // first, it can move the caret
        let Some(text) = self.word_text() else {
            return;
        };
        let whole_lines = matches!(change, Change::Align(_));
        if !text.is_selection() && !whole_lines {
            let kind = std::mem::discriminant(&change);
            text.next.retain(|c| std::mem::discriminant(c) != kind);
            set(&mut text.style, &change);
            text.next.push(change);
            return;
        }
        let (from, caret) = (text.from.clone(), text.caret.clone());
        let kind = match change {
            Change::Size(_) => Edit::Size,
            _ => Edit::Other,
        };
        self.edit_word(kind, |session| {
            let ends = session.in_order(&from, &caret);
            let (start, end) = ends.ok_or(WordError::Damaged)?;
            session.format(&start, &end, &change)
        });
        self.read_word_style();
    }

    fn move_by_key(&mut self, way: Move, select: bool, times: usize) {
        let Some(word) = &mut self.word else {
            return;
        };
        let Some(text) = &word.text else {
            return;
        };
        let mut to = text.caret.clone();
        let mut goal = text.goal;
        let sideways = matches!(way, Move::Left | Move::Right);
        if sideways && !select && text.is_selection() {
            // The caret goes to an end of the selection first.
            if let Some((start, end)) = word.session.in_order(&text.from, &text.caret) {
                to = if way == Move::Left { start } else { end };
            }
        } else {
            // A selection goes past a table and not into it, so that takes more steps.
            let mut most = 200;
            let mut left = times;
            while left > 0 && most > 0 {
                most -= 1;
                if matches!(way, Move::Up | Move::Down) && goal.is_none() {
                    let view = word.session.view();
                    goal = view.and_then(|v| v.caret(&to)).map(|c| c.x);
                }
                match word.session.moved(&to, way, goal.unwrap_or(0.0)) {
                    Ok(next) if next != to => to = next,
                    _ => break,
                }
                if !select || to.story == text.from.story {
                    left -= 1;
                }
            }
        }
        self.move_caret(to, select);
        if let Some(text) = self.word_text() {
            text.goal = goal.filter(|_| matches!(way, Move::Up | Move::Down));
        }
    }

    fn selected_text(&self) -> String {
        let text = self.word.as_ref().and_then(|w| {
            let text = w.text.as_ref()?;
            let (from, to) = w.session.in_order(&text.from, &text.caret)?;
            w.session.text(&from, &to).ok()
        });
        text.unwrap_or_default()
    }

    fn word_key(&mut self, key: Key, m: Modifiers) {
        let mac = cfg!(target_os = "macos");
        let whole_word = if mac { m.alt } else { m.ctrl };
        let way = match key {
            Key::ArrowLeft if mac && m.command => Move::LineStart,
            Key::ArrowRight if mac && m.command => Move::LineEnd,
            Key::ArrowUp if mac && m.command => Move::Start,
            Key::ArrowDown if mac && m.command => Move::End,
            Key::ArrowLeft if whole_word => Move::WordLeft,
            Key::ArrowRight if whole_word => Move::WordRight,
            Key::ArrowLeft => Move::Left,
            Key::ArrowRight => Move::Right,
            Key::ArrowUp | Key::PageUp => Move::Up,
            Key::ArrowDown | Key::PageDown => Move::Down,
            Key::Home if m.command => Move::Start,
            Key::End if m.command => Move::End,
            Key::Home => Move::LineStart,
            Key::End => Move::LineEnd,
            _ => return self.word_command(key, m, whole_word),
        };
        let page = matches!(key, Key::PageUp | Key::PageDown);
        self.move_by_key(way, m.shift, if page { PAGE_LINES } else { 1 });
    }

    /// The keys that do not move the caret.
    fn word_command(&mut self, key: Key, m: Modifiers, whole_word: bool) {
        let style = self.word_text().map(|t| t.style.clone());
        let style = style.unwrap_or_default();
        match key {
            Key::Backspace | Key::Delete => {
                self.erase_text(key == Key::Backspace, whole_word);
            }
            Key::Tab if !m.any() => self.type_text("\t"),
            Key::Escape => {
                if let Some(word) = &mut self.word {
                    word.text = None;
                }
            }
            Key::Z if m.command && m.shift => self.redo(),
            Key::Z if m.command => self.undo(),
            Key::Y if m.command => self.redo(),
            Key::B if m.command => self.format_word(Change::Bold(!style.bold)),
            Key::I if m.command => self.format_word(Change::Italic(!style.italic)),
            Key::U if m.command => self.format_word(Change::Underline(!style.underline)),
            Key::A if m.command => {
                let ends = self.word.as_ref().and_then(|w| {
                    let story = &w.text.as_ref()?.caret.story;
                    w.session.ends(story).ok()
                });
                if let Some((from, to)) = ends {
                    self.move_caret(from, false);
                    self.move_caret(to, true);
                    if let Some(text) = self.word_text() {
                        text.follow = false;
                    }
                }
            }
            _ => {}
        }
    }

    /// What was typed since the last frame.
    fn word_events(&mut self, ctx: &egui::Context) {
        // Letters that came while the last ones were placed are placed together.
        let mut typed = String::new();
        for event in ctx.input(|i| i.events.clone()) {
            match &event {
                Event::Text(text) => {
                    typed += text;
                    continue;
                }
                Event::Key {
                    key: Key::Enter,
                    pressed: true,
                    modifiers,
                    ..
                } if !modifiers.command => {
                    typed.push('\n');
                    continue;
                }
                Event::Key { pressed: false, .. } => continue,
                _ => {}
            }
            if !typed.is_empty() {
                self.type_text(&std::mem::take(&mut typed));
            }
            match event {
                Event::Paste(text) => self.type_text(&text),
                Event::Ime(egui::ImeEvent::Preedit(text)) => self.draft_text(&text, false),
                Event::Ime(egui::ImeEvent::Commit(text)) => self.draft_text(&text, true),
                Event::Copy | Event::Cut => {
                    let text = self.selected_text();
                    if !text.is_empty() {
                        ctx.copy_text(text);
                        if event == Event::Cut {
                            self.erase_text(true, false);
                        }
                    }
                }
                Event::Key {
                    key,
                    pressed: true,
                    modifiers,
                    ..
                } => self.word_key(key, modifiers),
                _ => {}
            }
        }
        if !typed.is_empty() {
            self.type_text(&typed);
        }
    }

    /// Takes the keys, before the pages are drawn.
    pub(super) fn update_word_text(&mut self, ui: &egui::Ui, canvas: Rect, typing: bool) {
        let ctx = ui.ctx();
        let id = word_text_id();
        if !typing {
            if let Some(word) = &mut self.word {
                word.text = None;
            }
        }
        let Some(text) = self.word_text() else {
            ctx.memory_mut(|m| m.surrender_focus(id));
            return;
        };
        let take_keys = std::mem::take(&mut text.take_keys);
        ui.interact(canvas, id, egui::Sense::focusable_noninteractive());
        // A press on the page takes the keyboard; it goes when another field gets it.
        // It also comes back after a click on a button.
        let is_free = ctx.memory(|m| m.focused().is_none()) && !self.is_dialog_open();
        if take_keys || is_free {
            ctx.memory_mut(|m| m.request_focus(id));
        }
        if ctx.memory(|m| m.has_focus(id)) {
            let filter = egui::EventFilter {
                tab: true,
                horizontal_arrows: true,
                vertical_arrows: true,
                escape: true,
            };
            ctx.memory_mut(|m| m.set_focus_lock_filter(id, filter));
            self.word_events(ctx);
        }
        self.follow_caret(canvas);
    }

    /// Scrolls until the caret is in view.
    fn follow_caret(&mut self, canvas: Rect) {
        let Some(word) = &self.word else {
            return;
        };
        let Some(text) = word.text.as_ref().filter(|t| t.follow) else {
            return;
        };
        let Some(view) = word.session.view() else {
            return;
        };
        let Some(caret) = view.caret(&text.caret) else {
            // Its page is not ready: that is when it comes into view.
            if let Some(page) = view.page_of(&text.caret) {
                self.go_to_page(page);
            }
            return;
        };
        let (x, y) = (caret.x as f32 * self.zoom, caret.y as f32 * self.zoom);
        let width = self.page_size(caret.page).0 as f32 * self.zoom;
        let y = PAGE_MARGIN + self.pan.y + self.page_top(caret.page) + y;
        let x = canvas.width() / 2.0 + self.pan.x - width / 2.0 + x;
        let below = y + caret.height as f32 * self.zoom;
        let edge = |low: f32, high: f32, end: f32| (24.0 - low).max(0.0) - (high - end).max(0.0);
        self.pan += vec2(
            edge(x, x + 24.0, canvas.width()),
            edge(y, below + 24.0, canvas.height()),
        );
        self.select_page(caret.page);
        self.clamp_pan();
        if let Some(text) = self.word_text() {
            text.follow = false;
        }
    }

    /// Draws the caret and the selection. `rect_of` tells where a page is on the screen.
    pub(super) fn draw_word_text(
        &mut self,
        ui: &egui::Ui,
        rect_of: impl Fn(&FreeInkApp, usize) -> Rect,
    ) {
        let ctx = ui.ctx();
        let (now, focused) = (ctx.input(|i| i.time), ctx.input(|i| i.focused));
        let has_keys = ctx.memory(|m| m.has_focus(word_text_id()));
        let Some(text) = self.word_text() else {
            return;
        };
        if text.moved_at > now {
            text.moved_at = now;
        }
        let since = now - text.moved_at;
        let Some(word) = &self.word else {
            return;
        };
        let (Some(text), Some(view)) = (&word.text, word.session.view()) else {
            return;
        };
        let zoom = self.zoom;
        let on_page =
            |page: usize, x: f64, y: f64| rect_of(self, page).min + vec2(x as f32, y as f32) * zoom;
        let pages = self.current_note().pages.len();
        if text.is_selection() {
            let shade = egui::Color32::from_rgb(0x34, 0x85, 0xed).gamma_multiply(0.27);
            for (page, area) in view.boxes(&text.from, &text.caret) {
                if page < pages {
                    let min = on_page(page, area.x, area.y);
                    let size = vec2(area.w as f32, area.h as f32) * zoom;
                    ui.painter()
                        .rect_filled(Rect::from_min_size(min, size), 0.0, shade);
                }
            }
        }
        let Some(caret) = view.caret(&text.caret).filter(|c| c.page < pages) else {
            return;
        };
        let top = on_page(caret.page, caret.x, caret.y);
        let bottom = top + vec2(0.0, caret.height as f32 * zoom);
        if text.take_keys {
            ctx.request_repaint();
        }
        if !has_keys {
            return;
        }
        if focused {
            let step = (since / BLINK) as u64;
            ctx.request_repaint_after_secs(((step + 1) as f64 * BLINK - since) as f32);
            if step.is_multiple_of(2) {
                // The paper is white in both themes.
                let line = egui::Stroke::new(1.5_f32, egui::Color32::BLACK);
                ui.painter().line_segment([top, bottom], line);
            }
        }
        // Without this the system does not turn its input method on.
        let cursor_rect = Rect::from_min_max(top, bottom).expand2(vec2(1.0, 0.0));
        ctx.output_mut(|o| {
            o.ime = Some(egui::output::IMEOutput {
                rect: ui.clip_rect(),
                cursor_rect,
            });
        });
    }
}
