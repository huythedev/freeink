pub mod color;
pub mod history;
pub mod hit;
pub mod i18n;
pub mod image_tools;
pub mod model;
pub mod room;
pub mod runtime;
pub mod split;
pub mod words;

pub use color::{hex_to_hsv, hsv_to_hex, normalize_hex, parse_rgba8, Hsv};
pub use history::{HistorySnapshot, HistoryStack, PageSnapshot};
pub use hit::{
    duplicate_page, hit_item, ink_distance, item_bounds, move_item, point_in_polygon,
    point_segment_distance, Face, TextHeight,
};
pub use i18n::{tr, tr_fmt, tr_message, Language};
pub use image_tools::{
    place_image, resize_box, stretch_item, transform_image, BoxRect, ResizeHandle,
};
pub use model::{
    ErasureMask, Item, LibraryBackupEnvelope, Limits, MaskPoint, Note, NoteFiles, Page,
    PageTemplate, PdfPage, ShapeKind, SingleNoteEnvelope, WordFile, LIMITS, MAX_PAGE_H, PAGE_H,
    PAGE_W,
};
pub use runtime::{
    check_files, erase_items, fitted_image, parse_backup, parse_page_range, stroke_bounds,
    translate_erasures, validate_page, RuntimeError, ValidatedBackup,
};
pub use split::{cut_ink, shape_stroke, split_ink};
