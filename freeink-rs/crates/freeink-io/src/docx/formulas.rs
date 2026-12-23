//! Writes the formulas of Word as one line of text, such as `y = (x + 1)/x²`. Brackets and spaces
//! keep what a fraction bar or a small raised letter showed: `(2x)²` is not `2x²`.

use super::{attribute, malformed};
use crate::IoError;
use quick_xml::escape::unescape;
use quick_xml::events::Event;
use quick_xml::Reader;

/// Parts that are nested deeper follow each other.
const DEEPEST: usize = 50;
/// Tags that say how a part looks.
const LOOKS: [&str; 6] = [
    "m:begChr", "m:chr", "m:endChr", "m:pos", "m:sepChr", "m:type",
];

#[derive(Clone, Copy, Default, PartialEq)]
enum Kind {
    #[default]
    Plain,
    /// With a power or an index.
    Script,
    /// With small numbers before it.
    Before,
    Fraction,
    Root,
    Function,
}

/// A part that is written as text.
struct Piece {
    name: String,
    text: String,
    kind: Kind,
}

/// One tag of a formula and what is in it.
#[derive(Default)]
struct Part {
    name: String,
    value: String,
    parts: Vec<Piece>,
    looks: Vec<(String, String)>,
}

/// The formula after an opening tag, and the ids of the pictures in it.
pub(super) fn read(reader: &mut Reader<&[u8]>) -> Result<(String, Vec<String>), IoError> {
    let mut open = vec![Part::default()];
    let mut deeper = 0;
    let mut pictures = Vec::new();
    loop {
        let event = reader.read_event().map_err(malformed)?;
        let last = open.len() - 1;
        let now = &mut open[last];
        let in_text = deeper > 0 || matches!(&*now.name, "m:t" | "w:t");
        if let Event::Start(tag) | Event::Empty(tag) = &event {
            match tag.name().as_ref() {
                "a:blip" => pictures.push(attribute(tag, "r:embed").unwrap_or_default()),
                "v:imagedata" => pictures.push(attribute(tag, "r:id").unwrap_or_default()),
                "w:p" => now.write("\n".into()),
                _ => {
                    if let Some(sign) = super::sign(tag) {
                        now.write(sign.into());
                    }
                }
            }
        }
        match event {
            Event::Start(tag) if super::is_left_out(&tag) => {
                let end = tag.to_end().into_owned();
                reader.read_to_end(end.name()).map_err(malformed)?;
            }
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
                    None => return Ok((done.text().0, pictures)),
                }
            }
            Event::Text(text) if in_text => now.write(text.to_string()),
            Event::GeneralRef(name) if in_text => {
                if let Ok(text) = unescape(&format!("&{};", &*name)) {
                    now.write(text.into_owned());
                }
            }
            Event::Eof => {
                let text = open.iter().map(|part| part.text().0).collect();
                return Ok((text, pictures));
            }
            _ => {}
        }
    }
}

impl Part {
    fn write(&mut self, text: String) {
        self.parts.push(Piece {
            name: String::new(),
            text,
            kind: Kind::Plain,
        });
    }

    fn add(&mut self, part: Part) {
        if LOOKS.contains(&&*part.name) {
            self.looks.push((part.name, part.value));
        } else if part.name.ends_with("Pr") {
            self.looks.extend(part.looks);
        } else {
            let (text, kind) = part.text();
            let name = part.name;
            self.parts.push(Piece { name, text, kind });
        }
    }

    fn all(&self, name: &str) -> Vec<&str> {
        let parts = self.parts.iter().filter(|p| p.name == name);
        parts.map(|p| p.text.trim()).collect()
    }

    fn get(&self, name: &str) -> &str {
        self.all(name).first().copied().unwrap_or_default()
    }

    fn look<'a>(&'a self, name: &str, usual: &'a str) -> &'a str {
        let look = self.looks.iter().find(|(n, _)| n == name);
        look.map_or(usual, |(_, value)| value)
    }

    fn text(&self) -> (String, Kind) {
        let inside = self.get("m:e");
        let kind = self.parts.iter().find(|p| p.name == "m:e").map(|p| p.kind);
        let kind = kind.unwrap_or_default();
        let (above, below) = (raised(self.get("m:sup")), lowered(self.get("m:sub")));
        let text = match &*self.name {
            "m:f" => {
                let (top, bottom) = (self.get("m:num"), self.get("m:den"));
                if self.look("m:type", "bar") != "noBar" {
                    let text = format!("{}/{}", in_brackets(top), in_brackets(bottom));
                    return (text, Kind::Fraction);
                }
                format!("{top}; {bottom}")
            }
            "m:rad" => {
                let inside = match inside.ends_with(is_small) {
                    true => format!("({inside})"),
                    false => in_brackets(inside),
                };
                let text = format!("{}√{inside}", raised(self.get("m:deg")));
                return (text, Kind::Root);
            }
            "m:sSup" | "m:sSub" | "m:sSubSup" => {
                let text = match kind {
                    Kind::Plain => format!("{inside}{below}{above}"),
                    _ => format!("({inside}){below}{above}"),
                };
                return (text, Kind::Script);
            }
            "m:sPre" => {
                let small = format!("{above}{below}");
                let gap = if small.chars().all(is_small) { "" } else { " " };
                return (format!("{small}{gap}{inside}"), Kind::Before);
            }
            "m:nary" => format!("{}{below}{above} {inside}", self.look("m:chr", "∫")),
            "m:limLow" => format!("{inside}{}", lowered(self.get("m:lim"))),
            "m:limUpp" => format!("{inside}{}", raised(self.get("m:lim"))),
            "m:func" => {
                let name = self.get("m:fName");
                let text = match kind {
                    Kind::Fraction => format!("{name} ({inside})"),
                    _ => format!("{name} {inside}"),
                };
                return (text, Kind::Function);
            }
            // Such as the arrow of a vector.
            "m:acc" => format!("{}{}", in_brackets(inside), self.look("m:chr", "\u{302}")),
            "m:bar" => {
                let line = match self.look("m:pos", "bot") {
                    "top" => '\u{305}',
                    _ => '\u{332}',
                };
                // One line is enough: a line on each line would double the text at every level.
                let drawn = |c| matches!(c, '\u{305}' | '\u{332}');
                let letters = inside.chars().filter(|c| !drawn(*c));
                letters.flat_map(|c| [c, line]).collect()
            }
            // The arrow of a reaction, with what is written on it.
            "m:groupChr" => match self.look("m:chr", "") {
                arrow if arrow.starts_with(|c| matches!(c, '←'..='⇿' | '⟰'..='⟿')) => {
                    match inside {
                        "" => format!(" {arrow} "),
                        _ => format!(" {arrow}({inside}) "),
                    }
                }
                _ => inside.into(),
            },
            "m:d" => {
                let between: String = self.look("m:sepChr", "|").chars().take(1).collect();
                let inside = self.all("m:e").join(&between);
                let (left, right) = (self.look("m:begChr", "("), self.look("m:endChr", ")"));
                format!("{left}{inside}{right}")
            }
            // `&` is where the lines meet, and `#` is before the number of an equation.
            "m:eqArr" => self
                .all("m:e")
                .join("; ")
                .replace('&', "")
                .replace('#', " "),
            "m:m" => self.all("m:mr").join("; "),
            "m:mr" => self.all("m:e").join(", "),
            _ => return self.joined(),
        };
        (text, Kind::Plain)
    }

    /// All parts, one after the other.
    fn joined(&self) -> (String, Kind) {
        let mut parts = self.parts.iter().filter(|p| !p.text.is_empty());
        let Some(first) = parts.next() else {
            return Default::default();
        };
        let (mut text, mut kind) = (first.text.clone(), first.kind);
        let mut before = kind;
        let mut from = 0;
        for part in parts {
            let end = text.chars().last().unwrap_or(' ');
            let start = part.text.chars().next().unwrap_or(' ');
            // `(n/2)!` is not `n/2!`, and `1/(2/3)` is not `1/2/3`.
            if before == Kind::Fraction && part.kind == Kind::Plain && "!^′'".contains(start) {
                text.insert(from, '(');
                text.push(')');
            }
            let divided = part.kind == Kind::Fraction && text.trim_end().ends_with(['/', '÷']);
            let marked = text.chars().rev().nth(1).is_some_and(|c| "^_".contains(c));
            let goes_on = match before {
                Kind::Plain | Kind::Before => false,
                Kind::Script => marked,
                Kind::Fraction | Kind::Root | Kind::Function => true,
            };
            let small = is_small(start) || "^_".contains(start);
            let closed = end.is_alphanumeric() || is_small(end) || ")]}".contains(end);
            // `2 1/2` is not `21/2`, `1/2 x` is not `1/2x`, and `(x) ³√y` is not `(x)³√y`.
            let apart = match part.kind {
                Kind::Plain | Kind::Script => false,
                Kind::Before => small && closed,
                _ => small && closed || end.is_alphanumeric() && start.is_alphanumeric(),
            };
            if apart || goes_on && (start.is_alphanumeric() || "([{√".contains(start)) {
                text.push(' ');
            }
            from = text.len();
            if divided {
                text += &format!("({})", part.text);
            } else {
                text += &part.text;
            }
            before = part.kind;
            kind = Kind::Plain;
        }
        (text, kind)
    }
}

/// Brackets show where a part of a fraction or root ends. A number or one letter needs none, also
/// with a small number at it.
fn in_brackets(text: &str) -> String {
    let bare = text.trim_end_matches(is_small);
    let number = bare.chars().all(|c| c.is_ascii_digit() || ".,".contains(c));
    let letter = bare.chars().count() == 1 && bare.chars().all(char::is_alphabetic);
    if text.is_empty() || !bare.is_empty() && (number || letter) {
        text.into()
    } else {
        format!("({text})")
    }
}

const SMALL: [&str; 2] = ["⁰¹²³⁴⁵⁶⁷⁸⁹⁺⁻⁻", "₀₁₂₃₄₅₆₇₈₉₊₋₋"];

fn is_small(c: char) -> bool {
    SMALL.iter().any(|digits| digits.contains(c))
}

pub(super) fn raised(text: &str) -> String {
    small(text, '^', SMALL[0])
}

fn lowered(text: &str) -> String {
    small(text, '_', SMALL[1])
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
