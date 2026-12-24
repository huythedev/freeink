//! Room for answers under the questions: Enter, blank lines and ink, where Word has numbers,
//! breaks, symbols and content controls.

mod common;

use common::*;
use freeink_word::{Session, WordError};

const NUMBER: &str = r#"<w:numPr><w:ilvl w:val="0"/><w:numId w:val="1"/></w:numPr>"#;
const PAGE: &str = r#"<w:r><w:br w:type="page"/></w:r>"#;
const SECTION: &str = r#"<w:sectPr><w:type w:val="nextPage"/></w:sectPr>"#;

fn paragraph(properties: &str, content: &str) -> String {
    format!("<w:p><w:pPr>{properties}</w:pPr>{content}</w:p>")
}

fn text(text: &str) -> String {
    format!(r#"<w:r><w:t xml:space="preserve">{text}</w:t></w:r>"#)
}

/// The body after `edit`, without the text around it. The file has to open again.
fn edited(body_xml: &str, edit: impl FnOnce(&mut Session)) -> String {
    let mut session = Session::open(file(body_xml)).unwrap();
    edit(&mut session);
    let saved = session.save().unwrap();
    let whole = body(&saved);
    let start = whole.find("<w:body>").unwrap() + "<w:body>".len();
    whole[start..whole.find("</w:body>").unwrap()].to_owned()
}

/// Enter at a place of the text, several times.
fn enter(session: &Session, at: (usize, u32), times: usize) {
    let mut at = place(session, "body", at.0, at.1);
    for _ in 0..times {
        at = session.split(&at).unwrap();
    }
}

#[test]
fn blank_lines_under_a_numbered_question_have_no_number() {
    let own = paragraph(&format!("{NUMBER}<w:pageBreakBefore/>"), &text("One"));
    let question = own.clone() + &paragraph(NUMBER, &text("Two"));
    let saved = edited(&question, |s| enter(s, (0, 3), 2));
    assert_eq!(saved.matches(NUMBER).count(), 2, "{saved}");
    assert!(saved.starts_with(&own), "{saved}");
    let none = r#"<w:pageBreakBefore w:val="0"/><w:numPr><w:numId w:val="0"/></w:numPr>"#;
    assert_eq!(saved.matches(none).count(), 2, "{saved}");
    // Enter between the letters makes another question, as in Word.
    let saved = edited(&question, |s| enter(s, (1, 1), 1));
    assert_eq!(saved.matches(NUMBER).count(), 3, "{saved}");
}

#[test]
fn a_question_keeps_its_number_when_the_blank_line_before_it_goes() {
    let lines = paragraph("", &text("Intro")) + "<w:p/><w:p/>" + &paragraph(NUMBER, &text("One"));
    let less = lines.replacen("<w:p/>", "", 1);
    let saved = edited(&lines, |s| {
        let (blank, question) = (place(s, "body", 2, 0), place(s, "body", 3, 0));
        let caret = s.delete(&blank, &question).unwrap();
        assert_eq!(caret, place(s, "body", 2, 0));
    });
    assert_eq!(saved, less);
}

#[test]
fn room_at_the_end_of_a_section_stays_in_it() {
    let last = paragraph(SECTION, &text("Last"));
    let lines = last.clone() + &paragraph("", &text("Next"));
    let saved = edited(&lines, |s| enter(s, (0, 4), 2));
    let (word, end) = (saved.find("Last").unwrap(), saved.find(SECTION).unwrap());
    assert_eq!(saved.matches(SECTION).count(), 1, "{saved}");
    assert_eq!(saved[word..end].matches("</w:p>").count(), 2, "{saved}");
    // Backspace gives the end of the section back.
    let saved = edited(&lines, |s| {
        enter(s, (0, 4), 1);
        let (from, to) = (place(s, "body", 0, 4), place(s, "body", 1, 0));
        s.delete(&from, &to).unwrap();
    });
    assert_eq!(saved, lines);
    let session = Session::open(file(&lines)).unwrap();
    let next = place(&session, "body", 1, 0);
    let joined = session.delete(&place(&session, "body", 0, 4), &next);
    assert!(matches!(joined, Err(WordError::Locked)));
}

#[test]
fn the_break_of_a_page_stays_with_its_letters() {
    let lines = paragraph("", &text("One")) + &paragraph("", &(PAGE.to_owned() + &text("Two")));
    // In front of the letters, the room is on the page before.
    let saved = edited(&lines, |s| {
        let at = place(s, "body", 1, 0);
        let at = s.split(&at).unwrap();
        s.insert_text(&at, "Now ").unwrap();
        s.insert_text(&place(s, "body", 1, 0), "room").unwrap();
    });
    let find = |what: &str| saved.find(what).unwrap_or_else(|| panic!("{what} {saved}"));
    let page = find(r#"w:type="page""#);
    assert!(find("room") < page && page < find("Now "), "{saved}");
    // A page that ends between letters cannot be shown there, so there is no Enter.
    let middle = text("One") + PAGE + &text("Two");
    let session = Session::open(file(&paragraph("", &middle))).unwrap();
    let end = place(&session, "body", 0, 6);
    assert!(matches!(session.split(&end), Err(WordError::Locked)));
}

#[test]
fn text_beside_a_symbol_has_the_font_of_the_text() {
    let symbol = r#"<w:r><w:sym w:font="Symbol" w:char="F0DE"/></w:r>"#;
    let lines = paragraph("", &(text("a ") + symbol));
    for (at, typed) in [(3, "x"), (2, "x"), (3, "\nx"), (2, "\nx"), (0, "x")] {
        let saved = edited(&lines, |s| {
            s.insert_text(&place(s, "body", 0, at), typed).unwrap();
        });
        assert!(!saved.contains("w:rFonts"), "{at} {typed:?} {saved}");
        assert_eq!(saved.matches(r#"w:char="F0DE""#).count(), 1, "{saved}");
    }
}

#[test]
fn room_below_the_last_table_or_control_is_saved() {
    let control = format!(
        "<w:sdt><w:sdtContent>{}</w:sdtContent></w:sdt>",
        paragraph("", &text("One"))
    );
    let end = "<w:sectPr/>";
    let saved = edited(&(control.clone() + end), |s| {
        let last = s.paragraphs("body").unwrap().pop().unwrap();
        let at = place(s, "body", s.paragraphs("body").unwrap().len() - 1, last.end);
        s.insert_ink(&at, vec![stroke("pen")], (5.0, 5.0)).unwrap();
        let at = s.split(&at).unwrap();
        s.insert_text(&at, "Answer").unwrap();
    });
    let new = &saved[control.len()..];
    assert!(
        saved.starts_with(&control) && saved.ends_with(end),
        "{saved}"
    );
    let (ink, answer) = (new.find("contentPart"), new.find("Answer"));
    assert!(ink.is_some() && ink < answer, "{new}");
    assert_eq!(edited(&(control.clone() + end), |_| {}), control + end);
}

#[test]
fn ink_in_line_with_the_text_keeps_its_place() {
    let with_ink = edited(&paragraph("", &text("before after")), |s| {
        s.insert_ink(&place(s, "body", 0, 0), vec![stroke("pen")], (5.0, 5.0))
            .unwrap();
    });
    // What Word makes of it with "In Line with Text".
    let (from, to) = (
        with_ink.find("<w:r><mc:").unwrap(),
        with_ink.rfind("<w:r><w:t").unwrap(),
    );
    let mut ink = with_ink[from..to].to_owned();
    while let Some(start) = ink.find("<wp:anchor") {
        let size = start + ink[start..].find("<wp:extent").unwrap();
        ink.replace_range(start..size, "<wp:inline>");
    }
    let ink = ink
        .replace("</wp:anchor>", "</wp:inline>")
        .replace("<wp:wrapNone/>", "");
    assert!(ink.contains("<wp:inline>"), "{ink}");
    let part_names = [
        "word/ink/ink1.xml",
        "word/_rels/document.xml.rels",
        "[Content_Types].xml",
    ];
    let mut session = Session::open(file(&paragraph("", &text("before after")))).unwrap();
    let first = place(&session, "body", 0, 0);
    session
        .insert_ink(&first, vec![stroke("pen")], (5.0, 5.0))
        .unwrap();
    let whole = session.save().unwrap();
    assert!(part_names.iter().all(|n| part(&whole, n).is_some()));
    let mut parts = ooxml_opc::unzip_parts(&whole).unwrap();
    let line = paragraph("", &(text("before ") + &ink + &text(" after")));
    for (name, bytes) in &mut parts {
        if name == "word/document.xml" {
            let old = String::from_utf8(bytes.clone()).unwrap();
            *bytes = old.replace(&with_ink, &line).into_bytes();
        }
    }
    let session = Session::open(ooxml_opc::rezip_parts(&parts).unwrap()).unwrap();
    assert_eq!(session.ink_count(), 1);
    session
        .insert_text(&place(&session, "body", 0, 0), "!")
        .unwrap();
    let saved = body(&session.save().unwrap());
    let places = ["before", "contentPart", " after"].map(|w| saved.find(w).unwrap());
    assert!(places.is_sorted(), "{places:?} {saved}");
}

#[test]
fn equations_stay_when_room_is_made_beside_them() {
    let math = r#"<m:oMath xmlns:m="http://schemas.openxmlformats.org/officeDocument/2006/math"><m:f><m:num><m:r><m:t>1</m:t></m:r></m:num><m:den><m:r><m:t>x</m:t></m:r></m:den></m:f></m:oMath>"#;
    let math_type = r#"<w:r><w:object><v:shape xmlns:v="urn:schemas-microsoft-com:vml" id="s1" style="width:72pt;height:18pt"/><o:OLEObject xmlns:o="urn:schemas-microsoft-com:office:office" Type="Embed" ProgID="Equation.DSMT4" ShapeID="s1" DrawAspect="Content" ObjectID="_1"/></w:object></w:r>"#;
    for equation in [math, math_type] {
        let question = text("Solve ") + equation;
        for content in [question.clone(), question + &text(" now")] {
            let lines = paragraph("", &content) + &paragraph("", &text("Next"));
            for at in [0, 3, 6, 7] {
                let saved = edited(&lines, |s| {
                    enter(s, (0, at), 2);
                    s.insert_text(&place(s, "body", 1, 0), "x = 1").unwrap();
                });
                // The run around it may be shared with the text.
                let bare = equation
                    .trim_start_matches("<w:r>")
                    .trim_end_matches("</w:r>");
                assert_eq!(saved.matches(bare).count(), 1, "{at} {saved}");
                assert!(saved.contains("x = 1") && saved.contains("Next"), "{saved}");
            }
        }
    }
}
