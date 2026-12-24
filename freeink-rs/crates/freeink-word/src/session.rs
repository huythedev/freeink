//! A Word file that is open: its text and ink, one history for both, and saving.

use crate::object::{ink_objects, open_ink, InkObject, HEIGHT, PICTURE_ID};
use crate::package::Package;
use crate::story::{self, ink_key, InkNodes, Paragraph, Source, INK};
use crate::view::View;
use crate::xml::{replace, Tree};
use crate::WordError;
use docx_edit::{
    EditCtx, EditingDoc, EngineSession, Loc, ParagraphRef, Position, SegmentContent, StoryRange,
    UndoCaptureMode, UndoSession,
};
use freeink_render::fontdb::Database;
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use yrs::Any;

const BODY: &str = "body";
/// Any picture: the engine only needs one to be there, and this app draws the ink.
const DOT: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" width="1" height="1"/>"#;

/// A place in the text.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Place {
    /// The text itself (`body`) or a cell in it.
    pub story: String,
    pub paragraph: String,
    /// In UTF-16 units, where an object counts as one.
    pub offset: u32,
}

/// A paragraph: letters can be typed from `start` to `end`. A table in front of it comes first.
#[derive(Debug, Clone, PartialEq)]
pub struct Line {
    pub id: String,
    pub start: u32,
    pub end: u32,
}

pub struct Session {
    package: Package,
    tree: Tree,
    ink_nodes: InkNodes,
    /// The paragraphs as they were opened, by story.
    sources: Vec<(String, Vec<Source>)>,
    /// Empty paragraphs that the engine put behind the last table, by story. They are not in the
    /// file.
    added: Vec<(String, String)>,
    engine: EngineSession,
    undo: UndoSession,
    pub(crate) inks: HashMap<String, InkObject>,
    pub(crate) made: usize,
    /// The highest number of an ink object, for what is in front.
    pub(crate) order: u32,
    /// The key of the ink that was drawn last.
    pub(crate) last_ink: String,
    /// What the engine was opened with.
    seed: Vec<u8>,
    pub(crate) view: Option<View>,
    /// The names of pictures that the painter does not have yet.
    pub(crate) unsent: Vec<String>,
}

pub fn failed(error: impl std::fmt::Debug) -> WordError {
    WordError::Engine(format!("{error:?}"))
}

pub fn local() -> EditCtx {
    EditCtx::local("", "")
}

fn body_stories(doc: &EditingDoc) -> Vec<String> {
    let all = doc.list_stories().stories.into_iter();
    all.filter(|s| s.root == BODY).map(|s| s.story).collect()
}

impl Session {
    pub fn open(file: Vec<u8>) -> Result<Self, WordError> {
        let package = Package::open(file)?;
        let tree = Tree::parse(package.text(&package.document)?)?;
        if tree.name(0) != "w:document" {
            return Err(WordError::Unsupported("it is not a normal Word file"));
        }
        let mut inks = HashMap::new();
        let mut ink_nodes = InkNodes::new();
        let mut shown = Vec::new();
        let relations = package.relations_of(&package.document, "")?;
        for node in ink_objects(&tree) {
            let key = format!("w{}", ink_nodes.len());
            // Ink that this app cannot draw stays as it is, and its picture is shown.
            let Some((object, xml)) = open_ink(&package, &relations, &tree, node, &key) else {
                continue;
            };
            shown.push((tree.nodes[node].span.clone(), xml));
            ink_nodes.insert(node, key.clone());
            inks.insert(key, object);
        }
        let seed = if shown.is_empty() {
            package.write()?
        } else {
            let mut copy = package.clone();
            let kind = ("image", "image/svg+xml");
            let id = copy.add(("media", "ink", "svg"), kind, DOT.into())?;
            let text = replace(&tree.text, shown).replace(PICTURE_ID, &id);
            copy.put(&package.document, text.into());
            copy.write()?
        };
        let order = inks.values().map(|o: &InkObject| o.order).max();
        let engine = EngineSession::new(1);
        docx_edit::seed_from_docx(engine.doc(), &seed).map_err(WordError::Engine)?;
        let mut session = Self {
            package,
            tree,
            ink_nodes,
            sources: Vec::new(),
            added: Vec::new(),
            engine,
            undo: UndoSession::new(),
            inks,
            made: 0,
            order: order.unwrap_or(0).max(HEIGHT),
            last_ink: String::new(),
            unsent: Vec::new(),
            seed,
            view: None,
        };
        session.unsent = session.inks.keys().map(|k| format!("{INK}{k}")).collect();
        session.show_inks()?;
        session.find_sources()?;
        session.undo.set_capture_mode(UndoCaptureMode::Manual);
        session.undo.track(session.engine.doc());
        Ok(session)
    }

    pub(crate) fn doc(&self) -> &EditingDoc {
        self.engine.doc()
    }

    /// Puts pictures that name their ink in the place of the ones that came with the file, which
    /// the engine does not allow to be changed.
    fn show_inks(&mut self) -> Result<(), WordError> {
        let mut seen = Vec::new();
        for story in body_stories(self.doc()) {
            let mut at = 0;
            for segment in self.doc().story_segments(&story).map_err(failed)? {
                let start = at;
                at += match &segment.content {
                    SegmentContent::Text(text) => text.encode_utf16().count() as u32,
                    _ => 1,
                };
                let SegmentContent::OtherEmbed { kind, mut payload } = segment.content else {
                    continue;
                };
                let Some(key) = ink_key(&payload).map(str::to_owned) else {
                    continue;
                };
                payload.insert("src".into(), Any::from(format!("{INK}{key}")));
                payload.insert("embedId".into(), Any::from(format!("{INK}{key}")));
                let payload = payload.into_iter().collect();
                let position = Position::new(&*story, start);
                let range = StoryRange::new(&*story, start, at);
                let doc = self.doc();
                doc.delete_range(&local(), range).map_err(failed)?;
                doc.insert_embed(&local(), position, &kind, payload)
                    .map_err(failed)?;
                seen.push(key);
            }
        }
        // Ink that the engine does not show must never look as if it was deleted.
        self.ink_nodes.retain(|_, key| seen.contains(key));
        Ok(())
    }

    fn find_sources(&mut self) -> Result<(), WordError> {
        let paragraphs: Vec<usize> = (0..self.tree.nodes.len())
            .filter(|&n| self.tree.name(n) == "w:p")
            .collect();
        let part = format!("/{}", self.package.document);
        let mut nodes = HashMap::new();
        for found in self.doc().paragraph_identities().paragraphs {
            if let (ParagraphRef::Session { story, para_id }, Some(source)) =
                (found.paragraph, found.source)
            {
                if source.part_uri == part {
                    let node = paragraphs.get(source.paragraph_ordinal as usize);
                    let node = *node.ok_or(WordError::Damaged)?;
                    nodes.insert((story.to_string(), para_id.to_string()), node);
                }
            }
        }
        for story in body_stories(self.doc()) {
            let mut sources = Vec::new();
            for paragraph in self.read(&story)? {
                let name = (story.clone(), paragraph.id.clone());
                match nodes.get(&name) {
                    Some(&node) => {
                        sources.push(Source::new(&self.tree, &self.ink_nodes, node, paragraph))
                    }
                    None => self.added.push(name),
                }
            }
            self.sources.push((story, sources));
        }
        Ok(())
    }

    pub(crate) fn read(&self, story: &str) -> Result<Vec<Paragraph>, WordError> {
        let segments = self.doc().story_segments(story).map_err(failed)?;
        Ok(story::read(segments))
    }

    /// Whether a page ends in the middle of this paragraph.
    pub(crate) fn has_break_inside(&self, place: &Place) -> bool {
        let source = self.source(place);
        source.is_some_and(|s| s.has_break_inside(&self.tree))
    }

    pub(crate) fn source(&self, place: &Place) -> Option<&Source> {
        let (_, all) = self.sources.iter().find(|(s, _)| *s == place.story)?;
        all.iter().find(|s| s.id() == place.paragraph)
    }

    /// Whether the text of this paragraph cannot be edited.
    pub fn is_locked(&self, place: &Place) -> bool {
        self.source(place).is_some_and(Source::is_locked)
    }

    pub(crate) fn position(&self, place: &Place) -> Result<Position, WordError> {
        let loc = Loc::new(&*place.story, &*place.paragraph, place.offset);
        self.doc().locate(&loc).map_err(failed)
    }

    /// Starts a new step of the history; edits up to the next call are undone together.
    pub fn step(&self) {
        self.undo.add_undo_barrier();
    }

    /// Another number after every change, for `take_back`.
    pub fn revision(&self) -> u64 {
        self.doc().stories_changed_since(u64::MAX).0
    }

    /// Takes back what an edit did that failed halfway. It must have begun its own step. Without
    /// any change since `revision` there is none, and the one before stays.
    pub fn take_back(&self, revision: u64) {
        if self.revision() != revision {
            self.undo();
        }
    }

    pub fn can_undo(&self) -> bool {
        self.undo.can_undo()
    }

    pub fn can_redo(&self) -> bool {
        self.undo.can_redo()
    }

    pub fn undo(&self) -> bool {
        self.undo.undo()
    }

    pub fn redo(&self) -> bool {
        self.undo.redo()
    }

    /// The paragraphs of the text or of a cell, in their order.
    pub fn paragraphs(&self, story: &str) -> Result<Vec<Line>, WordError> {
        let lines = self.read(story)?.into_iter().map(|p| Line {
            start: p.blocks(),
            end: p.length,
            id: p.id,
        });
        Ok(lines.collect())
    }

    pub fn stories(&self) -> Vec<String> {
        body_stories(self.doc())
    }

    /// Lays the pages out with the fonts in `db`. `ready` is called on another thread when a page
    /// was drawn.
    pub fn start_view(
        &mut self,
        db: Database,
        ready: impl Fn() + Send + 'static,
    ) -> Result<(), WordError> {
        self.view = Some(View::new(&self.seed, db, ready)?);
        self.seed = Vec::new();
        self.layout()
    }

    /// Places everything anew after edits.
    pub fn layout(&mut self) -> Result<(), WordError> {
        let mut text = String::new();
        for story in self.doc().list_stories().stories {
            for paragraph in self.doc().paragraphs(&story.story).map_err(failed)? {
                text += &paragraph.text;
            }
        }
        match &mut self.view {
            Some(view) => view.layout(&self.engine, &text)?,
            None => return Ok(()),
        }
        self.see_inks();
        Ok(())
    }

    /// Moves the ink on the pages to its exact place.
    pub(crate) fn see_inks(&mut self) {
        if let Some(view) = &mut self.view {
            view.see_inks(|key| self.inks.get(key)?.seen);
        }
    }

    pub fn view(&self) -> Option<&View> {
        self.view.as_ref()
    }

    /// Makes the content of these pages ready. Returns whether some of it was not.
    pub fn show(&mut self, pages: std::ops::Range<usize>) -> Result<bool, WordError> {
        let new = match &mut self.view {
            Some(view) => view.show(&self.engine, pages)?,
            None => return Ok(false),
        };
        if new {
            self.see_inks();
        }
        Ok(new)
    }

    /// Orders a picture of a page without some of its ink. It comes back from the `finished` of
    /// the view, with the number that this returns.
    pub fn paint(&mut self, page: usize, scale: f32, without: &[String]) -> Option<u64> {
        let pictures = self.unsent.drain(..).filter_map(|name| {
            let object = self.inks.get(name.strip_prefix(INK)?)?;
            let svg = object.svg.clone();
            Some((name, svg))
        });
        let pictures = pictures.collect();
        let view = self.view.as_mut()?;
        view.paint(page, scale, pictures, without)
    }

    pub fn ink_count(&self) -> usize {
        self.inks.len()
    }

    /// The whole file with all edits.
    pub fn save(&self) -> Result<Vec<u8>, WordError> {
        let tree = &self.tree;
        let package = RefCell::new(self.package.clone());
        let id = |n: usize| tree.attribute(n, "id")?.parse::<u32>().ok();
        let docprs = (0..tree.nodes.len()).filter(|&n| tree.name(n) == "wp:docPr");
        let taken: HashSet<u32> = docprs.filter_map(id).collect();
        // From 1 on: some files have the highest number that Word allows.
        let numbers = RefCell::new((1..).filter(|n| !taken.contains(n)));
        let ink_xml = |key: &str| {
            let object = self.inks.get(key).ok_or(WordError::Damaged)?;
            if let Some(node) = object.node {
                return Ok(format!("<w:r>{}</w:r>", tree.xml(node)));
            }
            let number = numbers.borrow_mut().next().ok_or(WordError::Damaged)?;
            object.write(&mut package.borrow_mut(), number)
        };
        let mut edits = Vec::new();
        let mut used = Vec::new();
        for (story, sources) in &self.sources {
            let mut now = self.read(story)?;
            used.extend(now.iter().flat_map(|p| p.all_inks().map(str::to_owned)));
            // The paragraph that the engine added behind the last table is only for the file when
            // there is something in it now.
            let added = |p: &Paragraph| self.added.contains(&(story.clone(), p.id.clone()));
            if let Some(added) = now.iter().position(added) {
                let new = now.split_off(added);
                if new.len() > 1 || !new[0].is_empty() {
                    let xml = story::write_new(tree, &new, &ink_xml)?;
                    let at = self.end_of(story)?;
                    edits.push((at..at, xml));
                }
            }
            let sources: Vec<&Source> = sources.iter().collect();
            story::write(tree, &sources, &now, &self.ink_nodes, &ink_xml, &mut edits)?;
        }
        if edits.is_empty() {
            return Ok(self.package.clone().into_file());
        }
        let mut package = package.into_inner();
        let text = replace(&tree.text, edits);
        let mut gone = Vec::new();
        for (&node, key) in &self.ink_nodes {
            if !used.contains(key) {
                gone.extend(tree.inside(node).flat_map(|n| {
                    let ids = ["r:id", "r:embed", "r:link", "r:pict"];
                    ids.into_iter()
                        .filter_map(move |name| tree.attribute(n, name))
                }));
            }
        }
        gone.retain(|id| !text.contains(&format!("\"{id}\"")));
        package.put(&self.package.document, text.into());
        package.remove(&gone)?;
        let file = package.write()?;
        self.compare(&file)?;
        Ok(file)
    }

    /// The place in the XML behind everything in a story.
    fn end_of(&self, story: &str) -> Result<usize, WordError> {
        let tree = &self.tree;
        let body = (0..tree.nodes.len()).find(|&n| tree.name(n) == "w:body");
        // A cell without a paragraph at its end is damaged anyway.
        let body = body.filter(|_| story == BODY).ok_or(WordError::Damaged)?;
        let content = tree.children(body).filter(|&n| tree.name(n) != "w:sectPr");
        let last = content.last().map(|n| tree.nodes[n].span.end);
        Ok(last.unwrap_or(tree.nodes[body].inner.start))
    }

    /// Fails unless `file` reads as what is on the screen.
    fn compare(&self, file: &[u8]) -> Result<(), WordError> {
        let other = Self::open(file.to_vec())?;
        let stories = self.stories();
        if stories != other.stories() {
            return Err(WordError::Unsupported("the saved file has other tables"));
        }
        for story in stories {
            let (now, saved) = (self.read(&story)?, other.read(&story)?);
            let same = now.len() == saved.len()
                && now.iter().zip(&saved).all(|(a, b)| a.same_when_saved(b));
            debug_assert!(
                !same || now.iter().zip(&saved).all(|(a, b)| a.same_layout(b)),
                "other numbers or indents"
            );
            if !same {
                return Err(WordError::Unsupported("the saved file reads differently"));
            }
        }
        Ok(())
    }
}
