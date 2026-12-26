use crate::room::PdfPart;
use freeink_ink::{InkTool, RawSample, SmoothingLevel, StrokeStyle};
use rayon::prelude::*;
use serde::{de::Error, Deserialize, Deserializer, Serialize, Serializer};
use serde_json::{value::to_raw_value, Map, Value};
use std::collections::BTreeMap;
use std::sync::Arc;

pub const PAGE_W: f64 = 816.0;
pub const PAGE_H: f64 = 1056.0;
/// Screen textures cannot be much taller than this.
pub const MAX_PAGE_H: f64 = 8000.0;
/// The widest text box and the largest picture that a file may hold.
pub const MAX_ITEM_SIZE: f64 = 10_000.0;

#[derive(Debug, Clone, Copy)]
pub struct Limits {
    pub title: usize,
    pub pages: usize,
    pub text: usize,
    pub image_pixels: u64,
    pub image_edge: u32,
    pub zip_bytes: u64,
}

pub const LIMITS: Limits = Limits {
    title: 200,
    pages: 2_000,
    text: 5_000_000,
    image_pixels: 4_000_000,
    image_edge: 4_096,
    zip_bytes: 100 * 1024 * 1024,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PageTemplate {
    #[default]
    Ruled,
    Blank,
    Graph,
    Dots,
    Dark,
    Music,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ShapeKind {
    #[default]
    Line,
    Arrow,
    Rect,
    Triangle,
    Ellipse,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct MaskPoint {
    pub x: f64,
    pub y: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ErasureMask {
    pub width: f64,
    pub points: Vec<MaskPoint>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub aspect: Option<f64>,
    /// As wide at the ends as in the middle. Older marks get narrower there, and keep doing
    /// so, or ink that was left would vanish from old notes.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub even: bool,
}

impl ErasureMask {
    /// The mark as a pen stroke, before `aspect` stretches it.
    pub fn stroke(&self) -> (Vec<RawSample>, StrokeStyle) {
        let aspect = self.aspect.unwrap_or(1.0);
        let points = self.points.iter();
        // The highlighter is the tool that keeps its width, 5 times the given one.
        let (tool, width) = if self.even {
            (InkTool::Highlighter, self.width / 5.0)
        } else {
            (InkTool::Pen, self.width)
        };
        (
            points
                .map(|p| RawSample::new(p.x, p.y / aspect, 0.5))
                .collect(),
            StrokeStyle {
                tool,
                width,
                smoothing: SmoothingLevel::Off,
                ..StrokeStyle::default()
            },
        )
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase", remote = "Self")]
pub enum Item {
    Stroke {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        id: Option<String>,
        #[serde(rename = "inkVersion", default = "default_ink_version")]
        ink_version: u8,
        #[serde(default)]
        tool: InkTool,
        #[serde(default = "default_color")]
        color: String,
        #[serde(default = "default_width")]
        width: f64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        smoothing: Option<SmoothingLevel>,
        #[serde(skip_deserializing)]
        points: Vec<RawSample>,
        /// See `StrokeStyle::cut`.
        #[serde(default, skip_serializing_if = "is_whole")]
        cut: [f64; 2],
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        erasures: Vec<ErasureMask>,
    },
    Shape {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        id: Option<String>,
        #[serde(default)]
        shape: ShapeKind,
        x: f64,
        y: f64,
        x2: f64,
        y2: f64,
        #[serde(default = "default_width")]
        width: f64,
        #[serde(default = "default_color")]
        color: String,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        erasures: Vec<ErasureMask>,
    },
    Text {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        id: Option<String>,
        text: String,
        x: f64,
        y: f64,
        #[serde(default = "default_text_width")]
        w: f64,
        #[serde(default = "default_text_size")]
        size: f64,
        #[serde(default = "default_text_weight")]
        weight: u16,
        /// The name of its font, or nothing for the usual one.
        #[serde(default, skip_serializing_if = "String::is_empty")]
        font: String,
        #[serde(default = "default_color")]
        color: String,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        erasures: Vec<ErasureMask>,
    },
    Image {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        id: Option<String>,
        src: Arc<str>,
        x: f64,
        y: f64,
        w: f64,
        h: f64,
        #[serde(default)]
        locked: bool,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        erasures: Vec<ErasureMask>,
    },
}

impl Serialize for Item {
    fn serialize<S: Serializer>(&self, to: S) -> Result<S::Ok, S::Error> {
        Self::serialize(self, to)
    }
}

/// Reads the points of a stroke straight from the text. An enum with a tag first collects all that
/// it holds in small pieces, which takes a third of the time that a page of ink needs.
impl<'de> Deserialize<'de> for Item {
    fn deserialize<D: Deserializer<'de>>(from: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        struct Parts {
            points: Option<Vec<RawSample>>,
            #[serde(flatten)]
            rest: Map<String, Value>,
        }
        let Parts { points, rest } = Parts::deserialize(from)?;
        let mut item = Self::deserialize(Value::Object(rest)).map_err(D::Error::custom)?;
        if let Self::Stroke { points: ink, .. } = &mut item {
            let points = points.ok_or_else(|| D::Error::missing_field("points"))?;
            // It grew while it was read. A copy takes no more than it needs, and unlike a smaller
            // `Vec` it gives the rest back on every system.
            *ink = if points.len() == points.capacity() {
                points
            } else {
                points.to_vec()
            };
        }
        Ok(item)
    }
}

fn is_whole(cut: &[f64; 2]) -> bool {
    *cut == [0.0; 2]
}
const fn default_ink_version() -> u8 {
    2
}
fn default_color() -> String {
    "#262e3a".to_string()
}
const fn default_width() -> f64 {
    3.0
}
const fn default_text_width() -> f64 {
    500.0
}
const fn default_text_size() -> f64 {
    22.0
}
const fn default_text_weight() -> u16 {
    400
}

impl Item {
    pub fn id(&self) -> Option<&str> {
        match self {
            Item::Stroke { id, .. }
            | Item::Shape { id, .. }
            | Item::Text { id, .. }
            | Item::Image { id, .. } => id.as_deref(),
        }
    }

    pub fn set_id(&mut self, new_id: Option<String>) {
        match self {
            Item::Stroke { id, .. }
            | Item::Shape { id, .. }
            | Item::Text { id, .. }
            | Item::Image { id, .. } => *id = new_id,
        }
    }

    pub fn is_locked(&self) -> bool {
        matches!(self, Item::Image { locked: true, .. })
    }

    pub fn erasures(&self) -> &[ErasureMask] {
        match self {
            Item::Stroke { erasures, .. }
            | Item::Shape { erasures, .. }
            | Item::Text { erasures, .. }
            | Item::Image { erasures, .. } => erasures,
        }
    }

    pub fn erasures_mut(&mut self) -> &mut Vec<ErasureMask> {
        match self {
            Item::Stroke { erasures, .. }
            | Item::Shape { erasures, .. }
            | Item::Text { erasures, .. }
            | Item::Image { erasures, .. } => erasures,
        }
    }
}

/// The original page of an imported PDF, shown under the ink.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PdfPage {
    /// Id of the PDF, which is stored once per note or file, apart from the pages.
    pub file: String,
    /// Counted from 0.
    pub page: u32,
    /// Page height when its width is `PAGE_W`.
    pub height: f64,
    /// What of it is shown where, after room was made. Empty when it is shown as it is.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub parts: Vec<PdfPart>,
    /// The whole PDF. Only the open note keeps it in memory.
    #[serde(skip)]
    pub data: Option<Arc<Vec<u8>>>,
}

/// The Word file that a note shows instead of its pages. The ink is inside.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WordFile {
    /// Its id. It is stored like a PDF, and gets a new id with every change.
    pub file: String,
    /// The whole file. Only the open note keeps it in memory.
    #[serde(skip)]
    pub data: Option<Arc<Vec<u8>>>,
}

/// PDFs and Word files by id.
pub type NoteFiles = BTreeMap<String, Arc<Vec<u8>>>;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Page {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    #[serde(default)]
    pub template: PageTemplate,
    #[serde(default)]
    /// Shared with undo snapshots; edit through `Arc::make_mut`.
    pub items: Vec<Arc<Item>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pdf: Option<PdfPage>,
}

impl Page {
    /// Whether nothing on the page changed. Edits replace items, never change them.
    pub fn same_content(&self, other: &Self) -> bool {
        fn pdf(p: &PdfPage) -> (&str, u32, f64, &[PdfPart]) {
            (p.file.as_str(), p.page, p.height, p.parts.as_slice())
        }
        self.template == other.template
            && self.pdf.as_ref().map(pdf) == other.pdf.as_ref().map(pdf)
            && self.items.len() == other.items.len()
            && (self.items.iter().zip(&other.items)).all(|(a, b)| Arc::ptr_eq(a, b))
    }

    pub fn new(template: PageTemplate) -> Self {
        Self {
            id: None,
            template,
            items: Vec::new(),
            pdf: None,
        }
    }

    /// Every page is `PAGE_W` wide.
    pub fn height(&self) -> f64 {
        self.pdf.as_ref().map_or(PAGE_H, |p| p.height)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Note {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    #[serde(default = "default_title")]
    pub title: String,
    #[serde(default)]
    pub created: i64,
    #[serde(default)]
    pub modified: i64,
    /// Never empty, except while the note is closed: then they are only in the library.
    /// Those of a Word file are blank, and only tell how many it has.
    #[serde(serialize_with = "write_pages")]
    pub pages: Vec<Page>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub word: Option<WordFile>,
    /// How many pages a closed note has, and the paper of the first.
    #[serde(skip)]
    pub closed: Option<(usize, PageTemplate)>,
}

/// On all cores: a full notebook has millions of numbers.
fn write_pages<S: Serializer>(pages: &[Page], to: S) -> Result<S::Ok, S::Error> {
    let texts = pages.par_iter().map(to_raw_value);
    let texts = texts.collect::<Result<Vec<_>, _>>();
    texts.map_err(serde::ser::Error::custom)?.serialize(to)
}

impl Note {
    pub fn new(id: String, title: impl Into<String>, template: PageTemplate, now_ms: i64) -> Self {
        Self {
            id: Some(id),
            title: title.into(),
            created: now_ms,
            modified: now_ms,
            pages: vec![Page::new(template)],
            word: None,
            closed: None,
        }
    }

    /// The number of pages and the paper of the first, also of a closed note.
    pub fn summary(&self) -> (usize, PageTemplate) {
        let first = self.pages.first().map(|p| p.template);
        let open = first.map(|paper| (self.pages.len(), paper));
        open.or(self.closed).unwrap_or_default()
    }

    /// The ids of the PDFs behind the pages and of the Word file, with those that are in memory.
    pub fn file_ids(&self) -> impl Iterator<Item = (&String, Option<&Arc<Vec<u8>>>)> {
        let pdfs = self.pages.iter().filter_map(|p| p.pdf.as_ref());
        let pdfs = pdfs.map(|p| (&p.file, p.data.as_ref()));
        pdfs.chain(self.word.iter().map(|w| (&w.file, w.data.as_ref())))
    }

    /// Those of them that are in memory.
    pub fn files(&self) -> NoteFiles {
        let files = self.file_ids();
        files
            .filter_map(|(id, data)| Some((id.clone(), data?.clone())))
            .collect()
    }

    /// Give the note its files, or none to free the memory.
    pub fn set_files(&mut self, files: &NoteFiles) {
        for pdf in self.pages.iter_mut().filter_map(|p| p.pdf.as_mut()) {
            pdf.data = files.get(&pdf.file).cloned();
        }
        if let Some(word) = &mut self.word {
            word.data = files.get(&word.file).cloned();
        }
    }

    /// Selection, moving and text editing find items by id, but `.freeink` files carry none.
    pub fn ensure_item_ids(&mut self, mut next_id: impl FnMut() -> String) {
        for item in self.pages.iter_mut().flat_map(|p| &mut p.items) {
            if item.id().is_none() {
                Arc::make_mut(item).set_id(Some(next_id()));
            }
        }
    }

    pub fn welcome(id: String, now_ms: i64) -> Self {
        let mut note = Self::new(id, "Welcome to FreeInk", PageTemplate::Ruled, now_ms);
        note.pages[0].items = vec![
            Item::Text {
                id: Some("welcome-title".into()),
                text: "Your ideas, in your own handwriting.".into(),
                x: 107.0,
                y: 104.0,
                w: 620.0,
                size: 28.0,
                weight: 600,
                font: String::new(),
                color: "#233751".into(),
                erasures: Vec::new(),
            }
            .into(),
            Item::Stroke {
                id: Some("welcome-line".into()),
                ink_version: 2,
                tool: InkTool::Pen,
                color: "#397cda".into(),
                width: 3.5,
                smoothing: Some(SmoothingLevel::Natural),
                points: vec![
                    RawSample::new(108.0, 185.0, 0.42),
                    RawSample::new(180.0, 190.0, 0.56),
                    RawSample::new(260.0, 184.0, 0.68),
                    RawSample::new(340.0, 190.0, 0.54),
                    RawSample::new(430.0, 185.0, 0.36),
                ],
                cut: [0.0; 2],
                erasures: Vec::new(),
            }
            .into(),
            Item::Text {
                id: Some("welcome-body".into()),
                text: "Write here with the pen. FreeInk saves by itself.\nClick “+ New note” on the left for fresh paper.\nStuck? Click “Help” at the lower left.".into(),
                x: 108.0,
                y: 201.0,
                w: 600.0,
                size: 22.0,
                weight: 400,
                font: String::new(),
                color: "#60738b".into(),
                erasures: Vec::new(),
            }
            .into(),
        ];
        note
    }
}

fn default_title() -> String {
    "Untitled note".to_string()
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SingleNoteEnvelope {
    pub app: String,
    pub version: u32,
    #[serde(default)]
    pub exported: String,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub pdfs: BTreeMap<String, String>,
    pub note: Note,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LibraryBackupEnvelope {
    pub app: String,
    pub version: u32,
    pub kind: String,
    #[serde(default)]
    pub exported: String,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub pdfs: BTreeMap<String, String>,
    pub notes: Vec<Note>,
}
