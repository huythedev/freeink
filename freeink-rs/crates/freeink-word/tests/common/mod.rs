//! A small Word file for the tests.
#![allow(dead_code)] // no test uses all of it

use freeink_core::Item;
use freeink_word::{Place, Session};

pub const TYPES: &str = r#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/><Override PartName="/word/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml"/></Types>"#;
pub const RELS: &str = r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="r1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#;
pub const DOCUMENT_RELS: &str = r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="r1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/></Relationships>"#;
pub const STYLES: &str = r#"<w:styles xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:docDefaults><w:rPrDefault><w:rPr><w:rFonts w:ascii="Arial" w:hAnsi="Arial"/><w:sz w:val="22"/></w:rPr></w:rPrDefault></w:docDefaults><w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/></w:style><w:style w:type="paragraph" w:styleId="Heading1"><w:name w:val="heading 1"/><w:rPr><w:b/><w:sz w:val="40"/></w:rPr></w:style></w:styles>"#;
/// A heading, text with things that this app does not know, a table, and a tracked change.
pub const BODY: &str = r#"<w:p><w:pPr><w:pStyle w:val="Heading1"/></w:pPr><w:r><w:t>Title</w:t></w:r></w:p>
<w:p w:rsidR="00AB12CD"><w:pPr><w:unknown w:x="1"/></w:pPr><w:bookmarkStart w:id="0" w:name="here"/><w:r w:rsidR="00000001"><w:t xml:space="preserve">One </w:t></w:r><w:r><w:rPr><w:b/><w:x w:y="z"/></w:rPr><w:t>bold</w:t></w:r><w:bookmarkEnd w:id="0"/><w:r><w:t xml:space="preserve"> and </w:t></w:r><w:r><w:fldChar w:fldCharType="begin"/></w:r><w:r><w:instrText> PAGE </w:instrText></w:r><w:r><w:fldChar w:fldCharType="separate"/></w:r><w:r><w:t>1</w:t></w:r><w:r><w:fldChar w:fldCharType="end"/></w:r></w:p>
<w:tbl><w:tblPr/><w:tblGrid><w:gridCol w:w="4000"/><w:gridCol w:w="4000"/></w:tblGrid><w:tr><w:tc><w:tcPr><w:tcW w:w="4000" w:type="dxa"/></w:tcPr><w:p><w:r><w:t>left</w:t></w:r></w:p></w:tc><w:tc><w:tcPr><w:tcW w:w="4000" w:type="dxa"/></w:tcPr><w:p><w:r><w:t>right</w:t></w:r></w:p></w:tc></w:tr></w:tbl>
<w:p><w:r><w:t>After</w:t></w:r></w:p>
<w:p><w:r><w:t>Was </w:t></w:r><w:ins w:id="9" w:author="A" w:date="2026-01-01T00:00:00Z"><w:r><w:t>changed</w:t></w:r></w:ins></w:p>
<w:sectPr><w:pgSz w:w="11906" w:h="16838"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440" w:header="708" w:footer="708" w:gutter="0"/></w:sectPr>"#;

pub fn file(body: &str) -> Vec<u8> {
    let document = format!(
        r#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><w:body>{body}</w:body></w:document>"#
    );
    let part = |name: &str, text: &str| (name.to_owned(), text.as_bytes().to_vec());
    ooxml_opc::rezip_parts(&[
        part("[Content_Types].xml", TYPES),
        part("_rels/.rels", RELS),
        part("word/document.xml", &document),
        part("word/_rels/document.xml.rels", DOCUMENT_RELS),
        part("word/styles.xml", STYLES),
        part("custom/unknown.bin", "\u{1}anything"),
    ])
    .unwrap()
}

pub fn part(file: &[u8], name: &str) -> Option<String> {
    let mut parts = ooxml_opc::unzip_parts(file).unwrap().into_iter();
    let (_, bytes) = parts.find(|(n, _)| n == name)?;
    Some(String::from_utf8(bytes).unwrap())
}

pub fn body(file: &[u8]) -> String {
    part(file, "word/document.xml").unwrap()
}

pub fn place(session: &Session, story: &str, paragraph: usize, offset: u32) -> Place {
    Place {
        story: story.into(),
        paragraph: session.paragraphs(story).unwrap()[paragraph].id.clone(),
        offset,
    }
}

pub fn stroke(tool: &str) -> Item {
    let text = format!(
        r##"{{"kind":"stroke","tool":"{tool}","color":"#1144dd","width":3,"points":[[5,5,0.2,10,-20],[60,12,0.9],[90,40,0.4]]}}"##
    );
    serde_json::from_str(&text).unwrap()
}
