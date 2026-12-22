use crate::IoError;
use freeink_core::{Item, Note, Page, PageTemplate, LIMITS};
use freeink_render::TextEngine;
use quick_xml::escape::unescape;
use quick_xml::events::Event;
use quick_xml::Reader;
use std::fs::File;
use std::io::Read;
use std::path::Path;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};
use uuid::Uuid;
use zip::ZipArchive;

const MAX_DOCX_BYTES: u64 = 25 * 1024 * 1024;
const MAX_ZIP_ENTRIES: usize = 5_000;

/// Pure-Rust DOCX importer (text only) reading `word/document.xml` safely with bounded zip
/// expansion and text limits. Reflows paragraphs, headings, and table rows into
/// editable FreeInk text boxes.
pub fn import_docx_file(path: &Path, engine: &mut TextEngine) -> Result<Note, IoError> {
    let meta = std::fs::metadata(path)?;
    if !meta.is_file() || meta.len() > MAX_DOCX_BYTES {
        return Err(IoError::Invalid(
            "DOCX exceeds the 25 MB import limit".into(),
        ));
    }
    let file = File::open(path)?;
    let mut archive = ZipArchive::new(file).map_err(|e| IoError::Invalid(e.to_string()))?;
    if archive.len() > MAX_ZIP_ENTRIES {
        return Err(IoError::Invalid("DOCX archive has too many entries".into()));
    }
    let mut expanded: u64 = 0;
    for i in 0..archive.len() {
        let entry = archive
            .by_index(i)
            .map_err(|e| IoError::Invalid(e.to_string()))?;
        expanded = expanded.saturating_add(entry.size());
        if expanded > LIMITS.zip_bytes {
            return Err(IoError::Invalid(
                "DOCX expands beyond the 100 MB import limit".into(),
            ));
        }
    }

    let mut xml = String::new();
    archive
        .by_name("word/document.xml")
        .map_err(|_| IoError::Invalid("Invalid DOCX archive: missing word/document.xml".into()))?
        .take(LIMITS.zip_bytes) // the size in the archive's own list can be false
        .read_to_string(&mut xml)?;

    let blocks = read_blocks(&xml)?;
    let now_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0);
    let title = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Imported DOCX")
        .to_string();

    let mut pages = Vec::new();
    let mut page = Page::new(PageTemplate::Blank);
    let top = 64.0_f64;
    let mut y = top;
    let margin = 55.0_f64;
    let content_w = 706.0_f64;
    let bottom = 990.0_f64;
    let mut total_chars = 0usize;

    for (text, heading) in blocks {
        total_chars += text.chars().count();
        if total_chars > LIMITS.text {
            return Err(IoError::Invalid("DOCX text exceeds import limit".into()));
        }
        let (size, weight) = if heading { (25.0, 600) } else { (19.0, 400) };
        let mut rest = text.as_str();
        while !rest.is_empty() {
            // A paragraph longer than a page continues on the next one.
            let (len, height) = engine.fit(rest, content_w, size, weight, bottom - top);
            if y + height > bottom && !page.items.is_empty() {
                pages.push(page);
                if pages.len() >= LIMITS.pages {
                    return Err(IoError::Invalid(
                        "DOCX exceeds the 2,000-page import limit".into(),
                    ));
                }
                page = Page::new(PageTemplate::Blank);
                y = top;
            }
            let (part, after) = rest.split_at(len);
            page.items.push(Arc::new(Item::Text {
                id: Some(Uuid::new_v4().to_string()),
                text: part.trim().into(),
                x: margin,
                y,
                w: content_w,
                size,
                weight,
                color: "#273449".into(),
                erasures: Vec::new(),
            }));
            y += height + 12.0;
            rest = after.trim_start();
        }
    }
    pages.push(page);

    Ok(Note {
        id: Some(Uuid::new_v4().to_string()),
        title,
        created: now_ms,
        modified: now_ms,
        pages,
        closed: None,
    })
}

/// Paragraphs of `word/document.xml`, and whether each is a heading.
fn read_blocks(xml: &str) -> Result<Vec<(String, bool)>, IoError> {
    fn finish(text: &mut String, heading: bool, blocks: &mut Vec<(String, bool)>) {
        let lines = text
            .lines()
            .map(|l| l.split_whitespace().collect::<Vec<_>>().join(" "));
        let block = lines.collect::<Vec<_>>().join("\n");
        if !block.trim().is_empty() {
            blocks.push((block.trim().into(), heading));
        }
        text.clear();
    }
    let mut reader = Reader::from_str(xml);
    reader.config_mut().allow_dangling_amp = true;
    let mut blocks = Vec::new();
    let mut text = String::new();
    let (mut in_text, mut heading) = (false, false);
    // Text boxes are inside a paragraph and have their own.
    let mut depth = 0;
    loop {
        let event = reader.read_event();
        match event.map_err(|e| IoError::Invalid(format!("Malformed DOCX XML: {e}")))? {
            // The same text box again, for old programs.
            Event::Start(e) if e.name().as_ref() == "mc:Fallback" => {
                let end = e.to_end().into_owned();
                reader
                    .read_to_end(end.name())
                    .map_err(|e| IoError::Invalid(format!("Malformed DOCX XML: {e}")))?;
            }
            Event::Start(e) if e.name().as_ref() == "w:p" => {
                finish(&mut text, heading, &mut blocks);
                heading = false;
                depth += 1;
            }
            Event::End(e) if e.name().as_ref() == "w:p" => {
                finish(&mut text, heading, &mut blocks);
                heading = false;
                depth -= 1;
            }
            Event::End(e) if e.name().as_ref() == "w:t" => in_text = false,
            Event::Text(e) if in_text => text.push_str(&e),
            // Such as `&amp;` or `&#233;`.
            Event::GeneralRef(e) if in_text => {
                if let Ok(part) = unescape(&format!("&{};", &*e)) {
                    text.push_str(&part);
                }
            }
            Event::Start(e) | Event::Empty(e) if depth > 0 => match e.name().as_ref() {
                "w:t" => in_text = true,
                "w:tab" => text.push(' '),
                "w:br" | "w:cr" => text.push('\n'),
                "w:noBreakHyphen" => text.push('-'),
                "w:pStyle" => {
                    let style = e.attributes().flatten();
                    heading |= style
                        .filter(|a| a.key.as_ref() == "w:val")
                        .any(|a| a.value.starts_with("Heading") || a.value.as_ref() == "Title");
                }
                _ => {}
            },
            Event::Eof => return Ok(blocks),
            _ => {}
        }
    }
}
