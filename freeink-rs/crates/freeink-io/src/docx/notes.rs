//! Footnotes and endnotes. FreeInk has no place at the foot of a page for them, so they follow
//! the text, in the order in which it names them.

use super::formulas::raised;
use super::lists::Lists;
use super::{attribute, malformed, read_blocks, Block, Styles};
use crate::IoError;
use quick_xml::events::{BytesStart, Event};
use quick_xml::Reader;
use std::collections::HashMap;

#[derive(Default)]
struct Note {
    xml: String,
    number: Option<usize>,
}

#[derive(Default)]
pub(super) struct Notes {
    /// By their kind and id, such as `w:footnote2`.
    all: HashMap<String, Note>,
    /// The keys of those that the text has named so far.
    named: Vec<String>,
}

impl Notes {
    /// Add the notes of a part of the file. `kind` is `w:footnote` or `w:endnote`.
    pub(super) fn read(&mut self, xml: &str, kind: &str) -> Result<(), IoError> {
        let mut reader = Reader::from_str(xml);
        reader.config_mut().allow_dangling_amp = true;
        loop {
            match reader.read_event().map_err(malformed)? {
                Event::Start(tag) if tag.name().as_ref() == kind => {
                    let key = format!("{kind}{}", attribute(&tag, "w:id").unwrap_or_default());
                    let xml = reader.read_text(tag.to_end().name()).map_err(malformed)?;
                    let xml = xml.to_string();
                    self.all.insert(key, Note { xml, number: None });
                }
                Event::Eof => return Ok(()),
                _ => {}
            }
        }
    }

    /// The small number in the text for a tag such as `w:footnoteReference`.
    pub(super) fn mark(&mut self, tag: &BytesStart) -> Option<String> {
        let name = tag.name();
        let kind = name.as_ref().strip_suffix("Reference")?;
        let key = format!("{kind}{}", attribute(tag, "w:id")?);
        let note = self.all.get_mut(&key)?;
        let number = *note.number.get_or_insert_with(|| {
            self.named.push(key);
            self.named.len()
        });
        Some(raised(&number.to_string()))
    }

    /// The notes that the text has named. They can name others.
    pub(super) fn blocks(
        &mut self,
        styles: &Styles,
        lists: &mut Lists,
    ) -> Result<Vec<Block>, IoError> {
        let mut blocks = Vec::new();
        let mut done = 0;
        while let Some(key) = self.named.get(done) {
            done += 1;
            let note = self
                .all
                .get_mut(key)
                .map(|note| std::mem::take(&mut note.xml));
            let mut note = read_blocks(&note.unwrap_or_default(), styles, lists, self)?;
            for block in &mut note {
                if let Block::Picture { id, .. } = block {
                    // It is one of another list of files, so it counts as missing.
                    id.clear();
                }
            }
            let number = raised(&done.to_string());
            match note.first_mut() {
                Some(Block::Text { text, .. }) => text.insert_str(0, &format!("{number} ")),
                _ => blocks.push(Block::Text {
                    text: number,
                    heading: false,
                    level: 0,
                }),
            }
            blocks.extend(note);
        }
        Ok(blocks)
    }
}
