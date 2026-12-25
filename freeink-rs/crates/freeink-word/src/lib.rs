//! Word files opened for editing.
//!
//! Ink is part of the document, like a picture: it is tied to a paragraph and moves with it.

mod caret;
mod drawing;
mod fonts;
pub mod ink;
mod look;
mod object;
mod package;
mod painter;
mod print;
mod session;
mod story;
mod typing;
mod view;
mod xml;

pub use caret::Move;
pub use drawing::NO_TEXT;
pub use painter::Painted;
pub use print::pages_to_print;
pub use session::{Line, Place, Session};
pub use typing::{Change, Style};
pub use view::{Caret, Shown};

use thiserror::Error;

#[derive(Debug, Error)]
pub enum WordError {
    #[error("The Word file is damaged")]
    Damaged,
    #[error("This change cannot be saved in the Word file: {0}")]
    Unsupported(&'static str),
    #[error("This part of the document cannot be edited here")]
    Locked,
    #[error("The Word engine failed: {0}")]
    Engine(String),
    #[error("{0}")]
    Ink(&'static str),
    #[error("XML error: {0}")]
    Xml(#[from] quick_xml::Error),
}
