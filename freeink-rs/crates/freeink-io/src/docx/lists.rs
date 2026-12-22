//! The numbers and bullets of lists. Word files do not have them in the text: they say which
//! list a paragraph belongs to, and how the levels of each list are counted.

use super::{attribute, tags};
use crate::IoError;
use std::collections::HashMap;

/// Word has nine levels.
const LEVELS: usize = 9;
const LONGEST_LABEL: usize = 100;

/// The list of a paragraph, and its level from 0.
pub(super) type Place = (String, usize);

#[derive(Clone, Default)]
struct Level {
    /// The first number less one.
    before: u32,
    format: String,
    /// Such as "%1.%2)".
    text: String,
}

#[derive(Default)]
pub(super) struct Lists {
    /// How each kind of list is counted.
    kinds: HashMap<String, Vec<Level>>,
    /// The kind of every list. Lists of one kind go on counting together.
    lists: HashMap<String, String>,
    /// Levels where a list begins again, although others of its kind came before.
    restarts: HashMap<Place, u32>,
    /// The last number of each level, by kind.
    counts: HashMap<String, [Option<u32>; LEVELS]>,
}

impl Lists {
    pub(super) fn read(xml: &str) -> Result<Self, IoError> {
        let mut all = Self::default();
        let (mut kind, mut list, mut level) = (None, String::new(), 0);
        tags(xml, |tag| {
            let value = |name| attribute(tag, name).unwrap_or_default();
            // Inside of a kind, or of a list that differs from its kind.
            let mut here = kind.as_ref().and_then(|kind| all.kinds.get_mut(kind));
            let here = here.as_mut().map(|levels| &mut levels[level]);
            let number = |text: String| text.parse::<u32>().unwrap_or(1).saturating_sub(1);
            match (tag.name().as_ref(), here) {
                ("w:abstractNum", _) => {
                    let id = value("w:abstractNumId");
                    all.kinds.insert(id.clone(), vec![Level::default(); LEVELS]);
                    kind = Some(id);
                }
                ("w:num", _) => (kind, list) = (None, value("w:numId")),
                ("w:abstractNumId", _) => {
                    all.lists.insert(list.clone(), value("w:val"));
                }
                ("w:lvl" | "w:lvlOverride", _) => level = depth(&value("w:ilvl")),
                ("w:startOverride", _) => {
                    let place = (list.clone(), level);
                    all.restarts.insert(place, number(value("w:val")));
                }
                ("w:start", Some(level)) => level.before = number(value("w:val")),
                ("w:numFmt", Some(level)) => level.format = value("w:val"),
                // Short, or a made-up file could fill the memory with it at every paragraph.
                ("w:lvlText", Some(level)) => {
                    level.text = value("w:val").chars().take(LONGEST_LABEL).collect();
                }
                _ => {}
            }
        })?;
        Ok(all)
    }

    /// Count a paragraph. Returns what stands before its text, such as "2.1".
    pub(super) fn next(&mut self, place: Place) -> String {
        let Some(kind) = self.lists.get(&place.0) else {
            return String::new();
        };
        let Some(levels) = self.kinds.get(kind) else {
            return String::new();
        };
        let counts = self.counts.entry(kind.clone()).or_default();
        let level = place.1;
        if let Some(before) = self.restarts.remove(&place) {
            counts[level] = Some(before);
        }
        counts[level] = Some(
            counts[level]
                .unwrap_or(levels[level].before)
                .saturating_add(1),
        );
        counts[level + 1..].fill(None);

        let Level { format, text, .. } = &levels[level];
        if format == "bullet" {
            // Most of them are letters of a font for symbols.
            let dash = |c: char| c.is_ascii_punctuation() || matches!(c, '–' | '—');
            let dash = !text.is_empty() && text.chars().all(dash);
            return if dash { text } else { "•" }.into();
        }
        let mut label = text.clone();
        for (i, level) in levels.iter().enumerate() {
            let count = counts[i].unwrap_or(level.before.saturating_add(1));
            label = label.replace(&format!("%{}", i + 1), &written(count, &level.format));
        }
        label
    }
}

/// The lists that belong to styles, by the ids of the styles.
pub(super) fn of_styles(xml: &str) -> Result<HashMap<String, Place>, IoError> {
    let (mut style, mut level, mut lists) = (String::new(), 0, HashMap::new());
    tags(xml, |tag| {
        let value = |name| attribute(tag, name).unwrap_or_default();
        match tag.name().as_ref() {
            "w:style" => (style, level) = (value("w:styleId"), 0),
            "w:ilvl" => level = depth(&value("w:val")),
            "w:numId" => {
                lists.insert(style.clone(), (value("w:val"), level));
            }
            _ => {}
        }
    })?;
    Ok(lists)
}

/// A level as a number that is always one of the nine.
pub(super) fn depth(value: &str) -> usize {
    value.parse().unwrap_or(0).min(LEVELS - 1)
}

fn written(n: u32, format: &str) -> String {
    let lower = format.starts_with("lower");
    let text = match format {
        "none" => String::new(),
        "decimalZero" => format!("{n:02}"),
        // After z comes aa, then bb. A made-up file could ask for a million letters.
        "lowerLetter" | "upperLetter" if (1..=260).contains(&n) => {
            let letter = (b'A' + ((n - 1) % 26) as u8) as char;
            letter.to_string().repeat((n as usize - 1) / 26 + 1)
        }
        "lowerRoman" | "upperRoman" if (1..4000).contains(&n) => roman(n),
        _ => n.to_string(),
    };
    if lower {
        text.to_lowercase()
    } else {
        text
    }
}

fn roman(mut n: u32) -> String {
    let parts = [
        (1000, "M"),
        (900, "CM"),
        (500, "D"),
        (400, "CD"),
        (100, "C"),
        (90, "XC"),
        (50, "L"),
        (40, "XL"),
        (10, "X"),
        (9, "IX"),
        (5, "V"),
        (4, "IV"),
        (1, "I"),
    ];
    let mut text = String::new();
    for (value, letters) in parts {
        while n >= value {
            text.push_str(letters);
            n -= value;
        }
    }
    text
}
