use crate::IoError;
use freeink_core::{Item, Note, Page, PageTemplate, LIMITS};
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

/// Pure-Rust DOCX importer reading `word/document.xml` safely with bounded zip
/// expansion and text limits. Reflows paragraphs, headings, and table rows into
/// editable FreeInk text boxes.
pub fn import_docx_file(path: &Path) -> Result<Note, IoError> {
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
        .read_to_string(&mut xml)?;

    let mut reader = Reader::from_str(&xml);
    reader.config_mut().trim_text(false);
    let mut buf = Vec::new();
    let mut in_p = false;
    let mut in_t = false;
    let mut is_heading = false;
    let mut current_text = String::new();
    let mut blocks: Vec<(String, bool)> = Vec::new();

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(e)) => {
                let name = e.name();
                if name.as_ref() == b"w:p" {
                    in_p = true;
                    is_heading = false;
                    current_text.clear();
                } else if name.as_ref() == b"w:t" && in_p {
                    in_t = true;
                } else if name.as_ref() == b"w:pStyle" && in_p {
                    for attr in e.attributes().flatten() {
                        if attr.key.as_ref() == b"w:val" {
                            let val = String::from_utf8_lossy(&attr.value);
                            if val.starts_with("Heading") || val == "Title" {
                                is_heading = true;
                            }
                        }
                    }
                }
            }
            Ok(Event::Empty(e)) => {
                if e.name().as_ref() == b"w:pStyle" && in_p {
                    for attr in e.attributes().flatten() {
                        if attr.key.as_ref() == b"w:val" {
                            let val = String::from_utf8_lossy(&attr.value);
                            if val.starts_with("Heading") || val == "Title" {
                                is_heading = true;
                            }
                        }
                    }
                }
            }
            Ok(Event::Text(e)) if in_t => {
                if let Ok(text) = e.unescape() {
                    current_text.push_str(&text);
                }
            }
            Ok(Event::End(e)) => {
                let name = e.name();
                if name.as_ref() == b"w:t" {
                    in_t = false;
                } else if name.as_ref() == b"w:p" && in_p {
                    in_p = false;
                    let trimmed = current_text
                        .split_whitespace()
                        .collect::<Vec<_>>()
                        .join(" ");
                    if !trimmed.is_empty() {
                        blocks.push((trimmed, is_heading));
                    }
                }
            }
            Ok(Event::Eof) => break,
            Err(e) => return Err(IoError::Invalid(format!("Malformed DOCX XML: {e}"))),
            _ => {}
        }
        buf.clear();
    }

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
    let mut y = 64.0_f64;
    let margin = 55.0_f64;
    let content_w = 706.0_f64;
    let bottom = 990.0_f64;
    let mut total_chars = 0usize;

    for (text, heading) in blocks {
        total_chars += text.chars().count();
        if total_chars > LIMITS.text {
            return Err(IoError::Invalid("DOCX text exceeds import limit".into()));
        }
        let size = if heading { 25.0 } else { 19.0 };
        let est_chars_per_line = (content_w / (size * 0.52)).max(12.0) as usize;
        let est_lines = (text.chars().count() / est_chars_per_line).max(1) as f64;
        let block_h = est_lines * size * 1.44 + 12.0;
        if y + block_h > bottom && !page.items.is_empty() {
            pages.push(page);
            if pages.len() >= LIMITS.pages {
                return Err(IoError::Invalid(
                    "DOCX exceeds the 2,000-page import limit".into(),
                ));
            }
            page = Page::new(PageTemplate::Blank);
            y = 64.0;
        }
        page.items.push(Arc::new(Item::Text {
            id: Some(Uuid::new_v4().to_string()),
            text,
            x: margin,
            y,
            w: content_w,
            size,
            weight: if heading { 600 } else { 400 },
            color: "#273449".into(),
            erasures: Vec::new(),
        }));
        y += block_h;
    }
    pages.push(page);

    Ok(Note {
        id: Some(Uuid::new_v4().to_string()),
        title,
        created: now_ms,
        modified: now_ms,
        pages,
    })
}
