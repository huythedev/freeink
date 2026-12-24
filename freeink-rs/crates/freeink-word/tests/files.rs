//! Whole files: opened, edited, saved and opened again.

mod common;

use common::*;
use freeink_core::Item;
use freeink_word::{Session, WordError};

#[test]
fn a_file_without_edits_is_the_same_file() {
    let original = file(BODY);
    let session = Session::open(original.clone()).unwrap();
    assert_eq!(session.save().unwrap(), original);
    session.step();
    session
        .insert_text(&place(&session, "body", 0, 0), "x")
        .unwrap();
    assert!(session.undo());
    assert_eq!(session.save().unwrap(), original);
}

#[test]
fn only_the_edited_letters_change() {
    let original = file(BODY);
    let session = Session::open(original.clone()).unwrap();
    let at = place(&session, "body", 1, 6);
    session.insert_text(&at, "<ệ>").unwrap();
    let saved = session.save().unwrap();
    let expected = body(&original).replace(
        "<w:rPr><w:b/><w:x w:y=\"z\"/></w:rPr><w:t>bold</w:t>",
        "<w:rPr><w:b/><w:x w:y=\"z\"/></w:rPr><w:t xml:space=\"preserve\">bo&lt;ệ&gt;ld</w:t>",
    );
    assert_eq!(body(&saved), expected);
    for name in [
        "custom/unknown.bin",
        "word/styles.xml",
        "[Content_Types].xml",
    ] {
        assert_eq!(part(&saved, name), part(&original, name), "{name}");
    }
}

#[test]
fn cells_and_new_paragraphs_are_saved() {
    let session = Session::open(file(BODY)).unwrap();
    session
        .insert_text(&place(&session, "body:t0:r0c1", 0, 5), "!")
        .unwrap();
    // The offset counts the table in front of this paragraph.
    let after = place(&session, "body", 2, 0);
    session.insert_text(&after, "New\n").unwrap();
    session
        .insert_text(&place(&session, "body", 0, 5), "\nNext")
        .unwrap();
    let text = body(&session.save().unwrap());
    assert!(text.contains("right!"), "{text}");
    let (table, new) = (text.find("</w:tbl>").unwrap(), text.find(">New<").unwrap());
    assert!(table < new && new < text.find(">After<").unwrap(), "{text}");
    // It has the style of the heading that it came out of.
    let next = text.find(">Next<").unwrap();
    let paragraph = text[..next].rfind("<w:p>").unwrap();
    assert!(text[paragraph..next].contains("Heading1"), "{text}");
}

#[test]
fn joined_paragraphs_keep_how_their_letters_look() {
    let session = Session::open(file(BODY)).unwrap();
    let (from, to) = (place(&session, "body", 0, 5), place(&session, "body", 1, 0));
    session.delete(&from, &to).unwrap();
    let text = body(&session.save().unwrap());
    // The heading is large and bold, and these letters were not.
    let one = text.find(">One <").unwrap();
    let run = &text[text[..one].rfind("<w:r ").unwrap()..one];
    assert!(
        run.contains(r#"<w:b w:val="0"/>"#) && run.contains(r#"<w:sz w:val="22"/>"#),
        "{run}"
    );
    assert!(text.contains(r#"<w:bookmarkStart w:id="0" w:name="here"/>"#));
}

#[test]
fn text_that_is_not_understood_is_locked_but_can_have_ink() {
    let mut session = Session::open(file(BODY)).unwrap();
    let at = place(&session, "body", 3, 2);
    assert!(session.is_locked(&at));
    assert!(matches!(
        session.insert_text(&at, "x"),
        Err(WordError::Locked)
    ));
    session
        .insert_ink(&at, vec![stroke("pen")], (1.0, 2.0))
        .unwrap();
    let text = body(&session.save().unwrap());
    assert!(text.contains(r#"<w:ins w:id="9" w:author="A""#) && text.contains("w14:contentPart"));
}

#[test]
fn ink_and_text_have_one_history_and_are_saved_together() {
    let original = file(BODY);
    let mut session = Session::open(original.clone()).unwrap();
    session.step();
    let at = place(&session, "body", 1, 3);
    session
        .insert_ink(&at, vec![stroke("pen")], (20.0, 30.0))
        .unwrap();
    session.step();
    session
        .insert_text(&place(&session, "body", 0, 0), "Above ")
        .unwrap();
    let saved = session.save().unwrap();

    let again = Session::open(saved.clone()).unwrap();
    assert_eq!(again.ink_count(), 1);
    let [Item::Stroke { points, tool, .. }] = again.strokes("w0").unwrap() else {
        panic!("one stroke");
    };
    assert_eq!((points.len(), tool), (3, &freeink_ink::InkTool::Pen));
    assert!((points[2].x - 85.0).abs() < 0.05 && (points[1].p - 0.9).abs() < 0.001);
    assert_eq!((points[0].tx, points[0].ty), (10.0, -20.0));
    assert!(part(&saved, "word/ink/ink1.xml")
        .unwrap()
        .contains("<inkml:ink"));

    // Editing the text again leaves the ink exactly as it was.
    again
        .insert_text(&place(&again, "body", 1, 0), "x")
        .unwrap();
    let ink = |file: &[u8]| {
        let text = body(file);
        let (a, b) = ("<mc:AlternateContent", "</mc:AlternateContent>");
        text[text.find(a).unwrap()..text.find(b).unwrap()].to_owned()
    };
    assert_eq!(ink(&again.save().unwrap()), ink(&saved));

    assert!(session.undo() && session.undo() && !session.undo());
    assert_eq!(session.save().unwrap(), original);
    assert!(session.redo());
    assert_eq!(
        Session::open(session.save().unwrap()).unwrap().ink_count(),
        1
    );
}

#[test]
fn deleted_ink_takes_its_parts_along() {
    let mut session = Session::open(file(BODY)).unwrap();
    let at = place(&session, "body", 0, 0);
    session
        .insert_ink(&at, vec![stroke("highlighter")], (0.0, 0.0))
        .unwrap();
    let session = Session::open(session.save().unwrap()).unwrap();
    // The ink goes with its whole paragraph.
    let (from, to) = (place(&session, "body", 0, 0), place(&session, "body", 1, 0));
    session.delete(&from, &to).unwrap();
    let saved = session.save().unwrap();
    assert!(!body(&saved).contains("contentPart") && !body(&saved).contains(">Title<"));
    assert!(part(&saved, "word/ink/ink1.xml").is_none());
    assert!(!part(&saved, "[Content_Types].xml")
        .unwrap()
        .contains("ink1"));
    assert!(!part(&saved, "word/_rels/document.xml.rels")
        .unwrap()
        .contains("rIdInk"));
}

#[test]
fn files_that_are_not_word_are_refused() {
    for bad in [&b""[..], b"hello", &file("")[..40]] {
        assert!(Session::open(bad.to_vec()).is_err());
    }
    assert!(Session::open(file("<w:p>")).is_err());
}
