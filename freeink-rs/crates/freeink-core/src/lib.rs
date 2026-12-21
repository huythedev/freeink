pub mod color;
pub mod history;
pub mod hit;
pub mod i18n;
pub mod image_tools;
pub mod model;
pub mod runtime;

pub use color::{hex_to_hsv, hsv_to_hex, normalize_hex, parse_rgba8, Hsv};
pub use history::{HistorySnapshot, HistoryStack, PageSnapshot};
pub use hit::{
    duplicate_item, duplicate_page, hit_image, hit_item, item_bounds, move_item, point_in_polygon,
    point_segment_distance,
};
pub use i18n::{tr, tr_fmt, Language};
pub use image_tools::{
    move_box, place_image, resize_box, restore_proportions, same_box, transform_image, BoxRect,
    ResizeHandle,
};
pub use model::{
    ErasureMask, Item, LibraryBackupEnvelope, Limits, MaskPoint, Note, Page, PageTemplate,
    ShapeKind, SingleNoteEnvelope, LIMITS, PAGE_H, PAGE_W,
};
pub use runtime::{
    erase_items, fitted_image, page_window, parse_page_range, scale_erasures, stroke_bounds,
    translate_erasures, validate_backup, validate_note, PageWindow, RuntimeError, ValidatedBackup,
};
