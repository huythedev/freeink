//! Writes edited paragraphs back into the XML they came from.
//!
//! A paragraph that was not edited keeps every byte. Of an edited one, only the letters that
//! changed are written new.

use super::{is_symbol, letters_of_mark, style, Atom, InkNodes, Paragraph, Source, Token, IN_LINE};
use crate::look::{align, copied, no_section, set_mark, Layout, Look};
use crate::xml::{escape, Tree};
use crate::WordError;
use ooxml_diff::{diff_tokens, DiffKind, DiffLimits, LimitFallback};
use std::collections::HashMap;
use std::ops::Range;
use std::rc::Rc;

/// What changes in the XML of the document so that a story reads as `now`.
///
/// `ink_of` names the ink at a place of the XML, and `ink_xml` gives the run to write for a key.
pub fn write(
    tree: &Tree,
    sources: &[&Source],
    now: &[Paragraph],
    ink_of: &InkNodes,
    ink_xml: &dyn Fn(&str) -> Result<String, WordError>,
    edits: &mut Vec<(Range<usize>, String)>,
) -> Result<(), WordError> {
    let place: HashMap<&str, usize> = sources
        .iter()
        .enumerate()
        .map(|(i, s)| (s.was.id.as_str(), i))
        .collect();
    // Tables next to each other, without a paragraph between them, would become one in Word.
    let blocks = |all: &mut dyn Iterator<Item = &Paragraph>| -> Vec<Vec<Rc<str>>> {
        let all = all.filter(|p| !p.blocks.is_empty());
        all.map(|p| p.blocks.clone()).collect()
    };
    let before = blocks(&mut sources.iter().map(|s| &s.was));
    if before != blocks(&mut now.iter()) {
        return Err(WordError::Unsupported("a table was moved or deleted"));
    }
    // The next source paragraph, and what waits to be written before it.
    let (mut old, mut new) = (0, 0);
    let mut anchor: Option<usize> = None;
    while old < sources.len() || new < now.len() {
        // Paragraphs up to the next one that stayed the same.
        let mut end = new;
        let mut stop = sources.len();
        while end < now.len() {
            let kept = place.get(now[end].id.as_str()).copied();
            if let Some(i) = kept.filter(|&i| i >= old) {
                let more = now.get(end + 1);
                let split =
                    more.is_some_and(|p| p.blocks.is_empty() && !place.contains_key(&*p.id));
                if sources[i].was.same_text(&now[end]) && !(sources[i].ends_page && split) {
                    stop = i;
                    break;
                }
            }
            end += 1;
        }
        if old < stop || new < end {
            let window = Window {
                tree,
                old: &sources[old..stop],
                new: &now[new..end],
                before: anchor.map(|i| sources[i]),
                ink_xml,
            };
            let slots = window.write()?;
            for (source, xml) in window.old.iter().zip(slots.kept) {
                edits.push((tree.nodes[source.node].span.clone(), xml));
            }
            if !slots.loose.is_empty() {
                // They stand after a paragraph that stayed, or before the first one.
                let at = match (anchor, sources.get(old)) {
                    (Some(i), _) => tree.nodes[sources[i].node].span.end,
                    (None, Some(next)) if next.was.blocks.is_empty() => {
                        tree.nodes[next.node].span.start
                    }
                    _ => return Err(WordError::Unsupported("there is a table in front")),
                };
                edits.push((at..at, slots.loose));
            }
        }
        if end < now.len() {
            ink_only(tree, sources[stop], &now[end], ink_of, ink_xml, edits)?;
            anchor = Some(stop);
            (old, new) = (stop + 1, end + 1);
        } else {
            (old, new) = (sources.len(), now.len());
        }
    }
    Ok(())
}

/// Paragraphs behind the last table of the text, where the file has none.
pub fn write_new(
    tree: &Tree,
    now: &[Paragraph],
    ink_xml: &dyn Fn(&str) -> Result<String, WordError>,
) -> Result<String, WordError> {
    let window = Window {
        tree,
        old: &[],
        new: now,
        before: None,
        ink_xml,
    };
    Ok(window.write()?.loose)
}

/// A paragraph with the same text: only its ink may have changed.
fn ink_only(
    tree: &Tree,
    source: &Source,
    now: &Paragraph,
    ink_of: &InkNodes,
    ink_xml: &dyn Fn(&str) -> Result<String, WordError>,
    edits: &mut Vec<(Range<usize>, String)>,
) -> Result<(), WordError> {
    let mut there = Vec::new();
    for n in tree.inside(source.node) {
        if let Some(key) = ink_of.get(&n) {
            if now.inks.contains(key) {
                there.push(key);
            } else {
                edits.push((tree.nodes[n].span.clone(), String::new()));
            }
        }
    }
    let mut added = String::new();
    for key in now.inks.iter().filter(|key| !there.contains(key)) {
        added += &ink_xml(key)?;
    }
    if added.is_empty() {
        return Ok(());
    }
    let node = &tree.nodes[source.node];
    if node.inner.is_empty() && node.inner.start == node.span.end {
        // `<w:p/>`
        let attributes = tree.attributes(source.node);
        edits.push((node.span.clone(), format!("<w:p{attributes}>{added}</w:p>")));
    } else {
        let at = match tree.child(source.node, "w:pPr") {
            Some(p) => tree.nodes[p].span.end,
            None => node.inner.start,
        };
        edits.push((at..at, added));
    }
    Ok(())
}

/// Source paragraphs and the edited ones that take their place.
struct Window<'a> {
    tree: &'a Tree,
    old: &'a [&'a Source],
    new: &'a [Paragraph],
    /// The paragraph in front of them.
    before: Option<&'a Source>,
    ink_xml: &'a dyn Fn(&str) -> Result<String, WordError>,
}

struct Slots {
    /// What takes the place of each source paragraph.
    kept: Vec<String>,
    /// Paragraphs that have no such place.
    loose: String,
}

/// A letter or an object of the new text.
struct Piece<'a> {
    xml: String,
    /// Of the run around it; nothing for what stands beside the runs.
    run: Option<(&'a str, String)>,
    around: &'a [usize],
    /// The run in the source that it is a part of, unchanged, and its place there.
    whole: Option<(usize, usize)>,
}

impl<'a> Window<'a> {
    fn write(&self) -> Result<Slots, WordError> {
        let mut slots = Slots {
            kept: vec![String::new(); self.old.len()],
            loose: String::new(),
        };
        if let Some(gone) = self
            .old
            .iter()
            .find(|s| s.end_is_fixed() && !self.new.iter().any(|p| p.id == s.was.id))
        {
            return Err(WordError::Unsupported(if gone.ends_section {
                "the end of a section was deleted"
            } else {
                "text that this app does not know was deleted"
            }));
        }
        if self.old.iter().any(|s| s.is_locked()) {
            return Err(WordError::Unsupported("locked text was edited"));
        }
        let mut old = Vec::new();
        for (i, source) in self.old.iter().enumerate() {
            let tokens = source.was.tokens.iter();
            old.extend(tokens.map(|(t, look)| (t.clone(), i, look.clone())));
            old.push((Token::End(source.was.id.clone()), i, Rc::default()));
        }
        let mut new = Vec::new();
        for paragraph in self.new {
            let tokens = paragraph.tokens.iter();
            new.extend(tokens.map(|(t, look)| (t.clone(), look.link.as_deref())));
            new.push((Token::End(paragraph.id.clone()), None));
        }
        let old_tokens: Vec<_> = old
            .iter()
            .map(|(t, _, look)| (t.clone(), look.link.as_deref()))
            .collect();
        let limits = DiffLimits {
            max_tokens: usize::MAX,
            max_lcs_cells: 4_000_000,
            fallback: LimitFallback::ReplaceMiddle,
        };
        let diff = diff_tokens(&old_tokens, &new, limits).map_err(|_| WordError::Damaged)?;
        let mut from: Vec<Option<usize>> = vec![None; new.len()];
        for hunk in diff.hunks.iter().filter(|h| h.kind == DiffKind::Equal) {
            for (o, n) in hunk.old.clone().zip(hunk.new.clone()) {
                from[n] = Some(o);
            }
        }
        // The comparison keeps an order, but an object may stand on the other side of a new end.
        for n in 0..new.len() {
            let one_piece = match new[n].0 {
                Token::Object(_) => true,
                Token::Letter(c) => is_symbol(c),
                Token::End(_) => false,
            };
            if from[n].is_none() && one_piece {
                let mut same = (0..old_tokens.len()).filter(|&o| old_tokens[o] == new[n]);
                from[n] = same.find(|&o| !from.contains(&Some(o)));
            }
        }
        // Where each letter of the source is in its XML, and the marks without a width before it.
        let mut atoms: Vec<Option<(&'a Atom, usize)>> = Vec::new();
        let mut marks: Vec<Vec<&'a Atom>> = Vec::new();
        for source in self.old {
            let mut waiting = Vec::new();
            for (n, atom) in source.atoms.iter().flatten().enumerate() {
                if atom.token {
                    atoms.push(Some((atom, n)));
                    marks.push(std::mem::take(&mut waiting));
                } else if !atom.ink {
                    waiting.push(atom);
                }
            }
            atoms.push(None);
            marks.push(waiting);
        }
        if atoms.len() != old.len() {
            return Err(WordError::Damaged);
        }

        let (mut at, mut marks_done, mut slot) = (0, 0, None);
        let mut open_end = None;
        for (index, paragraph) in self.new.iter().enumerate() {
            let source = self.old.iter().position(|s| s.was.id == paragraph.id);
            // A new paragraph may have taken over the table in front of an old one.
            let table = || {
                let owner = |s: &&Source| s.was.blocks == paragraph.blocks;
                let blocks = !paragraph.blocks.is_empty();
                blocks.then(|| self.old.iter().position(owner)).flatten()
            };
            slot = source.or_else(table).or(slot);
            // One made by pressing Enter is like the paragraph that it came out of.
            let model = slot.map(|i| self.old[i]).or(self.before);
            let model = model.or(self.old.first().copied());
            let mark = model.map(|s| (letters_of_mark(self.tree, s), &s.was.mark));
            // Under another paragraph style, letters have to say all of how they look.
            let style_here = model.map(|s| style(self.tree, s));
            let was = |o: usize| {
                let same = Some(style(self.tree, self.old[old[o].1])) == style_here;
                same.then_some(&*old[o].2)
            };
            let mut pieces: Vec<Piece> = Vec::new();
            let end = at + paragraph.tokens.len();
            // The source letter whose run a new one takes over: the nearest in this paragraph, but
            // a letter of a link has to come from the same link.
            let near = |i: usize, link: Option<&str>| {
                let is_text = |o: usize| matches!(old[o].0, Token::Letter(c) if !is_symbol(c));
                let known = |j: usize| from[j].filter(|&o| is_text(o));
                let same = |j: usize| known(j).filter(|&o| old_tokens[o].1 == link);
                let around = || (at..i).rev().chain(i..end);
                let there = around().find_map(same).or_else(|| match link {
                    Some(_) => (0..old.len()).find(|&o| is_text(o) && old_tokens[o].1 == link),
                    None => around().find_map(known),
                })?;
                Some((atoms[there]?.0, was(there)))
            };
            for i in at..=end {
                let mut done = from[i];
                if let (true, None, Some(s)) = (i == at, done, source) {
                    // Letters typed in front stay behind what the paragraph began with.
                    let first = old.iter().position(|(_, of, _)| *of == s);
                    // A break that is in front of the next paragraph now is not one of them.
                    let moved = self.old[s].was.starts_page && !paragraph.starts_page;
                    done = first.filter(|_| i < end && !moved);
                } else if i == at && done.is_none() && paragraph.starts_page {
                    done = from[at..end].iter().copied().flatten().next();
                }
                if i == end {
                    // What stood at the end of a paragraph goes to the end of its last part.
                    open_end = done.or(open_end);
                    let more = self.new.get(index + 1);
                    let split = more.is_some_and(|p| {
                        p.blocks.is_empty() && !self.old.iter().any(|s| s.was.id == p.id)
                    });
                    done = match more {
                        None => marks.len().checked_sub(1),
                        Some(_) if split => open_end.and_then(|o| o.checked_sub(1)),
                        Some(_) => open_end.take(),
                    };
                }
                if let Some(o) = done {
                    for mark in marks.get(marks_done..=o).into_iter().flatten().flatten() {
                        pieces.push(self.mark(mark));
                    }
                    marks_done = marks_done.max(o + 1);
                }
                if i == end {
                    break;
                }
                let (token, look) = &paragraph.tokens[i - at];
                let piece = match from[i] {
                    Some(o) => {
                        let (atom, n) = atoms[o].ok_or(WordError::Damaged)?;
                        self.kept(atom, n, was(o), look)
                    }
                    None => {
                        let base = near(i, look.link.as_deref());
                        self.added(token, look, mark.as_ref(), base)?
                    }
                };
                pieces.push(piece);
            }
            at = end + 1;
            let xml = self.paragraph(paragraph, source, model, &pieces)?;
            match slot {
                Some(i) => slots.kept[i] += &xml,
                None => slots.loose += &xml,
            }
        }
        Ok(slots)
    }

    fn paragraph(
        &self,
        now: &Paragraph,
        source: Option<usize>,
        model: Option<&Source>,
        pieces: &[Piece],
    ) -> Result<String, WordError> {
        let tree = self.tree;
        let properties = |s: &Source| {
            let node = tree.child(s.node, "w:pPr");
            node.map_or("", |n| tree.xml(n)).to_owned()
        };
        let was = model.map(|s| s.was.alignment);
        let (attributes, properties) = match (source, model) {
            (Some(_), Some(s)) => (tree.attributes(s.node), properties(s)),
            (None, Some(s)) => {
                let like = |has: &dyn Fn(&Layout) -> bool| {
                    let mut all = self.old.iter().copied().chain(self.before);
                    let found = all.find(|s| has(&s.was.layout));
                    found.map_or(String::new(), properties)
                };
                let layout = &s.was.layout;
                (
                    "",
                    layout.change(&copied(&properties(s)), &now.layout, like),
                )
            }
            _ => ("", String::new()),
        };
        // The end of a section goes with the last part of its paragraph.
        let properties = match model {
            Some(s) if s.ends_section && !now.ends_section => no_section(&properties),
            _ => properties,
        };
        // No letters tell how a new empty paragraph looks.
        let properties = match model.filter(|_| now.tokens.is_empty()) {
            Some(s) if s.was.mark != now.mark => {
                let mark = s.was.mark.change(&letters_of_mark(tree, s), &now.mark);
                set_mark(&properties, mark)
            }
            _ => properties,
        };
        let properties = if was == Some(now.alignment) {
            properties
        } else {
            align(&properties, now.alignment)
        };
        let mut inks = String::new();
        for key in &now.inks {
            inks += &(self.ink_xml)(key)?;
        }
        let content = self.runs(pieces);
        Ok(format!(
            "<w:p{attributes}>{properties}{inks}{content}</w:p>"
        ))
    }

    fn mark(&self, atom: &'a Atom) -> Piece<'a> {
        self.kept(atom, usize::MAX, Some(&Look::default()), &Look::default())
    }

    fn kept(&self, atom: &'a Atom, n: usize, was: Option<&Look>, now: &Look) -> Piece<'a> {
        let tree = self.tree;
        let run = atom.run.map(|r| {
            let properties = tree.child(r, "w:rPr").map_or("", |p| tree.xml(p));
            let made = match was {
                Some(was) => was.change(properties, now),
                None => now.set(properties),
            };
            (tree.attributes(r), made)
        });
        let xml = match atom.letter {
            Some(c) => letter(c),
            None => tree.text[atom.xml.clone()].to_owned(),
        };
        let whole = atom.run.filter(|_| was == Some(now) && n != usize::MAX);
        Piece {
            xml,
            run,
            around: &atom.around,
            whole: whole.map(|r| (r, n)),
        }
    }

    fn added(
        &self,
        token: &Token,
        look: &Look,
        mark: Option<&(String, &Look)>,
        base: Option<(&'a Atom, Option<&Look>)>,
    ) -> Result<Piece<'a>, WordError> {
        let tree = self.tree;
        let xml = match token {
            Token::Letter(c) => letter(*c),
            Token::Object(value) if value.starts_with("break ") => "<w:br/>".into(),
            Token::Object(value) if value.starts_with(IN_LINE) => {
                return Ok(Piece {
                    xml: (self.ink_xml)(&value[IN_LINE.len()..])?,
                    run: None,
                    around: &[],
                    whole: None,
                })
            }
            _ => return Err(WordError::Unsupported("an object was copied")),
        };
        let base = base.and_then(|(atom, was)| Some((atom, atom.run?, was)));
        let (attributes, properties) = match base {
            Some((_, run, was)) => {
                let properties = tree.child(run, "w:rPr").map_or("", |p| tree.xml(p));
                let made = match was {
                    Some(was) => was.change(properties, look),
                    None => look.set(properties),
                };
                (tree.attributes(run), made)
            }
            None => match mark {
                Some((xml, was)) => ("", was.change(xml, look)),
                None => ("", look.set("")),
            },
        };
        // Its base is from the same link.
        let around = match (base, &look.link) {
            (Some((atom, ..)), Some(_)) => &atom.around[..],
            (None, Some(_)) => return Err(WordError::Unsupported("a link was copied")),
            (_, None) => &[],
        };
        Ok(Piece {
            xml,
            run: Some((attributes, properties)),
            around,
            whole: None,
        })
    }

    /// The runs around `pieces`, as few as possible.
    fn runs(&self, pieces: &[Piece]) -> String {
        let tree = self.tree;
        let mut out = String::new();
        let mut around: &[usize] = &[];
        let mut run: Option<&(&str, String)> = None;
        let mut letters = false;
        let mut i = 0;
        while i < pieces.len() {
            let piece = &pieces[i];
            let other_run = piece.run.as_ref() != run;
            if piece.around != around || other_run {
                if std::mem::take(&mut letters) {
                    out += "</w:t>";
                }
                if run.take().is_some() {
                    out += "</w:r>";
                }
            }
            if piece.around != around {
                let same = around
                    .iter()
                    .zip(piece.around)
                    .take_while(|(a, b)| a == b)
                    .count();
                for &n in around[same..].iter().rev() {
                    out += &format!("</{}>", tree.name(n));
                }
                for &n in &piece.around[same..] {
                    out += tree.tag(n);
                }
                around = piece.around;
            }
            // A run that is still complete is copied as it is.
            if let Some((node, _)) = piece.whole.filter(|_| run.is_none()) {
                let all = self.length(node);
                let there = pieces[i..]
                    .iter()
                    .zip(self.first(node)..)
                    .take_while(|(p, n)| p.whole == Some((node, *n)))
                    .count();
                let next = pieces.get(i + all);
                let grows = next.is_some_and(|p| p.run == piece.run && p.around == around);
                if there == all && !grows {
                    out += tree.xml(node);
                    i += all;
                    continue;
                }
            }
            if let (Some(new), None) = (&piece.run, run) {
                out += &format!("<w:r{}>{}", new.0, new.1);
                run = Some(new);
            }
            let is_letter = run.is_some() && !piece.xml.starts_with('<');
            if is_letter != letters {
                out += if is_letter {
                    r#"<w:t xml:space="preserve">"#
                } else {
                    "</w:t>"
                };
                letters = is_letter;
            }
            out += &piece.xml;
            i += 1;
        }
        if letters {
            out += "</w:t>";
        }
        if run.is_some() {
            out += "</w:r>";
        }
        for &n in around.iter().rev() {
            out += &format!("</{}>", tree.name(n));
        }
        out
    }

    fn of_run(&self, node: usize) -> impl Iterator<Item = usize> + '_ {
        let all = self.old.iter();
        all.flat_map(|s| s.atoms.iter().flatten().enumerate())
            .filter(move |(_, a)| a.run == Some(node))
            .map(|(n, _)| n)
    }

    /// The place of the first atom of a run, and how many it has.
    fn first(&self, node: usize) -> usize {
        self.of_run(node).next().unwrap_or(0)
    }

    fn length(&self, node: usize) -> usize {
        self.of_run(node).count()
    }
}

fn letter(c: char) -> String {
    match c {
        '\t' => "<w:tab/>".into(),
        '\n' => "<w:br/>".into(),
        '\u{ad}' => "<w:softHyphen/>".into(),
        '\u{2011}' => "<w:noBreakHyphen/>".into(),
        c => escape(c.encode_utf8(&mut [0; 4])),
    }
}
