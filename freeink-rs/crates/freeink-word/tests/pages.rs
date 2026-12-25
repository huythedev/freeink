//! What is seen on the pages: ink where it was drawn, and the caret between the letters.

mod common;

use common::*;
use freeink_core::Item;
use freeink_render::fontdb::{Database, Source};
use freeink_render::{render_page, ExportBackground, RenderResources};
use freeink_word::{pages_to_print, Change, Move, Place, Session, WordError};

fn open(body: &str) -> Session {
    open_file(file(body))
}

fn open_file(file: Vec<u8>) -> Session {
    let mut db = Database::new();
    db.load_system_fonts();
    let mut session = Session::open(file).unwrap();
    session.start_view(db, || {}).unwrap();
    session
}

/// A pen line from a point on the page.
fn line(x: f64, y: f64) -> Item {
    let text = format!(
        r##"{{"kind":"stroke","tool":"pen","color":"#1144dd","width":3,"points":[[{x},{y},0.5],[{},{},0.5]]}}"##,
        x + 40.0,
        y + 6.0
    );
    serde_json::from_str(&text).unwrap()
}

fn starts(session: &Session, page: usize) -> Vec<(f64, f64)> {
    let strokes = session.ink_on(page).into_iter().flat_map(|(_, s)| s);
    let starts = strokes.map(|s| match s {
        Item::Stroke { points, .. } => (points[0].x, points[0].y),
        _ => panic!("only strokes"),
    });
    starts.collect()
}

fn near(a: (f64, f64), b: (f64, f64)) -> bool {
    (a.0 - b.0).abs() < 0.2 && (a.1 - b.1).abs() < 0.2
}

#[test]
fn ink_stays_where_it_was_drawn_and_follows_its_paragraph() {
    let mut session = open(BODY);
    let second = place(&session, "body", 1, 0);
    let caret = session.view().unwrap().caret(&second).unwrap();
    session.step();
    session
        .draw(0, &[vec![line(300.0, caret.y + 5.0)]])
        .unwrap();
    assert!(near(starts(&session, 0)[0], (300.0, caret.y + 5.0)));

    // A line that is near belongs to the same object, and one step back takes only it away.
    session.step();
    session
        .draw(0, &[vec![line(320.0, caret.y + 15.0)]])
        .unwrap();
    assert_eq!(session.ink_on(0).len(), 1);
    assert!(near(starts(&session, 0)[1], (320.0, caret.y + 15.0)));
    session.undo();
    session.layout().unwrap();
    assert_eq!(starts(&session, 0).len(), 1);

    // New text above moves the ink by as much as its paragraph.
    session.step();
    let first = place(&session, "body", 0, 0);
    session.insert_text(&first, "New\nlines\n").unwrap();
    session.layout().unwrap();
    let after = session.view().unwrap().caret(&second).unwrap();
    assert!(after.y > caret.y + 20.0);
    assert!(near(starts(&session, 0)[0], (300.0, after.y + 5.0)));

    // The saved file shows the same.
    let mut again = open_file(session.save().unwrap());
    assert!(near(starts(&again, 0)[0], (300.0, after.y + 5.0)));

    // Ink from a file can be changed, too.
    let (key, mut strokes) = again.ink_on(0).remove(0);
    freeink_core::move_item(&mut strokes[0], 30.0, 10.0);
    again.redraw(0, &key, strokes).unwrap();
    assert!(near(starts(&again, 0)[0], (330.0, after.y + 15.0)));
    let (key, _) = again.ink_on(0).remove(0);
    again.redraw(0, &key, Vec::new()).unwrap();
    assert!(again.ink_on(0).is_empty());
    assert!(!body(&again.save().unwrap()).contains("contentPart"));
}

#[test]
fn ink_can_be_drawn_in_a_cell_and_beside_a_long_paragraph() {
    let long =
        "<w:p><w:r><w:t>many words </w:t></w:r></w:p>".replace("many", &"many ".repeat(3000));
    let cell = "<w:tbl><w:tblPr/><w:tblGrid><w:gridCol w:w=\"4000\"/></w:tblGrid><w:tr><w:tc><w:p><w:r><w:t>Cell</w:t></w:r></w:p></w:tc></w:tr></w:tbl>";
    let mut session = open(&format!("{cell}{long}"));
    assert!(session.view().unwrap().page_count() > 2);
    for (page, x, y) in [(0, 110.0, 100.0), (1, 200.0, 300.0), (0, 500.0, 700.0)] {
        session.step();
        session.show(page..page + 2).unwrap();
        session.draw(page, &[vec![line(x, y)]]).unwrap();
        let found = starts(&session, page);
        assert!(found.iter().any(|s| near(*s, (x, y))), "{page} {found:?}");
    }
    let saved = Session::open(session.save().unwrap()).unwrap();
    assert_eq!(saved.ink_count(), 3);
}

#[test]
fn a_page_is_drawn_with_its_ink() {
    let mut session = open(BODY);
    session.draw(0, &[vec![line(300.0, 500.0)]]).unwrap();
    session.paint(0, 2.0, &[]);
    let page = session.view().unwrap().wait().unwrap();
    let blue = |x: u32, y: u32| {
        let at = ((y * page.width + x) * 4) as usize;
        page.pixels[at + 2] > page.pixels[at].saturating_add(60)
    };
    let (width, height) = session.view().unwrap().page_size(0);
    assert_eq!(page.width, (width * 2.0).ceil() as u32);
    assert_eq!(page.height, (height * 2.0).ceil() as u32);
    assert!(blue(640, 1006) && !blue(640, 1040));

    let key = session.ink_on(0).remove(0).0;
    session.paint(0, 1.0, &[key]);
    let page = session.view().unwrap().wait().unwrap();
    let mut colors = page.pixels.chunks(4);
    assert!(!colors.any(|p| p[2] > p[0].saturating_add(60)));

    // The color behind the letters has no gaps between them.
    let (from, _) = session.ends("body").unwrap();
    let to = Place {
        offset: 5,
        ..from.clone()
    };
    let color = Change::Highlight(Some("#00FF00".into()));
    session.format(&from, &to, &color).unwrap();
    session.layout().unwrap();
    session.paint(0, 1.7, &[]);
    let view = session.view().unwrap();
    let (page, area) = (view.wait().unwrap(), view.boxes(&from, &to)[0].1);
    let [left, right, middle] =
        [area.x, area.x + area.w, area.y + area.h / 2.0].map(|v| (v * 1.7) as usize);
    let green = |y: usize| {
        let row = &page.pixels[(y * page.width as usize + left + 2) * 4..];
        let mut row = row.chunks(4).take(right - left - 4);
        row.all(|p| p[..3] == [0, 255, 0])
    };
    assert!((middle - 20..middle).any(green));
}

/// How dark the parts of a picture are that is 816 dots wide, each 12 dots wide and high.
fn darkness(pixels: &[u8]) -> Vec<f64> {
    let dots = pixels.as_chunks::<4>().0;
    let mut parts = vec![0.0; 68 * (dots.len() / 816 / 12)];
    for (i, dot) in dots.iter().enumerate() {
        if let Some(part) = parts.get_mut(i / 816 / 12 * 68 + i % 816 / 12) {
            *part += (255.0 - f64::from(dot[1])) / (144.0 * 255.0);
        }
    }
    parts
}

#[test]
fn a_printed_page_looks_like_the_one_on_the_screen() {
    let wide = r#"<w:p><w:pPr><w:sectPr><w:pgSz w:w="16838" w:h="11906" w:orient="landscape"/></w:sectPr></w:pPr><w:r><w:rPr><w:highlight w:val="yellow"/></w:rPr><w:t>Bài tập số một ⇒ kết quả</w:t></w:r></w:p>"#;
    let body = format!("{wide}{BODY}");
    let mut session = open(&body);
    for page in 0..2 {
        session.draw(page, &[vec![line(300.0, 500.0)]]).unwrap();
    }
    let file = session.save().unwrap();
    // The same fonts, which must not be put into a file now.
    let mut locked = Database::new();
    let mut fonts = Database::new();
    fonts.load_system_fonts();
    for face in fonts.faces() {
        let single = !matches!(&face.source, Source::File(path) if path.extension().is_some_and(|e| e == "ttc"));
        let known = ["Arial", "Liberation Sans", "DejaVu Sans"];
        if !single || !known.contains(&face.families[0].0.as_str()) {
            continue;
        }
        let bytes = fonts.with_face_data(face.id, |data, _| data.to_vec());
        let mut bytes = bytes.unwrap();
        let number = |at: usize| u32::from_be_bytes(bytes[at..at + 4].try_into().unwrap());
        let tables = u16::from_be_bytes([bytes[4], bytes[5]]) as usize;
        let mut records = (0..tables).map(|i| 12 + 16 * i);
        let record = records.find(|&at| &bytes[at..at + 4] == b"OS/2").unwrap();
        let rights = number(record + 8) as usize + 8;
        bytes[rights..rights + 2].copy_from_slice(&[0, 2]);
        locked.load_font_data(bytes);
    }

    let mut resources = RenderResources::new();
    for (fonts, id, letters) in [(fonts, "a", true), (locked, "b", false)] {
        let pages = pages_to_print(file.clone(), fonts, id).unwrap();
        assert_eq!(pages.len(), 2);
        let pdf = pages[0].pdf.as_ref().unwrap().data.as_ref().unwrap();
        let has_letters = pdf.windows(10).any(|w| w == b"/FontFile2");
        assert_eq!(has_letters, letters);
        assert!(pages[0].height() < 600.0 && pages[1].height() > 1100.0);
        for (i, page) in pages.iter().enumerate() {
            let paper = ExportBackground::Paper;
            let printed = render_page(page, 1.0, paper, &mut resources).unwrap();
            if let Some(folder) = std::env::var_os("FREEINK_KEEP_PRINT") {
                let name = std::path::Path::new(&folder).join(format!("{id}{i}.png"));
                printed.save_png(name).unwrap();
            }
            session.show(i..i + 1).unwrap();
            let (width, _) = session.view().unwrap().page_size(i);
            session.paint(i, 815.9 / width as f32, &[]); // rounded up
            let seen = session.view().unwrap().wait().unwrap();
            assert_eq!(seen.width, 816);
            let (printed, seen) = (darkness(printed.data()), darkness(&seen.pixels));
            assert!(seen.iter().any(|part| *part > 0.1));
            let other = printed.iter().zip(&seen).map(|(a, b)| (a - b).abs());
            let most = other.fold(0.0, f64::max);
            assert!(most < 0.15, "page {i} of {id}: {most}");
        }
    }
}

#[test]
fn letters_in_a_text_box_have_a_font_too() {
    let mut db = Database::new();
    db.load_system_fonts();
    let known = |f: &(String, _)| ["Segoe UI Symbol", "Apple Symbols"].contains(&f.0.as_str());
    if !db.faces().any(|f| f.families.iter().any(known)) {
        return; // without a font for arrows there is nothing to test
    }
    // Letters without a font all look the same.
    let picture = |letters: &str| {
        let xml = format!(
            r#"<w:p><w:r><mc:AlternateContent xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006"><mc:Choice Requires="wps"><w:drawing><wp:anchor xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing" distT="0" distB="0" distL="0" distR="0" simplePos="0" relativeHeight="1" behindDoc="0" locked="0" layoutInCell="1" allowOverlap="1"><wp:simplePos x="0" y="0"/><wp:positionH relativeFrom="page"><wp:posOffset>1000000</wp:posOffset></wp:positionH><wp:positionV relativeFrom="page"><wp:posOffset>1000000</wp:posOffset></wp:positionV><wp:extent cx="1500000" cy="700000"/><wp:wrapNone/><wp:docPr id="1" name="Box"/><a:graphic xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"><a:graphicData uri="http://schemas.microsoft.com/office/word/2010/wordprocessingShape"><wps:wsp xmlns:wps="http://schemas.microsoft.com/office/word/2010/wordprocessingShape"><wps:cNvSpPr txBox="1"/><wps:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="1500000" cy="700000"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></wps:spPr><wps:txbx><w:txbxContent><w:p><w:r><w:t>{letters}</w:t></w:r></w:p></w:txbxContent></wps:txbx><wps:bodyPr/></wps:wsp></a:graphicData></a:graphic></wp:anchor></w:drawing></mc:Choice></mc:AlternateContent></w:r></w:p>"#
        );
        let mut session = open(&xml);
        session.paint(0, 1.0, &[]);
        session.view().unwrap().wait().unwrap().pixels
    };
    assert!(picture("⇐⇐") != picture("⇒⇒"));
}

#[test]
fn the_caret_moves_through_the_text_and_past_ink() {
    let mut session = open(BODY);
    session.draw(0, &[vec![line(300.0, 500.0)]]).unwrap();
    let (first, last) = session.ends("body").unwrap();
    for (way, back, from) in [
        (Move::Right, Move::Left, &first),
        (Move::WordRight, Move::WordLeft, &first),
    ] {
        let mut place = from.clone();
        let mut places = vec![place.clone()];
        loop {
            let next = session.moved(&place, way, 0.0).unwrap();
            if next == place {
                break;
            }
            places.push(next.clone());
            place = next;
        }
        assert_eq!(place, last);
        let mut steps = 0;
        while place != first && steps < places.len() {
            place = session.moved(&place, back, 0.0).unwrap();
            steps += 1;
        }
        assert_eq!((place, steps), (first.clone(), places.len() - 1));
    }
    let caret = session.view().unwrap().caret(&first).unwrap();
    let down = session.moved(&first, Move::Down, caret.x).unwrap();
    assert_ne!(down.paragraph, first.paragraph);
    assert_eq!(session.moved(&down, Move::Up, caret.x).unwrap(), first);
    let end = session.moved(&first, Move::LineEnd, 0.0).unwrap();
    assert_eq!(session.text(&first, &end).unwrap(), "Title");
    assert_eq!(session.moved(&end, Move::LineStart, 0.0).unwrap(), first);
    // Deleting backwards joins paragraphs, and never takes ink that is not seen here.
    let second = place(&session, "body", 1, 0);
    session.erase(&second, true, false).unwrap();
    assert_eq!(session.paragraphs("body").unwrap()[0].id, first.paragraph);
    session.layout().unwrap();
    assert_eq!(session.ink_on(0).len(), 1);
}

#[test]
fn text_is_formatted_and_saved() {
    let session = open(BODY);
    let (from, _) = session.ends("body").unwrap();
    let to = Place {
        offset: 3,
        ..from.clone()
    };
    let changes = [
        Change::Bold(true),
        Change::Italic(true),
        Change::Underline(true),
        Change::Size(13.5),
        Change::Color("#ff0000".into()),
        Change::Font("Georgia".into()),
        Change::Highlight(Some("#FBE7C3".into())),
        Change::Align("center"),
    ];
    for change in &changes {
        session.format(&from, &to, change).unwrap();
    }
    let style = session.style(&from, &to).unwrap();
    assert!(style.bold && style.italic && style.underline);
    assert_eq!(
        (style.size, style.color.as_deref()),
        (Some(13.5), Some("#ff0000"))
    );
    assert_eq!(style.highlight.as_deref(), Some("#FBE7C3"));
    assert_eq!(
        (style.align, style.font.as_deref()),
        ("center", Some("Georgia"))
    );
    let saved = session.save().unwrap();
    let again = Session::open(saved).unwrap();
    let (from, _) = again.ends("body").unwrap();
    let to = Place {
        offset: 3,
        ..from.clone()
    };
    assert_eq!(again.style(&from, &to).unwrap(), style);
    for change in [
        Change::Bold(false),
        Change::Italic(false),
        Change::Underline(false),
        Change::Highlight(None),
    ] {
        again.format(&from, &to, &change).unwrap();
    }
    let plain = Session::open(again.save().unwrap()).unwrap();
    let (from, _) = plain.ends("body").unwrap();
    let to = Place {
        offset: 3,
        ..from.clone()
    };
    let style = plain.style(&from, &to).unwrap();
    assert!(!style.bold && !style.italic && !style.underline);
    assert_eq!(style.highlight, None);
    // What a style turns on can be turned off.
    let heading =
        r#"<w:p><w:pPr><w:pStyle w:val="Heading1"/></w:pPr><w:r><w:t>Title</w:t></w:r></w:p>"#;
    let session = Session::open(file(heading)).unwrap();
    let (from, to) = session.ends("body").unwrap();
    assert!(session.style(&from, &to).unwrap().bold);
    session.format(&from, &to, &Change::Bold(false)).unwrap();
    let again = Session::open(session.save().unwrap()).unwrap();
    let (from, to) = again.ends("body").unwrap();
    assert!(!again.style(&from, &to).unwrap().bold);
    // A paragraph with a tracked change is locked.
    let session = open(BODY);
    let end = session.ends("body").unwrap().1;
    let first = session.ends("body").unwrap().0;
    let all = session.format(&first, &end, &Change::Bold(true));
    assert!(matches!(all, Err(WordError::Locked)));
}

#[test]
fn a_new_empty_paragraph_is_as_high_as_with_letters() {
    let mut session = open(BODY);
    let (first, _) = session.ends("body").unwrap();
    let end = Place {
        offset: 5,
        ..first.clone()
    };
    let new = session.split(&end).unwrap();
    session.layout().unwrap();
    let after = |s: &Session| {
        let place = place(s, "body", 2, 0);
        s.view().unwrap().caret(&place).unwrap().y
    };
    let empty = after(&session);
    let again = open_file(session.save().unwrap());
    assert!((after(&again) - empty).abs() < 0.1);
    session.insert_text(&new, "x").unwrap();
    session.layout().unwrap();
    assert!((after(&session) - empty).abs() < 0.1);

    // In front of large letters, too.
    let big = r#"<w:p><w:r><w:rPr><w:sz w:val="96"/></w:rPr><w:t>Big</w:t></w:r></w:p>"#;
    let mut session = open(big);
    session.split(&place(&session, "body", 0, 0)).unwrap();
    session.layout().unwrap();
    let again = open_file(session.save().unwrap());
    let y = |session: &Session| {
        let second = place(session, "body", 1, 0);
        session.view().unwrap().caret(&second).unwrap().y
    };
    assert_eq!(y(&again), y(&session));
}

#[test]
fn ink_is_seen_in_a_cell_with_space_between_its_paragraphs() {
    let paragraph = |n: u8| {
        format!(
            r#"<w:p><w:pPr><w:contextualSpacing/><w:spacing w:before="240" w:after="360"/></w:pPr><w:r><w:t>Cell {n}</w:t></w:r></w:p>"#
        )
    };
    let body = format!(
        r#"<w:tbl><w:tblPr/><w:tblGrid><w:gridCol w:w="9000"/></w:tblGrid><w:tr><w:tc><w:tcPr><w:tcW w:w="9000" w:type="dxa"/></w:tcPr>{}{}{}</w:tc></w:tr></w:tbl><w:p><w:r><w:t>End</w:t></w:r></w:p>"#,
        paragraph(1),
        paragraph(2),
        paragraph(3)
    );
    let mut session = open(&body);
    let last = place(&session, "body:t0:r0c0", 2, 0);
    let y = session.view().unwrap().caret(&last).unwrap().y;
    let keys = session.draw(0, &[vec![line(300.0, y + 5.0)]]).unwrap();
    assert!(keys[0].is_some());
    assert!(near(starts(&session, 0)[0], (300.0, y + 5.0)));
}

#[test]
fn deleting_letters_leaves_the_ink_of_their_paragraph() {
    let text = |t: &str| format!("<w:p><w:r><w:t>{t}</w:t></w:r></w:p>");
    let mut session = open(&[text("First"), text("Middle"), text("Last")].concat());
    let place = |session: &Session, i: usize, offset| Place {
        story: "body".into(),
        paragraph: session.paragraphs("body").unwrap()[i].id.clone(),
        offset,
    };
    for i in 0..3 {
        let at = place(&session, i, 0);
        session
            .insert_ink(&at, vec![line(0., 0.)], (1., 2.))
            .unwrap();
    }
    let state = |session: &Session| {
        let (from, to) = session.ends("body").unwrap();
        let letters = session.letters_of_all().unwrap();
        let ink = letters.iter().map(|(_, t)| t.matches('\u{FFF9}').count());
        (session.text(&from, &to).unwrap(), ink.sum::<usize>())
    };
    // The first letter, which the ink is in front of.
    let caret = session.behind_letters(&place(&session, 0, 0), 1).unwrap();
    session.step();
    session.erase(&caret, true, false).unwrap();
    assert_eq!(state(&session), ("irst\nMiddle\nLast".into(), 3));
    // The paragraph in between goes with its ink.
    let from = session.behind_letters(&place(&session, 0, 0), 2).unwrap();
    let to = session.behind_letters(&place(&session, 2, 0), 2).unwrap();
    session.step();
    session.delete(&from, &to).unwrap();
    assert_eq!(state(&session), ("irst".into(), 2));
    assert!(session.undo() && session.undo());
    assert_eq!(state(&session), ("First\nMiddle\nLast".into(), 3));
}

#[test]
fn deleting_a_line_end_leaves_the_ink_of_the_line() {
    let body = "<w:p><w:r><w:t>One</w:t></w:r></w:p><w:p/><w:p/><w:p/><w:sectPr/>";
    let mut session = open(body);
    let blank = place(&session, "body", 1, 0);
    let at = session.view().unwrap().caret(&blank).unwrap();
    let ink = vec![stroke("pen")];
    session.insert_ink(&blank, ink, (at.x, at.y)).unwrap();
    let lines = session.paragraphs("body").unwrap().len();
    // In front of the ink, where a click in the line puts the caret.
    session.erase(&blank, false, false).unwrap();
    assert_eq!(session.paragraphs("body").unwrap().len(), lines - 1);
    assert_eq!(session.letters_of_all().unwrap()[1].1.chars().count(), 1);
}

#[test]
fn arrows_leave_a_table_row_that_goes_over_two_pages() {
    let long = "word ".repeat(2500);
    let table = format!(
        "<w:tbl><w:tblPr/><w:tblGrid><w:gridCol w:w=\"4000\"/></w:tblGrid><w:tr><w:tc><w:p><w:r><w:t>{long}</w:t></w:r></w:p></w:tc></w:tr></w:tbl><w:p><w:r><w:t>Last</w:t></w:r></w:p><w:sectPr/>"
    );
    let mut session = open(&table);
    let count = session.view().unwrap().page_count();
    session.show(0..count).unwrap();
    let last = place(&session, "body", 0, 0);
    let mut at = session.moved(&last, Move::Start, 0.0).unwrap();
    assert_ne!(at.story, "body", "the document starts in the table");
    let caret = |at: &freeink_word::Place| session.view().unwrap().caret(at).unwrap();
    for way in [Move::Down, Move::Up] {
        for _ in 0..500 {
            let next = session.moved(&at, way, caret(&at).x).unwrap();
            if next == at {
                break;
            }
            let (a, b) = (caret(&at), caret(&next));
            let on = ((a.page, a.y as i64) < (b.page, b.y as i64)) == (way == Move::Down);
            assert!(on, "{way:?} from {a:?} to {b:?}");
            at = next;
        }
        let page = caret(&at).page;
        assert_eq!(page, if way == Move::Down { count - 1 } else { 0 });
        assert_eq!(at.story == "body", way == Move::Down);
    }
}
