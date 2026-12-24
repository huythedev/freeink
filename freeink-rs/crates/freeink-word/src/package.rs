//! The parts inside a Word file, and how they refer to each other.

use crate::xml::{escape, replace, Tree};
use crate::WordError;

const TYPES: &str = "[Content_Types].xml";
const TYPES_NS: &str = "http://schemas.openxmlformats.org/package/2006/content-types";
const RELATIONS_NS: &str = "http://schemas.openxmlformats.org/package/2006/relationships";
const OFFICE: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

#[derive(Debug, Clone)]
pub struct Package {
    /// The file as it was opened, so that parts that stay the same are copied from it.
    file: Vec<u8>,
    parts: Vec<(String, Vec<u8>)>,
    /// The name of the main part, normally `word/document.xml`.
    pub document: String,
}

/// A line in a `.rels` part.
#[derive(Debug, Clone)]
pub struct Relation {
    pub id: String,
    /// The part that it leads to, or the address of something outside.
    pub target: String,
}

fn rels_name(part: &str) -> String {
    let (folder, name) = part.rsplit_once('/').unwrap_or(("", part));
    format!("{folder}/_rels/{name}.rels")
        .trim_start_matches('/')
        .to_owned()
}

/// The part that `target` means in a file of the folder that `part` is in.
fn resolve(part: &str, target: &str) -> String {
    if let Some(whole) = target.strip_prefix('/') {
        return whole.to_owned();
    }
    let mut path: Vec<&str> = part.split('/').collect();
    path.pop();
    for piece in target.split('/') {
        match piece {
            ".." => drop(path.pop()),
            "." => {}
            piece => path.push(piece),
        }
    }
    path.join("/")
}

impl Package {
    pub fn open(file: Vec<u8>) -> Result<Self, WordError> {
        let parts = ooxml_opc::unzip_parts(&file).map_err(|_| WordError::Damaged)?;
        let mut package = Self {
            file,
            parts,
            document: String::new(),
        };
        let kind = format!("{OFFICE}/officeDocument");
        package.document = package
            .relations_of("", &kind)?
            .pop()
            .ok_or(WordError::Unsupported("it is not a normal Word file"))?
            .target;
        Ok(package)
    }

    pub fn text(&self, name: &str) -> Result<String, WordError> {
        let part = self.parts.iter().find(|(n, _)| n == name);
        let bytes = &part.ok_or(WordError::Damaged)?.1;
        let text = std::str::from_utf8(bytes).map_err(|_| WordError::Damaged)?;
        Ok(text.trim_start_matches('\u{FEFF}').to_owned())
    }

    pub fn put(&mut self, name: &str, bytes: Vec<u8>) {
        match self.parts.iter_mut().find(|(n, _)| n == name) {
            Some(part) => part.1 = bytes,
            None => self.parts.push((name.to_owned(), bytes)),
        }
    }

    /// The relations of `part`, all of them or those of one `kind`.
    pub fn relations_of(&self, part: &str, kind: &str) -> Result<Vec<Relation>, WordError> {
        let name = rels_name(part);
        if !self.parts.iter().any(|(n, _)| *n == name) {
            return Ok(Vec::new());
        }
        let tree = Tree::parse(self.text(&name)?)?;
        let lines = tree.children(0).filter_map(|n| {
            let get = |name| tree.attribute(n, name);
            if !kind.is_empty() && get("Type")? != kind {
                return None;
            }
            let target = get("Target")?;
            let outside = get("TargetMode").as_deref() == Some("External");
            Some(Relation {
                id: get("Id")?,
                target: if outside {
                    target
                } else {
                    resolve(part, &target)
                },
            })
        });
        Ok(lines.collect())
    }

    /// Adds a part next to the document, as `folder/name1.extension`, and returns the id by which
    /// the document can refer to it.
    pub fn add(
        &mut self,
        (folder, name, extension): (&str, &str, &str),
        (kind, content): (&str, &str),
        bytes: Vec<u8>,
    ) -> Result<String, WordError> {
        let root = self.document.rsplit_once('/').map_or("", |(root, _)| root);
        let mut n = 1;
        let (part, target) = loop {
            let target = format!("{folder}/{name}{n}.{extension}");
            let part = format!("{root}/{target}")
                .trim_start_matches('/')
                .to_owned();
            // Some systems do not tell capital letters apart.
            if !self
                .parts
                .iter()
                .any(|(p, _)| p.eq_ignore_ascii_case(&part))
            {
                break (part, target);
            }
            n += 1;
        };
        self.parts.push((part.clone(), bytes));

        let types = Tree::parse(self.text(TYPES)?)?;
        let known = types.children(0).any(|n| {
            let is = |name, value: &str| {
                let found = types.attribute(n, name);
                found.is_some_and(|v| v.eq_ignore_ascii_case(value))
            };
            is("Extension", extension) && is("ContentType", content)
        });
        if !known {
            let line = format!(
                r#"<Override xmlns="{TYPES_NS}" PartName="/{}" ContentType="{content}"/>"#,
                escape(&part)
            );
            let at = types.nodes[0].inner.end;
            self.put(TYPES, replace(&types.text, vec![(at..at, line)]).into());
        }

        let rels = rels_name(&self.document);
        let all = self.relations_of(&self.document.clone(), "")?;
        let id = (1..)
            .map(|n| format!("rIdInk{n}"))
            .find(|id| !all.iter().any(|r| r.id == *id))
            .ok_or(WordError::Damaged)?;
        let kind = format!("{OFFICE}/{kind}");
        let line = format!(
            r#"<Relationship xmlns="{RELATIONS_NS}" Id="{id}" Type="{kind}" Target="{target}"/>"#
        );
        let text = match self.text(&rels) {
            Ok(text) => {
                let tree = Tree::parse(text)?;
                let node = &tree.nodes[0];
                if node.inner.is_empty() && node.inner.start == node.span.end {
                    relationships(&line)
                } else {
                    let at = node.inner.end;
                    replace(&tree.text, vec![(at..at, line)])
                }
            }
            Err(_) => relationships(&line),
        };
        self.put(&rels, text.into());
        Ok(id)
    }

    /// Takes away relations of the document, and their parts when nothing else needs them.
    pub fn remove(&mut self, ids: &[String]) -> Result<(), WordError> {
        let document = self.document.clone();
        let rels = rels_name(&document);
        let (gone, kept): (Vec<_>, Vec<_>) = self
            .relations_of(&document, "")?
            .into_iter()
            .partition(|r| ids.contains(&r.id));
        if gone.is_empty() {
            return Ok(());
        }
        let tree = Tree::parse(self.text(&rels)?)?;
        let lines = tree.children(0).filter(|&n| {
            let id = tree.attribute(n, "Id");
            id.is_some_and(|id| ids.contains(&id))
        });
        let edits = lines.map(|n| (tree.nodes[n].span.clone(), String::new()));
        self.put(&rels, replace(&tree.text, edits.collect()).into());

        let mut used: Vec<String> = kept.into_iter().map(|r| r.target).collect();
        for (name, _) in &self.parts {
            let Some((folder, file)) = name.rsplit_once("_rels/") else {
                continue;
            };
            let owner = format!("{folder}{}", file.trim_end_matches(".rels"));
            if owner != document {
                used.extend(self.relations_of(&owner, "")?.into_iter().map(|r| r.target));
            }
        }
        for part in gone.into_iter().map(|r| r.target) {
            if used.contains(&part) {
                continue;
            }
            self.parts.retain(|(name, _)| *name != part);
            let types = Tree::parse(self.text(TYPES)?)?;
            let line = types
                .children(0)
                .find(|&n| types.attribute(n, "PartName") == Some(format!("/{part}")));
            if let Some(n) = line {
                let edit = (types.nodes[n].span.clone(), String::new());
                self.put(TYPES, replace(&types.text, vec![edit]).into());
            }
        }
        Ok(())
    }

    /// The file as it was opened.
    pub fn into_file(self) -> Vec<u8> {
        self.file
    }

    pub fn write(&self) -> Result<Vec<u8>, WordError> {
        ooxml_opc::rezip_parts_preserving(&self.parts, &self.file).map_err(|_| WordError::Damaged)
    }
}

fn relationships(line: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="{RELATIONS_NS}">{line}</Relationships>"#
    )
}
