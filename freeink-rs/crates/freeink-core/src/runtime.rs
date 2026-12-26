use crate::color::normalize_hex;
use crate::hit::{ink_reach, line_gap, shape_line, stroke_line_gap};
use crate::image_tools::BoxRect;
use crate::model::{
    ErasureMask, Item, MaskPoint, Note, NoteFiles, Page, PageTemplate, PdfPage, ShapeKind,
    WordFile, LIMITS, MAX_ITEM_SIZE, MAX_PAGE_H, PAGE_W,
};
use crate::room::PdfPart;
use base64::{engine::general_purpose::STANDARD as BASE64, Engine};
use freeink_ink::{InkTool, RawSample, SmoothingLevel};
use rayon::prelude::*;
use serde::Deserialize;
use serde_json::{value::RawValue, Map, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use thiserror::Error;

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum RuntimeError {
    #[error("{0}")]
    Invalid(String),
}

#[derive(Debug, Clone, PartialEq)]
pub enum ValidatedBackup {
    Note(Note),
    LibraryBackup(Vec<Note>),
}

/// 1:1 port of `parsePageRange` in `runtime.js`.
pub fn parse_page_range(input: &str, total: usize) -> Result<Vec<usize>, RuntimeError> {
    if total < 1 {
        return Err(RuntimeError::Invalid("No pages available".into()));
    }
    let raw = input.trim();
    if raw.is_empty() {
        return Err(RuntimeError::Invalid(
            "Enter at least one page number (e.g. 1-3, 5)".into(),
        ));
    }
    let mut selected = BTreeSet::new();
    for part in raw.split(',') {
        let token = part.trim();
        if token.is_empty() {
            continue;
        }
        let (start, end) = if let Some((a, b)) = token.split_once('-') {
            let s: usize = a.trim().parse().map_err(|_| {
                RuntimeError::Invalid("Invalid page range. Use numbers like 1-3, 5".into())
            })?;
            let e: usize = b.trim().parse().map_err(|_| {
                RuntimeError::Invalid("Invalid page range. Use numbers like 1-3, 5".into())
            })?;
            (s, e)
        } else {
            let p: usize = token.parse().map_err(|_| {
                RuntimeError::Invalid("Invalid page range. Use numbers like 1-3, 5".into())
            })?;
            (p, p)
        };
        if start < 1 || end < 1 || start > total || end > total || start > end {
            return Err(RuntimeError::Invalid(format!(
                "Page numbers must be between 1 and {total}"
            )));
        }
        for p in start..=end {
            selected.insert(p - 1);
        }
    }
    if selected.is_empty() {
        return Err(RuntimeError::Invalid(
            "Enter at least one page number (e.g. 1-3, 5)".into(),
        ));
    }
    Ok(selected.into_iter().collect())
}

pub fn stroke_bounds(points: &[RawSample], width: f64, tool: InkTool) -> BoxRect {
    let mut x = f64::INFINITY;
    let mut y = f64::INFINITY;
    let mut x2 = f64::NEG_INFINITY;
    let mut y2 = f64::NEG_INFINITY;
    for p in points {
        if !p.x.is_finite() || !p.y.is_finite() {
            continue;
        }
        x = x.min(p.x);
        y = y.min(p.y);
        x2 = x2.max(p.x);
        y2 = y2.max(p.y);
    }
    if !x.is_finite() {
        return BoxRect {
            x: 0.0,
            y: 0.0,
            w: 0.0,
            h: 0.0,
        };
    }
    let w = if width > 0.0 { width } else { 3.0 };
    let pad = w * if tool == InkTool::Highlighter {
        2.5
    } else {
        1.1
    } + 5.0;
    BoxRect {
        x: x - pad,
        y: y - pad,
        w: x2 - x + pad * 2.0,
        h: y2 - y + pad * 2.0,
    }
}

pub fn fitted_image(w: f64, h: f64) -> Result<(u32, u32), RuntimeError> {
    if !w.is_finite() || !h.is_finite() || w <= 0.0 || h <= 0.0 {
        return Err(RuntimeError::Invalid("Invalid image dimensions".into()));
    }
    let edge = LIMITS.image_edge as f64;
    let pixels = LIMITS.image_pixels as f64;
    let scale = (1.0_f64)
        .min(edge / w.max(h))
        .min((pixels / (w * h)).sqrt());
    Ok((
        (w * scale).floor().max(1.0) as u32,
        (h * scale).floor().max(1.0) as u32,
    ))
}

pub fn translate_erasures(erasures: &mut [ErasureMask], dx: f64, dy: f64) {
    for mask in erasures {
        for p in &mut mask.points {
            p.x += dx;
            p.y += dy;
        }
    }
}

pub fn erase_items<F>(
    items: &[Arc<Item>],
    mask: ErasureMask,
    mut bounds: F,
) -> (Vec<Arc<Item>>, bool)
where
    F: FnMut(&Item) -> BoxRect,
{
    let mut x = f64::INFINITY;
    let mut y = f64::INFINITY;
    let mut x2 = f64::NEG_INFINITY;
    let mut y2 = f64::NEG_INFINITY;
    for p in &mask.points {
        if p.x.is_finite() && p.y.is_finite() {
            x = x.min(p.x);
            y = y.min(p.y);
            x2 = x2.max(p.x);
            y2 = y2.max(p.y);
        }
    }
    let area = if x.is_finite() {
        let w = if mask.width > 0.0 { mask.width } else { 3.0 };
        let pad = w * 1.1 + 5.0;
        BoxRect {
            x: x - pad,
            y: y - pad,
            w: x2 - x + pad * 2.0,
            h: y2 - y + pad * 2.0,
        }
    } else {
        BoxRect {
            x: 0.0,
            y: 0.0,
            w: 0.0,
            h: 0.0,
        }
    };
    let path: Vec<_> = mask.points.iter().map(|p| (p.x, p.y)).collect();
    let mut changed = false;
    let mut result = Vec::with_capacity(items.len());
    for item in items {
        let b = bounds(item);
        // A locked picture is the paper: an old PDF page.
        if item.is_locked()
            || b.x + b.w < area.x
            || area.x + area.w < b.x
            || b.y + b.h < area.y
            || area.y + area.h < b.y
        {
            result.push(item.clone());
            continue;
        }
        // Not a frame around the place: it would collect the marks of everything inside it.
        let reach = mask.width * 0.5 + ink_reach(item) + 2.0;
        let missed = match &**item {
            Item::Stroke { points, .. } => stroke_line_gap(points, &path) > reach,
            _ => shape_line(item).is_some_and(|ink| line_gap(&ink, &path) > reach),
        };
        if missed {
            result.push(item.clone());
            continue;
        }
        changed = true;
        let mut next = item.clone();
        Arc::make_mut(&mut next).erasures_mut().push(mask.clone());
        result.push(next);
    }
    (result, changed)
}

/// How far from its page an item may be. A long text reaches far above it when its end is on it.
/// A picture may be as large.
const FAR: f64 = 1e6;

/// A page as it is in a file. Only the points of the ink, by far most of it, have places of their
/// own: a map for each of them takes several times the memory of the file.
#[derive(Deserialize)]
struct RawPage {
    items: Option<Vec<RawItem>>,
    template: Option<Value>,
    pdf: Option<Value>,
}

#[derive(Deserialize)]
struct RawItem {
    points: Option<Vec<RawPoint>>,
    #[serde(flatten)]
    rest: Map<String, Value>,
}

#[derive(Deserialize)]
struct RawPoint {
    x: Option<f64>,
    y: Option<f64>,
    p: Option<f64>,
    tx: Option<f64>,
    ty: Option<f64>,
    twist: Option<f64>,
}

fn check_number(
    v: Option<&Value>,
    fallback: Option<f64>,
    min: f64,
    max: f64,
) -> Result<f64, RuntimeError> {
    let n = match v {
        None | Some(Value::Null) => None,
        // Anything but a number is out of range.
        Some(val) => Some(val.as_f64().unwrap_or(f64::NAN)),
    };
    in_range(n, fallback, min, max)
}

fn in_range(
    n: Option<f64>,
    fallback: Option<f64>,
    min: f64,
    max: f64,
) -> Result<f64, RuntimeError> {
    // Not true for a number that is none.
    let good = n.or(fallback).filter(|n| (min..=max).contains(n));
    good.ok_or_else(|| RuntimeError::Invalid("Invalid note coordinates or dimensions".into()))
}

fn check_color(v: Option<&Value>) -> String {
    v.and_then(|x| x.as_str())
        .and_then(|s| {
            let trimmed = s.trim();
            if trimmed.len() == 7 && trimmed.starts_with('#') {
                normalize_hex(trimmed)
            } else {
                None
            }
        })
        .unwrap_or_else(|| "#262e3a".to_string())
}

fn is_embedded_image_src(src: &str) -> bool {
    const PREFIXES: [&str; 5] = [
        "data:image/png;base64,",
        "data:image/jpeg;base64,",
        "data:image/jpg;base64,",
        "data:image/webp;base64,",
        "data:image/gif;base64,",
    ];
    PREFIXES.iter().any(|p| {
        src.get(..p.len())
            .is_some_and(|s| s.eq_ignore_ascii_case(p))
    })
}

fn read_cut(raw_item: &Map<String, Value>) -> Result<[f64; 2], RuntimeError> {
    let end = |i: usize| {
        let cut = raw_item.get("cut").and_then(|cut| cut.get(i));
        check_number(cut, Some(0.0), 0.0, 1e9)
    };
    Ok([end(0)?, end(1)?])
}

/// Read one page, whatever its origin. Counts are not limited: the file size is.
pub fn validate_page(json: &str) -> Result<Page, RuntimeError> {
    let raw_page: RawPage = parse(json)?;
    let raw_items = raw_page
        .items
        .ok_or_else(|| RuntimeError::Invalid("Invalid note page".into()))?;
    let template = match raw_page.template.as_ref().and_then(Value::as_str) {
        Some("ruled") => PageTemplate::Ruled,
        Some("graph") => PageTemplate::Graph,
        Some("dots") => PageTemplate::Dots,
        Some("dark") => PageTemplate::Dark,
        Some("music") => PageTemplate::Music,
        _ => PageTemplate::Blank,
    };
    let mut items = Vec::with_capacity(raw_items.len());
    for RawItem {
        points,
        rest: raw_item,
    } in &raw_items
    {
        let kind = raw_item.get("kind").and_then(Value::as_str).unwrap_or("");
        let item = match kind {
            "stroke" => {
                let pts = points
                    .as_ref()
                    .filter(|pts| !pts.is_empty())
                    .ok_or_else(|| RuntimeError::Invalid("Invalid ink".into()))?;
                let mut points = Vec::with_capacity(pts.len());
                for p in pts {
                    points.push(RawSample {
                        x: in_range(p.x, None, -FAR, FAR)?,
                        y: in_range(p.y, None, -FAR, FAR)?,
                        p: in_range(p.p, Some(0.5), 0.0, 1.0)?,
                        tx: in_range(p.tx, Some(0.0), -90.0, 90.0)? as f32,
                        ty: in_range(p.ty, Some(0.0), -90.0, 90.0)? as f32,
                        twist: in_range(p.twist, Some(0.0), 0.0, 360.0)? as f32,
                    });
                }
                let tool = match raw_item.get("tool").and_then(Value::as_str) {
                    Some("pencil") => InkTool::Pencil,
                    Some("highlighter") => InkTool::Highlighter,
                    _ => InkTool::Pen,
                };
                let smoothing = match raw_item.get("smoothing").and_then(Value::as_str) {
                    Some("off") => Some(SmoothingLevel::Off),
                    Some("natural") => Some(SmoothingLevel::Natural),
                    Some("smooth") => Some(SmoothingLevel::Smooth),
                    _ => None,
                };
                Item::Stroke {
                    id: None,
                    ink_version: if raw_item.get("inkVersion").and_then(Value::as_u64) == Some(2) {
                        2
                    } else {
                        1
                    },
                    tool,
                    color: check_color(raw_item.get("color")),
                    width: check_number(raw_item.get("width"), Some(3.0), 0.1, 100.0)?,
                    smoothing,
                    points,
                    cut: read_cut(raw_item)?,
                    erasures: Vec::new(),
                }
            }
            "shape" => {
                let shape = match raw_item.get("shape").and_then(Value::as_str) {
                    Some("arrow") => ShapeKind::Arrow,
                    Some("rect") => ShapeKind::Rect,
                    Some("triangle") => ShapeKind::Triangle,
                    Some("ellipse") => ShapeKind::Ellipse,
                    _ => ShapeKind::Line,
                };
                Item::Shape {
                    id: None,
                    shape,
                    x: check_number(raw_item.get("x"), None, -FAR, FAR)?,
                    y: check_number(raw_item.get("y"), None, -FAR, FAR)?,
                    x2: check_number(raw_item.get("x2"), None, -FAR, FAR)?,
                    y2: check_number(raw_item.get("y2"), None, -FAR, FAR)?,
                    width: check_number(raw_item.get("width"), Some(3.0), 0.1, 100.0)?,
                    color: check_color(raw_item.get("color")),
                    erasures: Vec::new(),
                }
            }
            "text" => {
                let value = raw_item
                    .get("text")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                Item::Text {
                    id: None,
                    text: value,
                    x: check_number(raw_item.get("x"), None, -FAR, FAR)?,
                    y: check_number(raw_item.get("y"), None, -FAR, FAR)?,
                    w: check_number(raw_item.get("w"), Some(500.0), 1.0, MAX_ITEM_SIZE)?,
                    size: check_number(raw_item.get("size"), Some(22.0), 1.0, 200.0)?,
                    weight: if raw_item.get("weight").and_then(Value::as_u64) == Some(600) {
                        600
                    } else {
                        400
                    },
                    // Not on this computer, or no name at all: the usual font stands in.
                    font: raw_item
                        .get("font")
                        .and_then(Value::as_str)
                        .filter(|name| name.len() <= 200 && !name.contains(char::is_control))
                        .unwrap_or("")
                        .into(),
                    color: check_color(raw_item.get("color")),
                    erasures: Vec::new(),
                }
            }
            "image" => {
                let src = raw_item
                    .get("src")
                    .and_then(Value::as_str)
                    .filter(|s| is_embedded_image_src(s))
                    .ok_or_else(|| {
                        RuntimeError::Invalid(
                            "Notes may contain embedded raster images only".into(),
                        )
                    })?;
                Item::Image {
                    id: None,
                    src: src.into(),
                    x: check_number(raw_item.get("x"), None, -FAR, FAR)?,
                    y: check_number(raw_item.get("y"), None, -FAR, FAR)?,
                    // Up to 1.5.0 a picture could be saved without a size, up to 1.5.1 with a huge one.
                    w: check_number(raw_item.get("w"), Some(1.0), 0.0, FAR)?.max(1.0),
                    h: check_number(raw_item.get("h"), Some(1.0), 0.0, FAR)?.max(1.0),
                    locked: raw_item
                        .get("locked")
                        .and_then(Value::as_bool)
                        .unwrap_or(false),
                    erasures: Vec::new(),
                }
            }
            _ => return Err(RuntimeError::Invalid("Unsupported note item".into())),
        };
        items.push(Arc::new(item));
    }
    for (item, raw_item) in items.iter_mut().zip(&raw_items) {
        let Some(masks) = raw_item.rest.get("erasures") else {
            continue;
        };
        let arr = masks
            .as_array()
            .ok_or_else(|| RuntimeError::Invalid("Invalid pixel eraser data".into()))?;
        let mut validated_masks = Vec::with_capacity(arr.len());
        for mask in arr {
            let mpts = mask
                .get("points")
                .and_then(Value::as_array)
                .filter(|pts| !pts.is_empty())
                .ok_or_else(|| RuntimeError::Invalid("Invalid pixel eraser data".into()))?;
            let mut points = Vec::with_capacity(mpts.len());
            for p in mpts {
                points.push(MaskPoint {
                    x: check_number(p.get("x"), None, -1e9, 1e9)?,
                    y: check_number(p.get("y"), None, -1e9, 1e9)?,
                });
            }
            validated_masks.push(ErasureMask {
                width: check_number(mask.get("width"), Some(20.0), 0.0, 1e6)?.max(1e-6),
                points,
                aspect: match mask.get("aspect") {
                    Some(v) => Some(check_number(Some(v), Some(1.0), 1e-9, 1e9)?),
                    None => None,
                },
                even: mask.get("even").and_then(Value::as_bool) == Some(true),
            });
        }
        *Arc::make_mut(item).erasures_mut() = validated_masks;
    }
    let pdf = match &raw_page.pdf {
        None | Some(Value::Null) => None,
        Some(pdf) => {
            let height = check_number(pdf.get("height"), None, 1.0, MAX_PAGE_H)?;
            Some(PdfPage {
                file: pdf["file"].as_str().unwrap_or_default().into(),
                page: check_number(pdf.get("page"), None, 0.0, 1e6)? as u32,
                height,
                parts: read_parts(pdf.get("parts"), height)?,
                data: None,
            })
        }
    };
    Ok(Page {
        id: None,
        template,
        items,
        pdf,
    })
}

fn read_parts(json: Option<&Value>, height: f64) -> Result<Vec<PdfPart>, RuntimeError> {
    let parts = json.map(Vec::<PdfPart>::deserialize).transpose();
    let parts = parts.ok().map(Option::unwrap_or_default);
    let good = |p: &PdfPart| {
        // Not true for numbers that are none. Sums of heights may be a trace too large.
        let near = |a: f64, b: f64| a <= b + 1e-6;
        let inside = |from: f64, to: f64, end| near(0.0, from) && near(from, to) && near(to, end);
        inside(p.left, p.right, PAGE_W)
            && inside(p.top, p.bottom, height)
            && inside(p.at, p.to, height)
    };
    parts
        .filter(|parts| parts.len() <= 10_000 && parts.iter().all(good))
        .ok_or_else(|| RuntimeError::Invalid("Invalid note page".into()))
}

/// The outside of a note or backup. Pages stay text until each is checked on its own, because
/// parsed ink takes more memory than the file.
#[derive(Deserialize)]
struct RawFile<'a> {
    #[serde(borrow)]
    pdfs: Option<BTreeMap<String, &'a RawValue>>,
    kind: Option<Value>,
    title: Option<Value>,
    #[serde(borrow)]
    note: Option<Box<RawFile<'a>>>,
    #[serde(borrow)]
    notes: Option<Vec<RawFile<'a>>>,
    #[serde(borrow)]
    pages: Option<Vec<&'a RawValue>>,
    word: Option<WordFile>,
}

fn parse<'a, T: Deserialize<'a>>(json: &'a str) -> Result<T, RuntimeError> {
    serde_json::from_str(json).map_err(|e| RuntimeError::Invalid(format!("Damaged file: {e}")))
}

fn read_note(raw: RawFile, pdfs: &NoteFiles) -> Result<Note, RuntimeError> {
    let raw_pages = raw.pages.unwrap_or_default();
    if raw_pages.is_empty() {
        return Err(RuntimeError::Invalid("Invalid note: no pages".into()));
    }
    let title = raw.title.as_ref().and_then(Value::as_str);
    let mut note = Note {
        id: None,
        title: (title.unwrap_or("Imported note").chars())
            .take(LIMITS.title)
            .collect(),
        created: 0,
        modified: 0,
        pages: raw_pages
            .into_par_iter()
            .map(|page| validate_page(page.get()))
            .collect::<Result<_, _>>()?,
        word: raw.word,
        closed: None,
    };
    note.set_files(pdfs);
    check_files(&note)?;
    Ok(note)
}

/// A page without its PDF would silently show an empty sheet.
pub fn check_files(note: &Note) -> Result<(), RuntimeError> {
    if note.word.as_ref().is_some_and(|w| w.data.is_none()) {
        return Err(RuntimeError::Invalid(format!(
            "The Word file of a note is missing: \"{}\"",
            note.title
        )));
    }
    let lost = |p: &Page| p.pdf.as_ref().is_some_and(|pdf| pdf.data.is_none());
    match note.pages.iter().position(lost) {
        Some(i) => Err(RuntimeError::Invalid(format!(
            "The PDF behind a page is missing: {}, \"{}\"",
            i + 1,
            note.title
        ))),
        None => Ok(()),
    }
}

/// Read and check the text of a `.freeink` file: one note, or a backup of many.
pub fn parse_backup(json: &str) -> Result<ValidatedBackup, RuntimeError> {
    let mut file: RawFile = parse(json)?;
    let mut pdfs = NoteFiles::new();
    for (id, raw) in file.pdfs.take().unwrap_or_default() {
        let data = BASE64.decode(parse::<&str>(raw.get())?);
        let data = data.map_err(|e| RuntimeError::Invalid(format!("Damaged PDF: {e}")))?;
        pdfs.insert(id, Arc::new(data));
    }
    if file.kind.as_ref().is_some_and(|k| k == "library-backup") {
        if let Some(notes) = file.notes.take() {
            if notes.is_empty() {
                return Err(RuntimeError::Invalid("Backup contains no notes".into()));
            }
            let notes = notes.into_iter().map(|note| read_note(note, &pdfs));
            return Ok(ValidatedBackup::LibraryBackup(
                notes.collect::<Result<_, _>>()?,
            ));
        }
    }
    let note = file.note.take().map_or(file, |note| *note);
    Ok(ValidatedBackup::Note(read_note(note, &pdfs)?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_image_prefix_check_is_case_insensitive_and_safe() {
        assert!(is_embedded_image_src("data:image/png;base64,AAAA"));
        assert!(is_embedded_image_src("DATA:IMAGE/JPEG;BASE64,AAAA"));
        assert!(is_embedded_image_src("Data:Image/WebP;Base64,AAAA"));
        assert!(!is_embedded_image_src(""));
        assert!(!is_embedded_image_src("data:image/svg+xml;base64,AAAA"));
        assert!(!is_embedded_image_src("https://example.com/a.png"));
    }
}
