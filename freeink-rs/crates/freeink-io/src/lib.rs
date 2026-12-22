pub mod docx;
pub mod files;
pub mod pdf;
pub mod storage;

use thiserror::Error;

#[derive(Debug, Error)]
pub enum IoError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("SQLite error: {0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error("Image error: {0}")]
    Image(String),
    #[error("Invalid file: {0}")]
    Invalid(String),
    #[error("{0}")]
    Validation(#[from] freeink_core::RuntimeError),
}

pub use docx::import_docx_file;
pub use files::{
    decode_data_url_jpeg, import_image_file, import_image_rgba, load_freeink_file,
    sanitize_file_name, save_library_backup, save_note_file, write_atomic, ImportedImage,
    MAX_BYTES,
};
pub use pdf::{create_vector_pdf, PdfExportOptions};
pub use storage::{LoadedLibrary, NotebookStore};
