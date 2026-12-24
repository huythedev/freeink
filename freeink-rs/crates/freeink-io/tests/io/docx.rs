//! Word files that become an ordinary note, when they cannot be edited in place.

use super::*;

/// Import a Word file with these parts. Also returns how many pictures are missing.
fn import(parts: &[(&str, &[u8])]) -> (Note, usize) {
    let path = temp_file("import.docx");
    let mut zip = ZipWriter::new(std::fs::File::create(&path).unwrap());
    for (name, content) in parts {
        zip.start_file(*name, SimpleFileOptions::default()).unwrap();
        zip.write_all(content).unwrap();
    }
    zip.finish().unwrap();
    let imported = import_docx_file(&path, &mut TextEngine::new()).unwrap();
    assert_eq!(
        imported.0.title,
        path.file_stem().unwrap().to_str().unwrap()
    );
    std::fs::remove_file(path).unwrap();
    imported
}

/// As Word Online and the Vietnamese Word write it: with another name for the main part, and
/// with translated names for the styles.
#[test]
fn docx_pictures_stay_between_their_paragraphs() {
    let png = |w, h| {
        let mut png = std::io::Cursor::new(Vec::new());
        image::DynamicImage::new_rgb8(w, h)
            .write_to(&mut png, image::ImageFormat::Png)
            .unwrap();
        png.into_inner()
    };
    let relation = |id: &str, kind: &str, target: &str| {
        format!(r#"<Relationship Id="{id}" Type="http://x/{kind}" Target="{target}"/>"#)
    };
    let picture = |id: &str, dots: u32| {
        format!(
            r#"<w:drawing><wp:inline><wp:extent cx="{}" cy="1"/><a:blip r:embed="{id}"/></wp:inline></w:drawing>"#,
            dots * 9525
        )
    };
    let document = format!(
        r#"<w:document><w:body>
        <w:p><w:pPr><w:pStyle w:val="u1"/></w:pPr><w:r><w:t>Đầu đề</w:t></w:r></w:p>
        <w:p><w:r><w:t>before</w:t>{}<w:t>after</w:t></w:r></w:p>
        <w:p><w:r><mc:AlternateContent><mc:Choice>{}</mc:Choice><mc:Fallback>{}</mc:Fallback>
          </mc:AlternateContent></w:r></w:p>
        <w:p><w:r><w:pict><v:imagedata r:id="p1"/></w:pict>{}{}</w:r></w:p>
        <w:p><w:r>{}{}</w:r></w:p>
        </w:body></w:document>"#,
        picture("p1", 400),
        picture("p2", 9000),
        picture("p2", 9000),
        picture("emf", 100),
        picture("gone", 100),
        picture("thin", 1),
        picture("flat", 400),
    );
    let main = relation("a", "officeDocument", "/word/document2.xml");
    let parts = [
        relation("s", "styles", "styles.xml"),
        relation("p1", "image", "media/1.png"),
        relation("p2", "image", "/word/media/1.png"),
        relation("emf", "image", "media/2.emf"),
        relation("thin", "image", "media/3.png"),
        relation("flat", "image", "media/4.png"),
    ];
    let styles = r#"<w:styles><w:style w:styleId="Binhthng"><w:name w:val="Normal"/></w:style>
        <w:style w:styleId="u1"><w:name w:val="heading 1"/></w:style></w:styles>"#;
    let (note, missing) = import(&[
        ("_rels/.rels", main.as_bytes()),
        ("word/_rels/document2.xml.rels", parts.concat().as_bytes()),
        ("word/document2.xml", document.as_bytes()),
        ("word/styles.xml", styles.as_bytes()),
        ("word/media/1.png", &png(200, 100)),
        ("word/media/2.emf", b"not a picture"),
        ("word/media/3.png", &png(1, 4000)),
        ("word/media/4.png", &png(4000, 1)),
    ]);
    assert_eq!(missing, 2);
    let items = note.pages.iter().flat_map(|p| &p.items);
    let seen: Vec<_> = items
        .map(|item| match &**item {
            Item::Text { text, weight, .. } => format!("{text} {weight}"),
            Item::Image { w, h, .. } => format!("{w} x {h}"),
            _ => unreachable!(),
        })
        .collect();
    let expected = [
        "Đầu đề 600",
        "before 400",
        "400 x 200",
        "after 400",
        "706 x 353", // never wider than the page
        "200 x 100",
        "1 x 926", // a line as a picture is never thinner than a saved note may have it
        "400 x 1",
    ];
    assert_eq!(seen, expected);
}

#[test]
fn docx_lists_keep_their_numbers_and_tables_their_rows() {
    let level = |i: u32, start: u32, format: &str, text: &str| {
        format!(
            r#"<w:lvl w:ilvl="{i}"><w:start w:val="{start}"/><w:numFmt w:val="{format}"/><w:lvlText w:val="{text}"/></w:lvl>"#
        )
    };
    let numbering = format!(
        r#"<w:numbering><w:abstractNum w:abstractNumId="7">{}{}{}</w:abstractNum>
        <w:abstractNum w:abstractNumId="8">{}{}{}</w:abstractNum>
        <w:num w:numId="1"><w:abstractNumId w:val="7"/></w:num>
        <w:num w:numId="2"><w:abstractNumId w:val="7"/><w:lvlOverride w:ilvl="0"><w:startOverride w:val="1"/></w:lvlOverride></w:num>
        <w:num w:numId="3"><w:abstractNumId w:val="8"/></w:num></w:numbering>"#,
        level(0, 4, "decimal", "%1."),
        level(1, 1, "lowerLetter", "%1.%2)"),
        level(2, 9, "upperRoman", "%3 -"),
        level(0, 1, "bullet", "\u{f0b7}"),
        level(1, 1, "bullet", "–"),
        level(2, 1, "none", ""),
    );
    let in_list = |list: u32, level: u32, text: &str| {
        format!(
            r#"<w:p><w:pPr><w:numPr><w:ilvl w:val="{level}"/><w:numId w:val="{list}"/></w:numPr></w:pPr><w:r><w:t>{text}</w:t></w:r></w:p>"#
        )
    };
    let styled = |more: &str, text: &str| {
        format!(
            r#"<w:p><w:pPr><w:pStyle w:val="gach"/>{more}</w:pPr><w:r><w:t>{text}</w:t></w:r></w:p>"#
        )
    };
    // Not the order that Word uses, but some programs do.
    let style_last = |more: &str, text: &str| {
        format!(
            r#"<w:p><w:pPr>{more}<w:pStyle w:val="gach"/></w:pPr><w:r><w:t>{text}</w:t></w:r></w:p>"#
        )
    };
    let long = "layout ".repeat(50);
    let old_list =
        r#"<w:pPrChange><w:pPr><w:numPr><w:numId w:val="1"/></w:numPr></w:pPr></w:pPrChange>"#;
    let moved = in_list(1, 0, "").replace("</w:pPr>", "<w:rPr><w:moveFrom/></w:rPr></w:pPr>");
    let body = [
        in_list(1, 0, "four"),
        in_list(1, 1, "a"),
        in_list(1, 1, "b"),
        in_list(1, 2, "nine"),
        in_list(1, 0, ""), // takes the five
        moved,
        in_list(1, 0, "six"),
        in_list(1, 1, "again"),
        in_list(2, 0, "one"),
        in_list(1, 0, "two"),
        in_list(3, 0, "dot"),
        styled("", "dash"),
        styled(r#"<w:numPr><w:numId w:val="0"/></w:numPr>"#, "no list"),
        styled(old_list, "still a dash"),
        style_last(r#"<w:numPr><w:ilvl w:val="0"/><w:numId w:val="3"/></w:numPr>"#, "own list"),
        style_last(r#"<w:numPr><w:numId w:val="0"/></w:numPr>"#, "again no list"),
        in_list(3, 2, "nothing"),
        in_list(99, 0, "unknown"),
        "<w:tbl><w:tr><w:tc><w:p><w:r><w:t>A</w:t></w:r></w:p><w:p><w:r><w:t>B</w:t></w:r></w:p></w:tc>\
         <w:tc><w:p/></w:tc><w:tc><w:tbl><w:tr><w:tc><w:p><w:r><w:t>C</w:t></w:r></w:p></w:tc></w:tr></w:tbl></w:tc></w:tr>\
         <w:tr><w:tc><w:p/></w:tc></w:tr></w:tbl><w:p><w:r><w:t>after</w:t></w:r></w:p>".into(),
        format!(
            "<w:tbl><w:tr><w:tc>{}{}</w:tc></w:tr></w:tbl>",
            in_list(1, 0, "x"),
            in_list(1, 0, &long)
        ),
    ];
    let document = format!(
        "<w:document><w:body>{}</w:body></w:document>",
        body.concat()
    );
    let styles = r#"<w:styles><w:style w:styleId="gach"><w:pPr><w:numPr><w:ilvl w:val="1"/><w:numId w:val="3"/></w:numPr></w:pPr></w:style></w:styles>"#;
    let relations = r#"<Relationship Id="n" Type="http://x/numbering" Target="numbering.xml"/><Relationship Id="s" Type="http://x/styles" Target="styles.xml"/>"#;
    let (note, _) = import(&[
        ("word/document.xml", document.as_bytes()),
        ("word/_rels/document.xml.rels", relations.as_bytes()),
        ("word/numbering.xml", numbering.as_bytes()),
        ("word/styles.xml", styles.as_bytes()),
    ]);
    let items = note.pages.iter().flat_map(|p| &p.items);
    let seen: Vec<_> = items
        .map(|item| match &**item {
            Item::Text { text, x, .. } => format!("{}{text}", " ".repeat((x - 55.0) as usize / 26)),
            _ => unreachable!(),
        })
        .collect();
    let expected = [
        "4. four",
        " 4.a) a",
        " 4.b) b",
        "  IX - nine",
        "6. six",
        " 6.a) again",
        "1. one",
        "2. two",
        "• dot",
        " – dash",
        "no list",
        " – still a dash",
        "• own list",
        "again no list",
        "  nothing",
        "unknown",
        "A B |  | C",
        "after",
        "3. x",
        &format!("4. {}", long.trim()),
    ];
    assert_eq!(seen, expected);
}

#[test]
fn docx_formulas_become_text() {
    let run = |text: &str| format!("<m:r><m:rPr/><m:t>{text}</m:t></m:r>");
    let part = |name: &str, inside: &str| format!("<m:{name}>{inside}</m:{name}>");
    let look = |name: &str, value: &str| format!(r#"<m:{name} m:val="{value}"/>"#);
    let e = |text: &str| part("e", &run(text));
    let power = |base: &str, n: &str| part("sSup", &(e(base) + &part("sup", &run(n))));
    let root = part("rad", &(part("deg", "") + &e("x + 1")));
    let fraction = |top: &str, bottom: &str| part("f", &(part("num", top) + &part("den", bottom)));
    let limit = part("limLow", &(e("lim") + &part("lim", &run("x→0"))));
    let sum = [
        part("naryPr", &look("chr", "∑")),
        part("sub", &run("i=1")),
        part("sup", &run("n")),
        e("i"),
    ];
    let lines = part("eqArr", &(e("x+y=1") + &e("x−y=2")));
    let ends = part("dPr", &(look("begChr", "{") + &look("endChr", "")));
    let index = part("sSub", &(e("H") + &part("sub", &run("2"))));
    let deep = "<m:e>".repeat(70_000) + &run("deep") + &"</m:e>".repeat(70_000);
    let half = fraction(&run("1"), &run("2"));
    let power_of = |base: &str, n: &str| part("sSup", &(part("e", base) + &part("sup", &run(n))));
    let root_of = |inside: &str| part("rad", &part("e", inside));
    let bar = part("barPr", &look("pos", "top")) + &e("A");
    let arrow = part("groupChrPr", &look("chr", "→")) + &e("Δ");
    let choice = part("eqArr", &(e("−x, &amp;x&lt;0") + &e("x, &amp;x≥0")));
    let new_line = "<m:r><w:br/></m:r>";
    let was = format!("<w:del>{}</w:del><w:ins>{}</w:ins>", run("2"), run("3"));
    let function =
        |name: &str, inside: &str| part("func", &(part("fName", &run(name)) + &part("e", inside)));
    let before = |sup: &str, sub: &str, text: &str| {
        let small = part("sub", &run(sub)) + &part("sup", &run(sup));
        part("sPre", &(small + &e(text)))
    };
    let third = part("rad", &(part("deg", &run("3")) + &e("x")));
    let bars = "<m:bar><m:e>".repeat(24) + &run("AB") + &"</m:e></m:bar>".repeat(24);
    let word = r#"<m:r><w:t>x</w:t><w:noBreakHyphen/><w:t>1</w:t></m:r>"#;
    let cases = [
        (run("3") + &before("1", "0", "n"), "3 ¹₀n"),
        (before("A", "Z", "X"), "^A_Z X"),
        (part("d", &e("x+1")) + &third, "(x+1) ³√x"),
        (run("x·") + &third, "x·³√x"),
        (
            run("x") + &function("sin", &run("x")) + &function("cos", &run("y")),
            "x sin x cos y",
        ),
        (function("cos²", &half) + &run("/3"), "cos² (1/2)/3"),
        (run("1/") + &half + &run("/3"), "1/(1/2)/3"),
        (half.clone() + &run("!"), "(1/2)!"),
        (bars, "A\u{332}B\u{332}"),
        (word.into(), "x-1"),
        // What would look like other numbers or another formula.
        (run("2") + &half, "2 1/2"),
        (half.clone() + &half + &run("5"), "1/2 1/2 5"),
        (half.clone() + &run("x"), "1/2 x"),
        (half.clone() + &run("(x+1)"), "1/2 (x+1)"),
        (fraction(&run("1"), &run("2x")), "1/(2x)"),
        (power_of(&half, "2"), "(1/2)²"),
        (power_of(&root_of(&run("x")), "2"), "(√x)²"),
        (root_of(&power("x", "2")), "√(x²)"),
        (root_of(&run("2")) + &run("x"), "√2 x"),
        (power_of(&power("x", "2"), "3"), "(x²)³"),
        (power("e", "x") + &run("y"), "e^x y"),
        (run("P(") + &part("bar", &bar) + &run(")"), "P(A\u{305})"),
        (run("A") + &part("groupChr", &arrow) + &run("B"), "A →(Δ) B"),
        (choice, "−x, x<0; x, x≥0"),
        (run("x=1") + new_line + &run("2y=3"), "x=1\n2y=3"),
        (part("sSup", &(e("x") + &part("sup", &was))), "x³"),
        (
            run("y = ") + &power("x", "3") + &run(" − 3x &lt; 1"),
            "y = x³ − 3x < 1",
        ),
        (fraction(&run("a+b"), &run("2")), "(a+b)/2"),
        (fraction(&root, &power("x", "n+1")), "(√(x + 1))/(x^(n+1))"),
        (part("nary", &sum.concat()), "∑_(i=1)^n i"),
        (
            part("func", &(part("fName", &limit) + &e("x"))),
            "lim_(x→0) x",
        ),
        (part("d", &(ends + &part("e", &lines))), "{x+y=1; x−y=2"),
        (index + &run("O"), "H₂O"),
        (part("d", &e("a, b")), "(a, b)"),
        (deep, "deep"),
    ];
    let body = cases.iter().map(|(formula, _)| {
        format!("<w:p><w:r><w:t>Cho </w:t></w:r><m:oMath>{formula}</m:oMath><w:r><w:t> nhé</w:t></w:r></w:p>")
    });
    let (note, _) = import(&[("word/document.xml", body.collect::<String>().as_bytes())]);
    let items = note.pages.iter().flat_map(|p| &p.items);
    let texts = items.map(|item| match &**item {
        Item::Text { text, .. } => text.to_string(),
        _ => String::new(),
    });
    let wanted = cases.iter().map(|(_, text)| format!("Cho {text} nhé"));
    assert_eq!(texts.collect::<Vec<_>>(), wanted.collect::<Vec<_>>());
}

#[test]
fn docx_formulas_keep_their_lines_and_pictures() {
    let run = |text: &str| format!("<m:r><m:t>{text}</m:t></m:r>");
    let formula = |inside: &str| format!("<m:oMath>{inside}</m:oMath>");
    let picture = r#"<m:r><w:drawing><a:blip r:embed="gone"/></w:drawing></m:r>"#;
    let body = [
        "<m:oMathPara>".into(),
        formula(&run("x=1")),
        formula(&(run("y=") + picture)),
        "</m:oMathPara>".into(),
        format!("<w:del>{}</w:del>", formula(&run("old"))),
        "<w:moveFrom><w:r><w:t>moved</w:t></w:r></w:moveFrom>".into(),
    ];
    // The last one is in no paragraph.
    let body = format!("<w:p>{}</w:p>{}", body.concat(), formula(&run("z=2")));
    let (note, missing) = import(&[("word/document.xml", body.as_bytes())]);
    assert_eq!((note.pages[0].items.len(), missing), (2, 1));
    for (item, wanted) in note.pages[0].items.iter().zip(["x=1\ny=", "z=2"]) {
        assert!(matches!(&**item, Item::Text { text, .. } if text == wanted));
    }
}

#[test]
fn docx_footnotes_follow_the_text() {
    let relation = |kind: &str, target: &str| {
        format!(r#"<Relationship Id="{target}" Type="http://x/{kind}" Target="{target}.xml"/>"#)
    };
    let note = |kind: &str, id: i32, inside: &str| {
        format!(r#"<w:{kind} w:id="{id}"><w:p><w:r><w:{kind}Ref/>{inside}</w:r></w:p></w:{kind}>"#)
    };
    let named = |kind: &str, id: i32| format!(r#"<w:{kind}Reference w:id="{id}"/>"#);
    let text = |text: &str| format!("<w:t>{text}</w:t>");
    let document = [
        "<w:p><w:r>".into(),
        text("Hai"),
        named("footnote", 7),
        text(", ba"),
        named("endnote", 7),
        text(", hai"),
        named("footnote", 7),
        text(", mất"),
        named("footnote", 99),
        "</w:r></w:p>".into(),
        // Named only in what was deleted.
        format!("<w:p><w:del>{}</w:del></w:p>", named("footnote", 8)),
    ];
    let again = text(" chú &amp; thích") + &named("footnote", 7) + &named("footnote", 9);
    let picture = r#"<a:blip r:embed="p1"/>"#;
    let footnotes = [
        note("footnote", -1, "<w:separator/>"),
        note("footnote", 7, &again) + "<w:footnote/>",
        note("footnote", 8, &text("deleted")),
        note("footnote", 9, picture),
    ];
    let more = "</w:t></w:r></w:p><w:p><w:r><w:t>hai đoạn";
    let endnotes = note("endnote", 7, &text(&format!("cuối{more}")));
    let parts = relation("footnotes", "foot") + &relation("endnotes", "end");
    let (note, missing) = import(&[
        ("word/document.xml", document.concat().as_bytes()),
        ("word/_rels/document.xml.rels", parts.as_bytes()),
        ("word/foot.xml", footnotes.concat().as_bytes()),
        ("word/end.xml", endnotes.as_bytes()),
    ]);
    let texts = note.pages[0].items.iter().map(|item| match &**item {
        Item::Text { text, .. } => text.to_string(),
        _ => String::new(),
    });
    let wanted = [
        "Hai¹, ba², hai¹, mất",
        "¹ chú & thích¹³",
        "² cuối",
        "hai đoạn",
        "³",
    ];
    assert_eq!(
        (texts.collect::<Vec<_>>(), missing),
        (wanted.map(String::from).to_vec(), 1)
    );
}

/// Looking for names that are there twice took a minute for a tag like this one.
#[test]
fn a_hostile_docx_does_not_hang_the_import() {
    let attributes: String = (0..100_000).map(|n| format!(" a{n}='1'")).collect();
    let text = "<w:t>Still here</w:t>";
    let document = format!("<w:document><w:p><w:pStyle{attributes}/>{text}</w:p></w:document>");
    let start = std::time::Instant::now();
    import(&[("word/document.xml", document.as_bytes())]);
    assert!(start.elapsed().as_secs() < 5);
}

#[test]
fn docx_paragraphs_do_not_overlap_or_leave_the_page() {
    let words = "lorem ipsum dolor ".repeat(8); // a little more than one line
    let long = "sit amet elit ".repeat(500); // more than a page
    let xml = format!(
        "<w:document><w:body><w:p><w:r><w:t>{words}</w:t></w:r></w:p>\
         <w:p><w:r><w:t>one</w:t><w:tab/><w:t>t&#7915; &amp; &lt;b&gt; & c&amp;</w:t><w:br/><w:t>three</w:t></w:r></w:p>\
         <w:p><w:r><w:t>before </w:t><w:txbxContent><w:p><w:r><w:t>box</w:t></w:r></w:p>\
         </w:txbxContent><mc:Fallback><w:p><w:r><w:t>box</w:t></w:r></w:p></mc:Fallback>\
         <w:t>after</w:t></w:r></w:p>\
         <w:p><w:r><w:t>A</w:t><w:sym w:font=\"Wingdings\" w:char=\"F0E0\"/><w:t>B</w:t><w:ptab/>\
         <w:sym w:font=\"Symbol\" w:char=\"F061\"/><w:sym w:font=\"Symbol\" w:char=\"F0FE\"/>\
         <w:sym w:font=\"Arial\" w:char=\"2264\"/><w:sym w:font=\"Webdings\" w:char=\"F021\"/></w:r></w:p>\
         <w:p><w:r><w:t>{long}</w:t></w:r></w:p></w:body></w:document>"
    );
    let (note, _) = import(&[("word/document.xml", xml.as_bytes())]);
    let mut engine = TextEngine::new();

    let mut texts = Vec::new();
    for page in &note.pages {
        let mut below = 0.0;
        for item in &page.items {
            let Item::Text {
                text,
                y,
                w,
                size,
                weight,
                font: family,
                ..
            } = &**item
            else {
                panic!("only text");
            };
            assert!(*y >= below, "{text:.20} overlaps");
            below = y + engine.height(
                text,
                *w,
                *size,
                Face {
                    family,
                    weight: *weight,
                },
            );
            assert!(below < 1000.0, "{text:.20} leaves the page");
            texts.push(text.clone());
        }
    }
    assert_eq!(
        texts[1..6],
        [
            "one từ & <b> & c&\nthree",
            "before",
            "box",
            "after",
            "A→B α⎭≤\u{fffd}"
        ]
    );
    assert_eq!(texts[6..].join(" "), long.trim(), "no words are lost");
    assert!(note.pages.len() > 1);
}
