//! Writes the formulas of Word as one line of text, such as `y = (x + 1)/x²`.

use super::{attribute, malformed};
use crate::IoError;
use quick_xml::escape::unescape;
use quick_xml::events::Event;
use quick_xml::Reader;

/// Parts that are nested deeper follow each other.
const DEEPEST: usize = 50;
/// Tags that say how a part looks.
const LOOKS: [&str; 5] = ["m:begChr", "m:chr", "m:endChr", "m:sepChr", "m:type"];

/// One tag of a formula and what is in it.
#[derive(Default)]
struct Part {
    name: String,
    value: String,
    parts: Vec<(String, String)>,
    looks: Vec<(String, String)>,
}

/// A formula, after its opening tag.
pub(super) fn read(reader: &mut Reader<&[u8]>) -> Result<String, IoError> {
    let mut open = vec![Part::default()];
    let mut deeper = 0;
    loop {
        let event = reader.read_event().map_err(malformed)?;
        let last = open.len() - 1;
        let now = &mut open[last];
        let in_text = deeper > 0 || matches!(&*now.name, "m:t" | "w:t");
        match event {
            Event::Start(_) if last >= DEEPEST => deeper += 1,
            Event::End(_) if deeper > 0 => deeper -= 1,
            Event::Start(tag) => open.push(Part {
                name: tag.name().as_ref().into(),
                value: attribute(&tag, "m:val").unwrap_or_default(),
                ..Part::default()
            }),
            Event::Empty(tag) => now.add(Part {
                name: tag.name().as_ref().into(),
                value: attribute(&tag, "m:val").unwrap_or_default(),
                ..Part::default()
            }),
            Event::End(_) => {
                let done = open.pop().unwrap_or_default();
                match open.last_mut() {
                    Some(around) => around.add(done),
                    None => return Ok(done.text()),
                }
            }
            Event::Text(text) if in_text => {
                now.parts.push((String::new(), text.to_string()));
            }
            Event::GeneralRef(name) if in_text => {
                if let Ok(text) = unescape(&format!("&{};", &*name)) {
                    now.parts.push((String::new(), text.into_owned()));
                }
            }
            Event::Eof => return Ok(open.iter().map(Part::text).collect()),
            _ => {}
        }
    }
}

impl Part {
    fn add(&mut self, part: Part) {
        if LOOKS.contains(&&*part.name) {
            self.looks.push((part.name, part.value));
        } else if part.name.ends_with("Pr") {
            self.looks.extend(part.looks);
        } else {
            let text = part.text();
            self.parts.push((part.name, text));
        }
    }

    fn all(&self, name: &str) -> Vec<&str> {
        let parts = self.parts.iter().filter(|(n, _)| n == name);
        parts.map(|(_, text)| text.trim()).collect()
    }

    fn get(&self, name: &str) -> &str {
        self.all(name).first().copied().unwrap_or_default()
    }

    fn look<'a>(&'a self, name: &str, usual: &'a str) -> &'a str {
        let look = self.looks.iter().find(|(n, _)| n == name);
        look.map_or(usual, |(_, value)| value)
    }

    fn text(&self) -> String {
        let base = self.get("m:e");
        let (above, below) = (raised(self.get("m:sup")), lowered(self.get("m:sub")));
        match &*self.name {
            "m:f" => {
                let (top, bottom) = (self.get("m:num"), self.get("m:den"));
                match self.look("m:type", "bar") {
                    "noBar" => format!("{top}; {bottom}"),
                    _ => format!("{}/{}", in_brackets(top), in_brackets(bottom)),
                }
            }
            "m:sSup" | "m:sSub" | "m:sSubSup" => format!("{base}{below}{above}"),
            "m:sPre" => format!("{above}{below}{base}"),
            "m:rad" => format!("{}√{}", raised(self.get("m:deg")), in_brackets(base)),
            "m:nary" => format!("{}{below}{above} {base}", self.look("m:chr", "∫")),
            "m:limLow" => format!("{base}{}", lowered(self.get("m:lim"))),
            "m:limUpp" => format!("{base}{}", raised(self.get("m:lim"))),
            "m:func" => format!("{} {base}", self.get("m:fName")),
            // Such as the arrow of a vector.
            "m:acc" => format!("{base}{}", self.look("m:chr", "\u{302}")),
            "m:d" => {
                let inside = self.all("m:e").join(self.look("m:sepChr", "|"));
                let (left, right) = (self.look("m:begChr", "("), self.look("m:endChr", ")"));
                format!("{left}{inside}{right}")
            }
            "m:eqArr" => self.all("m:e").join("; "),
            "m:m" => self.all("m:mr").join("; "),
            "m:mr" => self.all("m:e").join(", "),
            _ => self.parts.iter().map(|(_, text)| &**text).collect(),
        }
    }
}

/// Brackets show where a part of a fraction or root ends.
fn in_brackets(text: &str) -> String {
    if text.chars().all(char::is_alphanumeric) {
        text.into()
    } else {
        format!("({text})")
    }
}

fn raised(text: &str) -> String {
    small(text, '^', "⁰¹²³⁴⁵⁶⁷⁸⁹⁺⁻⁻")
}

fn lowered(text: &str) -> String {
    small(text, '_', "₀₁₂₃₄₅₆₇₈₉₊₋₋")
}

/// Numbers have small letters. Anything else gets a mark.
fn small(text: &str, mark: char, digits: &str) -> String {
    let digit = |c| {
        digits
            .chars()
            .nth("0123456789+-−".chars().position(|d| d == c)?)
    };
    if let Some(small) = text.chars().map(digit).collect::<Option<String>>() {
        small
    } else if text.chars().all(|c| "′″'°*".contains(c)) {
        text.into()
    } else if text.chars().count() == 1 {
        format!("{mark}{text}")
    } else {
        format!("{mark}({text})")
    }
}
