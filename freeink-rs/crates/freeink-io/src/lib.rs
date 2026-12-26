pub mod backup;
pub mod docx;
pub mod files;
pub mod pdf;
pub mod pdf_import;
mod pdf_parts;
pub mod storage;
mod store;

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
    #[error("{0}")]
    Pdf(String),
    #[error("This PDF is protected with a password")]
    Password,
    #[error("{0}")]
    Damaged(&'static str),
    #[error("Invalid file: {0}")]
    Invalid(String),
    #[error("{0}")]
    Validation(#[from] freeink_core::RuntimeError),
}

pub use backup::{
    back_up_daily, backup_folders, backups, copy_to_second_folder, load_backup, open_library,
    set_second_folder, BackupFolder, OpenedLibrary,
};
pub use docx::import_docx_file;
pub use files::{
    import_image_file, import_image_rgba, load_freeink_file, sanitize_file_name,
    save_library_backup, save_note_file, write_atomic, ImportedImage,
};
pub use pdf::{create_vector_pdf, PdfExportOptions};
pub use pdf_import::import_pdf_file;
pub use storage::{LoadedLibrary, NotebookStore};
pub use store::{copy_first_notes, from_store, FirstNotes};
