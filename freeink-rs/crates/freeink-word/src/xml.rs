//! Where the elements of an XML text are, so that parts of it can be replaced and every other byte
//! stays as it was.

use crate::WordError;
use quick_xml::escape::unescape;
use quick_xml::events::Event;
use quick_xml::Reader;
use std::borrow::Cow;
use std::ops::Range;

#[derive(Debug)]
pub struct Node {
    /// With its prefix, as written: `w:p`.
    pub name: String,
    pub span: Range<usize>,
    /// Between the tags; empty for `<w:p/>`.
    pub inner: Range<usize>,
    pub children: Vec<usize>,
}

#[derive(Debug)]
pub struct Tree {
    pub text: String,
    pub nodes: Vec<Node>,
}

impl Tree {
    pub fn parse(text: String) -> Result<Self, WordError> {
        let mut nodes: Vec<Node> = Vec::new();
        let mut open: Vec<usize> = Vec::new();
        let mut reader = Reader::from_str(&text);
        loop {
            let start = reader.buffer_position() as usize;
            let event = reader.read_event()?;
            let end = reader.buffer_position() as usize;
            let empty = matches!(event, Event::Empty(_));
            match event {
                Event::Start(e) | Event::Empty(e) => {
                    let n = nodes.len();
                    if let Some(&parent) = open.last() {
                        nodes[parent].children.push(n);
                    }
                    nodes.push(Node {
                        name: e.name().as_ref().to_owned(),
                        span: start..end,
                        inner: end..end,
                        children: Vec::new(),
                    });
                    if !empty {
                        open.push(n);
                    }
                }
                Event::End(_) => {
                    let n = open.pop().ok_or(WordError::Damaged)?;
                    nodes[n].inner.end = start;
                    nodes[n].span.end = end;
                }
                // It could bring in other files, and Word refuses it as well.
                Event::DocType(_) => return Err(WordError::Damaged),
                Event::Eof => break,
                _ => {}
            }
        }
        if nodes.is_empty() || !open.is_empty() {
            return Err(WordError::Damaged);
        }
        Ok(Self { text, nodes })
    }

    pub fn name(&self, n: usize) -> &str {
        &self.nodes[n].name
    }

    pub fn xml(&self, n: usize) -> &str {
        &self.text[self.nodes[n].span.clone()]
    }

    pub fn children(&self, n: usize) -> impl Iterator<Item = usize> + '_ {
        self.nodes[n].children.iter().copied()
    }

    pub fn child(&self, n: usize, name: &str) -> Option<usize> {
        self.children(n).find(|&c| self.name(c) == name)
    }

    /// Everything inside `n`, in the order of the text.
    pub fn inside(&self, n: usize) -> impl Iterator<Item = usize> + '_ {
        let end = self.nodes[n].span.end;
        (n + 1..self.nodes.len()).take_while(move |&c| self.nodes[c].span.start < end)
    }

    /// The opening tag, from `<` to `>`.
    pub fn tag(&self, n: usize) -> &str {
        let node = &self.nodes[n];
        let end = if node.inner.is_empty() && node.inner.start == node.span.end {
            node.span.end
        } else {
            node.inner.start
        };
        &self.text[node.span.start..end]
    }

    /// The attributes as they are written, with a space before the first one.
    pub fn attributes(&self, n: usize) -> &str {
        let tag = self.tag(n);
        tag[1 + self.name(n).len()..]
            .trim_end_matches('>')
            .trim_end_matches('/')
            .trim_end()
    }

    pub fn attribute(&self, n: usize, name: &str) -> Option<String> {
        let mut reader = Reader::from_str(self.tag(n));
        reader.config_mut().check_end_names = false;
        let (Event::Start(e) | Event::Empty(e)) = reader.read_event().ok()? else {
            return None;
        };
        let found = e.attributes().flatten().find(|a| a.key.as_ref() == name)?;
        Some(unescape(&found.value).ok()?.into_owned())
    }

    /// The letters in an element that holds only text.
    pub fn letters(&self, n: usize) -> Option<Cow<'_, str>> {
        let inner = &self.text[self.nodes[n].inner.clone()];
        (!inner.contains('<')).then(|| unescape(inner).ok())?
    }
}

pub fn escape(text: &str) -> String {
    quick_xml::escape::escape(text).into_owned()
}

/// `text` with some ranges replaced. The ranges must not overlap.
pub fn replace(text: &str, mut edits: Vec<(Range<usize>, String)>) -> String {
    edits.sort_by_key(|(range, _)| (range.start, range.end));
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    for (range, new) in edits {
        out.push_str(&text[at..range.start]);
        out.push_str(&new);
        at = range.end;
    }
    out.push_str(&text[at..]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn elements_are_found_with_their_exact_places() {
        let text = r#"<?xml version="1.0"?><!-- x --><a x="1 &amp; 2"><b/><c y='>'>t&lt;é</c> <b z="3" /></a>"#;
        let tree = Tree::parse(text.into()).unwrap();
        let root: Vec<_> = tree.children(0).map(|n| tree.xml(n)).collect();
        assert_eq!(root, ["<b/>", "<c y='>'>t&lt;é</c>", r#"<b z="3" />"#]);
        assert_eq!(tree.attribute(0, "x").unwrap(), "1 & 2");
        assert_eq!(tree.letters(2).unwrap(), "t<é");
        assert_eq!(
            (tree.attributes(2), tree.attributes(3)),
            (" y='>'", r#" z="3""#)
        );
        assert_eq!((tree.tag(1), tree.attributes(1)), ("<b/>", ""));
        let edits = vec![
            (tree.nodes[3].span.clone(), "Z".into()),
            (tree.nodes[1].span.clone(), String::new()),
        ];
        assert!(replace(text, edits).ends_with("2\"><c y='>'>t&lt;é</c> Z</a>"));
        for damaged in ["", "<a>", "<a></b>", "</a>", r#"<!DOCTYPE a><a/>"#] {
            assert!(Tree::parse(damaged.into()).is_err(), "{damaged}");
        }
    }
}
