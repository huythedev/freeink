//! How letters look: from the values of the engine into the XML of Word.

use crate::xml::{escape, Tree};
use std::collections::BTreeMap;
use yrs::Any;

pub type Values = BTreeMap<String, Any>;

/// The formatting that this app can change. Everything else of a letter stays in its XML.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Look {
    pub bold: bool,
    pub italic: bool,
    pub strike: Option<bool>,
    pub underline: Option<String>,
    /// In half points, as Word counts.
    pub size: Option<f64>,
    /// Six digits, or nothing for the color of the paper's text.
    pub color: Option<String>,
    pub highlight: Option<String>,
    pub font: Option<String>,
    pub raised: Option<&'static str>,
    pub link: Option<String>,
}

fn text(value: &Any) -> Option<String> {
    match value {
        Any::String(s) => Some(s.to_string()),
        _ => None,
    }
}

fn field<'a>(value: &'a Any, name: &str) -> Option<&'a Any> {
    match value {
        Any::Map(map) => map.get(name).filter(|v| **v != Any::Null),
        _ => None,
    }
}

fn number(value: &Any) -> Option<f64> {
    match value {
        Any::Number(n) => Some(*n),
        Any::BigInt(n) => Some(*n as f64),
        _ => None,
    }
}

/// A value as text, the same for equal values: the engine keeps no order in its maps.
pub fn canonical(value: &Any, out: &mut String) {
    match value {
        Any::Map(map) => {
            out.push('{');
            for (key, value) in map.iter().collect::<BTreeMap<_, _>>() {
                // These name paragraphs, and their names are new each time a file is opened.
                if matches!(key.as_str(), "fieldCodeTarget" | "fieldCodeMarks") {
                    continue;
                }
                out.push_str(key);
                out.push(':');
                canonical(value, out);
                out.push(',');
            }
            out.push('}');
        }
        Any::Array(list) => {
            out.push('[');
            for value in list.iter() {
                canonical(value, out);
                out.push(',');
            }
            out.push(']');
        }
        value => out.push_str(&format!("{value:?}")),
    }
}

impl Look {
    /// Both the values of a letter and the ones that a paragraph gives to new letters.
    pub fn of(values: &Values) -> Self {
        let on = |name: &str| values.get(name) == Some(&Any::Bool(true));
        let get = |name: &str| values.get(name).filter(|v| **v != Any::Null);
        Self {
            bold: on("bold"),
            italic: on("italic"),
            strike: get("strike").map(|v| field(v, "double") == Some(&Any::Bool(true))),
            underline: get("underline").and_then(|v| {
                let style = field(v, "style").and_then(text).unwrap_or("single".into());
                let color = field(v, "color").and_then(|c| field(c, "rgb"));
                match color.and_then(text) {
                    _ if style == "none" => None,
                    Some(color) => Some(format!("{style} {color}")),
                    None => Some(style),
                }
            }),
            size: get("fontSize").and_then(|v| number(v).or(field(v, "size").and_then(number))),
            color: get("textColor")
                .or(get("color"))
                .and_then(|v| field(v, "rgb").and_then(text))
                .map(|c| c.to_uppercase()),
            highlight: get("highlight")
                .and_then(|v| text(v).or(field(v, "color").and_then(text)))
                .filter(|v| v != "none"),
            font: get("fontFamily").and_then(|v| field(v, "ascii").and_then(text)),
            raised: match (on("superscript"), on("subscript")) {
                (true, _) => Some("superscript"),
                (_, true) => Some("subscript"),
                _ => None,
            },
            link: get("hyperlink").map(|v| {
                let mut link = String::new();
                canonical(v, &mut link);
                link
            }),
        }
    }

    /// The same in the saved file, where the engine may know a default that it did not know here.
    pub fn same_when_saved(&self, saved: &Self) -> bool {
        let known = Self {
            size: self.size.or(saved.size),
            color: self.color.clone().or(saved.color.clone()),
            font: self.font.clone().or(saved.font.clone()),
            ..self.clone()
        };
        known == *saved
    }

    /// The run properties `xml` (`<w:rPr>` or nothing), which look as `self`, changed to look as
    /// `new`.
    pub fn change(&self, xml: &str, new: &Self) -> String {
        self.write(xml, new, false)
    }

    /// The run properties `xml` with this look, whatever the letters looked like before.
    pub fn set(&self, xml: &str) -> String {
        self.write(xml, self, true)
    }

    fn write(&self, xml: &str, new: &Self, all: bool) -> String {
        let mut changes: Vec<(&str, Option<String>)> = Vec::new();
        let switch = |on: bool| if on { "" } else { r#" w:val="0""# };
        if all || self.bold != new.bold {
            changes.push(("w:b", Some(format!("<w:b{}/>", switch(new.bold)))));
        }
        if all || self.italic != new.italic {
            changes.push(("w:i", Some(format!("<w:i{}/>", switch(new.italic)))));
        }
        if all || self.strike != new.strike {
            let single = new.strike == Some(false);
            let double = new.strike == Some(true);
            changes.push(("w:strike", Some(format!("<w:strike{}/>", switch(single)))));
            changes.push(("w:dstrike", double.then(|| "<w:dstrike/>".into())));
        }
        if all || self.underline != new.underline {
            let value = new.underline.as_deref().unwrap_or("none");
            let (style, color) = value.split_once(' ').unwrap_or((value, ""));
            let color = match color {
                "" => String::new(),
                color => format!(r#" w:color="{}""#, escape(color)),
            };
            let xml = format!(r#"<w:u w:val="{}"{color}/>"#, escape(style));
            changes.push(("w:u", Some(xml)));
        }
        if all || self.size != new.size {
            if let Some(size) = new.size {
                let size = size.round();
                changes.push(("w:sz", Some(format!(r#"<w:sz w:val="{size}"/>"#))));
                changes.push(("w:szCs", Some(format!(r#"<w:szCs w:val="{size}"/>"#))));
            }
        }
        if all || self.color != new.color {
            let color = escape(new.color.as_deref().unwrap_or("auto"));
            changes.push(("w:color", Some(format!(r#"<w:color w:val="{color}"/>"#))));
        }
        if all || self.highlight != new.highlight {
            let value = new.highlight.as_deref();
            let hex = value.and_then(|v| v.strip_prefix('#'));
            let name = if hex.is_some() { None } else { value };
            let name = name.map(|v| format!(r#"<w:highlight w:val="{}"/>"#, escape(v)));
            let fill = hex.map(|v| {
                let fill = escape(&v.to_uppercase());
                format!(r#"<w:shd w:val="clear" w:color="auto" w:fill="{fill}"/>"#)
            });
            changes.push(("w:highlight", name));
            changes.push(("w:shd", fill));
        }
        if all || self.font != new.font {
            if let Some(font) = &new.font {
                let f = escape(font);
                changes.push((
                    "w:rFonts",
                    Some(format!(
                        r#"<w:rFonts w:ascii="{f}" w:hAnsi="{f}" w:eastAsia="{f}" w:cs="{f}"/>"#
                    )),
                ));
            }
        }
        if all || self.raised != new.raised {
            let value = new.raised.unwrap_or("baseline");
            let xml = format!(r#"<w:vertAlign w:val="{value}"/>"#);
            changes.push(("w:vertAlign", Some(xml)));
        }
        put(xml, "w:rPr", &RUN, changes)
    }
}

/// The order that Word demands inside `w:rPr`.
const RUN: [&str; 40] = [
    "w:rStyle",
    "w:rFonts",
    "w:b",
    "w:bCs",
    "w:i",
    "w:iCs",
    "w:caps",
    "w:smallCaps",
    "w:strike",
    "w:dstrike",
    "w:outline",
    "w:shadow",
    "w:emboss",
    "w:imprint",
    "w:noProof",
    "w:snapToGrid",
    "w:vanish",
    "w:webHidden",
    "w:color",
    "w:spacing",
    "w:w",
    "w:kern",
    "w:position",
    "w:sz",
    "w:szCs",
    "w:highlight",
    "w:u",
    "w:effect",
    "w:bdr",
    "w:shd",
    "w:fitText",
    "w:vertAlign",
    "w:rtl",
    "w:cs",
    "w:em",
    "w:lang",
    "w:eastAsianLayout",
    "w:specVanish",
    "w:oMath",
    "w:rPrChange",
];

/// The order that Word demands inside `w:pPr`.
const PARAGRAPH: [&str; 34] = [
    "w:pStyle",
    "w:keepNext",
    "w:keepLines",
    "w:pageBreakBefore",
    "w:framePr",
    "w:widowControl",
    "w:numPr",
    "w:suppressLineNumbers",
    "w:pBdr",
    "w:shd",
    "w:tabs",
    "w:suppressAutoHyphens",
    "w:kinsoku",
    "w:wordWrap",
    "w:overflowPunct",
    "w:topLinePunct",
    "w:autoSpaceDE",
    "w:autoSpaceDN",
    "w:bidi",
    "w:adjustRightInd",
    "w:snapToGrid",
    "w:spacing",
    "w:ind",
    "w:contextualSpacing",
    "w:jc",
    "w:textDirection",
    "w:textAlignment",
    "w:textboxTightWrap",
    "w:outlineLvl",
    "w:divId",
    "w:cnfStyle",
    "w:rPr",
    "w:sectPr",
    "w:pPrChange",
];

/// `xml`, an element called `name` or nothing, with some children replaced or removed.
fn put(xml: &str, name: &str, order: &[&str], changes: Vec<(&str, Option<String>)>) -> String {
    if changes.is_empty() {
        return xml.to_owned();
    }
    // A piece of a document that was read before; its names keep their prefix.
    let tree = Tree::parse(xml.to_owned()).ok();
    let mut children: Vec<(String, String)> = Vec::new();
    if let Some(tree) = &tree {
        for n in tree.children(0) {
            children.push((tree.name(n).to_owned(), tree.xml(n).to_owned()));
        }
    }
    for (child, new) in changes {
        let place = |name: &str| order.iter().position(|o| *o == name);
        children.retain(|(name, _)| name != child);
        if let Some(new) = new {
            let after = |(name, _): &(String, String)| place(name) > place(child);
            let at = children.iter().position(after).unwrap_or(children.len());
            children.insert(at, (child.to_owned(), new));
        }
    }
    let inner: String = children.into_iter().map(|(_, xml)| xml).collect();
    match inner.as_str() {
        "" => String::new(),
        inner => format!("<{name}>{inner}</{name}>"),
    }
}

/// What the engine does not give to a new empty paragraph: the element of Word, the values of the
/// engine, and what takes it away again where a style or a list has it.
const LAYOUT: [(&str, &[&str], &str); 8] = [
    ("w:keepNext", &["keepNext"], r#"<w:keepNext w:val="0"/>"#),
    ("w:keepLines", &["keepLines"], r#"<w:keepLines w:val="0"/>"#),
    (
        "w:pageBreakBefore",
        &["pageBreakBefore"],
        r#"<w:pageBreakBefore w:val="0"/>"#,
    ),
    (
        "w:numPr",
        &["numPr"],
        r#"<w:numPr><w:numId w:val="0"/></w:numPr>"#,
    ),
    (
        "w:pBdr",
        &["borders"],
        r#"<w:pBdr><w:top w:val="nil"/><w:left w:val="nil"/><w:bottom w:val="nil"/><w:right w:val="nil"/></w:pBdr>"#,
    ),
    (
        "w:shd",
        &["shading"],
        r#"<w:shd w:val="clear" w:color="auto" w:fill="auto"/>"#,
    ),
    ("w:tabs", &["tabs"], ""),
    (
        "w:ind",
        &["indentLeft", "indentRight", "indentFirstLine"],
        r#"<w:ind w:left="0" w:right="0" w:firstLine="0"/>"#,
    ),
];

/// The values of a paragraph for each of `LAYOUT`, as text. Nothing for one that does nothing.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Layout([String; LAYOUT.len()]);

impl Layout {
    pub fn of(values: &Values) -> Self {
        let mut all = Self::default();
        for (out, (_, keys, _)) in all.0.iter_mut().zip(LAYOUT) {
            for (key, value) in keys.iter().filter_map(|k| values.get_key_value(*k)) {
                let list = field(value, "numId").and_then(number);
                if list.or(number(value)) != Some(0.0)
                    && !matches!(value, Any::Bool(false) | Any::Null)
                {
                    *out += key;
                    canonical(value, out);
                }
            }
        }
        all
    }

    /// Whether lists and indents, which every eye sees, are the same.
    pub fn looks_like(&self, other: &Self) -> bool {
        let seen = |all: &Self| [all.0[3].clone(), all.0[7].clone()];
        seen(self) == seen(other)
    }

    /// The paragraph properties `xml` of a paragraph with this layout, for one with the layout
    /// `new`. `like` finds the properties of a paragraph that has a wanted value.
    pub fn change(
        &self,
        xml: &str,
        new: &Self,
        like: impl Fn(&dyn Fn(&Self) -> bool) -> String,
    ) -> String {
        let mut changes = Vec::new();
        for (n, (name, _, off)) in LAYOUT.into_iter().enumerate() {
            let wanted = &new.0[n];
            if self.0[n] == *wanted {
                continue;
            }
            let there = match wanted.is_empty() {
                true => off.to_owned(),
                false => child(&like(&|other| other.0[n] == *wanted), name),
            };
            changes.push((name, Some(there).filter(|xml| !xml.is_empty())));
        }
        put(xml, "w:pPr", &PARAGRAPH, changes)
    }
}

/// The XML of a child of `xml`.
fn child(xml: &str, name: &str) -> String {
    let tree = Tree::parse(xml.to_owned()).ok();
    let found = tree.and_then(|t| Some(t.xml(t.child(0, name)?).to_owned()));
    found.unwrap_or_default()
}

/// The paragraph properties `xml` without the end of a section.
pub fn no_section(xml: &str) -> String {
    put(xml, "w:pPr", &PARAGRAPH, vec![("w:sectPr", None)])
}

/// `left`, `center`, `right` or `both`, whatever name a value has for it.
pub fn alignment(values: &Values) -> &'static str {
    let value = values.get("alignment").and_then(text).unwrap_or_default();
    match value.as_str() {
        "center" => "center",
        "right" | "end" => "right",
        "both" | "justify" | "distribute" => "both",
        _ => "left",
    }
}

/// The paragraph properties `xml` (`<w:pPr>` or nothing) with another alignment.
pub fn align(xml: &str, alignment: &str) -> String {
    let jc = format!(r#"<w:jc w:val="{alignment}"/>"#);
    put(xml, "w:pPr", &PARAGRAPH, vec![("w:jc", Some(jc))])
}

/// The paragraph properties `xml` without what belongs to one paragraph alone: the marks of a
/// tracked change.
pub fn copied(xml: &str) -> String {
    put(xml, "w:pPr", &PARAGRAPH, vec![("w:pPrChange", None)])
}

/// The paragraph properties `xml` with the run properties `mark` for the paragraph mark.
pub fn set_mark(xml: &str, mark: String) -> String {
    put(xml, "w:pPr", &PARAGRAPH, vec![("w:rPr", Some(mark))])
}

/// The run properties of a paragraph mark, for a letter: without the marks of tracked changes.
pub fn run_of_mark(xml: &str) -> String {
    let gone = ["w:ins", "w:del", "w:moveFrom", "w:moveTo", "w:rPrChange"].map(|name| (name, None));
    put(xml, "w:rPr", &RUN, gone.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_changed_formatting_is_written_and_in_the_order_of_word() {
        let plain = Look::default();
        let new = Look {
            bold: true,
            size: Some(27.0),
            color: Some("FF0000".into()),
            underline: Some("single".into()),
            highlight: Some("yellow".into()),
            ..plain.clone()
        };
        let xml = r#"<w:rPr><w:rStyle w:val="A"/><w:lang w:val="vi"/><w14:glow/></w:rPr>"#;
        assert_eq!(plain.change(xml, &plain), xml);
        let made = plain.change(xml, &new);
        assert_eq!(
            made,
            r#"<w:rPr><w:rStyle w:val="A"/><w:b/><w:color w:val="FF0000"/><w:sz w:val="27"/><w:szCs w:val="27"/><w:highlight w:val="yellow"/><w:u w:val="single"/><w:lang w:val="vi"/><w14:glow/></w:rPr>"#
        );
        // A style can make letters bold, so taking it away has to be said.
        let back = new.change(&made, &plain);
        assert!(back.contains(r#"<w:b w:val="0"/>"#) && back.contains(r#"<w:u w:val="none"/>"#));
        assert!(!back.contains("highlight") && back.contains("<w14:glow/>"));
        assert_eq!(plain.change("", &new).matches("<w:rPr>").count(), 1);
    }

    #[test]
    fn alignment_goes_to_its_place() {
        let xml = r#"<w:pPr><w:keepNext/><w:jc w:val="left"/><w:rPr><w:b/></w:rPr></w:pPr>"#;
        assert_eq!(
            align(xml, "both"),
            r#"<w:pPr><w:keepNext/><w:jc w:val="both"/><w:rPr><w:b/></w:rPr></w:pPr>"#
        );
        assert_eq!(
            align("", "right"),
            r#"<w:pPr><w:jc w:val="right"/></w:pPr>"#
        );
        let section = r#"<w:pPr><w:sectPr><w:pgSz/></w:sectPr></w:pPr>"#;
        assert_eq!(no_section(section), "");
    }
}
