//! Finds the fonts of a document on this computer. The engine never looks for any itself, and a
//! letter without a font would be missing on the page without a word.

use freeink_render::fontdb::{Database, Family, Query, Style, Weight, ID};
use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

/// The fonts for each family and style, best first, as the engine asks for them.
pub type Chains = BTreeMap<String, Vec<u32>>;

/// A font that is given to the engine. The number of each is its place in the order given.
#[derive(Clone)]
pub enum Given {
    File(Arc<Vec<u8>>),
    /// An earlier font that stands for a family that is not on this computer, with the widths of
    /// the letters of that family where they are known.
    Instead(u32, String),
}

/// What stands for a family that is missing, and after that, what is searched for letters that the
/// first font does not have.
const SANS: [&str; 5] = [
    "Arial",
    "Segoe UI",
    "Helvetica Neue",
    "Liberation Sans",
    "DejaVu Sans",
];
const SERIF: [&str; 4] = [
    "Times New Roman",
    "Times",
    "Liberation Serif",
    "DejaVu Serif",
];
const MONO: [&str; 4] = [
    "Courier New",
    "Menlo",
    "Liberation Mono",
    "DejaVu Sans Mono",
];
const OTHERS: [&str; 14] = [
    "Segoe UI Symbol",
    "Segoe UI Emoji",
    "Cambria Math",
    "Microsoft YaHei",
    "Yu Gothic",
    "Malgun Gothic",
    "Apple Symbols",
    "PingFang SC",
    "Hiragino Sans",
    "Apple SD Gothic Neo",
    "STIX Two Math",
    "Noto Sans CJK SC",
    "Noto Sans Symbols2",
    "Arial Unicode MS",
];

pub struct Fonts {
    db: Database,
    /// The number of each font that was given, by its face and the family that it stands for.
    given: HashMap<(ID, String), u32>,
    /// Letters that were looked for, and the face that has them.
    others: HashMap<char, Option<ID>>,
    count: u32,
    /// Those that the painter does not have yet.
    pub waiting: Vec<Given>,
}

/// How the engine names a family and style.
fn key(family: &str, bold: bool, italic: bool) -> String {
    let family = family.trim().to_lowercase();
    format!("{family}|{}|{}", u8::from(bold), u8::from(italic))
}

impl Fonts {
    pub fn new(db: Database) -> Self {
        Self {
            db,
            given: HashMap::new(),
            others: HashMap::new(),
            count: 0,
            waiting: Vec::new(),
        }
    }

    fn face(&self, families: &[&str], bold: bool, italic: bool) -> Option<ID> {
        let names: Vec<_> = families.iter().map(|f| Family::Name(f)).collect();
        self.db.query(&Query {
            families: &names,
            weight: if bold { Weight::BOLD } else { Weight::NORMAL },
            style: if italic { Style::Italic } else { Style::Normal },
            ..Query::default()
        })
    }

    /// The number of a face for the engine, which gets its file the first time. `instead` is the
    /// family that it stands for.
    fn number(&mut self, face: ID, instead: &str) -> Option<u32> {
        if let Some(&number) = self.given.get(&(face, instead.to_owned())) {
            return Some(number);
        }
        let (font, number) = if instead.is_empty() {
            let bytes = self.db.with_face_data(face, single_font)??;
            let number = docx_layout::register_measure_font_bytes(&bytes[..]).ok()?;
            (Given::File(Arc::new(bytes)), number)
        } else {
            let base = self.number(face, "")?;
            let number = docx_layout::register_substitute_measure_font_id(base, instead).ok()?;
            (Given::Instead(base, instead.to_owned()), number)
        };
        // The engine gives an old number for a font that it knows by another name.
        if number >= self.count {
            self.count = number + 1;
            self.waiting.push(font);
        }
        self.given.insert((face, instead.to_owned()), number);
        Some(number)
    }

    /// Adds what is missing in `chains` for a family in a style, for a text with these letters.
    pub fn add(&mut self, chains: &mut Chains, need: (&str, bool, bool), letters: &[char]) {
        let (family, bold, italic) = need;
        let mut chain = Vec::new();
        let mut faces = Vec::new();
        if let Some(face) = self.face(&[family], bold, italic) {
            faces.push(face);
            chain.extend(self.number(face, ""));
        }
        let name = family.to_lowercase();
        let has = |words: &[&str]| words.iter().any(|w| name.contains(w));
        let similar: &[&str] = if has(&["mono", "courier", "consol", "code"]) {
            &MONO
        } else if has(&[
            "times", "serif", "cambria", "georgia", "garamond", "roman", "book",
        ]) && !has(&["sans"])
        {
            &SERIF
        } else {
            &SANS
        };
        if let Some(face) = self.face(similar, bold, italic) {
            let instead = if chain.is_empty() { family } else { "" };
            chain.extend(self.number(face, instead));
            faces.push(face);
        }
        for &c in letters {
            if faces.iter().any(|&f| self.has(f, c)) {
                continue;
            }
            if let Some(face) = self.other(c) {
                chain.extend(self.number(face, ""));
                faces.push(face);
            }
        }
        chains.insert(key(family, bold, italic), chain);
    }

    fn has(&self, face: ID, c: char) -> bool {
        let found = self.db.with_face_data(face, |data, index| {
            let face = ttf_parser::Face::parse(data, index).ok()?;
            face.glyph_index(c)
        });
        found.flatten().is_some()
    }

    fn other(&mut self, c: char) -> Option<ID> {
        if let Some(&known) = self.others.get(&c) {
            return known;
        }
        let known = OTHERS.iter().filter_map(|f| self.face(&[f], false, false));
        let found = known.into_iter().find(|&f| self.has(f, c));
        self.others.insert(c, found);
        found
    }
}

/// The bytes of one font. Files with several fonts in them are not read by the engine.
fn single_font(data: &[u8], index: u32) -> Option<Vec<u8>> {
    let number = |at: usize| -> Option<usize> {
        let bytes = data.get(at..at + 4)?.try_into().ok()?;
        Some(u32::from_be_bytes(bytes) as usize)
    };
    if !data.starts_with(b"ttcf") {
        return Some(data.to_vec());
    }
    let start = number(12 + 4 * index as usize)?;
    let count = u16::from_be_bytes(data.get(start + 4..start + 6)?.try_into().ok()?) as usize;
    let head = 12 + 16 * count;
    let mut out = data.get(start..start + head)?.to_vec();
    for table in 0..count {
        let record = start + 12 + 16 * table;
        let (from, length) = (number(record + 8)?, number(record + 12)?);
        let place = (out.len() as u32).to_be_bytes();
        out[12 + 16 * table + 8..][..4].copy_from_slice(&place);
        out.extend_from_slice(data.get(from..from.checked_add(length)?)?);
        out.resize(out.len().next_multiple_of(4), 0);
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_font_is_taken_out_of_a_collection() {
        // Two fonts that share a table of 5 bytes; the second one has another of 4.
        let mut file = b"ttcf\0\x01\0\0\0\0\0\x02".to_vec();
        let (first, second, shared, own) = (20u32, 48u32, 92u32, 100u32);
        file.extend(first.to_be_bytes());
        file.extend(second.to_be_bytes());
        let head = |count: u8| [0, 1, 0, 0, 0, count, 0, 0, 0, 0, 0, 0];
        let record = |tag: &[u8; 4], at: u32, length: u32| {
            let mut r = tag.to_vec();
            for n in [0, at, length] {
                r.extend(n.to_be_bytes());
            }
            r
        };
        file.extend(head(1));
        file.extend(record(b"glyf", shared, 5));
        file.extend(head(2));
        file.extend(record(b"glyf", shared, 5));
        file.extend(record(b"name", own, 4));
        assert_eq!(file.len(), 92);
        file.extend(b"HELLO\0\0\0NAME");
        let font = single_font(&file, 1).unwrap();
        let at = |record: usize| {
            let bytes = font[12 + 16 * record + 8..][..4].try_into().unwrap();
            u32::from_be_bytes(bytes) as usize
        };
        assert_eq!(&font[at(0)..][..5], b"HELLO");
        assert_eq!(&font[at(1)..][..4], b"NAME");
        assert!(single_font(&file, 7).is_none() && single_font(&file[..95], 1).is_none());
        assert_eq!(single_font(b"\0\x01\0\0", 0).unwrap(), b"\0\x01\0\0");
    }

    #[test]
    fn every_letter_gets_a_font_of_this_computer() {
        let mut db = Database::new();
        db.load_system_fonts();
        let store = docx_layout::MeasureFonts::default();
        let _scope = store.enter();
        let mut fonts = Fonts::new(db);
        let mut chains = Chains::new();
        fonts.add(&mut chains, ("No Such Font", true, false), &['ế', 'a']);
        // A computer without any font is possible, but then there is nothing to test.
        if fonts.face(&SANS, true, false).is_some() {
            assert_eq!(chains["no such font|1|0"].len(), 1);
            assert_eq!(fonts.waiting.len(), fonts.count as usize);
        }
    }
}
