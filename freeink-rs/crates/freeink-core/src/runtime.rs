use crate::color::normalize_hex;
use crate::hit::{ink_line, ink_reach, line_gap};
use crate::image_tools::BoxRect;
use crate::model::{
    ErasureMask, Item, MaskPoint, Note, Page, PageTemplate, PdfFiles, PdfPage, ShapeKind, LIMITS,
    MAX_PAGE_H,
};
use base64::{engine::general_purpose::STANDARD as BASE64, Engine};
use freeink_ink::{InkTool, RawSample, SmoothingLevel};
use serde::{Deserialize, Serialize};
use serde_json::{value::RawValue, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use thiserror::Error;

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum RuntimeError {
    #[error("{0}")]
    Invalid(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PageWindow {
    pub start: usize,
    pub end: isize,
    pub current: usize,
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

pub fn page_window(
    count: usize,
    scroll_top: f64,
    height: f64,
    page_height: f64,
    top: f64,
    gap: f64,
    overscan: isize,
) -> PageWindow {
    if count == 0 {
        return PageWindow {
            start: 0,
            end: -1,
            current: 0,
        };
    }
    let step = page_height + gap;
    let max_idx = (count - 1) as isize;
    let clamp_i = |v: isize| v.max(0).min(max_idx) as usize;
    PageWindow {
        start: clamp_i(((scroll_top - top) / step).floor() as isize - overscan),
        end: clamp_i(((scroll_top + height - top) / step).floor() as isize + overscan) as isize,
        current: clamp_i(
            ((scroll_top + height * 0.42 - top - page_height / 2.0) / step).round() as isize,
        ),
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

pub fn scale_erasures(erasures: &mut [ErasureMask], scale: f64, ox: f64, oy: f64) {
    for mask in erasures {
        mask.width *= scale;
        for p in &mut mask.points {
            p.x = ox + (p.x - ox) * scale;
            p.y = oy + (p.y - oy) * scale;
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
    let raw_pts: Vec<RawSample> = mask
        .points
        .iter()
        .map(|p| RawSample::new(p.x, p.y, 0.5))
        .collect();
    let area = stroke_bounds(&raw_pts, mask.width, InkTool::Pen);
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
        if ink_line(item).is_some_and(|ink| line_gap(&ink, &path) > reach) {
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

fn check_number(
    v: Option<&Value>,
    fallback: Option<f64>,
    min: f64,
    max: f64,
) -> Result<f64, RuntimeError> {
    let n = match v {
        None | Some(Value::Null) => fallback.ok_or_else(|| {
            RuntimeError::Invalid("Invalid note coordinates or dimensions".into())
        })?,
        Some(val) => val.as_f64().ok_or_else(|| {
            RuntimeError::Invalid("Invalid note coordinates or dimensions".into())
        })?,
    };
    if !n.is_finite() || n < min || n > max {
        return Err(RuntimeError::Invalid(
            "Invalid note coordinates or dimensions".into(),
        ));
    }
    Ok(n)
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
    let lower = src.to_ascii_lowercase();
    lower.starts_with("data:image/png;base64,")
        || lower.starts_with("data:image/jpeg;base64,")
        || lower.starts_with("data:image/jpg;base64,")
        || lower.starts_with("data:image/webp;base64,")
        || lower.starts_with("data:image/gif;base64,")
}

fn read_cut(raw_item: &Value) -> Result<[f64; 2], RuntimeError> {
    let end = |i: usize| {
        let cut = raw_item.get("cut").and_then(|cut| cut.get(i));
        check_number(cut, Some(0.0), 0.0, 1e9)
    };
    Ok([end(0)?, end(1)?])
}

/// Read one page, whatever its origin. Counts are not limited: the file size is.
pub fn validate_page(raw_page: &Value) -> Result<Page, RuntimeError> {
    let raw_items = raw_page
        .get("items")
        .and_then(Value::as_array)
        .ok_or_else(|| RuntimeError::Invalid("Invalid note page".into()))?;
    let template = match raw_page.get("template").and_then(Value::as_str) {
        Some("ruled") => PageTemplate::Ruled,
        Some("graph") => PageTemplate::Graph,
        Some("dots") => PageTemplate::Dots,
        Some("dark") => PageTemplate::Dark,
        Some("music") => PageTemplate::Music,
        _ => PageTemplate::Blank,
    };
    let mut items = Vec::with_capacity(raw_items.len());
    for raw_item in raw_items {
        let kind = raw_item.get("kind").and_then(Value::as_str).unwrap_or("");
        let item = match kind {
            "stroke" => {
                let pts = raw_item
                    .get("points")
                    .and_then(Value::as_array)
                    .filter(|pts| !pts.is_empty())
                    .ok_or_else(|| RuntimeError::Invalid("Invalid ink".into()))?;
                let mut points = Vec::with_capacity(pts.len());
                for p in pts {
                    points.push(RawSample {
                        x: check_number(p.get("x"), None, -10000.0, 10000.0)?,
                        y: check_number(p.get("y"), None, -10000.0, 10000.0)?,
                        p: check_number(p.get("p"), Some(0.5), 0.0, 1.0)?,
                        tx: check_number(p.get("tx"), Some(0.0), -90.0, 90.0)?,
                        ty: check_number(p.get("ty"), Some(0.0), -90.0, 90.0)?,
                        twist: check_number(p.get("twist"), Some(0.0), 0.0, 360.0)?,
                        t: None,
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
                    x: check_number(raw_item.get("x"), None, -10000.0, 10000.0)?,
                    y: check_number(raw_item.get("y"), None, -10000.0, 10000.0)?,
                    x2: check_number(raw_item.get("x2"), None, -10000.0, 10000.0)?,
                    y2: check_number(raw_item.get("y2"), None, -10000.0, 10000.0)?,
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
                    x: check_number(raw_item.get("x"), None, -10000.0, 10000.0)?,
                    y: check_number(raw_item.get("y"), None, -10000.0, 10000.0)?,
                    w: check_number(raw_item.get("w"), Some(500.0), 1.0, 10000.0)?,
                    size: check_number(raw_item.get("size"), Some(22.0), 1.0, 200.0)?,
                    weight: if raw_item.get("weight").and_then(Value::as_u64) == Some(600) {
                        600
                    } else {
                        400
                    },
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
                    x: check_number(raw_item.get("x"), None, -10000.0, 10000.0)?,
                    y: check_number(raw_item.get("y"), None, -10000.0, 10000.0)?,
                    w: check_number(raw_item.get("w"), Some(1.0), 1.0, 10000.0)?,
                    h: check_number(raw_item.get("h"), Some(1.0), 1.0, 10000.0)?,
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
    for (item, raw_item) in items.iter_mut().zip(raw_items) {
        let Some(masks) = raw_item.get("erasures") else {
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
                width: check_number(mask.get("width"), Some(20.0), 1e-6, 1e6)?,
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
    let pdf = match raw_page.get("pdf") {
        None | Some(Value::Null) => None,
        Some(pdf) => Some(PdfPage {
            file: pdf["file"].as_str().unwrap_or_default().into(),
            page: check_number(pdf.get("page"), None, 0.0, 1e6)? as u32,
            height: check_number(pdf.get("height"), None, 1.0, MAX_PAGE_H)?,
            data: None,
        }),
    };
    Ok(Page {
        id: None,
        template,
        items,
        pdf,
    })
}

/// The outside of a note or backup. Pages stay text until each is checked on its own, because
/// parsed ink takes several times the memory of the file.
#[derive(Deserialize)]
struct RawFile<'a> {
    #[serde(borrow)]
    pdfs: Option<BTreeMap<String, &'a RawValue>>,
    kind: Option<Value>,
    title: Option<Value>,
    #[serde(borrow)]
    note: Option<&'a RawValue>,
    #[serde(borrow)]
    notes: Option<Vec<&'a RawValue>>,
    #[serde(borrow)]
    pages: Option<Vec<&'a RawValue>>,
}

fn parse<'a, T: Deserialize<'a>>(json: &'a str) -> Result<T, RuntimeError> {
    serde_json::from_str(json).map_err(|e| RuntimeError::Invalid(format!("Damaged file: {e}")))
}

fn read_note(raw: RawFile, pdfs: &PdfFiles) -> Result<Note, RuntimeError> {
    let raw_pages = raw.pages.unwrap_or_default();
    if raw_pages.is_empty() {
        return Err(RuntimeError::Invalid("Invalid note: no pages".into()));
    }
    let title = raw.title.as_ref().and_then(Value::as_str);
    let mut note = Note {
        id: None,
        title: title.unwrap_or("Imported note").chars().take(200).collect(),
        created: 0,
        modified: 0,
        pages: raw_pages
            .into_iter()
            .map(|page| validate_page(&parse(page.get())?))
            .collect::<Result<_, _>>()?,
        closed: None,
    };
    note.set_pdf_files(pdfs);
    check_pdfs(&note)?;
    Ok(note)
}

/// A page without its PDF would silently show an empty sheet.
pub fn check_pdfs(note: &Note) -> Result<(), RuntimeError> {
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
    let mut pdfs = PdfFiles::new();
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
            let notes = notes.into_iter().map(|n| read_note(parse(n.get())?, &pdfs));
            return Ok(ValidatedBackup::LibraryBackup(
                notes.collect::<Result<_, _>>()?,
            ));
        }
    }
    let note = file.note.map(|n| parse(n.get())).transpose()?;
    Ok(ValidatedBackup::Note(read_note(
        note.unwrap_or(file),
        &pdfs,
    )?))
}
