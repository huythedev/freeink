//! Takes the text and the pictures out of Word files.

use crate::files::{import_image, ImportedImage};
use crate::IoError;
use freeink_core::{Item, Note, Page, PageTemplate, LIMITS};
use freeink_render::TextEngine;
use quick_xml::escape::unescape;
use quick_xml::events::{BytesStart, Event};
use quick_xml::Reader;
use rayon::prelude::*;
use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::Read;
use std::path::Path;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};
use uuid::Uuid;
use zip::ZipArchive;

const MAX_DOCX_BYTES: u64 = 25 * 1024 * 1024;
const MAX_ZIP_ENTRIES: usize = 5_000;
/// Word measures pictures in 914,400 parts of an inch, and a page has 96 dots per inch.
const EMU_PER_DOT: f64 = 9_525.0;

const LEFT: f64 = 55.0;
const TOP: f64 = 64.0;
const WIDTH: f64 = 706.0;
const BOTTOM: f64 = 990.0;

/// The text and pictures of a Word file as items on pages, and how many pictures are missing
/// because they have a format that the app cannot read.
pub fn import_docx_file(path: &Path, engine: &mut TextEngine) -> Result<(Note, usize), IoError> {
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

    let main = relations(&mut archive, "", "/officeDocument")?;
    let main = main
        .into_values()
        .next()
        .unwrap_or("word/document.xml".into());
    let xml = read_text(&mut archive, &main)?
        .ok_or_else(|| IoError::Invalid("This is not a Word document".into()))?;
    let mut headings = HashSet::new();
    for styles in relations(&mut archive, &main, "/styles")?.values() {
        let styles = read_text(&mut archive, styles)?.unwrap_or_default();
        headings.extend(heading_styles(&styles)?);
    }
    let blocks = read_blocks(&xml, &headings)?;
    let used: HashSet<&str> = blocks
        .iter()
        .filter_map(|b| match b {
            Block::Picture { id, .. } => Some(id.as_str()),
            Block::Text { .. } => None,
        })
        .collect();
    let mut pictures = Vec::new();
    for (id, file) in relations(&mut archive, &main, "/image")? {
        if used.contains(id.as_str()) {
            pictures.extend(read_part(&mut archive, &file)?.map(|raw| (id, raw)));
        }
    }
    let pictures: HashMap<String, ImportedImage> = pictures
        .into_par_iter()
        .filter_map(|(id, raw)| Some((id, import_image(&raw).ok()?)))
        .collect();

    let mut pages = Pages {
        full: Vec::new(),
        page: Page::new(PageTemplate::Blank),
        y: TOP,
    };
    let mut total_chars = 0usize;
    let mut picture_bytes = 0;
    let mut missing = 0;
    for block in blocks {
        match block {
            Block::Text { text, heading } => {
                total_chars += text.chars().count();
                if total_chars > LIMITS.text {
                    return Err(IoError::Invalid("DOCX text exceeds import limit".into()));
                }
                pages.add_text(&text, heading, engine)?;
            }
            Block::Picture { id, width } => {
                let picture = pictures.get(&id);
                // A small file can show the same picture a million times.
                let picture = picture.filter(|p| {
                    picture_bytes += p.data_url.len() as u64;
                    picture_bytes <= LIMITS.zip_bytes
                });
                match picture {
                    Some(picture) => pages.add_picture(picture, width)?,
                    None => missing += 1,
                }
            }
        }
    }
    pages.full.push(pages.page);

    let now_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0);
    let title = path.file_stem().and_then(|s| s.to_str());
    let note = Note {
        id: Some(Uuid::new_v4().to_string()),
        title: title.unwrap_or("Imported DOCX").to_string(),
        created: now_ms,
        modified: now_ms,
        pages: pages.full,
        closed: None,
    };
    Ok((note, missing))
}

/// Items go below each other, and on to the next page when one is full.
struct Pages {
    full: Vec<Page>,
    page: Page,
    y: f64,
}

impl Pages {
    fn add(&mut self, height: f64, item: impl FnOnce(f64) -> Item) -> Result<(), IoError> {
        if self.y + height > BOTTOM && !self.page.items.is_empty() {
            let new = Page::new(PageTemplate::Blank);
            self.full.push(std::mem::replace(&mut self.page, new));
            if self.full.len() >= LIMITS.pages {
                return Err(IoError::Invalid(
                    "DOCX exceeds the 2,000-page import limit".into(),
                ));
            }
            self.y = TOP;
        }
        self.page.items.push(Arc::new(item(self.y)));
        self.y += height + 12.0;
        Ok(())
    }

    fn add_text(
        &mut self,
        text: &str,
        heading: bool,
        engine: &mut TextEngine,
    ) -> Result<(), IoError> {
        let (size, weight) = if heading { (25.0, 600) } else { (19.0, 400) };
        let mut rest = text;
        while !rest.is_empty() {
            // A paragraph longer than a page continues on the next one.
            let (len, height) = engine.fit(rest, WIDTH, size, weight, BOTTOM - TOP);
            let (part, after) = rest.split_at(len);
            self.add(height, |y| Item::Text {
                id: Some(Uuid::new_v4().to_string()),
                text: part.trim().into(),
                x: LEFT,
                y,
                w: WIDTH,
                size,
                weight,
                color: "#273449".into(),
                erasures: Vec::new(),
            })?;
            rest = after.trim_start();
        }
        Ok(())
    }

    /// As wide as in Word, if it fits.
    fn add_picture(&mut self, picture: &ImportedImage, width: Option<f64>) -> Result<(), IoError> {
        let shape = f64::from(picture.h) / f64::from(picture.w);
        let width = width.unwrap_or(picture.w.into());
        let w = width.clamp(1.0, WIDTH.min((BOTTOM - TOP) / shape));
        let h = w * shape;
        self.add(h, |y| Item::Image {
            id: Some(Uuid::new_v4().to_string()),
            src: picture.data_url.as_str().into(),
            x: LEFT,
            y,
            w,
            h,
            locked: false,
            erasures: Vec::new(),
        })
    }
}

fn read_part(archive: &mut ZipArchive<File>, name: &str) -> Result<Option<Vec<u8>>, IoError> {
    let Ok(part) = archive.by_name(name) else {
        return Ok(None);
    };
    let mut bytes = Vec::new();
    // The size in the archive's own list can be false.
    part.take(LIMITS.zip_bytes).read_to_end(&mut bytes)?;
    Ok(Some(bytes))
}

fn read_text(archive: &mut ZipArchive<File>, name: &str) -> Result<Option<String>, IoError> {
    let bytes = read_part(archive, name)?;
    Ok(bytes.map(|b| String::from_utf8_lossy(&b).into_owned()))
}

fn malformed(e: impl std::fmt::Display) -> IoError {
    IoError::Invalid(format!("Malformed DOCX XML: {e}"))
}

fn attribute(tag: &BytesStart, name: &str) -> Option<String> {
    let mut all = tag.attributes().flatten();
    let found = all.find(|a| a.key.as_ref() == name)?;
    unescape(&found.value).ok().map(|value| value.into_owned())
}

/// Every opening tag of a document.
fn tags(xml: &str, mut each: impl FnMut(&BytesStart)) -> Result<(), IoError> {
    let mut reader = Reader::from_str(xml);
    loop {
        match reader.read_event().map_err(malformed)? {
            Event::Start(tag) | Event::Empty(tag) => each(&tag),
            Event::Eof => return Ok(()),
            _ => {}
        }
    }
}

/// The files that one `part` of the archive uses for a purpose such as "/image", by their ids.
fn relations(
    archive: &mut ZipArchive<File>,
    part: &str,
    purpose: &str,
) -> Result<HashMap<String, String>, IoError> {
    let (folder, name) = match part.rfind('/') {
        Some(end) => part.split_at(end + 1),
        None => ("", part),
    };
    let mut files = HashMap::new();
    let list = read_text(archive, &format!("{folder}_rels/{name}.rels"))?;
    tags(&list.unwrap_or_default(), |tag| {
        let [id, kind, target] = ["Id", "Type", "Target"].map(|name| attribute(tag, name));
        if let (Some(id), Some(kind), Some(target)) = (id, kind, target) {
            if kind.ends_with(purpose) {
                let inside = target.strip_prefix('/').map(String::from);
                files.insert(id, inside.unwrap_or(format!("{folder}{target}")));
            }
        }
    })?;
    Ok(files)
}

/// The ids of the styles for headings. Word translates the ids, but not the names.
fn heading_styles(xml: &str) -> Result<HashSet<String>, IoError> {
    let (mut style, mut headings) = (None, HashSet::new());
    tags(xml, |tag| match tag.name().as_ref() {
        "w:style" => style = attribute(tag, "w:styleId"),
        "w:name" => {
            let name = attribute(tag, "w:val").unwrap_or_default().to_lowercase();
            if name.starts_with("heading ") || name == "title" {
                headings.extend(style.take());
            }
        }
        _ => {}
    })?;
    Ok(headings)
}

enum Block {
    Text { text: String, heading: bool },
    Picture { id: String, width: Option<f64> },
}

/// The paragraphs and pictures of the main part.
fn read_blocks(xml: &str, headings: &HashSet<String>) -> Result<Vec<Block>, IoError> {
    fn finish(text: &mut String, heading: bool, blocks: &mut Vec<Block>) {
        let lines = text
            .lines()
            .map(|l| l.split_whitespace().collect::<Vec<_>>().join(" "));
        let block = lines.collect::<Vec<_>>().join("\n");
        if !block.trim().is_empty() {
            let text = block.trim().into();
            blocks.push(Block::Text { text, heading });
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
    let mut width = None;
    loop {
        match reader.read_event().map_err(malformed)? {
            // The same text box again, for old programs.
            Event::Start(e) if e.name().as_ref() == "mc:Fallback" => {
                let end = e.to_end().into_owned();
                reader.read_to_end(end.name()).map_err(malformed)?;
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
                    let style = attribute(&e, "w:val").unwrap_or_default();
                    heading |= headings.contains(&style)
                        || style.starts_with("Heading")
                        || style == "Title";
                }
                "wp:extent" => {
                    let size = attribute(&e, "cx").and_then(|cx| cx.parse::<f64>().ok());
                    width = size.map(|cx| cx / EMU_PER_DOT);
                }
                // The second is how Word 2003 and older kept pictures.
                name @ ("a:blip" | "v:imagedata") => {
                    finish(&mut text, heading, &mut blocks);
                    let id = if name == "a:blip" { "r:embed" } else { "r:id" };
                    blocks.push(Block::Picture {
                        id: attribute(&e, id).unwrap_or_default(),
                        width: width.take(),
                    });
                }
                _ => {}
            },
            Event::Eof => return Ok(blocks),
            _ => {}
        }
    }
}
