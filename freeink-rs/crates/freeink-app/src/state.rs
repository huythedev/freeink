use eframe::egui::{self, TextureHandle, Vec2};
use freeink_core::{
    hex_to_hsv, hit_item, hsv_to_hex, ink_distance, item_bounds, move_item, parse_page_range,
    resize_box, split_ink, tr, tr_fmt, tr_message, BoxRect, ErasureMask, HistorySnapshot,
    HistoryStack, Item, Language, Note, Page, PageSnapshot, PageTemplate, ResizeHandle, ShapeKind,
    ValidatedBackup, PAGE_W,
};
use freeink_ink::{InkTool, RawSample, SmoothingLevel};
use freeink_input::{InputSource, LiveStrokeBuffer, PalmRejector, PenQueue, PointerEvent};
use freeink_io::{
    create_vector_pdf, import_docx_file, import_image_file, import_image_rgba, import_pdf_file,
    load_freeink_file, sanitize_file_name, save_library_backup, save_note_file, write_atomic,
    ImportedImage, IoError, NotebookStore, PdfExportOptions,
};
use freeink_render::{
    render_page_export, DirtyRect, ExportBackground, ExportImageFormat, RenderResources,
    WetDrySurface,
};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::mpsc::Receiver;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use uuid::Uuid;

pub const PALETTE: &[&str] = &[
    "#262e3a", "#db464c", "#f0a829", "#49b976", "#397cda", "#9359cb", "#ec78ad", "#ffffff",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActiveTool {
    Pen,
    Pencil,
    Highlighter,
    ObjectEraser,
    PixelEraser,
    Lasso,
    Shape,
    Text,
    Hand,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExportTab {
    Pdf,
    Image,
    FreeInk,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PdfScope {
    All,
    Current,
    Custom,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImageScope {
    Current,
    All,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FreeInkScope {
    Current,
    AllNotes,
}

#[derive(Debug, Clone)]
pub struct LinkedFile {
    pub path: PathBuf,
    pub dirty: bool,
}

#[derive(Debug, Clone)]
pub struct ToastItem {
    pub message: String,
    pub reveal_path: Option<PathBuf>,
    pub open_path: Option<PathBuf>,
    /// Offer to restart into the downloaded update.
    pub update: bool,
    pub expires_at: Instant,
}

/// Names the notes in a folder that the old Electron app wrote for this one.
pub const OLD_LIBRARY: &str = "library.json";

#[derive(Deserialize)]
struct OldLibrary {
    notes: Vec<OldNote>,
    current: Option<String>,
    lang: Option<String>,
}

#[derive(Deserialize)]
struct OldNote {
    file: String,
    id: String,
    title: String,
    created: i64,
    modified: i64,
}

pub struct TextEditSession {
    pub item_id: Option<String>,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub size: f64,
    pub weight: u16,
    pub color: String,
    pub text: String,
}

/// The selection being moved or resized. The page changes once, when the drag ends; until
/// then the items are hidden on it and shown as a picture above it.
pub struct Drag {
    /// `None` moves the selection.
    pub handle: Option<ResizeHandle>,
    /// Bounds of the selection when the drag began.
    pub start: BoxRect,
    pub from: (f64, f64),
    pub to: (f64, f64),
    pub keep_aspect: bool,
    pub page_height: f64,
    pub moved: bool,
    pub picture: Option<TextureHandle>,
}

impl Drag {
    pub fn target(&self) -> BoxRect {
        let (dx, dy) = (self.to.0 - self.from.0, self.to.1 - self.from.1);
        let b = self.start;
        match self.handle {
            Some(h) => resize_box(
                b,
                h,
                dx,
                dy,
                PAGE_W,
                self.page_height,
                self.keep_aspect,
                24.0,
            ),
            // Its middle stays on the page, so it can always be grabbed again.
            None => BoxRect {
                x: (b.x + dx).clamp(-b.w / 2.0, PAGE_W - b.w / 2.0),
                y: (b.y + dy).clamp(-b.h / 2.0, self.page_height - b.h / 2.0),
                ..b
            },
        }
    }
}

/// Choices remembered between runs.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    lang: Language,
    color: String,
    width: f64,
    pencil: (String, f64),
    highlighter: (String, f64),
    text: (String, f64),
    eraser_width: f64,
    pixel_eraser: bool,
    smoothing: SmoothingLevel,
    pressure: bool,
    /// None follows the system.
    dark: Option<bool>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            lang: Language::En,
            color: PALETTE[0].into(),
            width: 3.0,
            pencil: (PALETTE[0].into(), 2.0),
            highlighter: (PALETTE[2].into(), 4.0),
            text: (PALETTE[0].into(), 22.0),
            eraser_width: 20.0,
            pixel_eraser: false,
            smoothing: SmoothingLevel::Natural,
            pressure: true,
            dark: None,
        }
    }
}

pub struct ExportModalState {
    pub open: bool,
    pub tab: ExportTab,
    pub filename: String,
    pub pdf_scope: PdfScope,
    pub pdf_range: String,
    pub pdf_range_error: String,
    pub pdf_include_bg: bool,
    pub img_scope: ImageScope,
    pub img_format: ExportImageFormat,
    pub img_scale: f32,
    pub img_bg: ExportBackground,
    pub freeink_scope: FreeInkScope,
}

pub struct ColorPickerState {
    pub open: bool,
    pub h: f32,
    pub s: f32,
    pub v: f32,
    pub hex_input: String,
}

pub struct NewNoteModalState {
    pub open: bool,
    pub title: String,
    pub template: PageTemplate,
}

pub struct RenameModalState {
    pub open: bool,
    pub note_id: String,
    pub title: String,
}

pub struct PageView {
    pub surface: WetDrySurface,
    pub texture: Option<TextureHandle>,
    stale: bool,
    /// The PDF behind the page is still being drawn.
    waiting: bool,
}

impl PageView {
    fn new(scale: f32) -> Self {
        Self {
            surface: WetDrySurface::new(scale),
            texture: None,
            stale: true,
            waiting: false,
        }
    }

    pub fn upload(&mut self, ctx: &egui::Context, rect: DirtyRect) {
        let rgba = self.surface.composite_rgba_patch(rect);
        let img =
            egui::ColorImage::from_rgba_unmultiplied([rect.w as usize, rect.h as usize], &rgba);
        let options = egui::TextureOptions::LINEAR;
        match &mut self.texture {
            Some(tex) if rect == self.surface.full_rect() => tex.set(img, options),
            Some(tex) => tex.set_partial([rect.x as usize, rect.y as usize], img, options),
            None => self.texture = Some(ctx.load_texture("freeink_page", img, options)),
        }
    }
}

/// Space above the first page and below the last one, in screen points.
pub const PAGE_MARGIN: f32 = 22.0;
const PAGE_GAP: f32 = 24.0;

pub struct FreeInkApp {
    /// `Err` holds why the database cannot be used; nothing is saved then.
    pub store: Result<NotebookStore, String>,
    pub notes: Vec<Note>,
    pub current_note_idx: usize,
    pub current_page_idx: usize,
    pub linked_files: HashMap<String, LinkedFile>,
    pub history: HistoryStack,
    pub lang: Language,

    pub resources: RenderResources,
    /// Rendered pages near the viewport, by page index.
    pub views: HashMap<usize, PageView>,
    /// Canvas size on screen, set every frame.
    pub view_size: Vec2,

    pub tool: ActiveTool,
    pub last_eraser: ActiveTool,
    pub shape_kind: ShapeKind,
    /// Color and width of the tool in use. For text, the width is the letter size.
    pub color: String,
    pub width: f64,
    /// What each tool goes back to: pen and shapes, pencil, highlighter, text.
    pub inks: [(String, f64); 4],
    /// The one `color` and `width` belong to.
    pub ink: usize,
    pub eraser_width: f64,
    pub smoothing: SmoothingLevel,
    pub pressure: bool,
    /// The theme; None follows the system.
    pub dark: Option<bool>,
    pub saved_settings: Settings,
    pub ruler: bool,
    pub zoom: f32,
    /// Pages are redrawn at the new size once zooming pauses.
    pub zoomed_at: Instant,
    pub pan: Vec2,

    pub logo: Option<TextureHandle>,
    pub sidebar_open: bool,
    pub search_query: String,
    pub selection: Vec<String>,
    pub live_stroke: Option<LiveStrokeBuffer>,
    pub live_tool: InkTool,
    pub live_erase_pts: Vec<RawSample>,
    pub live_shape: Option<((f64, f64), (f64, f64))>,
    pub live_lasso: Vec<(f64, f64)>,
    /// Moving or resizing the selection.
    pub drag: Option<Drag>,
    /// The pointer went down on the canvas and has not been lifted.
    pub drawing: Option<InputSource>,
    /// The object eraser already took something in this gesture.
    pub erased: bool,
    /// Where the object eraser was last.
    pub erase_from: (f64, f64),
    /// Tool of the gesture in progress: the pen's eraser end overrides `tool`.
    pub gesture_tool: ActiveTool,
    pub pen_queue: PenQueue,
    pub palm: PalmRejector,
    pub last_sample: Option<PointerEvent>,
    pub text_edit: Option<TextEditSession>,

    pub export_modal: ExportModalState,
    pub color_picker: ColorPickerState,
    pub new_note_modal: NewNoteModalState,
    pub rename_modal: RenameModalState,
    pub show_shortcuts: bool,
    pub printing: Option<crate::print::Printing>,
    /// Ids of notes with changes not yet in the database.
    pub unsaved: HashSet<String>,
    /// When the oldest unsaved change was made.
    pub unsaved_since: Option<Instant>,
    /// When `autosave` writes next.
    pub save_due: Option<Instant>,
    pub save_error: Option<String>,
    pub toast: Option<ToastItem>,

    /// Files that later starts of the app were asked to open.
    pub open_requests: Option<Receiver<Vec<PathBuf>>>,
    pub instance: Option<crate::instance::Instance>,
    /// Where and what to tell the old app about its notes.
    pub old_notes_report: Option<(PathBuf, String)>,

    pub updater: crate::updater::UpdaterController,
    pub should_close_for_update: bool,

    /// For `paste_requested`.
    pub command_at: Option<f64>,
    pub v_pressed: bool,

    pub show_hud: bool,
    pub last_frame_at: Instant,
    pub frame_ms: f64,
    pub wet_draw_us: u128,
    pub input_count_window: usize,
    pub input_hz: f64,
    pub input_window_start: Instant,
}

pub fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

pub fn new_id() -> String {
    Uuid::new_v4().to_string()
}

/// The language to start with, before one was chosen.
fn system_language() -> Language {
    match sys_locale::get_locale() {
        Some(name) if name.starts_with("vi") && !cfg!(test) => Language::Vi,
        _ => Language::En,
    }
}

pub fn doc_stem(title: &str) -> String {
    sanitize_file_name(title, "FreeInk Note")
}

pub fn is_selected(selection: &[String], item: &Item) -> bool {
    item.id()
        .is_some_and(|id| selection.iter().any(|s| s == id))
}

/// Resize handles of a box: corners first, they win on small images.
pub fn handles(b: BoxRect) -> [(ResizeHandle, f64, f64); 8] {
    use ResizeHandle::*;
    let (r, m) = (b.x + b.w, b.x + b.w / 2.0);
    let (d, c) = (b.y + b.h, b.y + b.h / 2.0);
    [
        (Nw, b.x, b.y),
        (Ne, r, b.y),
        (Se, r, d),
        (Sw, b.x, d),
        (N, m, b.y),
        (E, r, c),
        (S, m, d),
        (W, b.x, c),
    ]
}

impl FreeInkApp {
    pub fn new(cc: &eframe::CreationContext<'_>, startup_files: Vec<PathBuf>) -> Self {
        let mut app = Self::with_store(NotebookStore::open_default(), startup_files);
        let ctx = cc.egui_ctx.clone();
        app.resources.pdfs.wake = Some(Arc::new(move || ctx.request_repaint()));
        crate::ui::configure(&cc.egui_ctx, &app.resources);
        #[cfg(windows)]
        {
            use eframe::wgpu::rwh::{HasWindowHandle, RawWindowHandle};
            if let Ok(RawWindowHandle::Win32(w)) = cc.window_handle().map(|h| h.as_raw()) {
                // SAFETY: eframe creates the app on the thread that owns this live window.
                unsafe {
                    freeink_input::win32::install_pointer_subclass(
                        w.hwnd.get(),
                        app.pen_queue.clone(),
                    );
                    // eframe gives the taskbar its icon only once the window is in front, but
                    // after an update it opens behind. The title bar already has the icon.
                    use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
                    use windows::Win32::UI::WindowsAndMessaging::{
                        SendMessageW, ICON_BIG, ICON_SMALL, WM_GETICON, WM_SETICON,
                    };
                    let window = HWND(w.hwnd.get() as *mut _);
                    let small = WPARAM(ICON_SMALL as usize);
                    let icon = SendMessageW(window, WM_GETICON, small, LPARAM(0));
                    let big = WPARAM(ICON_BIG as usize);
                    SendMessageW(window, WM_SETICON, big, LPARAM(icon.0));
                };
            }
        }
        app
    }

    pub(crate) fn with_store(
        store: Result<NotebookStore, IoError>,
        startup_files: Vec<PathBuf>,
    ) -> Self {
        let (store, library) = match store.and_then(|st| st.load_all().map(|lib| (st, lib))) {
            Ok((st, lib)) => (Ok(st), Some(lib)),
            Err(e) => (Err(e.to_string()), None),
        };
        let mut notes = Vec::new();
        let mut linked_files = HashMap::new();
        // Notes edited after their own .freeink file was last saved.
        let changed: Vec<String> = store
            .as_ref()
            .ok()
            .and_then(|st| serde_json::from_str(&st.get_meta("changed_links").ok()??).ok())
            .unwrap_or_default();
        let mut initial_current_id: Option<String> = None;

        let mut skipped = 0;
        if let Some(library) = library {
            initial_current_id = library.current_id;
            skipped = library.skipped;
            for (note, linked) in library.notes {
                if let (Some(id), Some(path)) = (&note.id, linked) {
                    let dirty = changed.contains(id);
                    linked_files.insert(id.clone(), LinkedFile { path, dirty });
                }
                notes.push(note);
            }
        }

        let is_new_library = notes.is_empty();
        if is_new_library {
            notes.push(Note::welcome(new_id(), now_ms()));
        }

        let current_note_idx = initial_current_id
            .as_deref()
            .and_then(|cid| notes.iter().position(|n| n.id.as_deref() == Some(cid)))
            .unwrap_or(0);

        let now = Instant::now();
        let default_color = PALETTE[0].to_string();
        let hsv = hex_to_hsv(&default_color, 0.0).unwrap_or(freeink_core::Hsv {
            h: 215.0,
            s: 0.35,
            v: 0.23,
        });
        let mut app = Self {
            store,
            notes,
            current_note_idx,
            current_page_idx: 0,
            linked_files,
            history: HistoryStack::new(),
            lang: Language::En,
            resources: RenderResources::new(),
            views: HashMap::new(),
            view_size: Vec2::ZERO,
            tool: ActiveTool::Pen,
            last_eraser: ActiveTool::ObjectEraser,
            shape_kind: ShapeKind::Line,
            color: default_color.clone(),
            width: 3.0,
            inks: Default::default(),
            ink: 0,
            eraser_width: 20.0,
            smoothing: SmoothingLevel::Natural,
            pressure: true,
            dark: None,
            saved_settings: Settings::default(),
            ruler: false,
            zoom: 1.0,
            zoomed_at: now,
            pan: Vec2::ZERO,
            logo: None,
            sidebar_open: false,
            search_query: String::new(),
            selection: Vec::new(),
            live_stroke: None,
            live_tool: InkTool::Pen,
            live_erase_pts: Vec::new(),
            live_shape: None,
            live_lasso: Vec::new(),
            drag: None,
            drawing: None,
            erased: false,
            erase_from: (0.0, 0.0),
            gesture_tool: ActiveTool::Pen,
            pen_queue: PenQueue::default(),
            palm: PalmRejector::new(500.0),
            last_sample: None,
            text_edit: None,
            export_modal: ExportModalState {
                open: false,
                tab: ExportTab::Pdf,
                filename: "FreeInk Note".into(),
                pdf_scope: PdfScope::All,
                pdf_range: "1".into(),
                pdf_range_error: String::new(),
                pdf_include_bg: true,
                img_scope: ImageScope::Current,
                img_format: ExportImageFormat::Png,
                img_scale: 2.0,
                img_bg: ExportBackground::Paper,
                freeink_scope: FreeInkScope::Current,
            },
            color_picker: ColorPickerState {
                open: false,
                h: hsv.h as f32,
                s: hsv.s as f32,
                v: hsv.v as f32,
                hex_input: default_color,
            },
            new_note_modal: NewNoteModalState {
                open: false,
                title: "Untitled note".into(),
                template: PageTemplate::Ruled,
            },
            rename_modal: RenameModalState {
                open: false,
                note_id: String::new(),
                title: String::new(),
            },
            show_shortcuts: false,
            printing: None,
            unsaved: HashSet::new(),
            unsaved_since: None,
            save_due: None,
            save_error: None,
            toast: None,
            open_requests: None,
            instance: None,
            old_notes_report: None,
            updater: crate::updater::UpdaterController::new(),
            should_close_for_update: false,
            command_at: None,
            v_pressed: false,
            show_hud: false,
            last_frame_at: now,
            frame_ms: 0.0,
            wet_draw_us: 0,
            input_count_window: 0,
            input_hz: 0.0,
            input_window_start: now,
        };

        app.load_settings();
        if is_new_library {
            app.persist_current_note();
        }
        app.load_current_pdfs();
        for file in startup_files {
            app.import_path(&file);
        }
        let warning = if app.store.is_err() {
            Some(app.t("Could not open your saved notes. Changes are not being saved; use Save to .freeink file to keep them."))
        } else if skipped > 0 {
            Some(tr_fmt(
                app.lang,
                "{count} damaged notes could not be opened. They were left untouched in the database.",
                &[("count", &skipped.to_string())],
            ))
        } else {
            None
        };
        if let Some(message) = warning {
            app.show_toast(message, None, None);
            if let Some(toast) = &mut app.toast {
                toast.expires_at = Instant::now() + Duration::from_secs(20);
            }
        }
        app
    }

    pub fn t(&self, key: &str) -> String {
        tr(self.lang, key)
    }

    pub fn tf(&self, key: &str, name: &str, value: impl ToString) -> String {
        tr_fmt(self.lang, key, &[(name, &value.to_string())])
    }

    pub fn current_note(&self) -> &Note {
        &self.notes[self.current_note_idx.min(self.notes.len() - 1)]
    }

    pub fn current_note_mut(&mut self) -> &mut Note {
        let idx = self.current_note_idx.min(self.notes.len() - 1);
        &mut self.notes[idx]
    }

    pub fn current_page(&self) -> &Page {
        let n = self.current_note();
        &n.pages[self.current_page_idx.min(n.pages.len() - 1)]
    }

    pub fn current_page_mut(&mut self) -> &mut Page {
        let p = self.current_page_idx;
        let n = self.current_note_mut();
        let idx = p.min(n.pages.len() - 1);
        &mut n.pages[idx]
    }

    pub fn current_link(&self) -> Option<&LinkedFile> {
        let id = self.current_note().id.as_deref()?;
        self.linked_files.get(id)
    }

    pub fn show_toast(
        &mut self,
        message: impl Into<String>,
        reveal: Option<PathBuf>,
        open: Option<PathBuf>,
    ) {
        let message = tr_message(self.lang, &message.into());
        let buttons = if reveal.is_some() || open.is_some() {
            3
        } else {
            0
        };
        // Long messages, mostly errors, need more time to read.
        let dur = 3 + buttons + message.chars().count() as u64 / 25;
        self.toast = Some(ToastItem {
            message,
            reveal_path: reveal,
            open_path: open,
            update: false,
            expires_at: Instant::now() + Duration::from_secs(dur),
        });
    }

    pub fn snapshot(&self) -> HistorySnapshot {
        let n = self.current_note();
        HistorySnapshot {
            pages: n
                .pages
                .iter()
                .map(|p| PageSnapshot {
                    template: p.template,
                    items: p.items.clone(),
                    pdf: p.pdf.clone(),
                })
                .collect(),
        }
    }

    pub fn push_history(&mut self) {
        let snap = self.snapshot();
        self.history.push(snap);
    }

    pub fn undo(&mut self) {
        self.commit_text_edit();
        let cur = self.snapshot();
        if let Some(prev) = self.history.undo(cur) {
            self.restore_snapshot(prev);
        }
    }

    pub fn redo(&mut self) {
        self.commit_text_edit();
        let cur = self.snapshot();
        if let Some(next) = self.history.redo(cur) {
            self.restore_snapshot(next);
        }
    }

    fn restore_snapshot(&mut self, snap: HistorySnapshot) {
        let n = self.current_note_mut();
        n.pages = snap
            .pages
            .into_iter()
            .map(|p| Page {
                id: None,
                template: p.template,
                items: p.items,
                pdf: p.pdf,
            })
            .collect();
        if self.current_page_idx >= self.current_note().pages.len() {
            self.current_page_idx = self.current_note().pages.len().saturating_sub(1);
        }
        self.selection.clear();
        self.mark_changed();
        self.rebuild_all_pages();
    }

    /// Record an edit. `autosave` writes it 1 s after the last one, or 10 s after the first.
    pub fn touch_note(&mut self, id: &str) {
        if let Some(n) = self.notes.iter_mut().find(|n| n.id.as_deref() == Some(id)) {
            n.modified = now_ms();
        }
        if let Some(link) = self.linked_files.get_mut(id) {
            link.dirty = true;
        }
        self.unsaved.insert(id.to_string());
        let now = Instant::now();
        let since = *self.unsaved_since.get_or_insert(now);
        self.save_due = Some((now + Duration::from_secs(1)).min(since + Duration::from_secs(10)));
    }

    /// Pen, pencil, highlighter and text each have their own color and width.
    pub fn use_tool_ink(&mut self) {
        self.inks[self.ink] = (self.color.clone(), self.width);
        self.ink = match self.tool {
            ActiveTool::Pen | ActiveTool::Shape => 0,
            ActiveTool::Pencil => 1,
            ActiveTool::Highlighter => 2,
            ActiveTool::Text => 3,
            _ => return,
        };
        let (color, width) = self.inks[self.ink].clone();
        if color != self.color {
            self.set_color(&color);
        }
        self.width = width;
    }

    fn settings(&self) -> Settings {
        let mut inks = self.inks.clone();
        inks[self.ink] = (self.color.clone(), self.width);
        let [(color, width), pencil, highlighter, text] = inks;
        Settings {
            lang: self.lang,
            color,
            width,
            pencil,
            highlighter,
            text,
            eraser_width: self.eraser_width,
            pixel_eraser: self.last_eraser == ActiveTool::PixelEraser,
            smoothing: self.smoothing,
            pressure: self.pressure,
            dark: self.dark,
        }
    }

    fn load_settings(&mut self) {
        let saved = self
            .store
            .as_ref()
            .ok()
            .and_then(|st| st.get_meta("settings").ok()?);
        // Unreadable settings are no reason to bother the user: start from the defaults.
        let s: Settings = saved
            .and_then(|json| serde_json::from_str(&json).ok())
            .unwrap_or_else(|| Settings {
                lang: system_language(),
                ..Settings::default()
            });
        self.lang = s.lang;
        self.set_color(&s.color);
        self.width = s.width.clamp(1.0, 24.0);
        let pen = (self.color.clone(), self.width);
        let ink = |(color, width): (String, f64)| (color, width.clamp(1.0, 24.0));
        let text = (s.text.0, s.text.1.clamp(1.0, 200.0));
        self.inks = [pen, ink(s.pencil), ink(s.highlighter), text];
        self.ink = 0;
        self.eraser_width = s.eraser_width.clamp(2.0, 100.0);
        if s.pixel_eraser {
            self.last_eraser = ActiveTool::PixelEraser;
        }
        self.smoothing = s.smoothing;
        self.pressure = s.pressure;
        self.dark = s.dark;
        self.saved_settings = self.settings();
    }

    /// Call when no button is down, so dragging a slider does not write every step.
    pub fn save_settings(&mut self) {
        let now = self.settings();
        if now == self.saved_settings {
            return;
        }
        if let (Ok(st), Ok(json)) = (&self.store, serde_json::to_string(&now)) {
            let _ = st.set_meta("settings", &json);
        }
        self.saved_settings = now;
    }

    /// Write recent edits once the user pauses, so saving never interrupts writing.
    pub fn autosave(&mut self, ctx: &egui::Context) {
        let Some(due) = self.save_due.filter(|_| self.drawing.is_none()) else {
            return;
        };
        let wait = due.saturating_duration_since(Instant::now());
        if wait.is_zero() || !ctx.input(|i| i.focused) {
            self.save_pending();
        } else {
            ctx.request_repaint_after(wait);
        }
    }

    pub fn touch_current(&mut self) {
        if let Some(id) = self.current_note().id.clone() {
            self.touch_note(&id);
        }
    }

    pub fn mark_changed(&mut self) {
        self.touch_current();
    }

    pub fn persist_current_note(&mut self) {
        self.unsaved.extend(self.current_note().id.clone());
        self.save_pending();
    }

    /// Write every unsaved note, including ones whose earlier save failed.
    pub fn save_pending(&mut self) {
        let links = self.linked_files.iter();
        let changed: Vec<_> = links.filter(|(_, l)| l.dirty).map(|(id, _)| id).collect();
        if let (Ok(st), Ok(json)) = (&self.store, serde_json::to_string(&changed)) {
            let _ = st.set_meta("changed_links", &json);
        }
        let mut error = None;
        for note in &self.notes {
            let Some(id) = note.id.as_deref().filter(|id| self.unsaved.contains(*id)) else {
                continue;
            };
            let link = self.linked_files.get(id).map(|l| l.path.as_path());
            let result = match &self.store {
                Ok(st) => st.save_note(note, link).map_err(|e| e.to_string()),
                Err(e) => Err(e.clone()),
            };
            match result {
                Ok(()) => {
                    self.unsaved.remove(id);
                }
                Err(e) => error = Some(e),
            }
        }
        self.unsaved_since = None;
        // A failed save is tried again, but not on every frame.
        self.save_due = error
            .as_ref()
            .map(|_| Instant::now() + Duration::from_secs(5));
        self.save_error = error;
    }

    /// Finish typing and save while the current indices still point at the edited note.
    /// Call before adding, removing or switching notes.
    fn finish_edits(&mut self) {
        if self.drawing.is_some() {
            self.discard_gesture(); // or its ink would land in the next note
        }
        self.commit_text_edit();
        self.save_pending();
    }

    /// Insert a note at the top, open it and save it.
    pub fn add_note(&mut self, note: Note) {
        self.finish_edits();
        self.notes.insert(0, note);
        self.activate_note(0);
        self.persist_current_note();
    }

    /// Redraw the current page before it is next shown.
    pub fn rebuild_page(&mut self) {
        if let Some(view) = self.views.get_mut(&self.current_page_idx) {
            view.stale = true;
        }
    }

    /// Redraw every page: the note or the page order changed.
    pub fn rebuild_all_pages(&mut self) {
        for view in self.views.values_mut() {
            view.stale = true;
        }
    }

    /// Render the page if needed. Returns whether it had to.
    pub fn prepare_page(&mut self, ctx: &egui::Context, idx: usize) -> bool {
        // One texture pixel per screen pixel, or pages look soft on scaled displays.
        let page = &self.notes[self.current_note_idx].pages[idx];
        let gpu_limit = ctx.input(|i| i.max_texture_side) as f32 / page.height().max(PAGE_W) as f32;
        let scale = (self.zoom * ctx.pixels_per_point())
            .min(gpu_limit)
            .clamp(0.4, 4.0);
        let settle = Duration::from_millis(150).saturating_sub(self.zoomed_at.elapsed());
        let view = self
            .views
            .entry(idx)
            .or_insert_with(|| PageView::new(scale));
        if !view.stale {
            if view.surface.scale == scale {
                return false;
            }
            if !settle.is_zero() {
                ctx.request_repaint_after(settle); // stretch the old picture meanwhile
                return false;
            }
        }
        view.surface.resize(scale, page.height());
        // Finished pictures are not shown while the pen is down, so do not start one then.
        let wait = self.drawing.is_some();
        // What is being moved or typed is shown above the page.
        let dragged = self.drag.as_ref().is_some_and(|d| d.moved);
        let typed = self.text_edit.as_ref().and_then(|t| t.item_id.as_deref());
        if idx == self.current_page_idx && (dragged || typed.is_some()) {
            let mut rest = page.clone();
            rest.items.retain(|it| {
                !(dragged && is_selected(&self.selection, it))
                    && (typed.is_none() || it.id() != typed)
            });
            view.waiting =
                !view
                    .surface
                    .rebuild_dry_with_resources(&rest, &mut self.resources, wait);
        } else {
            view.waiting =
                !view
                    .surface
                    .rebuild_dry_with_resources(page, &mut self.resources, wait);
        }
        view.upload(ctx, view.surface.full_rect());
        view.stale = false;
        true
    }

    /// Show PDF pages that were drawn in the background.
    pub fn receive_pdf_pages(&mut self) {
        // Never swap the page picture under a moving pen.
        if self.drawing.is_none() && self.resources.pdfs.receive() {
            for view in self.views.values_mut().filter(|v| v.waiting) {
                view.stale = true;
            }
        }
    }

    /// Distance from the top of the first page to the top of another, in screen points.
    /// One past the last page is allowed.
    pub fn page_top(&self, idx: usize) -> f32 {
        let above = self.current_note().pages[..idx].iter();
        above.map(|p| p.height() as f32 + PAGE_GAP).sum::<f32>() * self.zoom
    }

    /// Page at a vertical position measured from the top of the canvas.
    pub fn page_at(&self, y: f32) -> usize {
        let pages = &self.current_note().pages;
        let mut bottom = PAGE_MARGIN + self.pan.y;
        let below = |p: &Page| {
            bottom += (p.height() as f32 + PAGE_GAP) * self.zoom;
            y < bottom
        };
        pages.iter().position(below).unwrap_or(pages.len() - 1)
    }

    /// Make a page current without scrolling.
    pub fn select_page(&mut self, idx: usize) {
        if idx != self.current_page_idx {
            self.commit_text_edit();
            self.selection.clear();
            self.current_page_idx = idx;
        }
    }

    pub fn go_to_page(&mut self, idx: usize) {
        self.select_page(idx);
        self.pan.y = -self.page_top(idx);
    }

    /// Keep the pages in reach of the viewport.
    pub fn clamp_pan(&mut self) {
        let pages = self.current_note().pages.len();
        let height = self.page_top(pages) - PAGE_GAP * self.zoom + PAGE_MARGIN * 2.0;
        let width = PAGE_W as f32 * self.zoom + PAGE_MARGIN * 2.0;
        let extra = (Vec2::new(width, height) - self.view_size).max(Vec2::ZERO);
        self.pan.x = self.pan.x.clamp(-extra.x / 2.0, extra.x / 2.0);
        self.pan.y = self.pan.y.clamp(-extra.y, 0.0);
    }

    /// Zoom around the middle of the canvas.
    pub fn set_zoom(&mut self, next: f32) {
        self.zoom_at(next, self.view_size / 2.0);
    }

    /// Zoom while keeping the point under `anchor` (from the canvas top left) in place.
    pub fn zoom_at(&mut self, next: f32, anchor: Vec2) {
        let clamped = next.clamp(0.25, 3.0);
        if (clamped - self.zoom).abs() > 0.01 {
            let from_origin = anchor - Vec2::new(self.view_size.x / 2.0, PAGE_MARGIN);
            self.pan = from_origin - (from_origin - self.pan) * (clamped / self.zoom);
            self.zoom = clamped;
            self.zoomed_at = Instant::now();
        }
    }

    pub fn set_color(&mut self, hex: &str) {
        if let Some(norm) = freeink_core::normalize_hex(hex) {
            self.color = norm.clone();
            if let Ok(hsv) = hex_to_hsv(&norm, self.color_picker.h as f64) {
                self.color_picker.h = hsv.h as f32;
                self.color_picker.s = hsv.s as f32;
                self.color_picker.v = hsv.v as f32;
            }
            self.color_picker.hex_input = norm;
        }
    }

    pub fn sync_picker_hex(&mut self) {
        let hex = hsv_to_hex(
            self.color_picker.h as f64,
            self.color_picker.s as f64,
            self.color_picker.v as f64,
        );
        self.color = hex.clone();
        self.color_picker.hex_input = hex;
    }

    pub fn switch_note(&mut self, idx: usize) {
        if idx >= self.notes.len() {
            return;
        }
        self.finish_edits();
        self.activate_note(idx);
    }

    /// Keep PDFs in memory for the open note, and for notes that are not saved yet.
    fn load_current_pdfs(&mut self) {
        let Ok(st) = &self.store else {
            return;
        };
        for (i, note) in self.notes.iter_mut().enumerate() {
            let saved = note.id.as_ref().is_none_or(|id| !self.unsaved.contains(id));
            if i != self.current_note_idx && saved {
                note.set_pdf_files(&Default::default());
            }
        }
        let note = &mut self.notes[self.current_note_idx];
        if let Err(e) = st.load_pdfs(note) {
            self.show_toast(e.to_string(), None, None);
        }
    }

    /// A copy of a note with its PDFs, which are not in memory while it is closed.
    pub fn complete_note(&self, idx: usize) -> Note {
        let mut note = self.notes[idx].clone();
        if let Ok(st) = &self.store {
            // Saving a note without its PDF is refused later, so nothing is lost silently.
            let _ = st.load_pdfs(&mut note);
        }
        note
    }

    fn activate_note(&mut self, idx: usize) {
        self.current_note_idx = idx;
        self.current_page_idx = 0;
        self.history.clear();
        self.selection.clear();
        self.resources.images.clear();
        self.resources.pdfs.clear();
        self.pan = Vec2::ZERO;
        self.load_current_pdfs();
        if let (Ok(st), Some(id)) = (&self.store, &self.notes[idx].id) {
            let _ = st.set_meta("current_note_id", id);
        }
        self.rebuild_all_pages();
    }

    pub fn create_note(&mut self, title: String, template: PageTemplate) {
        let note = Note::new(
            new_id(),
            if title.trim().is_empty() {
                "Untitled note".into()
            } else {
                title
            },
            template,
            now_ms(),
        );
        self.add_note(note);
        self.show_toast(self.t("New note created"), None, None);
    }

    pub fn delete_note(&mut self, idx: usize) {
        if idx >= self.notes.len() {
            return;
        }
        self.finish_edits();
        if let (Ok(st), Some(id)) = (&self.store, &self.notes[idx].id) {
            if let Err(e) = st.delete_note(id) {
                self.show_toast(e.to_string(), None, None);
                return; // or it would come back at the next start
            }
        }
        if let Some(id) = self.notes.remove(idx).id {
            self.linked_files.remove(&id);
            self.unsaved.remove(&id);
        }
        if idx != self.current_note_idx {
            // Another note stays open where it was.
            self.current_note_idx -= usize::from(idx < self.current_note_idx);
            self.show_toast(self.t("Note deleted"), None, None);
            return;
        }
        if self.notes.is_empty() {
            self.notes.push(Note::new(
                new_id(),
                "Untitled note",
                PageTemplate::Ruled,
                now_ms(),
            ));
        }
        self.activate_note(0);
        self.persist_current_note();
        self.show_toast(self.t("Note deleted"), None, None);
    }

    pub fn bounds(&self, item: &Item) -> BoxRect {
        item_bounds(item, &|t, w, s, b| {
            self.resources.text.borrow_mut().height(t, w, s, b)
        })
    }

    pub fn hits(&self, item: &Item, x: f64, y: f64) -> bool {
        hit_item(item, x, y, &|t, w, s, b| {
            self.resources.text.borrow_mut().height(t, w, s, b)
        })
    }

    /// The item to take of those that are `hit` at a place: the top one or, among ink, the
    /// closest.
    pub fn item_at(&self, hit: impl Fn(&Item) -> bool, x: f64, y: f64) -> Option<usize> {
        let items = &self.current_page().items;
        let top = items.iter().rposition(|it| hit(it))?;
        let ink = |i: &usize| matches!(*items[*i], Item::Stroke { .. });
        if !ink(&top) {
            return Some(top);
        }
        let near = |i: &usize| ink_distance(&items[*i], x, y).unwrap_or(f64::INFINITY);
        let hits = (0..=top).rev().filter(ink).filter(|i| hit(&items[*i]));
        hits.min_by(|a, b| near(a).total_cmp(&near(b)))
    }

    /// Take away what the object eraser is on. A tap may miss the ink a little, but a swipe
    /// takes only what it touches.
    pub fn erase_object(&mut self, (x, y): (f64, f64), swipe: bool) {
        let hit = |app: &Self, it: &Item| {
            app.hits(it, x, y) && (!swipe || ink_distance(it, x, y).is_none_or(|d| d < 3.0))
        };
        self.part_ink(hit);
        let Some(idx) = self.item_at(|it| hit(self, it), x, y) else {
            return;
        };
        // One undo brings back everything a swipe took.
        if !std::mem::replace(&mut self.erased, true) {
            self.push_history();
        }
        self.current_page_mut().items.remove(idx);
        self.mark_changed();
        self.rebuild_page();
    }

    /// Cut the `touched` lines where the pixel eraser went through them. The page looks the
    /// same, but its parts can now be taken one by one.
    pub fn part_ink(&mut self, touched: impl Fn(&Self, &Item) -> bool) {
        let mut items = Vec::new();
        let mut parted = false;
        for it in &self.current_page().items {
            let erased = !it.erasures().is_empty() && touched(self, it);
            match erased.then(|| split_ink(it, new_id)).flatten() {
                Some(parts) => {
                    parted = true;
                    items.extend(parts.into_iter().map(Arc::new));
                }
                None => items.push(it.clone()),
            }
        }
        if parted {
            self.current_page_mut().items = items;
        }
    }

    /// Bounds around the selected items.
    pub fn selection_bounds(&self) -> Option<BoxRect> {
        let items = self.current_page().items.iter();
        items
            .filter(|it| is_selected(&self.selection, it))
            .map(|it| self.bounds(it))
            .reduce(|a, b| {
                let (x, y) = (a.x.min(b.x), a.y.min(b.y));
                BoxRect {
                    x,
                    y,
                    w: (a.x + a.w).max(b.x + b.w) - x,
                    h: (a.y + a.h).max(b.y + b.h) - y,
                }
            })
    }

    /// The selection is a single image, which can be resized.
    pub fn image_selected(&self) -> bool {
        let mut items = self.current_page().items.iter();
        self.selection.len() == 1
            && items
                .any(|it| matches!(**it, Item::Image { .. }) && is_selected(&self.selection, it))
    }

    /// Grab the selection at a page point: a resize handle within `reach`, or an item.
    pub fn start_drag(&mut self, p: (f64, f64), reach: f64) -> bool {
        let Some(start) = self.selection_bounds() else {
            return false;
        };
        let near = |&(_, x, y): &(ResizeHandle, f64, f64)| (x - p.0).hypot(y - p.1) <= reach;
        let handle = self
            .image_selected()
            .then(|| handles(start).into_iter().find(near))
            .flatten()
            .map(|(h, ..)| h);
        let mut items = self.current_page().items.iter();
        // Anywhere in the box that is shown around a selected item.
        let inside =
            |b: BoxRect| (b.x..=b.x + b.w).contains(&p.0) && (b.y..=b.y + b.h).contains(&p.1);
        if handle.is_none()
            && !items.any(|it| is_selected(&self.selection, it) && inside(self.bounds(it)))
        {
            return false;
        }
        self.drag = Some(Drag {
            handle,
            start,
            from: p,
            to: p,
            keep_aspect: true,
            page_height: self.current_page().height(),
            moved: false,
            picture: None,
        });
        true
    }

    pub fn finish_drag(&mut self) {
        let Some(drag) = self.drag.take().filter(|d| d.moved) else {
            return;
        };
        self.push_history();
        let next = drag.target();
        let sel = self.selection.clone();
        for it in &mut self.current_page_mut().items {
            if !is_selected(&sel, it) {
                continue;
            }
            match Arc::make_mut(it) {
                Item::Image {
                    x,
                    y,
                    w,
                    h,
                    erasures,
                    ..
                } if drag.handle.is_some() => {
                    let mut b = drag.start;
                    freeink_core::transform_image(&mut b, erasures, next);
                    (*x, *y, *w, *h) = (b.x, b.y, b.w, b.h);
                }
                item => move_item(item, next.x - drag.start.x, next.y - drag.start.y),
            }
        }
        self.mark_changed();
        self.rebuild_page();
    }

    pub fn delete_selection(&mut self) {
        if self.selection.is_empty() {
            return;
        }
        self.push_history();
        let sel = std::mem::take(&mut self.selection);
        self.current_page_mut()
            .items
            .retain(|it| !is_selected(&sel, it));
        self.mark_changed();
        self.rebuild_page();
    }

    pub fn select_all(&mut self) {
        self.commit_text_edit();
        self.tool = ActiveTool::Lasso;
        let items = self.current_page().items.iter();
        let ids = items.filter(|it| !it.is_locked()).filter_map(|it| it.id());
        self.selection = ids.map(String::from).collect();
    }

    /// Copy the selection next to itself and select the copy.
    pub fn duplicate_selection(&mut self) {
        let Some(b) = self.selection_bounds() else {
            return;
        };
        let page = self.current_page();
        // Back into the page at its edges.
        let step = |end: f64, limit: f64| if end + 18.0 > limit { -18.0 } else { 18.0 };
        let (dx, dy) = (step(b.x + b.w, PAGE_W), step(b.y + b.h, page.height()));
        let selected = page.items.iter();
        let copies: Vec<Item> = selected
            .filter(|it| is_selected(&self.selection, it))
            .map(|it| {
                let mut copy = Item::clone(it);
                copy.set_id(Some(new_id()));
                move_item(&mut copy, dx, dy);
                copy
            })
            .collect();
        self.push_history();
        let ids = copies.iter().filter_map(|it| it.id());
        self.selection = ids.map(String::from).collect();
        let copies = copies.into_iter().map(Arc::new);
        self.current_page_mut().items.extend(copies);
        self.mark_changed();
        self.rebuild_page();
    }

    /// Put the selection above or below everything else on the page.
    pub fn layer_selection(&mut self, front: bool) {
        self.push_history();
        let sel = self.selection.clone();
        // A stable sort keeps the order within the groups. Locked pictures are the paper.
        self.current_page_mut()
            .items
            .sort_by_key(|it| (!it.is_locked(), is_selected(&sel, it) == front));
        self.mark_changed();
        self.rebuild_page();
    }

    /// Place an image in the middle of the visible part of the page, ready to move or resize.
    pub fn insert_image(&mut self, img: ImportedImage) {
        self.commit_text_edit();
        let zoom = self.zoom as f64;
        let top = -(self.pan.y + PAGE_MARGIN) as f64 / zoom
            - self.page_top(self.current_page_idx) as f64 / zoom;
        let page_height = self.current_page().height();
        let bottom = (top + self.view_size.y as f64 / zoom).min(page_height);
        let top = top.max(0.0);
        let view = BoxRect {
            x: 0.0,
            y: top,
            w: PAGE_W,
            h: if bottom > top {
                bottom - top
            } else {
                page_height
            },
        };
        let place = |n| freeink_core::place_image(img.w as f64, img.h as f64, view, None, n);
        let mut rect = place(0.0);
        // Not exactly on top of an earlier one.
        let taken = |r: &BoxRect| {
            self.current_page().items.iter().any(
                |it| matches!(**it, Item::Image { x, y, .. } if (x - r.x).hypot(y - r.y) < 1.0),
            )
        };
        for n in 1..20 {
            if !taken(&rect) {
                break;
            }
            rect = place(n as f64 * 20.0);
        }
        self.push_history();
        let id = new_id();
        self.current_page_mut().items.push(Arc::new(Item::Image {
            id: Some(id.clone()),
            src: img.data_url.into(),
            x: rect.x,
            y: rect.y,
            w: rect.w,
            h: rect.h,
            locked: false,
            erasures: Vec::new(),
        }));
        self.selection = vec![id];
        self.tool = ActiveTool::Lasso;
        self.mark_changed();
        self.rebuild_page();
        self.show_toast(self.t("Image inserted"), None, None);
    }

    /// Insert the picture, or the copied picture files, on the clipboard.
    pub fn paste_image(&mut self) {
        let Ok(mut clipboard) = arboard::Clipboard::new() else {
            return;
        };
        if let Ok(files) = clipboard.get().file_list() {
            for path in files {
                self.import_path(&path);
            }
            return;
        }
        match clipboard.get_image() {
            Ok(img) => match import_image_rgba(img.width, img.height, img.bytes.into_owned()) {
                Ok(img) => self.insert_image(img),
                Err(e) => self.show_toast(e.to_string(), None, None),
            },
            Err(_) => self.show_toast(self.t("There is no picture to paste"), None, None),
        }
    }

    pub fn commit_text_edit(&mut self) {
        let Some(sess) = self.text_edit.take() else {
            return;
        };
        self.rebuild_page();
        let trimmed = sess.text.trim();
        let same = |it: &Arc<Item>| {
            it.id() == sess.item_id.as_deref()
                && matches!(&**it, Item::Text { text, size, color, .. }
                    if *text == sess.text && *size == sess.size && *color == sess.color)
        };
        if sess.item_id.is_some() && self.current_page().items.iter().any(same) {
            return; // opened and closed without a change
        }
        if let Some(existing_id) = sess.item_id {
            self.push_history();
            let page = self.current_page_mut();
            if trimmed.is_empty() {
                page.items
                    .retain(|it| it.id() != Some(existing_id.as_str()));
            } else if let Some(Item::Text {
                text,
                w,
                size,
                color,
                ..
            }) = page
                .items
                .iter_mut()
                .find(|it| it.id() == Some(existing_id.as_str()))
                .map(Arc::make_mut)
            {
                *text = sess.text;
                *w = sess.w;
                *size = sess.size;
                *color = sess.color;
            }
            self.mark_changed();
            self.rebuild_page();
        } else if !trimmed.is_empty() {
            self.push_history();
            self.current_page_mut().items.push(Arc::new(Item::Text {
                id: Some(new_id()),
                text: sess.text,
                x: sess.x,
                y: sess.y,
                w: sess.w,
                size: sess.size,
                weight: sess.weight,
                color: sess.color,
                erasures: Vec::new(),
            }));
            self.mark_changed();
            self.rebuild_page();
        }
    }

    pub fn smart_save(&mut self) {
        self.commit_text_edit();
        self.persist_current_note();
        if let Some(id) = self.current_note().id.clone() {
            if let Some(path) = self.linked_files.get(&id).map(|l| l.path.clone()) {
                let note = self.current_note().clone();
                match save_note_file(&path, &note) {
                    Ok(()) => {
                        if let Some(link) = self.linked_files.get_mut(&id) {
                            link.dirty = false;
                        }
                        self.persist_current_note();
                        let name = path
                            .file_name()
                            .and_then(|s| s.to_str())
                            .unwrap_or("file.freeink");
                        self.show_toast(self.tf("Saved to {file}", "file", name), Some(path), None);
                    }
                    Err(e) => self.show_toast(format!("Save failed: {e}"), None, None),
                }
                return;
            }
        }
        if let Some(e) = &self.save_error {
            let message = format!("{}: {e}", self.t("Save failed"));
            self.show_toast(message, None, None);
            return;
        }
        self.show_toast(
            self.tf(
                "Saved in FreeInk · {mod}+Shift+S to save as .freeink",
                "mod",
                crate::ui_topbar::MOD,
            ),
            None,
            None,
        );
    }

    pub fn save_as_freeink(&mut self, link: bool) {
        self.commit_text_edit();
        let default_name = format!("{}.freeink", doc_stem(&self.current_note().title));
        let Some(path) = rfd::FileDialog::new()
            .set_file_name(&default_name)
            .add_filter(self.t("FreeInk Notebook"), &["freeink"])
            .save_file()
        else {
            return;
        };
        let note = self.current_note().clone();
        match save_note_file(&path, &note) {
            Ok(()) => {
                if link {
                    if let Some(id) = note.id.clone() {
                        self.linked_files.insert(
                            id,
                            LinkedFile {
                                path: path.clone(),
                                dirty: false,
                            },
                        );
                    }
                }
                self.persist_current_note();
                let name = path
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or("file.freeink");
                self.show_toast(self.tf("Saved \"{file}\"", "file", name), Some(path), None);
            }
            Err(e) => self.show_toast(format!("Save failed: {e}"), None, None),
        }
    }

    pub fn backup_all_notes(&mut self) {
        self.commit_text_edit();
        let default_name = format!("FreeInk-Backup-{}.freeink", now_ms() / 1000);
        let Some(path) = rfd::FileDialog::new()
            .set_file_name(&default_name)
            .add_filter(self.t("FreeInk Backup"), &["freeink"])
            .save_file()
        else {
            return;
        };
        let notes: Vec<Note> = (0..self.notes.len())
            .map(|i| self.complete_note(i))
            .collect();
        match save_library_backup(&path, &notes) {
            Ok(()) => {
                let count = self.notes.len();
                self.show_toast(
                    self.tf("Backed up {count} notes", "count", count),
                    Some(path),
                    None,
                );
            }
            Err(e) => self.show_toast(format!("Backup failed: {e}"), None, None),
        }
    }

    pub fn open_file_dialog(&mut self) {
        let Some(path) = rfd::FileDialog::new()
            .add_filter(
                self.t("FreeInk / PDF / DOCX / Image"),
                &[
                    "freeink", "json", "pdf", "docx", "png", "jpg", "jpeg", "webp", "gif",
                ],
            )
            .pick_file()
        else {
            return;
        };
        self.import_path(&path);
    }

    /// Another PC may have changed the file of the open note since. Unsaved changes here win.
    fn reload_linked(&mut self, path: &Path) {
        if self.current_link().is_none_or(|l| l.dirty) {
            return;
        }
        let Ok(ValidatedBackup::Note(file)) = load_freeink_file(path) else {
            return;
        };
        // Ids are made up while loading.
        let content = |pages: &[Page]| -> Vec<Page> {
            let bare = |it: &Arc<Item>| {
                let mut it = Item::clone(it);
                it.set_id(None);
                Arc::new(it)
            };
            let pages = pages.iter().map(|p| Page {
                id: None,
                items: p.items.iter().map(bare).collect(),
                ..p.clone()
            });
            pages.collect()
        };
        let note = self.current_note();
        if note.title == file.title && content(&note.pages) == content(&file.pages) {
            return;
        }
        self.push_history();
        let note = self.current_note_mut();
        (note.title, note.pages) = (file.title, file.pages);
        note.modified = now_ms();
        self.current_page_idx = self
            .current_page_idx
            .min(self.current_note().pages.len() - 1);
        self.selection.clear();
        self.rebuild_all_pages();
        self.persist_current_note();
    }

    pub fn import_path(&mut self, path: &Path) {
        self.commit_text_edit();
        if path.join(OLD_LIBRARY).is_file() {
            self.import_old_notes(path);
            return;
        }
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        match ext.as_str() {
            "freeink" | "json" => {
                if let Some((idx, _)) = self.notes.iter().enumerate().find(|(_, n)| {
                    n.id.as_deref()
                        .and_then(|id| self.linked_files.get(id))
                        .is_some_and(|l| l.path == path)
                }) {
                    self.switch_note(idx);
                    self.reload_linked(path);
                    let title = self.notes[idx].title.clone();
                    self.show_toast(
                        self.tf("Switched to open note \"{title}\"", "title", title),
                        None,
                        None,
                    );
                    return;
                }
                match load_freeink_file(path) {
                    Ok(ValidatedBackup::Note(mut note)) => {
                        let id = new_id();
                        note.id = Some(id.clone());
                        note.created = now_ms();
                        note.modified = now_ms();
                        if ext == "freeink" {
                            self.linked_files.insert(
                                id,
                                LinkedFile {
                                    path: path.to_path_buf(),
                                    dirty: false,
                                },
                            );
                        }
                        self.add_note(note);
                        self.show_toast(self.t("Editable note imported"), None, None);
                    }
                    Ok(ValidatedBackup::LibraryBackup(restored)) => {
                        let count = restored.len();
                        self.finish_edits();
                        for mut n in restored.into_iter().rev() {
                            n.id = Some(new_id());
                            n.created = now_ms();
                            n.modified = now_ms();
                            self.unsaved.extend(n.id.clone());
                            self.notes.insert(0, n);
                        }
                        self.activate_note(0);
                        self.save_pending();
                        self.show_toast(
                            self.tf("Restored {count} notes from backup", "count", count),
                            None,
                            None,
                        );
                    }
                    Err(e) => self.show_toast(e.to_string(), None, None),
                }
            }
            "pdf" => match import_pdf_file(path) {
                Ok(mut note) => {
                    note.created = now_ms();
                    note.modified = now_ms();
                    self.add_note(note);
                    self.show_toast(
                        self.t("PDF opened, the original file stays as it is"),
                        None,
                        None,
                    );
                }
                Err(e) => self.show_toast(e.to_string(), None, None),
            },
            "docx" => match import_docx_file(path, self.resources.text.get_mut()) {
                Ok(note) => {
                    self.add_note(note);
                    self.show_toast("DOCX imported", None, None);
                }
                Err(e) => self.show_toast(e.to_string(), None, None),
            },
            "png" | "jpg" | "jpeg" | "webp" | "gif" => match import_image_file(path) {
                Ok(img) => self.insert_image(img),
                Err(e) => self.show_toast(e.to_string(), None, None),
            },
            _ => self.show_toast(
                "Supported: .freeink, .pdf, .docx, PNG, JPG, WebP, GIF",
                None,
                None,
            ),
        }
    }

    /// Take over the notes of the old Electron app. Doing it again adds only what changed since.
    fn import_old_notes(&mut self, dir: &Path) {
        let library = std::fs::read(dir.join(OLD_LIBRARY)).map_err(|e| e.to_string());
        let library = library.and_then(|json| {
            serde_json::from_slice::<OldLibrary>(&json).map_err(|e| e.to_string())
        });
        let mut moved = 0;
        let mut failed = Vec::new();
        let error = match library {
            Ok(library) => {
                moved = self.add_old_notes(dir, library, &mut failed);
                self.save_error.clone()
            }
            Err(e) => Some(e),
        };
        let report = serde_json::json!({ "moved": moved, "failed": failed, "error": error });
        self.old_notes_report = Some((dir.join("result.json"), report.to_string()));
        if let Some(e) = error {
            self.show_toast(format!("Save failed: {e}"), None, None);
        } else {
            let text = "{count} notes moved from the old FreeInk";
            self.show_toast(self.tf(text, "count", moved), None, None);
        }
    }

    fn add_old_notes(
        &mut self,
        dir: &Path,
        library: OldLibrary,
        failed: &mut Vec<String>,
    ) -> usize {
        self.finish_edits();
        let store = self.store.as_ref().ok();
        let meta = |key: &str| store.and_then(|st| st.get_meta(key).ok()?);
        // When each old note was last changed at the time it was taken over.
        let mut seen: HashMap<String, i64> = meta("old_notes")
            .and_then(|json| serde_json::from_str(&json).ok())
            .unwrap_or_default();
        if meta("settings").is_none() {
            self.lang = Language::from_code(library.lang.as_deref().unwrap_or("en"));
        }
        let untouched_welcome = matches!(self.notes.as_slice(),
            [n] if n.title == "Welcome to FreeInk" && n.created == n.modified);
        let open = self.current_note().id.clone();
        let mut current = None;
        let mut moved = 0;
        for old in library.notes.into_iter().rev() {
            if seen.get(&old.id) == Some(&old.modified) {
                continue;
            }
            let name = Path::new(&old.file).file_name().unwrap_or_default();
            let mut note = match load_freeink_file(&dir.join(name)) {
                Ok(ValidatedBackup::Note(note)) => note,
                Ok(_) => continue,
                Err(e) => {
                    failed.push(format!("{}: {e}", old.title));
                    continue;
                }
            };
            // A note that was taken over before and changed in the old app since is a second note.
            let taken = |n: &Note| n.id.as_deref() == Some(old.id.as_str());
            let id = if seen.contains_key(&old.id) || self.notes.iter().any(taken) {
                new_id()
            } else {
                old.id.clone()
            };
            if library.current.as_ref() == Some(&old.id) {
                current = Some(id.clone());
            }
            note.id = Some(id.clone());
            note.created = old.created;
            note.modified = old.modified;
            self.unsaved.insert(id);
            self.notes.insert(0, note);
            seen.insert(old.id, old.modified);
            moved += 1;
        }
        if moved == 0 {
            return 0;
        }
        self.save_pending();
        if self.save_error.is_none() {
            if let (Ok(st), Ok(json)) = (&self.store, serde_json::to_string(&seen)) {
                let _ = st.set_meta("old_notes", &json);
            }
            if untouched_welcome {
                if let (Ok(st), Some(id)) = (&self.store, self.notes.pop().and_then(|n| n.id)) {
                    let _ = st.delete_note(&id);
                }
            }
        }
        let show = current.or(open);
        let idx = self.notes.iter().position(|n| n.id == show);
        self.activate_note(idx.unwrap_or(0));
        moved
    }

    /// Save before the window closes. If that fails, ask before anything is lost.
    pub fn may_close(&mut self) -> bool {
        self.commit_text_edit();
        self.save_pending();
        if self.save_error.is_none() {
            return true;
        }
        let answer = rfd::MessageDialog::new()
            .set_level(rfd::MessageLevel::Warning)
            .set_title("FreeInk")
            .set_description(
                self.t("Your latest changes could not be saved. Close anyway and lose them?"),
            )
            .set_buttons(rfd::MessageButtons::YesNo)
            .show();
        answer == rfd::MessageDialogResult::Yes
    }

    pub fn open_export_modal(&mut self) {
        self.commit_text_edit();
        let total = self.current_note().pages.len();
        self.export_modal.filename = doc_stem(&self.current_note().title);
        self.export_modal.pdf_range = if total > 1 {
            format!("1-{total}")
        } else {
            "1".into()
        };
        self.export_modal.pdf_range_error.clear();
        if total == 1 {
            self.export_modal.img_scope = ImageScope::Current;
        }
        self.export_modal.open = true;
    }

    pub fn run_export_modal(&mut self) {
        let note = self.current_note().clone();
        let total = note.pages.len();
        let stem = doc_stem(&self.export_modal.filename);

        match self.export_modal.tab {
            ExportTab::Pdf => {
                let indices = match self.export_modal.pdf_scope {
                    PdfScope::All => (0..total).collect(),
                    PdfScope::Current => vec![self.current_page_idx.min(total - 1)],
                    PdfScope::Custom => match parse_page_range(&self.export_modal.pdf_range, total)
                    {
                        Ok(v) => v,
                        Err(e) => {
                            self.export_modal.pdf_range_error =
                                tr_message(self.lang, &e.to_string());
                            return;
                        }
                    },
                };
                let pages: Vec<Page> = indices.into_iter().map(|i| note.pages[i].clone()).collect();
                let include_bg = self.export_modal.pdf_include_bg;
                let Some(path) = rfd::FileDialog::new()
                    .set_file_name(format!("{stem}.pdf"))
                    .add_filter(self.t("PDF Document"), &["pdf"])
                    .save_file()
                else {
                    return;
                };
                match create_vector_pdf(
                    &pages,
                    self.resources.text.get_mut(),
                    PdfExportOptions {
                        include_background: include_bg,
                    },
                )
                .and_then(|bytes| write_atomic(&path, &bytes))
                {
                    Ok(()) => {
                        let name = path
                            .file_name()
                            .and_then(|s| s.to_str())
                            .unwrap_or("export.pdf");
                        self.export_modal.open = false;
                        self.show_toast(
                            self.tf("Exported \"{file}\"", "file", name),
                            Some(path.clone()),
                            Some(path),
                        );
                    }
                    Err(e) => self.show_toast(e.to_string(), None, None),
                }
            }
            ExportTab::Image => {
                let fmt = self.export_modal.img_format;
                let ext = if fmt == ExportImageFormat::Jpeg {
                    "jpg"
                } else {
                    "png"
                };
                let scale = self.export_modal.img_scale;
                let bg = self.export_modal.img_bg;
                let indices: Vec<usize> =
                    if total > 1 && self.export_modal.img_scope == ImageScope::All {
                        (0..total).collect()
                    } else {
                        vec![self.current_page_idx.min(total - 1)]
                    };
                if indices.len() == 1 {
                    let i = indices[0];
                    let default_name = if total > 1 {
                        format!("{stem} - {} {}.{ext}", self.t("page"), i + 1)
                    } else {
                        format!("{stem}.{ext}")
                    };
                    let Some(path) = rfd::FileDialog::new()
                        .set_file_name(&default_name)
                        .add_filter(
                            self.t(if fmt == ExportImageFormat::Jpeg {
                                "JPEG Image"
                            } else {
                                "PNG Image"
                            }),
                            &[ext],
                        )
                        .save_file()
                    else {
                        return;
                    };
                    match render_page_export(&note.pages[i], scale, bg, fmt, &mut self.resources)
                        .and_then(|b| write_atomic(&path, &b).map_err(|e| e.to_string()))
                    {
                        Ok(()) => {
                            let name = path
                                .file_name()
                                .and_then(|s| s.to_str())
                                .unwrap_or("page.png");
                            self.export_modal.open = false;
                            self.show_toast(
                                self.tf("Exported \"{file}\"", "file", name),
                                Some(path.clone()),
                                Some(path),
                            );
                        }
                        Err(e) => self.show_toast(e, None, None),
                    }
                } else {
                    let Some(dir) = rfd::FileDialog::new().pick_folder() else {
                        return;
                    };
                    let mut first: Option<PathBuf> = None;
                    for i in &indices {
                        let target =
                            dir.join(format!("{stem} - {} {}.{ext}", self.t("page"), i + 1));
                        match render_page_export(
                            &note.pages[*i],
                            scale,
                            bg,
                            fmt,
                            &mut self.resources,
                        )
                        .and_then(|b| write_atomic(&target, &b).map_err(|e| e.to_string()))
                        {
                            Ok(()) => {
                                if first.is_none() {
                                    first = Some(target);
                                }
                            }
                            Err(e) => {
                                self.show_toast(e, None, None);
                                return;
                            }
                        }
                    }
                    self.export_modal.open = false;
                    self.show_toast(
                        self.tf("Exported {count} images", "count", indices.len()),
                        first,
                        None,
                    );
                }
            }
            ExportTab::FreeInk => {
                self.export_modal.open = false;
                if self.export_modal.freeink_scope == FreeInkScope::AllNotes {
                    self.backup_all_notes();
                } else {
                    self.save_as_freeink(true);
                }
            }
        }
    }

    pub fn copy_current_page_image(&mut self) {
        let page = self.current_page().clone();
        let scale = self.export_modal.img_scale;
        let bg = self.export_modal.img_bg;
        match render_page_export(
            &page,
            scale,
            bg,
            ExportImageFormat::Png,
            &mut self.resources,
        ) {
            Ok(bytes) => {
                if let Ok(img) = image::load_from_memory(&bytes) {
                    let rgba = img.to_rgba8();
                    let data = arboard::ImageData {
                        width: rgba.width() as usize,
                        height: rgba.height() as usize,
                        bytes: std::borrow::Cow::Owned(rgba.into_raw()),
                    };
                    if let Ok(mut cb) = arboard::Clipboard::new() {
                        if cb.set_image(data).is_ok() {
                            self.show_toast(self.t("Page copied to clipboard"), None, None);
                            return;
                        }
                    }
                }
                self.show_toast("Clipboard copy failed", None, None);
            }
            Err(e) => self.show_toast(e, None, None),
        }
    }

    pub fn apply_pixel_eraser(&mut self, pts: Vec<RawSample>) {
        if pts.is_empty() {
            return;
        }
        let mask = ErasureMask {
            width: self.eraser_width,
            points: pts
                .into_iter()
                .map(|p| freeink_core::model::MaskPoint { x: p.x, y: p.y })
                .collect(),
            aspect: None,
            even: true,
        };
        let items = &self.current_page().items;
        let (items, changed) = freeink_core::erase_items(items, mask.clone(), |it| self.bounds(it));
        if changed {
            self.push_history();
            self.current_page_mut().items = items;
            self.part_ink(|_, it| it.erasures().last() == Some(&mask));
            self.mark_changed();
            self.rebuild_page();
        }
    }

    pub fn poll_updater(&mut self, ctx: &egui::Context) {
        let notices = self.updater.poll();
        for notice in notices {
            match notice {
                crate::updater::UpdaterNotification::Available { offer, quiet } => {
                    if !quiet {
                        self.show_toast(
                            self.tf("FreeInk {version} is available", "version", offer.version),
                            None,
                            None,
                        );
                    }
                }
                crate::updater::UpdaterNotification::UpToDate { quiet } => {
                    if !quiet {
                        self.show_toast(self.t("You have the latest FreeInk version."), None, None);
                    }
                }
                crate::updater::UpdaterNotification::Ready(offer) => {
                    let text = "FreeInk {version} is ready. It installs when you close the app.";
                    self.show_toast(self.tf(text, "version", offer.version), None, None);
                    if let Some(toast) = &mut self.toast {
                        toast.update = true;
                        toast.expires_at = Instant::now() + Duration::from_secs(15);
                    }
                }
                crate::updater::UpdaterNotification::Error { message, quiet } => {
                    if !quiet {
                        self.show_toast(
                            format!("{}: {message}", self.t("Update failed")),
                            None,
                            None,
                        );
                    }
                }
            }
        }
        if self.updater.is_busy() {
            ctx.request_repaint_after(Duration::from_millis(120));
        } else if let Some(wait) = self.updater.next_check_in() {
            ctx.request_repaint_after(wait);
        }
    }

    pub fn handle_update_click(&mut self) {
        match &self.updater.stage {
            crate::updater::UpdateStage::Idle
            | crate::updater::UpdateStage::UpToDate
            | crate::updater::UpdateStage::Error(_) => {
                self.updater.start_check(false);
            }
            crate::updater::UpdateStage::Available(_) => {
                self.updater.start_download();
            }
            crate::updater::UpdateStage::ReadyToInstall { .. } => {
                self.commit_text_edit();
                self.persist_current_note();
                if self.save_error.is_some() {
                    self.show_toast(self.t("Could not save notes before updating"), None, None);
                    return;
                }
                match self.updater.apply_and_restart() {
                    Ok(crate::updater::ApplyOutcome::Restarting) => {
                        self.should_close_for_update = true;
                    }
                    Ok(crate::updater::ApplyOutcome::OpenedExternally(path)) => {
                        let reveal = if path.exists() { Some(path) } else { None };
                        self.show_toast(self.t("Update ready to install"), reveal, None);
                    }
                    Err(e) => {
                        self.show_toast(format!("{}: {e}", self.t("Update failed")), None, None);
                    }
                }
            }
            crate::updater::UpdateStage::Checking
            | crate::updater::UpdateStage::Downloading { .. }
            | crate::updater::UpdateStage::Installing => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app() -> FreeInkApp {
        FreeInkApp::with_store(NotebookStore::open_in_memory(), Vec::new())
    }

    #[test]
    fn workspace_controls_work_at_desktop_and_minimum_sizes() {
        use egui::{Event, PointerButton, RawInput, Rect, Shape};
        for (size, lang, sidebar) in [
            (Vec2::new(1420., 920.), Language::En, true),
            (Vec2::new(760., 530.), Language::Vi, false),
        ] {
            let mut app = app();
            app.lang = lang;
            let ctx = egui::Context::default();
            crate::ui::configure(&ctx, &app.resources);
            let screen = Rect::from_min_size(egui::Pos2::ZERO, size);
            let frame = |app: &mut FreeInkApp, events| {
                ctx.run(
                    RawInput {
                        screen_rect: Some(screen),
                        events,
                        ..Default::default()
                    },
                    |ctx| app.draw_workspace(ctx),
                )
            };
            let press = |app: &mut FreeInkApp, pos| {
                for pressed in [true, false] {
                    frame(
                        app,
                        vec![
                            Event::PointerMoved(pos),
                            Event::PointerButton {
                                pos,
                                button: PointerButton::Primary,
                                pressed,
                                modifiers: Default::default(),
                            },
                        ],
                    );
                }
            };
            let click = |app: &mut FreeInkApp, key: &str| {
                let label = app.t(key);
                let output = frame(app, vec![]);
                let pos = output
                    .shapes
                    .iter()
                    .find_map(|shape| match &shape.shape {
                        Shape::Text(t) if t.galley.text().contains(&label) => {
                            Some(t.visual_bounding_rect().center())
                        }
                        _ => None,
                    })
                    .unwrap_or_else(|| panic!("missing {label}"));
                assert!(screen.contains(pos));
                press(app, pos);
            };
            frame(&mut app, vec![]);
            assert_eq!(app.sidebar_open, sidebar);
            for (choice, theme) in [("Light", egui::Theme::Light), ("Dark", egui::Theme::Dark)] {
                app.dark = Some(theme == egui::Theme::Light);
                let options = egui::pos2(size.x - 33., 30.);
                press(&mut app, options);
                click(&mut app, choice);
                frame(&mut app, vec![]);
                assert_eq!((ctx.theme(), app.dark), (theme, Some(choice == "Dark")));
                press(&mut app, options); // closes the menu again
            }
            app.sidebar_open = true;
            frame(&mut app, vec![]);
            // The lines around the panels meet: one edge from top to bottom, one above the feet.
            let panel = |id: &'static str| {
                let state = egui::containers::panel::PanelState::load(&ctx, egui::Id::new(id));
                state.unwrap().rect
            };
            let side = panel("freeink_sidebar");
            assert_eq!(side.y_range(), screen.y_range());
            for bar in ["freeink_topbar", "freeink_ribbon", "freeink_statusbar"] {
                assert_eq!(panel(bar).left(), side.right(), "{bar}");
            }
            assert_eq!(
                panel("sidebar_foot").top(),
                panel("freeink_statusbar").top()
            );
            click(&mut app, "New note");
            assert!(app.new_note_modal.open);
            frame(&mut app, vec![]);
            click(&mut app, "Graph paper");
            click(&mut app, "Create note");
            assert_eq!(app.notes.len(), 2);
            assert_eq!(app.current_page().template, PageTemplate::Graph);
            click(&mut app, "Fit");
            assert!(freeink_core::PAGE_H as f32 * app.zoom < size.y - 200.);
        }
    }

    #[test]
    fn long_notes_scroll_through_every_page() {
        use egui::{Event, MouseWheelUnit, PointerButton, RawInput, Rect};
        let path = std::env::temp_dir().join(format!("freeink-15p-{}.freeink", new_id()));
        let mut note = Note::new("n".into(), "15 pages", PageTemplate::Ruled, 1);
        note.pages = vec![Page::new(PageTemplate::Ruled); 15];
        save_note_file(&path, &note).unwrap();
        let mut app = app();
        app.import_path(&path);
        let _ = std::fs::remove_file(&path);
        assert_eq!(app.current_note().pages.len(), 15);

        let ctx = egui::Context::default();
        crate::ui::configure(&ctx, &app.resources);
        let screen = Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(1420., 920.));
        let frame = |app: &mut FreeInkApp, events| {
            let input = RawInput {
                screen_rect: Some(screen),
                events,
                ..Default::default()
            };
            let _ = ctx.run(input, |ctx| app.draw_workspace(ctx));
        };
        let over_page = egui::pos2(830., 500.);
        frame(&mut app, vec![Event::PointerMoved(over_page)]);
        let mut seen = vec![app.current_page_idx];
        for _ in 0..80 {
            let wheel = Event::MouseWheel {
                unit: MouseWheelUnit::Point,
                delta: Vec2::new(0., -250.),
                modifiers: Default::default(),
            };
            frame(&mut app, vec![wheel]);
            assert!(app.views.contains_key(&app.current_page_idx));
            assert!(app.views.len() <= 5, "off-screen pages must be freed");
            seen.push(app.current_page_idx);
        }
        seen.dedup();
        assert_eq!(seen, (0..15).collect::<Vec<_>>());

        // Pages match the screen pixels, also right after zooming settles.
        assert_eq!(app.views[&app.current_page_idx].surface.scale, app.zoom);
        // Zooming keeps the reader on the same page.
        app.go_to_page(9);
        frame(&mut app, vec![]);
        app.set_zoom(2.0);
        frame(&mut app, vec![]);
        assert_eq!(app.page_at(app.view_size.y / 2.0), 9);
        app.zoomed_at -= Duration::from_secs(1);
        frame(&mut app, vec![]);
        // egui's default limit is 2048 pixels; larger textures panic.
        let height = app.views[&9].surface.full_rect().h;
        assert!((2040..=2048).contains(&height), "{height}");

        // Ink lands on the page under the pen, not on the page last used.
        app.set_zoom(0.4);
        app.go_to_page(3);
        frame(&mut app, vec![]);
        let canvas_top = screen.bottom() - 50. - app.view_size.y;
        let y = canvas_top + PAGE_MARGIN + app.pan.y + 4.5 * app.page_top(1);
        let press = |pos, pressed| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        let at = |dx| egui::pos2(830. + dx, y);
        frame(&mut app, vec![Event::PointerMoved(at(0.))]);
        frame(&mut app, vec![press(at(0.), true)]);
        for i in 1..6 {
            frame(&mut app, vec![Event::PointerMoved(at(i as f32 * 8.))]);
        }
        frame(&mut app, vec![press(at(40.), false)]);
        let inked: Vec<usize> = (0..15)
            .filter(|&i| !app.current_note().pages[i].items.is_empty())
            .collect();
        assert_eq!(inked, [4]);
    }

    #[test]
    fn dots_slow_strokes_and_fast_taps_are_all_drawn() {
        use egui::{pos2, Event, PointerButton, Pos2, RawInput, Rect};
        let mut app = app();
        app.add_note(Note::new("n".into(), "ink", PageTemplate::Blank, 1));
        let ctx = egui::Context::default();
        crate::ui::configure(&ctx, &app.resources);
        let frame = |app: &mut FreeInkApp, events| {
            let input = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1420., 920.))),
                events,
                ..Default::default()
            };
            let _ = ctx.run(input, |ctx| app.draw_workspace(ctx));
        };
        let button = |pos, pressed| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        let strokes = |app: &FreeInkApp| -> Vec<Vec<(f64, f64)>> {
            app.current_page()
                .items
                .iter()
                .map(|it| match &**it {
                    Item::Stroke { points, .. } => points.iter().map(|p| (p.x, p.y)).collect(),
                    other => panic!("unexpected {other:?}"),
                })
                .collect()
        };
        let a = pos2(800., 500.);
        frame(&mut app, vec![Event::PointerMoved(a)]);

        // Ink shows while the pen creeps less than egui's 6 point drag threshold.
        frame(&mut app, vec![button(a, true)]);
        assert!(app.live_stroke.is_some(), "ink must start on contact");
        for i in 1..=8 {
            let pos = a + Vec2::new(i as f32 * 0.5, 0.);
            frame(&mut app, vec![Event::PointerMoved(pos)]);
        }
        assert!(app.live_stroke.as_ref().unwrap().points.len() >= 9);
        frame(&mut app, vec![button(a + Vec2::new(4., 0.), false)]);
        let slow = strokes(&app).remove(0);
        assert!((slow.last().unwrap().0 - slow[0].0 - 4.0 / app.zoom as f64).abs() < 0.01);

        // A dot, a tap within one frame, and a lift plus new press within one frame.
        frame(&mut app, vec![button(a, true)]);
        frame(&mut app, vec![button(a, false)]);
        assert_eq!(strokes(&app).len(), 2);
        frame(&mut app, vec![button(a, true), button(a, false)]);
        assert_eq!(strokes(&app).len(), 3);
        frame(&mut app, vec![button(a, true)]);
        frame(&mut app, vec![button(a, false), button(a, true)]);
        assert_eq!(strokes(&app).len(), 4);
        frame(&mut app, vec![button(a, false)]);
        assert_eq!(strokes(&app).len(), 5);

        // One eraser tap removes one of the stacked dots.
        app.tool = ActiveTool::ObjectEraser;
        frame(&mut app, vec![button(a, true)]);
        frame(&mut app, vec![button(a, false)]);
        assert_eq!(strokes(&app).len(), 4);
        app.tool = ActiveTool::Pen;

        // Hovering, or pressing outside the canvas, draws nothing.
        let toolbar = pos2(800., 30.);
        frame(&mut app, vec![Event::PointerMoved(toolbar)]);
        frame(&mut app, vec![button(toolbar, true)]);
        frame(&mut app, vec![Event::PointerMoved(a)]);
        frame(&mut app, vec![button(a, false)]);
        // Neither does the click that closes a dialog.
        app.new_note_modal.open = true;
        frame(&mut app, vec![]);
        frame(&mut app, vec![]);
        let outside = pos2(500., 800.);
        frame(&mut app, vec![Event::PointerMoved(outside)]);
        frame(&mut app, vec![button(outside, true)]);
        frame(&mut app, vec![button(outside, false)]);
        assert!(app.live_stroke.is_none());
        assert_eq!(strokes(&app).len(), 4);
    }

    #[test]
    fn pen_pressure_eraser_and_palm() {
        use egui::{pos2, Event, PointerButton, Pos2, RawInput, Rect, TouchPhase};
        use freeink_input::PointerPhase::{self, *};
        let mut app = app();
        app.add_note(Note::new("n".into(), "pen", PageTemplate::Blank, 1));
        let ctx = egui::Context::default();
        crate::ui::configure(&ctx, &app.resources);
        let ppp = 1.5;
        let mut time = 0.0;
        // One frame. `pen` is (phase, x, pressure, eraser); egui repeats it as a touch.
        let mut frame = |app: &mut FreeInkApp,
                         pen: &[(PointerPhase, f64, f64, bool)],
                         palm: &[(TouchPhase, f32)]| {
            let mut events = Vec::new();
            let mut touch = |phase, x| {
                let pos = pos2(x, 500.);
                events.push(Event::Touch {
                    device_id: egui::TouchDeviceId(0),
                    id: egui::TouchId(0),
                    phase,
                    pos,
                    force: None,
                });
                events.push(Event::PointerMoved(pos));
                if phase != TouchPhase::Move {
                    events.push(Event::PointerButton {
                        pos,
                        button: PointerButton::Primary,
                        pressed: phase == TouchPhase::Start,
                        modifiers: Default::default(),
                    });
                }
            };
            for &(phase, x, pressure, eraser_tip) in pen {
                app.pen_queue.lock().unwrap().push(PointerEvent {
                    pointer_id: 7,
                    source: InputSource::Pen,
                    phase,
                    x: x * ppp,
                    y: 500. * ppp,
                    pressure,
                    tilt_x: 20.,
                    tilt_y: -10.,
                    twist: 0.,
                    eraser_tip,
                    time_ms: 0.,
                });
                let phase = match phase {
                    Down => TouchPhase::Start,
                    Up => TouchPhase::End,
                    _ => TouchPhase::Move,
                };
                touch(phase, x as f32);
            }
            for &(phase, x) in palm {
                touch(phase, x);
            }
            time += 0.016;
            let mut input = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1420., 920.))),
                time: Some(time),
                events,
                ..Default::default()
            };
            input
                .viewports
                .get_mut(&egui::ViewportId::ROOT)
                .unwrap()
                .native_pixels_per_point = Some(ppp as f32);
            let _ = ctx.run(input, |ctx| app.draw_workspace(ctx));
        };
        frame(&mut app, &[], &[]);

        // Every sample keeps its own pressure and tilt, once, at the right place.
        frame(&mut app, &[(Hover, 700., 0., false)], &[]);
        frame(&mut app, &[(Down, 700., 0.1, false)], &[]);
        let batch = [(Move, 720., 0.4, false), (Move, 740., 0.9, false)];
        frame(&mut app, &batch, &[]);
        frame(&mut app, &[(Up, 750., 0., false)], &[]);
        let Item::Stroke { points, .. } = &*app.current_page().items[0] else {
            panic!("expected a stroke");
        };
        let pressures: Vec<f64> = points.iter().map(|p| p.p).collect();
        assert_eq!(pressures, [0.1, 0.4, 0.9, 0.9]);
        assert!(points.iter().take(3).all(|p| (p.tx, p.ty) == (20., -10.)));
        let length = points[3].x - points[0].x;
        assert!((length - 50. / app.zoom as f64).abs() < 0.01, "{length}");

        let sharp = &app.views[&0].surface;
        assert_eq!(sharp.scale, app.zoom * ppp as f32, "150% display");

        // A palm resting next to the pen draws nothing.
        use TouchPhase::{End, Move as Slide, Start};
        frame(&mut app, &[(Hover, 700., 0., false)], &[(Start, 900.)]);
        frame(&mut app, &[], &[(Slide, 950.)]);
        frame(&mut app, &[], &[(End, 950.)]);
        assert_eq!(app.current_page().items.len(), 1);

        // A palm that lands first is dropped when the pen touches.
        for _ in 0..40 {
            frame(&mut app, &[], &[]);
        }
        frame(&mut app, &[], &[(Start, 900.)]);
        assert_eq!(app.drawing, Some(InputSource::Touch));
        frame(&mut app, &[(Down, 600., 0.5, false)], &[(Slide, 950.)]);
        frame(&mut app, &[(Up, 610., 0., false)], &[(End, 950.)]);
        assert_eq!(app.current_page().items.len(), 2);

        // The eraser end erases with any tool selected, and the tool stays selected.
        frame(&mut app, &[(Down, 720., 0.5, true)], &[]);
        frame(&mut app, &[(Up, 720., 0., true)], &[]);
        assert_eq!(app.current_page().items.len(), 1);
        assert_eq!(app.tool, ActiveTool::Pen);

        // Opening another note mid-stroke does not carry the ink over.
        frame(&mut app, &[(Down, 700., 0.5, false)], &[]);
        app.switch_note(1);
        let count = app.current_page().items.len();
        frame(&mut app, &[(Up, 740., 0., false)], &[]);
        assert_eq!(app.current_page().items.len(), count);
        app.switch_note(0);

        // Fingers still draw when no pen is around.
        for _ in 0..40 {
            frame(&mut app, &[], &[]);
        }
        frame(&mut app, &[], &[(Start, 900.)]);
        frame(&mut app, &[], &[(End, 920.)]);
        assert_eq!(app.current_page().items.len(), 2);
    }

    #[test]
    fn each_tool_keeps_its_own_color_and_width() {
        let mut app = app();
        let mut pick = |tool, set: Option<(&str, f64)>| {
            app.tool = tool;
            app.use_tool_ink();
            let was = (app.color.clone(), app.width);
            if let Some((color, width)) = set {
                app.set_color(color);
                app.width = width;
            }
            was
        };
        let red = || ("#ff0000".to_string(), 5.0);
        pick(ActiveTool::Pen, Some(("#ff0000", 5.0)));
        let first = pick(ActiveTool::Highlighter, Some(("#00ff00", 7.0)));
        assert_eq!(first, (PALETTE[2].to_string(), 4.0));
        assert_eq!(pick(ActiveTool::Lasso, None), ("#00ff00".to_string(), 7.0));
        assert_eq!(pick(ActiveTool::Shape, None), red());
        assert_eq!(pick(ActiveTool::Text, None).1, 22.0, "letter size");
        assert_eq!(pick(ActiveTool::Pen, None), red());

        // Also after a restart, whichever tool was in use.
        pick(ActiveTool::Highlighter, None);
        app.save_settings();
        app.load_settings();
        app.tool = ActiveTool::Pen;
        app.use_tool_ink();
        assert_eq!((app.color.clone(), app.width), red());
        app.tool = ActiveTool::Highlighter;
        app.use_tool_ink();
        assert_eq!(app.width, 7.0);
    }

    #[test]
    fn erasers_reach_wrapped_lines_and_one_undo_brings_back_a_swipe() {
        use egui::{pos2, vec2, Event, PointerButton, Pos2, RawInput, Rect};
        let mut app = app();
        app.add_note(Note::new("n".into(), "erase", PageTemplate::Blank, 1));
        for y in [100.0, 400.0] {
            app.text_edit = typing(None, &"many words ".repeat(12));
            let text = app.text_edit.as_mut().unwrap();
            // Wide enough that the first ends above the second with any system's font.
            (text.y, text.w) = (y, 400.0);
            app.commit_text_edit();
        }
        let box_ = app.bounds(&app.current_page().items[0]);
        assert!((60.0..280.0).contains(&box_.h), "{} high", box_.h);
        let low = box_.y + box_.h - 15.0;
        app.apply_pixel_eraser(vec![RawSample::new(50.0, low, 0.5)]);
        assert_eq!(app.current_page().items[0].erasures().len(), 1);
        assert_eq!(app.current_page().items[1].erasures().len(), 0);
        app.undo();

        let ctx = egui::Context::default();
        crate::ui::configure(&ctx, &app.resources);
        let screen = Rect::from_min_size(Pos2::ZERO, vec2(1420., 920.));
        let frame = |app: &mut FreeInkApp, events| {
            let input = RawInput {
                screen_rect: Some(screen),
                events,
                ..Default::default()
            };
            let _ = ctx.run(input, |ctx| app.draw_workspace(ctx));
        };
        app.tool = ActiveTool::ObjectEraser;
        frame(&mut app, vec![]);
        let canvas = pos2(
            screen.right() - app.view_size.x / 2. - PAGE_W as f32 * app.zoom / 2.,
            screen.bottom() - 50. - app.view_size.y + PAGE_MARGIN,
        );
        let at = |y: f64| canvas + vec2(50., y as f32) * app.zoom;
        let button = |pos, pressed| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        let (a, b) = (at(low), at(415.0));
        frame(&mut app, vec![Event::PointerMoved(a), button(a, true)]);
        frame(&mut app, vec![Event::PointerMoved(b)]);
        frame(&mut app, vec![button(b, false)]);
        assert_eq!(app.current_page().items.len(), 0);
        app.undo();
        assert_eq!(app.current_page().items.len(), 2);
    }

    #[test]
    fn a_line_parted_by_the_pixel_eraser_is_taken_part_by_part() {
        let mut app = app();
        app.add_note(Note::new("n".into(), "parts", PageTemplate::Blank, 1));
        let stroke = |id: &str, y: f64| {
            let points = (0..=80).map(|i| RawSample::new(100.0 + f64::from(i) * 5.0, y, 0.5));
            Item::Stroke {
                id: Some(id.into()),
                ink_version: 2,
                tool: InkTool::Pen,
                color: "#000000".into(),
                width: 3.0,
                smoothing: None,
                points: points.collect(),
                cut: [0.0; 2],
                erasures: Vec::new(),
            }
        };
        let frame = Item::Shape {
            id: Some("frame".into()),
            shape: ShapeKind::Rect,
            x: 50.0,
            y: 50.0,
            x2: 700.0,
            y2: 900.0,
            width: 3.0,
            color: "#000000".into(),
            erasures: Vec::new(),
        };
        let page = app.current_page_mut();
        page.items = vec![stroke("a", 200.0).into(), frame.into()];
        let erase = |app: &mut FreeInkApp, line: [(f64, f64); 2]| {
            app.apply_pixel_eraser(line.map(|(x, y)| RawSample::new(x, y, 0.5)).to_vec());
        };
        // Nothing is there, although the frame goes around it.
        erase(&mut app, [(300.0, 400.0), (300.0, 500.0)]);
        assert!(!app.history.can_undo());

        erase(&mut app, [(300.0, 150.0), (300.0, 250.0)]);
        let items = &app.current_page().items;
        assert_eq!(items.len(), 3, "two halves and the frame");
        assert!(items[2].erasures().is_empty());
        // The right half goes, the left one stays. Undo brings the right one back.
        let mouse = |phase, x, y| PointerEvent {
            pointer_id: 0,
            source: InputSource::Mouse,
            phase,
            x,
            y,
            pressure: 0.5,
            tilt_x: 0.0,
            tilt_y: 0.0,
            twist: 0.0,
            eraser_tip: false,
            time_ms: 0.0,
        };
        app.gesture_tool = ActiveTool::ObjectEraser;
        app.tool_sample(mouse(freeink_input::PointerPhase::Down, 312.0, 200.0));
        let left = app.bounds(&app.current_page().items[0]);
        assert_eq!(app.current_page().items.len(), 2);
        assert!(left.x < 110.0 && left.x + left.w < 310.0, "{left:?}");
        app.undo();
        assert_eq!(app.current_page().items.len(), 3);

        // A quick swipe jumps over a line, and takes it all the same. One that only passes by
        // leaves the line alone, and a shaking hand takes one thing.
        let phase = freeink_input::PointerPhase::Move;
        app.current_page_mut().items = vec![stroke("a", 200.0).into(), stroke("b", 208.0).into()];
        app.tool_sample(mouse(freeink_input::PointerPhase::Down, 312.0, 199.0));
        app.tool_sample(mouse(phase, 313.0, 201.0));
        assert_eq!(app.current_page().items.len(), 1);
        app.current_page_mut().items = vec![stroke("a", 200.0).into(), stroke("b", 300.0).into()];
        app.tool_sample(mouse(freeink_input::PointerPhase::Down, 312.0, 100.0));
        app.tool_sample(mouse(phase, 312.0, 250.0));
        app.tool_sample(mouse(phase, 330.0, 291.0));
        assert_eq!(app.current_page().items[0].id(), Some("b"));
        assert_eq!(app.current_page().items.len(), 1);

        // The same for ink that an older version erased, here with the lasso.
        let mut old = stroke("old", 600.0);
        old.erasures_mut().push(ErasureMask {
            width: 20.0,
            points: vec![freeink_core::MaskPoint { x: 300.0, y: 600.0 }],
            aspect: None,
            even: false,
        });
        app.current_page_mut().items = vec![old.into()];
        app.live_lasso = vec![(80.0, 580.0), (200.0, 580.0), (200.0, 620.0), (80.0, 620.0)];
        app.finish_gesture(&egui::Context::default());
        assert_eq!(app.current_page().items.len(), 2);
        assert_eq!(app.selection, ["old"]);
        app.delete_selection();
        let right = app.bounds(&app.current_page().items[0]);
        assert!(right.x > 290.0, "{right:?}");

        // A ruled line has only its two ends, but is caught in the middle, too.
        let mut ruled = stroke("ruled", 300.0);
        if let Item::Stroke { points, .. } = &mut ruled {
            points.drain(1..80);
        }
        let kept = std::mem::replace(&mut app.current_page_mut().items, vec![ruled.into()]);
        app.live_lasso = vec![
            (280.0, 280.0),
            (320.0, 280.0),
            (320.0, 320.0),
            (280.0, 320.0),
        ];
        app.finish_gesture(&egui::Context::default());
        assert_eq!(app.selection, ["ruled"]);
        app.current_page_mut().items = kept;

        // Ink that is all gone leaves nothing behind.
        erase(&mut app, [(280.0, 600.0), (520.0, 600.0)]);
        assert!(app.current_page().items.is_empty());
    }

    #[test]
    fn a_print_job_that_crashed_does_not_block_the_next() {
        let mut app = app();
        let (job, answers) = std::sync::mpsc::channel();
        let busy = Default::default();
        app.printing = Some(crate::print::Printing { answers, busy });
        app.poll_printing(&Default::default());
        assert!(
            app.printing.is_some() && app.toast.is_none(),
            "still running"
        );
        drop(job);
        app.poll_printing(&Default::default());
        assert!(app.printing.is_none() && app.toast.is_some());
    }

    #[test]
    fn everything_but_the_paper_is_selected_and_copied() {
        let mut app = app();
        app.add_note(Note::new("n".into(), "all", PageTemplate::Blank, 1));
        let image = |id: &str, locked, y| Item::Image {
            id: Some(id.into()),
            src: "".into(),
            x: 0.0,
            y,
            w: 200.0,
            h: 100.0,
            locked,
            erasures: Vec::new(),
        };
        let bottom = app.current_page().height() - 100.0;
        app.current_page_mut().items = vec![
            image("paper", true, 0.0).into(),
            image("a", false, 10.0).into(),
            image("b", false, bottom).into(),
        ];
        let ids = |app: &FreeInkApp| -> Vec<String> {
            let items = app.current_page().items.iter();
            items.map(|it| it.id().unwrap().to_string()).collect()
        };
        app.select_all();
        assert_eq!(app.selection, ["a", "b"]);
        app.duplicate_selection();
        let now = ids(&app);
        assert_eq!((now.len(), &app.selection[..]), (5, &now[3..]));
        let copy = app.bounds(&app.current_page().items[4]);
        assert_eq!((copy.x, copy.y), (18.0, bottom - 18.0), "stays on the page");

        app.layer_selection(false);
        assert_eq!(ids(&app)[0], "paper");
        app.apply_pixel_eraser(vec![RawSample::new(100.0, 50.0, 0.5)]);
        let items = &app.current_page().items;
        assert!(items[0].erasures().is_empty(), "the paper cannot be erased");
        assert!(items.iter().any(|it| !it.erasures().is_empty()));
    }

    #[test]
    fn edits_are_saved_after_a_pause_and_undo_shares_items() {
        let ctx = egui::Context::default();
        let _ = ctx.run(Default::default(), |_| {}); // starts out unfocused
        let mut app = app();
        let text = |app: &FreeInkApp| {
            let (note, _) = &app.store.as_ref().unwrap().load_all().unwrap().notes[0];
            has_text(note, "new")
        };
        let before = app.current_page().items.clone();
        app.text_edit = typing(None, "new");
        app.commit_text_edit();
        app.autosave(&ctx);
        assert!(!text(&app) && !app.unsaved.is_empty(), "not while editing");

        app.drawing = Some(InputSource::Pen);
        app.save_due = Some(Instant::now());
        app.autosave(&ctx);
        assert!(!text(&app), "never while the pen is down");
        app.drawing = None;
        app.autosave(&ctx);
        assert!(text(&app) && app.unsaved.is_empty() && app.save_due.is_none());

        // Writing without a pause still saves within 10 s of the first change.
        app.mark_changed();
        app.unsaved_since = Instant::now().checked_sub(Duration::from_secs(10));
        app.mark_changed();
        assert!(app.save_due.unwrap() <= Instant::now());

        app.undo();
        let after = &app.current_page().items;
        assert!(before.iter().zip(after).all(|(a, b)| Arc::ptr_eq(a, b)));
    }

    #[test]
    fn images_move_resize_layer_and_undo() {
        use egui::{pos2, vec2, Event, PointerButton, Pos2, RawInput, Rect};
        let mut app = app();
        app.add_note(Note::new("n".into(), "img", PageTemplate::Blank, 1));
        let ctx = egui::Context::default();
        crate::ui::configure(&ctx, &app.resources);
        let screen = Rect::from_min_size(Pos2::ZERO, vec2(1420., 920.));
        let mut time = 0.0;
        let mut frame = |app: &mut FreeInkApp, events| {
            time += 0.016;
            let input = RawInput {
                screen_rect: Some(screen),
                time: Some(time),
                events,
                ..Default::default()
            };
            let _ = ctx.run(input, |ctx| app.draw_workspace(ctx));
        };
        frame(&mut app, vec![]);
        // Drag between two page points, checking that nothing changes before the release.
        let mut drag = |app: &mut FreeInkApp, from: (f64, f64), to: (f64, f64)| {
            let canvas = pos2(
                screen.right() - app.view_size.x,
                screen.bottom() - 50. - app.view_size.y,
            );
            let left = canvas.x + (app.view_size.x - PAGE_W as f32 * app.zoom) / 2.;
            let top = canvas.y + PAGE_MARGIN + app.pan.y;
            let at = |p: (f64, f64)| pos2(left, top) + vec2(p.0 as f32, p.1 as f32) * app.zoom;
            let (a, b) = (at(from), at(to));
            let button = |pos, pressed| Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed,
                modifiers: Default::default(),
            };
            let before = app.current_page().items.clone();
            frame(app, vec![Event::PointerMoved(a), button(a, true)]);
            frame(app, vec![Event::PointerMoved(a + (b - a) / 2.)]);
            frame(app, vec![Event::PointerMoved(b)]);
            assert_eq!(app.current_page().items, before);
            frame(app, vec![button(b, false)]);
        };
        let image_box = |app: &FreeInkApp| {
            let mut items = app.current_page().items.iter();
            items
                .find(|it| matches!(***it, Item::Image { .. }))
                .map(|it| app.bounds(it))
                .unwrap()
        };
        let near = |a: f64, b: f64| assert!((a - b).abs() < 1.0, "{a} is not {b}");

        let img = import_image_rgba(200, 100, vec![200; 200 * 100 * 4]).unwrap();
        app.insert_image(img.clone());
        assert!(app.image_selected() && app.tool == ActiveTool::Lasso);
        let b = image_box(&app);
        near(b.x + b.w / 2., PAGE_W / 2.);
        assert!(b.y >= 0. && b.y + b.h < app.view_size.y as f64 / app.zoom as f64);

        // Move it, then pull its bottom right corner: the shape is kept.
        let mid = (b.x + b.w / 2., b.y + b.h / 2.);
        drag(&mut app, mid, (mid.0 - 100., mid.1 + 40.));
        let m = image_box(&app);
        near(m.x, b.x - 100.);
        near(m.y, b.y + 40.);
        near(m.w, b.w);
        let corner = (m.x + m.w, m.y + m.h);
        drag(&mut app, corner, (corner.0 + 100., corner.1 + 50.));
        let r = image_box(&app);
        near(r.w, m.w + 100.);
        near(r.w / r.h, 2.);
        near(r.x, m.x);
        // One undo per drag.
        app.undo();
        near(image_box(&app).w, m.w);
        app.undo();
        near(image_box(&app).x, b.x);
        app.redo();
        app.redo();
        near(image_box(&app).w, r.w);

        // A tap selects, a second image goes elsewhere, layers swap and Delete removes.
        app.selection.clear();
        let inside = (r.x + 20., r.y + 20.);
        drag(&mut app, inside, inside);
        assert!(app.image_selected());
        let first = app.selection.clone();
        app.insert_image(img.clone());
        app.insert_image(img);
        let boxes: Vec<_> = app
            .current_page()
            .items
            .iter()
            .map(|i| app.bounds(i))
            .collect();
        assert!(boxes[1].x != boxes[2].x);
        app.selection = first.clone();
        app.layer_selection(true);
        assert!(is_selected(&first, &app.current_page().items[2]));
        app.layer_selection(false);
        assert!(is_selected(&first, &app.current_page().items[0]));
        app.delete_selection();
        assert_eq!(app.current_page().items.len(), 2);
    }

    #[test]
    fn settings_are_remembered() {
        let mut app = app();
        app.lang = Language::Vi;
        app.set_color("#db464c");
        app.width = 7.0;
        app.pressure = false;
        app.dark = Some(false);
        app.last_eraser = ActiveTool::PixelEraser;
        app.save_settings();
        let app = FreeInkApp::with_store(app.store.map_err(IoError::Invalid), Vec::new());
        assert_eq!((app.lang, app.width), (Language::Vi, 7.0));
        assert_eq!(app.color, "#db464c");
        assert!(!app.pressure && app.last_eraser == ActiveTool::PixelEraser);
        assert_eq!(app.dark, Some(false));

        // Unreadable settings fall back to the defaults.
        app.store
            .as_ref()
            .unwrap()
            .set_meta("settings", "{oops")
            .unwrap();
        let app = FreeInkApp::with_store(app.store.map_err(IoError::Invalid), Vec::new());
        assert_eq!((app.lang, app.width), (Language::En, 3.0));
    }

    #[test]
    fn linked_file_changes_are_remembered_after_restart() {
        let mut app = app();
        let id = app.current_note().id.clone().unwrap();
        let path = std::env::temp_dir().join(format!("{id}.freeink"));
        let link = LinkedFile {
            path: path.clone(),
            dirty: false,
        };
        app.linked_files.insert(id, link);
        app.persist_current_note();
        let restart =
            |app: FreeInkApp| FreeInkApp::with_store(app.store.map_err(IoError::Invalid), vec![]);

        let mut app = restart(app);
        assert!(!app.current_link().unwrap().dirty);
        app.mark_changed();
        app.save_pending();
        let mut app = restart(app);
        assert!(app.current_link().unwrap().dirty);
        app.smart_save();
        let mut app = restart(app);
        assert!(!app.current_link().unwrap().dirty);

        // Another PC changed the file: opening it again shows that, but keeps edits made here.
        let mut other = app.current_note().clone();
        app.import_path(&path);
        assert!(!app.history.can_undo(), "nothing new in the file");
        other.title = "elsewhere".into();
        other.pages[0].items.clear();
        save_note_file(&path, &other).unwrap();
        app.mark_changed();
        app.import_path(&path);
        assert_ne!(app.current_note().title, "elsewhere");
        let id = app.current_note().id.clone().unwrap();
        app.linked_files.get_mut(&id).unwrap().dirty = false;
        app.import_path(&path);
        assert_eq!(app.current_note().title, "elsewhere");
        assert!(app.current_page().items.is_empty() && !app.current_link().unwrap().dirty);
        app.undo();
        assert!(!app.current_page().items.is_empty());
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn pdf_pages_open_draw_and_come_back() {
        // A tall page and a slide.
        let mut doc = lopdf::Document::with_version("1.4");
        let tree = doc.new_object_id();
        let kids: Vec<lopdf::Object> = [[0, 0, 595, 842], [0, 0, 960, 540]]
            .into_iter()
            .map(|size| {
                let red =
                    lopdf::Stream::new(Default::default(), b"1 0 0 rg 0 0 9999 9999 re f".into());
                let red = doc.add_object(red);
                let mut page = lopdf::Dictionary::new();
                page.set("Type", "Page");
                page.set("Parent", tree);
                page.set("MediaBox", size.map(lopdf::Object::from).to_vec());
                page.set("Contents", red);
                doc.add_object(page).into()
            })
            .collect();
        let mut pages = lopdf::Dictionary::new();
        pages.set("Type", "Pages");
        pages.set("Count", 2);
        pages.set("Kids", kids);
        doc.set_object(tree, pages);
        let mut catalog = lopdf::Dictionary::new();
        catalog.set("Type", "Catalog");
        catalog.set("Pages", tree);
        let catalog = doc.add_object(catalog);
        doc.trailer.set("Root", catalog);
        let path = std::env::temp_dir().join(format!("{}.pdf", new_id()));
        doc.save(&path).unwrap();

        let mut app = app();
        app.resources.pdfs.wake = Some(Arc::new(|| {}));
        app.import_path(&path);
        std::fs::remove_file(&path).unwrap(); // the note has its own copy
        assert_eq!(app.current_note().pages.len(), 2);
        app.zoom = 0.5;
        let first = app.current_page().height() as f32;
        assert!((first - 816. * 842. / 595.).abs() < 0.1);
        assert_eq!(app.page_top(1), (first + PAGE_GAP) * 0.5);
        assert_eq!(app.page_at(PAGE_MARGIN + app.page_top(1) - 1.), 0);
        assert_eq!(app.page_at(PAGE_MARGIN + app.page_top(1) + 1.), 1);
        assert_eq!(app.page_at(1e6), 1);

        let ctx = egui::Context::default();
        let red = |app: &mut FreeInkApp, ctx: &egui::Context, idx: usize| {
            for _ in 0..500 {
                app.receive_pdf_pages();
                app.prepare_page(ctx, idx);
                if !app.views[&idx].waiting {
                    break;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            let dry = &app.views[&idx].surface.dry;
            let p = dry.pixel(dry.width() / 2, dry.height() - 2).unwrap();
            (p.red(), p.green()) == (255, 0)
        };
        let frame = |app: &mut FreeInkApp, idx| {
            let mut ok = false;
            let _ = ctx.run(Default::default(), |ctx| ok = red(app, ctx, idx));
            ok
        };
        assert!(frame(&mut app, 0) && frame(&mut app, 1));

        // Undo keeps the original page, and so does closing the app or the note.
        app.push_history();
        app.current_page_mut().items.clear();
        app.undo();
        app.save_pending();
        let mut app = FreeInkApp::with_store(app.store.map_err(IoError::Invalid), vec![]);
        assert!(frame(&mut app, 0));
        app.create_note("other".into(), PageTemplate::Ruled);
        assert!(app.notes[1].pdf_files().is_empty());
        assert_eq!(app.complete_note(1).pdf_files().len(), 1);
        app.switch_note(1);
        assert!(frame(&mut app, 1));
    }

    #[test]
    fn ctrl_v_is_recognized_without_text_on_the_clipboard() {
        use egui::{Event, Key, Modifiers, RawInput};
        let mut app = app();
        let ctx = egui::Context::default();
        let mut time = 0.0;
        let mut v = |app: &mut FreeInkApp, pressed: Option<bool>, modifiers: Modifiers| {
            time += 0.1;
            let key = pressed.map(|pressed| Event::Key {
                key: Key::V,
                physical_key: None,
                pressed,
                repeat: false,
                modifiers,
            });
            let input = RawInput {
                time: Some(time),
                modifiers,
                events: key.into_iter().collect(),
                ..Default::default()
            };
            let mut paste = false;
            let _ = ctx.run(input, |ctx| paste |= app.paste_requested(ctx));
            paste
        };
        let none = Modifiers::NONE;
        // Plain V picks the pan tool.
        assert!(!v(&mut app, Some(true), none) && !v(&mut app, Some(false), none));
        // Ctrl+V: the press is hidden, and Ctrl may be let go first.
        assert!(!v(&mut app, None, Modifiers::COMMAND));
        assert!(v(&mut app, Some(false), Modifiers::COMMAND));
        assert!(!v(&mut app, None, Modifiers::COMMAND));
        assert!(v(&mut app, Some(false), none));
    }

    fn typing(item_id: Option<String>, text: &str) -> Option<TextEditSession> {
        Some(TextEditSession {
            item_id,
            x: 10.0,
            y: 10.0,
            w: 200.0,
            size: 22.0,
            weight: 400,
            color: "#000000".into(),
            text: text.into(),
        })
    }

    fn has_text(note: &Note, wanted: &str) -> bool {
        note.pages
            .iter()
            .flat_map(|p| &p.items)
            .any(|i| matches!(&**i, Item::Text { text, .. } if text == wanted))
    }

    #[test]
    fn unusable_database_is_never_reported_as_saved() {
        let mut app = FreeInkApp::with_store(Err(IoError::Invalid("locked".into())), Vec::new());
        assert!(app.save_error.is_some() && app.toast.is_some());
        app.mark_changed();
        assert!(app.save_error.is_some() && !app.unsaved.is_empty());
    }

    #[test]
    fn earlier_failed_note_is_retried() {
        let mut app = app();
        let store = std::mem::replace(&mut app.store, Err("disk full".into()));
        app.mark_changed();
        let first = app.current_note().id.clone().unwrap();
        app.create_note("second".into(), PageTemplate::Blank);
        assert!(app.save_error.is_some());
        app.store = store;
        app.mark_changed();
        app.save_pending();
        assert!(app.save_error.is_none() && app.unsaved.is_empty());
        let saved = app.store.as_ref().unwrap().load_all().unwrap().notes;
        assert!(saved.iter().any(|(n, _)| n.id.as_ref() == Some(&first)));
        assert_eq!(saved.len(), 2);
    }

    #[test]
    fn typed_text_stays_in_its_note() {
        let mut app = app();
        app.text_edit = typing(None, "from create");
        app.create_note("second".into(), PageTemplate::Blank);
        assert!(!has_text(&app.notes[0], "from create"));
        assert!(has_text(&app.notes[1], "from create"));

        // Deleting another note shifts indices; the text must still land in "second".
        app.text_edit = typing(None, "from delete");
        app.delete_note(1);
        assert!(has_text(&app.notes[0], "from delete"));

        app.text_edit = typing(None, "from switch");
        app.add_note(Note::new(new_id(), "third", PageTemplate::Blank, 1));
        assert!(has_text(&app.notes[1], "from switch"));
        let saved = app.store.as_ref().unwrap().load_all().unwrap().notes;
        assert!(saved.iter().any(|(n, _)| has_text(n, "from switch")));
    }

    #[test]
    fn imported_text_is_edited_in_place() {
        let path = std::env::temp_dir().join(format!("freeink-app-{}.freeink", new_id()));
        save_note_file(&path, &Note::welcome("w".into(), 1)).unwrap();
        let mut app = app();
        app.import_path(&path);
        let _ = std::fs::remove_file(&path);

        let count = app.current_page().items.len();
        let id = app.current_page().items[0].id().map(String::from);
        assert!(id.is_some());
        app.text_edit = typing(id, "edited");
        app.commit_text_edit();
        assert_eq!(app.current_page().items.len(), count);
        assert!(has_text(app.current_note(), "edited"));
    }

    #[test]
    fn undo_keeps_a_new_title_and_looking_at_text_changes_nothing() {
        let mut app = app();
        app.text_edit = typing(None, "words");
        app.commit_text_edit();
        app.current_note_mut().title = "renamed".into();
        app.undo();
        assert_eq!(app.current_note().title, "renamed");
        assert!(!has_text(app.current_note(), "words"));

        app.redo();
        app.save_pending();
        let id = app.current_page().items.last().unwrap().id();
        let id = id.map(String::from);
        app.text_edit = typing(id, "words");
        app.commit_text_edit();
        assert!(app.unsaved.is_empty());
    }

    #[test]
    fn deleting_another_note_keeps_the_open_one() {
        let mut app = app();
        for title in ["c", "b", "a"] {
            app.create_note(title.into(), PageTemplate::Blank);
        }
        app.switch_note(1);
        app.delete_note(0);
        assert_eq!(app.current_note().title, "b");
        app.delete_note(1);
        assert_eq!(app.current_note().title, "b");
        app.delete_note(0);
        assert_eq!(app.notes.len(), 1);
        let saved = app.store.as_ref().unwrap().load_all().unwrap().notes;
        assert_eq!(saved.len(), 1);
    }

    #[test]
    fn text_boxes_near_the_right_edge_are_wide_enough() {
        use egui::{Event, PointerButton, RawInput, Rect};
        let mut app = app();
        app.tool = ActiveTool::Text;
        let ctx = egui::Context::default();
        crate::ui::configure(&ctx, &app.resources);
        let screen = Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(1420., 920.));
        let frame = |app: &mut FreeInkApp, events| {
            let input = RawInput {
                screen_rect: Some(screen),
                events,
                ..Default::default()
            };
            let _ = ctx.run(input, |ctx| app.draw_workspace(ctx));
        };
        frame(&mut app, vec![]);
        frame(&mut app, vec![]);
        // The page is 816 wide in the middle of the canvas, right of the sidebar.
        let canvas = Rect::from_min_max(egui::pos2(1420. - app.view_size.x, 136.), screen.max);
        let pos = canvas.center() + Vec2::new(PAGE_W as f32 / 2. * app.zoom - 6., 0.);
        for pressed in [true, false] {
            let click = Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed,
                modifiers: Default::default(),
            };
            frame(&mut app, vec![Event::PointerMoved(pos), click]);
        }
        let text = app.text_edit.as_ref().expect("a click starts a text box");
        assert!(text.w >= 180. && text.x + text.w <= PAGE_W);
    }

    #[test]
    fn notes_of_the_old_app_move_over_once() {
        let dir = std::env::temp_dir().join(format!("freeink-old-{}", new_id()));
        std::fs::create_dir_all(&dir).unwrap();
        let write = |notes: &[(&str, i64)]| {
            let list: Vec<_> = notes
                .iter()
                .map(|(title, modified)| {
                    let mut note = Note::new("x".into(), *title, PageTemplate::Dots, 5);
                    note.pages.push(Page::new(PageTemplate::Music));
                    save_note_file(&dir.join(format!("{title}.freeink")), &note).unwrap();
                    serde_json::json!({ "file": format!("{title}.freeink"), "id": format!("id-{title}"),
                        "title": title, "created": 5, "modified": modified })
                })
                .collect();
            let json = serde_json::json!({ "notes": list, "current": "id-hai", "lang": "vi" });
            std::fs::write(dir.join(OLD_LIBRARY), json.to_string()).unwrap();
        };
        write(&[("một", 10), ("hai", 20)]);
        let mut app = app();
        app.import_path(&dir);
        let titles = |app: &FreeInkApp| -> Vec<String> {
            app.notes.iter().map(|n| n.title.clone()).collect()
        };
        assert_eq!(titles(&app), ["một", "hai"], "the welcome note is replaced");
        assert_eq!(app.current_note().title, "hai");
        assert_eq!((app.lang, app.current_note().modified), (Language::Vi, 20));
        let report = &app.old_notes_report.as_ref().unwrap().1;
        assert!(report.contains("\"moved\":2") && report.contains("\"error\":null"));
        let saved = app.store.as_ref().unwrap().load_all().unwrap().notes;
        assert_eq!(saved.len(), 2);
        assert!(saved.iter().all(|(n, _)| n.pages.len() == 2));

        // Again: nothing twice, not even a note deleted here, but a later change is kept.
        app.delete_note(0);
        app.import_path(&dir);
        assert_eq!(titles(&app), ["hai"]);
        write(&[("một", 10), ("hai", 30)]);
        app.import_path(&dir);
        assert_eq!(titles(&app), ["hai", "hai"]);
        assert_ne!(app.notes[0].id, app.notes[1].id);

        // A damaged file is reported and does not stop the others.
        write(&[("ba", 1), ("tư", 1)]);
        std::fs::write(dir.join("ba.freeink"), "{").unwrap();
        app.import_path(&dir);
        assert_eq!(titles(&app), ["tư", "hai", "hai"]);
        assert!(app.old_notes_report.as_ref().unwrap().1.contains("ba: "));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
