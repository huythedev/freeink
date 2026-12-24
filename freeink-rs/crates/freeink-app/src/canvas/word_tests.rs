//! Works with a Word file as in the running app: made-up pen, mouse and keys, frame by frame.

use super::*;
use crate::canvas::monkey::Random;
use crate::state::{tests::app, Edit};
use egui::{pos2, vec2, Event, Key, Modifiers, PointerButton, RawInput};
use freeink_core::Item;
use freeink_word::{Place, Session, WordError};
use std::io::Write;
use std::path::PathBuf;

const WORDS: &str = r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main""#;
/// Three paragraphs, and a table with one row in between.
const BODY: &str = r#"<w:p><w:r><w:t>One two three</w:t></w:r></w:p><w:p><w:r><w:t>Second</w:t></w:r></w:p>
<w:tbl><w:tblPr/><w:tblGrid><w:gridCol w:w="4000"/><w:gridCol w:w="4000"/></w:tblGrid><w:tr><w:tc><w:tcPr><w:tcW w:w="4000" w:type="dxa"/></w:tcPr><w:p><w:r><w:t>left</w:t></w:r></w:p></w:tc><w:tc><w:tcPr><w:tcW w:w="4000" w:type="dxa"/></w:tcPr><w:p><w:r><w:t>right</w:t></w:r></w:p></w:tc></w:tr></w:tbl>
<w:p><w:r><w:t>Last</w:t></w:r></w:p><w:sectPr><w:pgSz w:w="11906" w:h="16838"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440"/></w:sectPr>"#;

pub(crate) fn word_file(body: &str) -> PathBuf {
    let path = std::env::temp_dir().join(format!("freeink-{}.docx", crate::state::new_id()));
    let mut zip = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
    let head = r#"xmlns="http://schemas.openxmlformats.org/package/2006"#;
    let office = "application/vnd.openxmlformats";
    for (name, text) in [
        (
            "[Content_Types].xml",
            format!(
                r#"<Types {head}/content-types"><Default Extension="rels" ContentType="{office}-package.relationships+xml"/><Override PartName="/word/document.xml" ContentType="{office}-officedocument.wordprocessingml.document.main+xml"/></Types>"#
            ),
        ),
        (
            "_rels/.rels",
            format!(
                r#"<Relationships {head}/relationships"><Relationship Id="r1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#
            ),
        ),
        (
            "word/document.xml",
            format!("<w:document {WORDS}><w:body>{body}</w:body></w:document>"),
        ),
    ] {
        let options = zip::write::SimpleFileOptions::default();
        zip.start_file(name, options).unwrap();
        zip.write_all(text.as_bytes()).unwrap();
    }
    zip.finish().unwrap();
    path
}

pub(super) struct Desk {
    pub app: FreeInkApp,
    pub ctx: egui::Context,
    pub time: f64,
}

impl Desk {
    pub fn open(path: &std::path::Path) -> Self {
        let mut app = app();
        app.import_path(path);
        assert!(app.word.is_some(), "{:?}", app.toast);
        let ctx = egui::Context::default();
        crate::ui::configure(&ctx, &app.resources);
        let mut desk = Self {
            app,
            ctx,
            time: 1.0,
        };
        desk.frame(vec![]);
        desk.frame(vec![]); // the message is not in the middle of the page any more
        desk
    }

    pub fn frame(&mut self, events: Vec<Event>) -> egui::FullOutput {
        self.time += 0.02;
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1420., 920.))),
            time: Some(self.time),
            events,
            ..Default::default()
        };
        let app = &mut self.app;
        self.ctx.run(input, |ctx| app.draw_workspace(ctx))
    }

    pub fn key(&mut self, key: Key, modifiers: Modifiers) {
        self.frame(vec![Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        }]);
    }

    pub fn write(&mut self, text: &str) {
        for letter in text.chars() {
            self.frame(vec![Event::Text(letter.into())]);
        }
    }

    /// Where a point of the current page is on the screen.
    pub fn at(&self, x: f64, y: f64) -> Pos2 {
        let app = &self.app;
        let canvas = pos2(1420. - app.view_size.x, 920. - 50. - app.view_size.y);
        let idx = app.current_page_idx;
        let left = (app.view_size.x - app.page_size(idx).0 as f32 * app.zoom) / 2.;
        let top = PAGE_MARGIN + app.pan.y + app.page_top(idx);
        canvas + vec2(left + app.pan.x, top) + vec2(x as f32, y as f32) * app.zoom
    }

    pub fn button(&mut self, pos: Pos2, pressed: bool) {
        self.frame(vec![
            Event::PointerMoved(pos),
            Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            },
        ]);
    }

    pub fn drag(&mut self, points: &[(f64, f64)]) {
        let at: Vec<_> = points.iter().map(|(x, y)| self.at(*x, *y)).collect();
        self.button(at[0], true);
        for pos in &at[1..] {
            self.frame(vec![Event::PointerMoved(*pos)]);
        }
        self.button(at[at.len() - 1], false);
    }

    /// Clicks at a letter of a paragraph.
    pub fn click(&mut self, story: &str, paragraph: usize, offset: u32) {
        let session = self.session();
        let place = Place {
            story: story.into(),
            paragraph: session.paragraphs(story).unwrap()[paragraph].id.clone(),
            offset,
        };
        let caret = session.view().unwrap().caret(&place).unwrap();
        self.time += 1.0; // not a double click
        self.drag(&[(caret.x + 0.5, caret.y + caret.height / 2.); 2]);
    }

    pub fn session(&self) -> &Session {
        &self.app.word.as_ref().unwrap().session
    }

    pub fn text(&self) -> String {
        let session = self.session();
        let all = session.stories().into_iter().map(|story| {
            let (from, to) = session.ends(&story).unwrap();
            session.text(&from, &to).unwrap()
        });
        all.collect::<Vec<_>>().join("|")
    }

    /// Lets the pages be drawn, and returns the ink color at a place of the current page.
    pub fn settle(&mut self) {
        for _ in 0..200 {
            self.frame(vec![]);
            let views = &self.app.views;
            let drawn = self.app.word.as_ref().unwrap().ink_due;
            if drawn.is_none() && views.values().all(|v| !v.is_waiting()) {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        panic!("the pages were not drawn");
    }

    pub fn is_ink(&self, x: f64, y: f64) -> bool {
        let surface = &self.app.views[&self.app.current_page_idx].surface;
        let dot = |v: f64| (v * f64::from(surface.scale)) as u32;
        let dot = surface.dry.pixel(dot(x), dot(y)).unwrap();
        dot.red() < 128
    }
}

#[test]
fn text_and_ink_of_a_word_file_share_one_history_and_are_saved_in_it() {
    let path = word_file(BODY);
    let mut desk = Desk::open(&path);
    assert_eq!(desk.app.page_size(0).0.round(), 794.);
    let line = [(300., 100.), (330., 101.), (360., 100.), (400., 100.)];
    desk.app.tool = ActiveTool::Pen;
    desk.drag(&line);
    assert!(
        desk.is_ink(350., 100.),
        "at once, before the page is drawn again"
    );
    desk.settle();
    assert!(desk.is_ink(350., 100.));
    let ink = |desk: &Desk| desk.app.current_page().items.clone();
    assert_eq!(ink(&desk).len(), 1);

    // Lines above it move it down.
    desk.app.tool = ActiveTool::Text;
    desk.click("body", 0, 0);
    desk.write("New");
    desk.key(Key::Enter, Modifiers::NONE);
    assert!(
        desk.text().starts_with("New\nOne two three\nSecond"),
        "{}",
        desk.text()
    );
    desk.settle();
    let y = |item: &Item| match item {
        Item::Stroke { points, .. } => points[0].y,
        _ => unreachable!(),
    };
    let moved = y(&ink(&desk)[0]);
    assert!(moved > 110., "{moved}");
    assert!(desk.is_ink(350., moved) && !desk.is_ink(350., 100.));

    let undo = |desk: &mut Desk| desk.key(Key::Z, Modifiers::COMMAND);
    undo(&mut desk);
    undo(&mut desk);
    assert!(desk.text().starts_with("One two"), "{}", desk.text());
    assert!((y(&ink(&desk)[0]) - 100.).abs() < 0.1);
    undo(&mut desk);
    assert!(ink(&desk).is_empty());
    for _ in 0..3 {
        desk.key(Key::Y, Modifiers::COMMAND);
    }
    assert!((y(&ink(&desk)[0]) - moved).abs() < 0.1);

    assert!(desk.app.word.as_ref().unwrap().dirty);
    desk.app.smart_save();
    assert!(
        !desk.app.word.as_ref().unwrap().dirty,
        "{:?}",
        desk.app.toast
    );
    let mut again = Desk::open(&path);
    std::fs::remove_file(&path).unwrap();
    assert_eq!(again.text(), desk.text());
    assert!((y(&ink(&again)[0]) - moved).abs() < 0.1);
    again.settle();
    assert!(again.is_ink(350., moved));
}

#[test]
fn tools_change_the_ink_of_a_word_file() {
    let path = word_file(BODY);
    let mut desk = Desk::open(&path);
    std::fs::remove_file(&path).unwrap();
    let points = |desk: &Desk| -> Vec<Vec<(f64, f64)>> {
        let items = desk.app.current_page().items.iter();
        let points = items.map(|it| match &**it {
            Item::Stroke { points, .. } => points.iter().map(|p| (p.x, p.y)).collect(),
            _ => unreachable!(),
        });
        points.collect()
    };
    let line =
        |y: f64| -> Vec<(f64, f64)> { (0..=20).map(|i| (200. + 10. * i as f64, y)).collect() };
    desk.app.tool = ActiveTool::Pen;
    desk.drag(&line(300.));
    desk.drag(&line(330.));
    assert_eq!(
        points(&desk).len(),
        2,
        "{:?} {:?}",
        points(&desk),
        desk.app.toast
    );
    let ids = |desk: &Desk| -> Vec<String> {
        let items = desk.app.current_page().items.iter();
        items.map(|it| it.id().unwrap().into()).collect()
    };
    let known = ids(&desk);
    // A tap selects one line, and then it moves without the other.
    desk.app.tool = ActiveTool::Lasso;
    desk.drag(&[(300., 330.), (300., 330.)]);
    assert_eq!(desk.app.selection.len(), 1);
    desk.drag(&[(300., 330.), (310., 360.), (320., 400.)]);
    assert_eq!(desk.app.selection.len(), 1, "still selected");
    let now = points(&desk);
    assert_eq!(now.len(), 2);
    assert!((now[0][0].1 - 300.).abs() < 0.1, "{now:?}");
    assert!((now[1][0].1 - 400.).abs() < 0.1 && (now[1][0].0 - 220.).abs() < 0.5);
    desk.settle();
    assert!(desk.is_ink(300., 300.) && desk.is_ink(300., 400.) && !desk.is_ink(300., 330.));
    desk.app.undo();
    assert_eq!(ids(&desk), known);
    assert!((points(&desk)[1][0].1 - 330.).abs() < 0.1);

    // The pixel eraser cuts a line, and then its parts are taken one by one.
    desk.app.tool = ActiveTool::PixelEraser;
    desk.drag(&[(300., 280.), (300., 300.), (300., 315.)]);
    assert_eq!(points(&desk).len(), 3);
    desk.settle();
    assert!(!desk.is_ink(300., 300.) && desk.is_ink(250., 300.) && desk.is_ink(300., 330.));
    desk.app.tool = ActiveTool::ObjectEraser;
    desk.drag(&[(250., 300.), (250., 300.)]);
    assert_eq!(points(&desk).len(), 2);
    desk.settle();
    assert!(!desk.is_ink(250., 300.) && desk.is_ink(350., 300.));

    // What a swipe takes is one step, and it is gone at once.
    let at = desk.at(350., 290.);
    desk.button(at, true);
    for y in 0..10 {
        let at = desk.at(350., 290. + 5. * y as f64);
        desk.frame(vec![Event::PointerMoved(at)]);
    }
    desk.settle();
    assert!(!desk.is_ink(350., 300.) && !desk.is_ink(350., 330.));
    let at = desk.at(350., 335.);
    desk.button(at, false);
    assert!(points(&desk).is_empty());
    desk.app.undo();
    assert_eq!(points(&desk).len(), 2);
    // A shape becomes ink.
    desk.app.tool = ActiveTool::Shape;
    desk.app.shape_kind = ShapeKind::Rect;
    desk.drag(&[(100., 500.), (150., 550.), (200., 600.)]);
    desk.settle();
    assert_eq!(points(&desk).len(), 3);
    assert!(desk.is_ink(100., 550.) && desk.is_ink(150., 600.) && !desk.is_ink(150., 550.));
}

#[test]
fn lines_drawn_in_a_row_are_steps_of_their_own() {
    let path = word_file(BODY);
    let mut desk = Desk::open(&path);
    std::fs::remove_file(&path).unwrap();
    desk.app.tool = ActiveTool::Pen;
    // The first two are near to each other and one object in the file, the third is another one.
    let lines = [300., 330., 600.].map(|y| [(200., y), (250., y), (300., y)]);
    for line in &lines {
        desk.drag(line);
    }
    let seen = |desk: &Desk| [300., 330., 600.].map(|y| desk.is_ink(250., y));
    assert_eq!(desk.session().ink_count(), 0, "the pen may go on at once");
    assert_eq!(seen(&desk), [true; 3]);
    let count = |desk: &Desk| desk.app.current_page().items.len();
    for left in [2, 1, 0] {
        desk.app.undo();
        assert_eq!(count(&desk), left);
        desk.settle();
        assert_eq!(seen(&desk), [left > 0, left > 1, false]);
    }
    for left in [1, 2, 3] {
        desk.app.redo();
        assert_eq!(count(&desk), left);
    }
    desk.settle();
    assert_eq!(seen(&desk), [true; 3]);

    // Text that is typed before the lines are in the document does not lose them.
    desk.drag(&[(200., 460.), (250., 460.), (300., 460.)]);
    desk.app.tool = ActiveTool::Text;
    desk.click("body", 0, 0);
    desk.write("x");
    assert_eq!((desk.session().ink_on(0).len(), count(&desk)), (3, 4));
    desk.settle();
    assert_eq!(seen(&desk), [true; 3]);
    assert!(desk.is_ink(250., 460.));
}

#[test]
fn text_is_selected_formatted_and_typed_in_a_cell() {
    let path = word_file(BODY);
    let mut desk = Desk::open(&path);
    std::fs::remove_file(&path).unwrap();
    desk.app.tool = ActiveTool::Text;
    desk.click("body", 0, 5);
    let shift = Modifiers::SHIFT;
    desk.key(Key::ArrowRight, shift);
    desk.key(Key::ArrowRight, shift);
    desk.key(Key::B, Modifiers::COMMAND);
    let look = |desk: &Desk| {
        desk.app
            .word
            .as_ref()
            .unwrap()
            .text
            .as_ref()
            .unwrap()
            .style
            .clone()
    };
    assert!(look(&desk).bold);
    desk.key(Key::ArrowRight, Modifiers::NONE);
    desk.key(Key::ArrowRight, Modifiers::NONE);
    assert!(!look(&desk).bold);
    // Chosen without a selection, it is for the letters typed next.
    desk.key(Key::I, Modifiers::COMMAND);
    desk.write("xy");
    assert!(look(&desk).italic);
    assert!(
        desk.text().starts_with("One two xythree"),
        "{}",
        desk.text()
    );
    // An input method changes what it shows until it is done.
    for text in ["t", "ti", "tiê", "tiế"] {
        desk.frame(vec![Event::Ime(egui::ImeEvent::Preedit(text.into()))]);
    }
    desk.frame(vec![Event::Ime(egui::ImeEvent::Commit("tiếng ".into()))]);
    assert!(
        desk.text().starts_with("One two xytiếng three"),
        "{}",
        desk.text()
    );
    // Vietnamese keyboard programs of Windows delete and type again.
    desk.write("a");
    desk.key(Key::Backspace, Modifiers::NONE);
    desk.write("â");
    assert!(
        desk.text().starts_with("One two xytiếng âthree"),
        "{}",
        desk.text()
    );

    let cell = desk.session().stories()[1].clone();
    desk.click(&cell, 0, 4);
    desk.write("!");
    desk.key(Key::Enter, Modifiers::NONE);
    desk.write("more");
    assert!(
        desk.text().contains("|left!\nmore|right"),
        "{}",
        desk.text()
    );
    desk.key(Key::A, Modifiers::COMMAND);
    desk.key(Key::Delete, Modifiers::NONE);
    assert!(desk.text().contains("||right"), "{}", desk.text());

    // The keys of tools are letters here, and tools again after Escape.
    desk.key(Key::P, Modifiers::NONE);
    assert_eq!(desk.app.tool, ActiveTool::Text);
    desk.key(Key::Escape, Modifiers::NONE);
    assert!(desk.app.word.as_ref().unwrap().text.is_none());
}

/// Works at random and checks that nothing is lost when the file is saved and opened again.
/// `FREEINK_WORD=<folder>` takes the Word files in there, and `FREEINK_ROUNDS` does more of it.
const LINE: [(f64, f64); 4] = [(400., 100.), (430., 101.), (460., 100.), (500., 100.)];

#[test]
fn a_line_is_kept_when_its_page_leaves_the_view_at_once() {
    let page = "<w:p><w:r><w:t>Text</w:t></w:r></w:p><w:p><w:r><w:br w:type=\"page\"/></w:r></w:p>";
    let path = word_file(&page.repeat(7));
    let mut desk = Desk::open(&path);
    desk.app.tool = ActiveTool::Pen;
    desk.drag(&LINE);
    desk.app.go_to_page(6);
    desk.settle();
    desk.app.go_to_page(0);
    desk.settle();
    assert_eq!(desk.app.current_page().items.len(), 1);
    std::fs::remove_file(&path).unwrap();
}

#[test]
fn typing_goes_on_between_the_same_letters_when_ink_comes_and_goes() {
    let path = word_file(BODY);
    let mut desk = Desk::open(&path);
    desk.app.tool = ActiveTool::Pen;
    desk.drag(&LINE);
    desk.app.tool = ActiveTool::Text;
    desk.click("body", 0, 3); // the line is not in the document yet
    desk.write("x");
    desk.settle();
    desk.write("y");
    assert!(
        desk.text().starts_with("Onexy two three\n"),
        "{}",
        desk.text()
    );
    let gone = desk.app.current_page().items[0].id().unwrap().to_owned();
    desk.app.selection = [gone].into();
    desk.app.delete_selection();
    desk.write("z");
    assert!(
        desk.text().starts_with("Onexyz two three\n"),
        "{}",
        desk.text()
    );
    std::fs::remove_file(&path).unwrap();
}

#[test]
fn an_edit_that_fails_halfway_leaves_the_text_as_it_was() {
    let body = r#"<w:p><w:r><w:t>One two</w:t><w:br w:type="page"/><w:t>three</w:t></w:r></w:p>"#;
    let path = word_file(body);
    let mut desk = Desk::open(&path);
    desk.app.tool = ActiveTool::Text;
    desk.app.toast = None;
    desk.click("body", 0, 0);
    desk.write("x");
    let all = |desk: &Desk| {
        let (from, to) = desk.session().ends("body").unwrap();
        desk.session().text(&from, &to).unwrap()
    };
    let before = all(&desk);
    desk.key(Key::ArrowRight, Modifiers::SHIFT);
    // The first line can be put there. The paragraph cannot be split for the second one.
    desk.frame(vec![Event::Paste("a\nb".into())]);
    assert!(desk.app.toast.is_some());
    assert_eq!(all(&desk), before);
    desk.write("y");
    desk.key(Key::Z, Modifiers::COMMAND);
    assert_eq!(all(&desk), before);
    // One that fails at once takes nothing else with it.
    let failed = desk
        .app
        .edit_word(Edit::Other, |_| Err::<(), _>(WordError::Damaged));
    assert!(failed.is_none() && all(&desk) == before);
    desk.key(Key::Z, Modifiers::COMMAND);
    assert_eq!(all(&desk), before[1..]);
    std::fs::remove_file(path).unwrap();
}

#[test]
fn keys_that_wait_are_typed_in_their_order() {
    let path = word_file(BODY);
    let mut desk = Desk::open(&path);
    desk.app.tool = ActiveTool::Text;
    desk.click("body", 0, 3);
    let key = |key| Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: true,
        modifiers: Modifiers::NONE,
    };
    let text = |text: &str| Event::Text(text.into());
    let (enter, back) = (key(Key::Enter), key(Key::Backspace));
    desk.frame(vec![
        enter.clone(),
        enter.clone(),
        text("a"),
        back,
        enter,
        text("b"),
    ]);
    assert!(
        desk.text().starts_with("One\n\n\nb two three\n"),
        "{}",
        desk.text()
    );
    std::fs::remove_file(&path).unwrap();
}

#[test]
fn accents_and_buttons_do_not_change_how_typed_letters_look() {
    let path = word_file(BODY);
    let mut desk = Desk::open(&path);
    desk.app.tool = ActiveTool::Text;
    let bold = |desk: &Desk, from: u32, to: u32| {
        let session = desk.session();
        let paragraph = session.paragraphs("body").unwrap()[0].id.clone();
        let at = |offset| Place {
            story: "body".into(),
            paragraph: paragraph.clone(),
            offset,
        };
        session.style(&at(from), &at(to)).unwrap().bold
    };
    desk.click("body", 0, 3);
    desk.app.format_word(freeink_word::Change::Bold(true));
    // As the keyboard programs of Windows write "đi": the letter is erased and written again.
    desk.write("d");
    desk.key(Key::Backspace, Modifiers::NONE);
    desk.write("đi");
    let ime = |desk: &mut Desk, event| {
        desk.frame(vec![Event::Ime(event)]);
    };
    for (word, text) in [("n", "Oneđin"), ("nh", "Oneđinh"), ("nhé", "Oneđinhé")] {
        ime(&mut desk, egui::ImeEvent::Preedit(word.into()));
        assert!(desk.text().starts_with(text), "{}", desk.text());
    }
    ime(&mut desk, egui::ImeEvent::Commit("nhé".into()));
    assert!(bold(&desk, 3, 8) && !bold(&desk, 0, 3) && !bold(&desk, 8, 9));
    ime(&mut desk, egui::ImeEvent::Commit(" ".into()));
    ime(&mut desk, egui::ImeEvent::Commit("a".into()));
    desk.app.undo();
    assert!(desk.text().starts_with("Oneđinhé  two"), "{}", desk.text());

    // A click on a button takes the keyboard only for a moment.
    desk.click("body", 0, 3);
    desk.button(pos2(700., 5.), true);
    desk.button(pos2(700., 5.), false);
    desk.frame(vec![]);
    desk.write("p");
    assert!(desk.text().starts_with("Onepđinhé"), "{}", desk.text());
    desk.app.show_shortcuts = true;
    desk.frame(vec![]);
    let before = desk.text();
    desk.write("q");
    assert_eq!(desk.text(), before);
    std::fs::remove_file(&path).unwrap();
}

#[test]
fn a_selection_goes_past_a_table_and_a_pasted_part_stays_cut() {
    let path = word_file(BODY);
    let mut desk = Desk::open(&path);
    desk.app.tool = ActiveTool::Text;
    desk.click("body", 1, 0);
    for _ in 0..2 {
        desk.key(Key::ArrowDown, Modifiers::SHIFT);
    }
    let out = desk.frame(vec![Event::Copy]);
    let copied = &out.platform_output.commands;
    assert!(
        matches!(&copied[..], [egui::OutputCommand::CopyText(t)] if t.starts_with("Second\n")),
        "{copied:?}"
    );

    // Ink that was cut in a note, under the mark of the eraser.
    let dots = (0..40).map(|i| serde_json::json!({"x": 300 + i * 5, "y": 60, "p": 0.5}));
    let line = serde_json::json!({
        "kind": "stroke", "id": "cut", "width": 12, "points": dots.collect::<Vec<_>>(),
        "erasures": [{"width": 20, "points": [{"x": 400, "y": 20}, {"x": 400, "y": 100}]}],
    });
    let line: Item = serde_json::from_value(line).unwrap();
    desk.app.paste_items(&[line.into()]);
    desk.settle();
    assert_eq!(desk.app.current_page().items.len(), 2);
    assert!(desk.is_ink(385., 60.) && desk.is_ink(415., 60.) && !desk.is_ink(400., 60.));
    std::fs::remove_file(&path).unwrap();
}

#[test]
fn random_work_on_word_files_is_saved() {
    let rounds = std::env::var("FREEINK_ROUNDS").map_or(60, |n| n.parse().unwrap());
    let mut files = Vec::new();
    if let Some(folder) = std::env::var_os("FREEINK_WORD") {
        for entry in std::fs::read_dir(folder).unwrap() {
            let path =
                std::env::temp_dir().join(format!("freeink-{}.docx", crate::state::new_id()));
            let from = entry.unwrap().path();
            std::fs::copy(&from, &path).unwrap();
            files.push((from, path));
        }
    } else {
        files.push((PathBuf::from("the small file"), word_file(BODY)));
    }
    files.sort();
    let mut failed = Vec::new();
    for (i, (name, path)) in files.iter().enumerate() {
        let work = || random_work(path, i as u64 + 1, rounds);
        if let Err(crash) = std::panic::catch_unwind(std::panic::AssertUnwindSafe(work)) {
            let text = crash.downcast_ref::<String>().cloned();
            failed.push((name, text.unwrap_or_default()));
        }
        let _ = std::fs::remove_file(path);
    }
    assert!(failed.is_empty(), "{failed:#?}");
}

fn random_work(path: &std::path::Path, seed: u64, rounds: usize) {
    use ActiveTool::*;
    let more = std::env::var("FREEINK_SEED").map_or(0, |n| n.parse().unwrap());
    let mut random = Random((seed + more) * 7919);
    let mut app = app();
    app.import_path(path);
    if app.word.is_none() {
        return; // it became a note
    }
    drop(app);
    let mut desk = Desk::open(path);
    let opened = desk.text();
    let mut log = Vec::new();
    for _ in 0..rounds {
        let what = random.next(12);
        let place =
            |random: &mut Random| pos2(random.within(300., 1400.), random.within(160., 860.));
        log.push(format!("{what} {:?}", desk.app.tool));
        match what {
            0 | 1 => {
                let tools = [
                    Pen,
                    Highlighter,
                    ObjectEraser,
                    PixelEraser,
                    Lasso,
                    Shape,
                    Text,
                ];
                desk.app.tool = tools[random.next(tools.len())];
            }
            2..=4 => {
                desk.time += 0.5 * random.next(2) as f64;
                let mut pos = place(&mut random);
                desk.button(pos, true);
                for _ in 0..random.next(12) {
                    pos += vec2(random.within(-40., 40.), random.within(-25., 25.));
                    desk.frame(vec![Event::PointerMoved(pos)]);
                }
                desk.button(pos, false);
            }
            5 | 6 => {
                let words = ["a", "Tiếng Việt ", "x\ny", "😀", " ", "\t"];
                desk.frame(vec![Event::Text(words[random.next(words.len())].into())]);
            }
            7 | 8 => {
                use Key::*;
                let keys = [
                    Backspace, Delete, Enter, ArrowLeft, ArrowRight, ArrowUp, ArrowDown, Home, End,
                ];
                let key = keys[random.next(keys.len())];
                let shift = [Modifiers::NONE, Modifiers::SHIFT, Modifiers::CTRL];
                desk.key(key, shift[random.next(3)]);
            }
            9 => {
                let keys = [Key::B, Key::I, Key::U, Key::Z, Key::Z, Key::Y, Key::A];
                desk.key(keys[random.next(keys.len())], Modifiers::COMMAND);
            }
            10 => match random.next(6) {
                0 => desk.app.undo(),
                1 => desk.app.redo(),
                2 => desk.app.duplicate_selection(),
                3 => desk.app.delete_selection(),
                4 => desk.app.select_all(),
                _ => {
                    let items = desk.app.selected_items();
                    if !items.is_empty() {
                        desk.app.paste_items(&items);
                    }
                }
            },
            _ => {
                let wheel = Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    delta: vec2(0., random.within(-900., 600.)),
                    modifiers: Modifiers::NONE,
                };
                desk.frame(vec![Event::PointerMoved(pos2(800., 500.)), wheel]);
            }
        }
        let word = desk.app.word.as_ref().unwrap();
        assert!(desk.app.current_page_idx < word.note.pages.len());
    }
    // Everything on all pages, once here and once in a new start.
    let ink = |desk: &Desk| {
        let session = desk.session();
        let mut all = Vec::new();
        for story in session.stories() {
            for (_, letters) in session.letters_of_all().unwrap() {
                all.push(letters.matches('\u{FFF9}').count());
            }
            all.push(story.len());
        }
        all
    };
    desk.app.toast = None;
    desk.app.word.as_mut().unwrap().dirty = true;
    desk.app.smart_save();
    let saved = desk.app.current_link().is_some_and(|l| !l.dirty);
    assert!(saved, "{:?} after {log:?}", desk.app.toast);
    let again = Desk::open(path);
    assert_eq!(again.text(), desk.text(), "after {log:?}");
    assert_eq!(ink(&again), ink(&desk), "after {log:?}");
    // The engine keeps 100 steps.
    if rounds < 90 {
        while desk.app.can_undo() {
            desk.app.undo();
        }
        assert_eq!(desk.text(), opened, "undone after {log:?}");
    }
}
