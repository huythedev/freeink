//! The highlighter that follows the text under it, whole words at a time.

use crate::state::{new_id, Edit, FreeInkApp};
use egui::{vec2, Color32, Rect};
use freeink_core::words::{word_lines, words_between, Letter, LetterKind, WordLine};
use freeink_core::{parse_rgba8, BoxRect, Face, Item};
use freeink_ink::{InkTool, RawSample};
use freeink_word::{Change, Place, WordError};

/// The highlighter covers this much of what is below it.
const COVERS: f64 = 0.28;

pub struct Marking {
    from: (f64, f64),
    /// The text of the page.
    lines: Vec<WordLine>,
    /// In a Word file: the word where it began, and the ends of what is marked.
    text: Option<[(Place, Place); 2]>,
    /// What is marked so far, with its page.
    boxes: Vec<(usize, BoxRect)>,
}

impl FreeInkApp {
    /// Begins to mark the text at a place of the current page. Without one there, the highlighter
    /// draws freely.
    pub(super) fn start_marking(&mut self, from: (f64, f64)) -> bool {
        if !self.follow_text {
            return false;
        }
        let (mut lines, mut text) = (Vec::new(), None);
        if self.word.is_some() {
            self.write_drawn_ink();
            let Some((word, away)) = self.word_near(from) else {
                return false;
            };
            if away > 4.0 {
                return false;
            }
            text = Some([word.clone(), word]);
        } else {
            lines = self.shown_lines();
            lines.extend(self.typed_lines());
            if words_between(&lines, from, from).is_none() {
                return false;
            }
        }
        self.marking = Some(Marking {
            from,
            lines,
            text,
            boxes: Vec::new(),
        });
        self.mark_to(from);
        true
    }

    /// The lines of the texts that were typed on this page.
    fn typed_lines(&self) -> Vec<WordLine> {
        let mut fonts = self.resources.text.borrow_mut();
        let mut lines = Vec::new();
        for item in &self.current_page().items {
            let Item::Text {
                text,
                x,
                y,
                w,
                size,
                weight,
                font: family,
                ..
            } = &**item
            else {
                continue;
            };
            let weight = *weight;
            let letters = fonts.outlines(text, *w, *size, Face { family, weight });
            lines.extend(word_lines(letters.iter().map(|l| Letter {
                left: x + f64::from(l.x),
                right: x + f64::from(l.x + l.width),
                y: y + f64::from(l.y),
                size: *size,
                kind: l.text.chars().next().map_or(LetterKind::Blank, Into::into),
            })));
        }
        lines
    }

    /// The word of the Word file that is nearest to a place, and how far away it is.
    fn word_near(&self, at: (f64, f64)) -> Option<((Place, Place), f64)> {
        let (page, (x, y), place) = self.word_place(at)?;
        let session = &self.word.as_ref()?.session;
        let view = session.view()?;
        // The place is between two letters, and maybe between two words.
        let before = Place {
            offset: place.offset.saturating_sub(1),
            ..place.clone()
        };
        let words = [place, before].into_iter().filter_map(|place| {
            let (start, end) = session.word(&place).ok()?;
            let blank = session.text(&start, &end).ok()?.trim().is_empty();
            let boxes = view.boxes(&start, &end).into_iter();
            let away = boxes.filter(|(p, _)| *p == page && !blank).map(|(_, b)| {
                let x = (b.x - x).max(x - b.x - b.w).max(0.0);
                x.hypot((b.y - y).max(y - b.y - b.h).max(0.0))
            });
            Some(((start, end), away.reduce(f64::min)?))
        });
        words.min_by(|a, b| a.1.total_cmp(&b.1))
    }

    /// Marks everything up to a place of the current page.
    pub(super) fn mark_to(&mut self, to: (f64, f64)) {
        let page = self.current_page_idx;
        if self.word.is_some() {
            let Some((word, _)) = self.word_near(to) else {
                return;
            };
            let session = self.word.as_ref().map(|w| &w.session);
            let Some((marking, session)) = self.marking.as_mut().zip(session) else {
                return;
            };
            let Some([first, marked]) = &mut marking.text else {
                return;
            };
            // Nothing for a place in another cell of a table.
            let start = session.in_order(&first.0, &word.0).map(|p| p.0);
            let end = session.in_order(&first.1, &word.1).map(|p| p.1);
            if let Some(ends) = start.zip(end) {
                *marked = ends;
                let boxes = session.view().map(|v| v.boxes(&marked.0, &marked.1));
                marking.boxes = boxes.unwrap_or_default();
            }
        } else if let Some(marking) = &mut self.marking {
            let boxes = words_between(&marking.lines, marking.from, to).unwrap_or_default();
            marking.boxes = boxes.into_iter().map(|b| (page, b)).collect();
        }
    }

    /// Leaves the marks on the page, or in the text of the Word file.
    pub(super) fn finish_marking(&mut self, ctx: &egui::Context) {
        let Some(marking) = self.marking.take() else {
            return;
        };
        if let Some([_, (start, end)]) = marking.text {
            let [r, g, b, _] = parse_rgba8(&self.color);
            // Word covers with a full color.
            let [r, g, b] = [r, g, b].map(|c| 255.0 - (255.0 - f64::from(c)) * COVERS);
            let color = format!(
                "#{r:02X}{g:02X}{b:02X}",
                r = r as u8,
                g = g as u8,
                b = b as u8
            );
            self.edit_word(Edit::Other, |session| {
                // Once more over the same text takes the color away.
                let there = session.style(&start, &end)?.highlight;
                let again = there.is_some_and(|there| there.eq_ignore_ascii_case(&color));
                let color = (!again).then_some(color);
                session.format(&start, &end, &Change::Highlight(color))?;
                Ok::<_, WordError>(())
            });
            return;
        }
        let mark = |(_, area): (usize, BoxRect)| {
            let y = area.y + area.h / 2.0;
            let end = |x| RawSample::new(x, y, 0.5).rounded();
            Item::Stroke {
                id: Some(new_id()),
                ink_version: 2,
                tool: InkTool::Highlighter,
                color: self.color.clone(),
                // This ink is five times as wide.
                width: (area.h / 5.0).clamp(0.1, 100.0),
                smoothing: Some(self.smoothing),
                points: vec![end(area.x), end(area.x + area.w.max(1.0))],
                cut: [1.0; 2], // straight ends, that do not reach over the next word
                erasures: Vec::new(),
            }
        };
        let marks = marking.boxes.into_iter().map(mark).collect();
        self.add_drawn(ctx, marks);
    }

    /// Shows what is marked so far. `rect_of` tells where a page is on the screen.
    pub(super) fn draw_marking(
        &self,
        painter: &egui::Painter,
        rect_of: impl Fn(&FreeInkApp, usize) -> Rect,
    ) {
        let Some(marking) = &self.marking else {
            return;
        };
        let [r, g, b, _] = parse_rgba8(&self.color);
        let color = Color32::from_rgb(r, g, b).gamma_multiply(COVERS as f32);
        let pages = self.current_note().pages.len();
        for (page, area) in marking.boxes.iter().filter(|(page, _)| *page < pages) {
            let min = rect_of(self, *page).min + vec2(area.x as f32, area.y as f32) * self.zoom;
            let size = vec2(area.w as f32, area.h as f32) * self.zoom;
            painter.rect_filled(Rect::from_min_size(min, size), 0.0, color);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::canvas::word_tests::{word_file, Desk};
    use crate::state::{open_exam, tests::app, ActiveTool};
    use freeink_input::{InputSource, PointerEvent, PointerPhase};

    /// Draws with the highlighter, and returns the areas that it covers on this page.
    fn draw(app: &mut FreeInkApp, points: &[(f64, f64)]) -> Vec<[f64; 4]> {
        app.gesture_tool = ActiveTool::Highlighter;
        let before = app.current_page().items.len();
        for (i, (x, y)) in points.iter().enumerate() {
            app.tool_sample(PointerEvent {
                pointer_id: 0,
                source: InputSource::Mouse,
                phase: match i {
                    0 => PointerPhase::Down,
                    _ => PointerPhase::Move,
                },
                x: *x,
                y: *y,
                pressure: 0.5,
                tilt_x: 0.0,
                tilt_y: 0.0,
                twist: 0.0,
                eraser_tip: false,
                time_ms: i as f64 * 8.0,
            });
        }
        app.finish_gesture(&egui::Context::default());
        let drawn = app.current_page().items[before..].iter();
        let area = |item: &std::sync::Arc<Item>| {
            let Item::Stroke { points, width, .. } = &**item else {
                panic!("not a stroke");
            };
            let ends = |of: fn(&RawSample) -> f64| {
                let all = points.iter().map(of);
                (all.clone().fold(f64::MAX, f64::min), all.fold(0., f64::max))
            };
            let ((left, right), (top, bottom)) = (ends(|p| p.x), ends(|p| p.y));
            [left, top - width * 2.5, right, bottom + width * 2.5].map(f64::round)
        };
        drawn.map(area).collect()
    }

    #[test]
    fn the_highlighter_follows_the_text_of_a_pdf_and_typed_text() {
        let mut app = app();
        open_exam(&mut app);
        // "Question 2: what is 2 and 2?" in two strokes of one step.
        let two = draw(&mut app, &[(120., 212.), (150., 260.), (100., 312.)]);
        let [[left, top, right, bottom], [left3, top3, right3, _]] = two[..] else {
            panic!("{two:?}");
        };
        assert!(
            (left - 90.).abs() < 4. && (left3 - 90.).abs() < 4.,
            "{two:?}"
        );
        assert!(right > 300. && (150. ..200.).contains(&right3), "{two:?}");
        assert!(top < 208. && bottom > 218. && bottom - top < 32., "{two:?}");
        assert_eq!(top3 - top, 100.);
        app.undo();
        assert!(app.current_page().items.is_empty(), "one step");

        // The same line, moved down by a blank line above it.
        const ROOM_LINE: f64 = 32.0;
        app.open_text_box(&egui::Context::default(), 300., 212.);
        app.add_room_line();
        app.commit_text_edit();
        let down = draw(&mut app, &[(100., 312. + ROOM_LINE)]);
        let [[.., right, _]] = down[..] else {
            panic!("{down:?}");
        };
        assert_eq!(down, [[left3, top3 + ROOM_LINE, right, down[0][3]]]);
        assert_eq!(right, right3, "a tap marks one word");

        // Freely beside the text, and everywhere when that is chosen.
        let free = draw(&mut app, &[(600., 500.), (650., 540.), (700., 500.)]);
        assert!(free[0][3] - free[0][1] > 40., "{free:?}");
        app.follow_text = false;
        let free = draw(&mut app, &[(120., 112.), (150., 160.), (200., 112.)]);
        assert!(free[0][3] - free[0][1] > 40., "{free:?}");

        // Text that was typed.
        app.follow_text = true;
        app.tool = ActiveTool::Text;
        app.open_text_box(&egui::Context::default(), 500., 700.);
        let typed = app.text_edit.as_mut().unwrap();
        typed.text = "some words".into();
        app.commit_text_edit();
        let item = app.current_page().items.last().unwrap().clone();
        let b = app.bounds(&item);
        let typed = draw(&mut app, &[(b.x + 5., b.y + b.h / 2.)]);
        let [[x, y, right, bottom]] = typed[..] else {
            panic!("{typed:?}");
        };
        assert!((x - b.x).abs() < 3. && right < b.x + b.w - 20., "{typed:?}");
        assert!(
            (y - b.y).abs() < 6. && (bottom - b.y - b.h).abs() < 8.,
            "{typed:?} {b:?}"
        );
    }

    #[test]
    fn the_highlighter_colors_the_text_of_a_word_file() {
        let path = word_file(
            r#"<w:p><w:r><w:t>One two three</w:t></w:r></w:p>
            <w:p><w:r><w:t>four five six</w:t></w:r></w:p>"#,
        );
        let mut desk = Desk::open(&path);
        std::fs::remove_file(&path).unwrap();
        desk.app.tool = ActiveTool::Highlighter;
        let middle = |desk: &Desk, paragraph: usize, offset: u32| {
            let session = desk.session();
            let place = Place {
                story: "body".into(),
                paragraph: session.paragraphs("body").unwrap()[paragraph].id.clone(),
                offset,
            };
            let caret = session.view().unwrap().caret(&place).unwrap();
            (caret.x, caret.y + caret.height / 2.0)
        };
        let marked = |desk: &Desk| {
            let session = desk.session();
            let mut all = Vec::new();
            for line in session.paragraphs("body").unwrap() {
                for offset in line.start..line.end {
                    let at = |offset| Place {
                        story: "body".into(),
                        paragraph: line.id.clone(),
                        offset,
                    };
                    let (from, to) = (at(offset), at(offset + 1));
                    if session.style(&from, &to).unwrap().highlight.is_some() {
                        all.push(session.text(&from, &to).unwrap());
                    }
                }
            }
            all.concat()
        };
        let way = [middle(&desk, 0, 5), middle(&desk, 1, 1)];
        desk.drag(&way);
        assert_eq!(marked(&desk), "two threefour");
        assert!(desk.app.current_page().items.is_empty(), "it is no ink");
        // Once more over the same words takes the color away, and so does undoing.
        desk.drag(&way);
        assert_eq!(marked(&desk), "");
        desk.app.undo();
        assert_eq!(marked(&desk), "two threefour");
        desk.app.undo();
        assert_eq!(marked(&desk), "");
        // Beside the text it is ink.
        let (x, y) = middle(&desk, 1, 13);
        desk.drag(&[(x + 80., y + 90.), (x + 180., y + 90.)]);
        assert_eq!(desk.app.current_page().items.len(), 1);
    }
}
