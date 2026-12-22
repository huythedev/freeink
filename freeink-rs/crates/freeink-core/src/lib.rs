pub mod color;
pub mod history;
pub mod hit;
pub mod i18n;
pub mod image_tools;
pub mod model;
pub mod runtime;
pub mod split;

pub use color::{hex_to_hsv, hsv_to_hex, normalize_hex, parse_rgba8, Hsv};
pub use history::{HistorySnapshot, HistoryStack, PageSnapshot};
pub use hit::{
    duplicate_item, duplicate_page, hit_image, hit_item, ink_distance, item_bounds, move_item,
    point_in_polygon, point_segment_distance, TextHeight,
};
pub use i18n::{tr, tr_fmt, tr_message, Language};
pub use image_tools::{
    move_box, place_image, resize_box, restore_proportions, same_box, transform_image, BoxRect,
    ResizeHandle,
};
pub use model::{
    ErasureMask, Item, LibraryBackupEnvelope, Limits, MaskPoint, Note, Page, PageTemplate,
    PdfFiles, PdfPage, ShapeKind, SingleNoteEnvelope, LIMITS, MAX_PAGE_H, PAGE_H, PAGE_W,
};
pub use runtime::{
    check_pdfs, erase_items, fitted_image, page_window, parse_backup, parse_page_range,
    scale_erasures, stroke_bounds, translate_erasures, validate_page, PageWindow, RuntimeError,
    ValidatedBackup,
};
pub use split::split_ink;
