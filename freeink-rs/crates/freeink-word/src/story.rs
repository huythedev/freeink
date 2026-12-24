//! The paragraphs of a story, as the engine sees them and in the XML that they came from.
//!
//! A paragraph with something this file does not understand is locked: its text cannot be edited,
//! but ink can still be tied to it.

use crate::look::{alignment, canonical, run_of_mark, Layout, Look, Values};
use crate::xml::Tree;
use docx_edit::{SegmentContent, StorySegment};
use std::collections::HashMap;
use std::ops::Range;
use std::rc::Rc;
use yrs::Any;

mod rewrite;
pub use rewrite::{write, write_new};

/// The ink of the document: which key each `mc:AlternateContent` with ink has.
pub type InkNodes = HashMap<usize, String>;

/// Something with a width in the text of a paragraph.
#[derive(Debug, Clone, PartialEq)]
enum Token {
    Letter(char),
    /// A picture, a field, a note mark and so on, by its place in the text of all its values.
    Object(Rc<str>),
    End(String),
}

/// One paragraph as the engine sees it.
#[derive(Debug, Clone)]
pub struct Paragraph {
    pub id: String,
    /// The tables and the like in front of it, which are not in its XML.
    blocks: Vec<Rc<str>>,
    tokens: Vec<(Token, Rc<Look>)>,
    /// In UTF-16 units, where an object or ink counts as one.
    pub length: u32,
    /// The letters that its mark gives to an empty paragraph.
    mark: Look,
    pub alignment: &'static str,
    layout: Layout,
    /// The section ends with it.
    pub ends_section: bool,
    /// The break of a page in front of its letters, which is not in its properties.
    starts_page: bool,
    /// The keys of the ink that is tied to it.
    pub inks: Vec<String>,
}

/// What the engine puts between paragraphs, into the one that comes next.
const BLOCKS: [&str; 5] = ["table", "blockSdt", "rawBlock", "pageBreak", "columnBreak"];
/// The engine shows ink as a picture whose description is this and the key of the ink.
pub const INK: &str = "freeink-ink:";

/// What an object is called that is ink.
const IN_LINE: &str = "ink ";
/// The values of a paragraph that ends a section, and of one that starts a page: by its
/// properties, or by a break in front of its letters.
pub const SECTION: [&str; 3] = ["sectPr", "sectionBreakType", "_sectionProperties"];
pub const PAGE_BREAKS: [&str; 2] = ["pageBreakBefore", "pageBreakBeforeRun"];

/// The key of the ink that a picture stands for.
pub fn ink_key(payload: &Values) -> Option<&str> {
    match payload.get("alt") {
        Some(Any::String(alt)) => alt.strip_prefix(INK),
        _ => None,
    }
}

/// The paragraphs of a story.
pub fn read(segments: Vec<StorySegment>) -> Vec<Paragraph> {
    let mut out = Vec::new();
    let (mut blocks, mut tokens, mut inks) = (Vec::new(), Vec::new(), Vec::new());
    let mut length = 0;
    for segment in segments {
        match segment.content {
            SegmentContent::Text(text) => {
                length += text.encode_utf16().count() as u32;
                let look = Rc::new(Look::of(&segment.attributes));
                tokens.extend(text.chars().map(|c| (Token::Letter(c), look.clone())));
            }
            SegmentContent::OtherEmbed { kind, payload } => {
                length += 1;
                if let Some(key) = ink_key(&payload) {
                    // Ink in line with the text has its place between the letters.
                    if payload.get("wrapType") == Some(&Any::from("inline")) {
                        tokens.push((
                            Token::Object(format!("{IN_LINE}{key}").into()),
                            Rc::default(),
                        ));
                    } else {
                        inks.push(key.to_owned());
                    }
                    continue;
                }
                let mut value = format!("{kind} ");
                canonical(
                    &Any::from(payload.into_iter().collect::<HashMap<_, _>>()),
                    &mut value,
                );
                let value: Rc<str> = value.into();
                if tokens.is_empty() && BLOCKS.contains(&kind.as_str()) {
                    blocks.push(value);
                } else {
                    tokens.push((Token::Object(value), Rc::default()));
                }
            }
            SegmentContent::Pilcrow(end) => {
                let mark: Values = match end.values.get("defaultTextFormatting") {
                    Some(Any::Map(m)) => m.iter().map(|(k, v)| (k.clone(), v.clone())).collect(),
                    _ => Values::new(),
                };
                out.push(Paragraph {
                    id: end.para_id.to_string(),
                    length: std::mem::take(&mut length),
                    blocks: std::mem::take(&mut blocks),
                    tokens: std::mem::take(&mut tokens),
                    mark: Look::of(&mark),
                    alignment: alignment(&end.values),
                    layout: Layout::of(&end.values),
                    ends_section: SECTION.iter().any(|k| end.values.contains_key(*k)),
                    starts_page: end.values.contains_key(PAGE_BREAKS[1]),
                    inks: std::mem::take(&mut inks),
                });
            }
        }
    }
    out
}

impl Paragraph {
    /// The same in another reading of the file. There, objects have other names inside them, the
    /// engine may put a floating one at another letter, and the break of a page depends on the
    /// letters around it.
    pub fn same_when_saved(&self, other: &Self) -> bool {
        let kind = |value: &str| value.split(' ').next().map(str::to_owned);
        let blocks = |p: &Self| -> Vec<_> {
            let all = p.blocks.iter().filter(|b| !b.contains("Break "));
            all.map(|b| kind(b)).collect()
        };
        let objects = |p: &Self| {
            let all = p.tokens.iter().filter_map(|(t, _)| match t {
                Token::Object(value) => Some(kind(value)),
                _ => None,
            });
            let mut all: Vec<_> = all.collect();
            all.sort();
            all
        };
        let letters = |p: &Self| -> Vec<_> {
            let all = p.tokens.iter();
            all.filter(|(t, _)| matches!(t, Token::Letter(_)))
                .cloned()
                .collect()
        };
        let (a, b) = (letters(self), letters(other));
        a.len() == b.len()
            && a.iter()
                .zip(&b)
                .all(|(a, b)| a.0 == b.0 && a.1.same_when_saved(&b.1))
            && objects(self) == objects(other)
            && blocks(self) == blocks(other)
            && self.alignment == other.alignment
            && self.ends_section == other.ends_section
            && self.inks.len() == other.inks.len()
    }

    /// Whether numbers and indents are the same.
    pub fn same_layout(&self, other: &Self) -> bool {
        self.layout.looks_like(&other.layout)
    }

    /// All ink that is tied to it, also that in its text.
    pub fn all_inks(&self) -> impl Iterator<Item = &str> {
        let in_line = self.tokens.iter().filter_map(|(t, _)| match t {
            Token::Object(value) => value.strip_prefix(IN_LINE),
            _ => None,
        });
        self.inks.iter().map(String::as_str).chain(in_line)
    }

    pub fn is_empty(&self) -> bool {
        self.tokens.is_empty() && self.inks.is_empty()
    }

    /// How many tables and the like are right in front of it. They count as its first letters.
    pub fn blocks(&self) -> u32 {
        self.blocks.len() as u32
    }

    /// Whether text and looks are the same. Ink does not count.
    pub fn same_text(&self, other: &Self) -> bool {
        self.blocks == other.blocks
            && self.tokens == other.tokens
            && self.alignment == other.alignment
            && self.ends_section == other.ends_section
    }
}

/// A piece of the XML of a paragraph.
#[derive(Debug, Clone)]
struct Atom {
    /// Its place among the letters and objects of the paragraph; nothing for what has no width.
    token: bool,
    /// The letter, when it is one from `w:t`, which has no XML of its own.
    letter: Option<char>,
    xml: Range<usize>,
    run: Option<usize>,
    /// The hyperlinks and tags around it, from the outside.
    around: Vec<usize>,
    ink: bool,
}

/// A paragraph in the XML of the document.
#[derive(Debug)]
pub struct Source {
    node: usize,
    was: Paragraph,
    /// Nothing for a locked one.
    atoms: Option<Vec<Atom>>,
    ends_section: bool,
    /// It ends with the break of a page, which moves on when a new paragraph follows.
    ends_page: bool,
}

impl Source {
    /// The paragraph `node` of the document, which the engine read as `was`.
    pub fn new(tree: &Tree, inks: &InkNodes, node: usize, was: Paragraph) -> Self {
        let mut atoms = Vec::new();
        let known = collect(tree, inks, node, &mut Vec::new(), &mut atoms).is_some();
        let properties = tree.child(node, "w:pPr");
        let ends_section = properties.is_some_and(|p| tree.child(p, "w:sectPr").is_some());
        for atom in atoms.iter_mut().filter(|a| a.ink) {
            let key = inks.get(&at(tree, atom)).map(String::as_str);
            atom.token = was.all_inks().skip(was.inks.len()).any(|k| Some(k) == key);
        }
        let atoms = (known && matching(tree, &mut atoms, &was)).then_some(atoms);
        Self {
            node,
            was,
            ends_page: atoms.as_ref().is_some_and(|a| ends_page(tree, a)),
            atoms,
            ends_section,
        }
    }

    pub fn id(&self) -> &str {
        &self.was.id
    }

    pub fn ends_section(&self) -> bool {
        self.ends_section
    }

    pub fn is_locked(&self) -> bool {
        self.atoms.is_none()
    }

    /// Whether a page ends between its letters. The engine shows them all in front of the break.
    pub fn has_break_inside(&self, tree: &Tree) -> bool {
        let atoms = self.atoms.iter().flatten();
        let mut behind = atoms
            .skip_while(|a| !a.token)
            .skip_while(|a| a.token || !moves_on(tree, a));
        behind.any(|a| a.token)
    }

    /// Whether the end of the paragraph can be deleted: it may hold the layout of a section.
    pub fn end_is_fixed(&self) -> bool {
        self.ends_section || self.is_locked()
    }
}

/// Splits the children of a paragraph, or of a link in it. Nothing for content that must stay in
/// one piece with what is around it.
fn collect(
    tree: &Tree,
    inks: &InkNodes,
    node: usize,
    around: &mut Vec<usize>,
    out: &mut Vec<Atom>,
) -> Option<()> {
    let atom = |xml: Range<usize>, token: bool, around: &[usize]| Atom {
        token,
        letter: None,
        xml,
        run: None,
        around: around.to_vec(),
        ink: false,
    };
    // A field reaches over several runs, from its first mark to its last one.
    let mut field: Option<(usize, usize)> = None;
    for n in tree.children(node) {
        let span = tree.nodes[n].span.clone();
        let marks = tree
            .children(n)
            .filter(|&c| tree.name(c) == "w:fldChar")
            .filter_map(|c| tree.attribute(c, "w:fldCharType"));
        let (mut begins, mut ends) = (0, 0);
        for mark in marks {
            begins += usize::from(mark == "begin");
            ends += usize::from(mark == "end");
        }
        if let Some((start, depth)) = field {
            let depth = (depth + begins).checked_sub(ends)?;
            field = Some((start, depth));
            if depth == 0 {
                out.push(atom(start..span.end, true, around));
                field = None;
            }
            continue;
        }
        if begins > 0 {
            // Letters before the mark in the same run would become a part of the field.
            let marks_only = tree
                .children(n)
                .all(|c| matches!(tree.name(c), "w:rPr" | "w:fldChar" | "w:instrText"));
            if !marks_only {
                return None;
            }
            match begins.checked_sub(ends)? {
                0 => out.push(atom(span, true, around)),
                depth => field = Some((span.start, depth)),
            }
            continue;
        }
        match tree.name(n) {
            "w:pPr" => {}
            "w:r" => run(tree, inks, n, around, out)?,
            "w:hyperlink" | "w:smartTag" => {
                around.push(n);
                collect(tree, inks, n, around, out)?;
                around.pop();
            }
            "w:smartTagPr" => {}
            "w:sdt" | "w:fldSimple" | "m:oMath" | "m:oMathPara" => {
                out.push(atom(span, true, around))
            }
            // Tracked changes, and what this app has never heard of.
            "w:ins" | "w:del" | "w:moveFrom" | "w:moveTo" | "w:customXml" | "w:dir" | "w:bdo" => {
                return None
            }
            _ => out.push(atom(span, false, around)),
        }
    }
    field.is_none().then_some(())
}

fn run(
    tree: &Tree,
    inks: &InkNodes,
    node: usize,
    around: &[usize],
    out: &mut Vec<Atom>,
) -> Option<()> {
    let first = out.len();
    for n in tree.children(node) {
        let mut atom = Atom {
            token: true,
            letter: None,
            xml: tree.nodes[n].span.clone(),
            run: Some(node),
            around: around.to_vec(),
            ink: false,
        };
        match tree.name(n) {
            "w:rPr" => continue,
            "w:t" => {
                for c in tree.letters(n)?.chars() {
                    // XML in Word files is on many lines at times, and these are spaces.
                    let c = if matches!(c, '\n' | '\r' | '\t') {
                        ' '
                    } else {
                        c
                    };
                    atom.letter = Some(c);
                    out.push(atom.clone());
                }
                continue;
            }
            "w:instrText" | "w:fldChar" | "w:delText" => return None,
            "w:lastRenderedPageBreak" => atom.token = false,
            _ if inks.contains_key(&n) => {
                atom.token = false;
                atom.ink = true;
            }
            _ => {}
        }
        out.push(atom);
    }
    // An empty run is kept, too.
    if out.len() == first {
        out.push(Atom {
            token: false,
            letter: None,
            xml: tree.nodes[node].span.clone(),
            run: None,
            around: around.to_vec(),
            ink: false,
        });
    }
    Some(())
}

/// The node that an atom begins with.
fn at(tree: &Tree, atom: &Atom) -> usize {
    let start = atom.xml.start;
    tree.nodes.partition_point(|n| n.span.start < start)
}

fn moves_on(tree: &Tree, atom: &Atom) -> bool {
    let node = at(tree, atom);
    let kind = tree.attribute(node, "w:type");
    tree.name(node) == "w:br" && matches!(kind.as_deref(), Some("page" | "column"))
}

fn ends_page(tree: &Tree, atoms: &[Atom]) -> bool {
    let end = atoms.iter().rev().take_while(|a| !a.token);
    end.into_iter().any(|a| moves_on(tree, a))
}

/// Whether each piece stands for the same thing as the engine says.
fn matching(tree: &Tree, atoms: &mut [Atom], was: &Paragraph) -> bool {
    // The engine moves the break of a page out of its paragraph.
    for atom in atoms.iter_mut().filter(|a| a.token && a.letter.is_none()) {
        atom.token = !moves_on(tree, atom);
    }
    let mut tokens = was.tokens.iter().map(|(t, _)| t);
    let mut pairs = atoms.iter().filter(|a| a.token).map(|a| (a, tokens.next()));
    let same = pairs.all(|(atom, token)| {
        let name = tree.name(at(tree, atom));
        match (atom.letter, token) {
            (Some(c), Some(Token::Letter(d))) => c == *d,
            (None, Some(Token::Letter(d))) => is_sign(*d) && name.starts_with("w:"),
            (None, Some(Token::Object(value))) => {
                let kind = value.split(' ').next().unwrap_or_default();
                match name {
                    _ if atom.ink => value.starts_with(IN_LINE),
                    "w:br" | "w:cr" => kind == "break",
                    "w:footnoteReference" | "w:endnoteReference" => kind == "noteRef",
                    "w:sdt" => kind == "sdt",
                    "m:oMath" | "m:oMathPara" => kind == "math",
                    "w:r" | "w:fldSimple" | "w:commentReference" => kind == "field",
                    "w:drawing" | "w:pict" | "w:object" | "mc:AlternateContent" => {
                        matches!(kind, "image" | "shape" | "chart" | "opaqueDrawing")
                    }
                    _ => false,
                }
            }
            _ => false,
        }
    });
    drop(pairs);
    same && tokens.next().is_none()
}

fn style(tree: &Tree, source: &Source) -> Option<String> {
    let properties = tree.child(source.node, "w:pPr")?;
    tree.attribute(tree.child(properties, "w:pStyle")?, "w:val")
}

/// The run properties that the mark of a paragraph gives to letters typed into it.
fn letters_of_mark(tree: &Tree, source: &Source) -> String {
    let properties = tree.child(source.node, "w:pPr");
    let mark = properties.and_then(|p| tree.child(p, "w:rPr"));
    mark.map_or(String::new(), |n| run_of_mark(tree.xml(n)))
}

/// A letter of `w:sym`, in the font of that element.
pub fn is_symbol(c: char) -> bool {
    matches!(c, '\u{E000}'..='\u{F8FF}')
}

/// Letters that Word writes as elements of their own.
fn is_sign(c: char) -> bool {
    is_symbol(c) || matches!(c, '\t' | '\n' | '\u{ad}' | '\u{2011}')
}
