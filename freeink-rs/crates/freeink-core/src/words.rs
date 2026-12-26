//! Words and lines of the text on a page, for the highlighter: which of them are between two
//! places.

use crate::BoxRect;

/// Something that was written, in the order of writing.
#[derive(Debug, Clone, Copy)]
pub struct Letter {
    pub left: f64,
    pub right: f64,
    /// Where it stands.
    pub y: f64,
    pub size: f64,
    pub kind: LetterKind,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum LetterKind {
    Blank,
    /// Part of a word.
    Letter,
    /// Chinese and Japanese have no blanks between words.
    Word,
}

impl From<char> for LetterKind {
    fn from(c: char) -> Self {
        match c {
            c if c.is_whitespace() => Self::Blank,
            '\u{2e80}'..='\u{9fff}' | '\u{f900}'..='\u{faff}' | '\u{ff00}'..='\u{ffef}' => {
                Self::Word
            }
            _ => Self::Letter,
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct Word {
    left: f64,
    right: f64,
    y: f64,
    size: f64,
    /// Nothing more belongs to it.
    ended: bool,
}

/// Words behind each other, without a wide gap such as the one between columns.
#[derive(Debug, Clone)]
pub struct WordLine {
    pub top: f64,
    pub bottom: f64,
    /// Where each word begins and ends.
    pub words: Vec<[f64; 2]>,
}

/// The widest gap inside of a word, and between the words of a line, in sizes of the letters.
const IN_WORD: f64 = 0.17;
const IN_LINE: f64 = 1.5;

/// How much of the shorter of two stretches is beside the other one.
fn beside(a: (f64, f64), b: (f64, f64)) -> f64 {
    (a.1.min(b.1) - a.0.max(b.0)) / (a.1 - a.0).min(b.1 - b.0)
}

impl Word {
    fn rows(&self) -> (f64, f64) {
        (self.y - self.size * 0.82, self.y + self.size * 0.24)
    }
}

impl WordLine {
    pub fn left(&self) -> f64 {
        self.words[0][0]
    }

    pub fn right(&self) -> f64 {
        self.words[self.words.len() - 1][1]
    }

    fn nearest_word(&self, x: f64) -> (usize, f64) {
        let away = |[left, right]: &[f64; 2]| (left - x).max(x - right).max(0.0);
        let all = self.words.iter().map(away).enumerate();
        let nearest = all.min_by(|a, b| a.1.total_cmp(&b.1));
        nearest.unwrap_or_default()
    }
}

fn words(letters: impl IntoIterator<Item = Letter>) -> Vec<Word> {
    let mut words: Vec<Word> = Vec::new();
    for l in letters {
        let last = words.last_mut().filter(|w| !w.ended);
        if l.kind == LetterKind::Blank {
            if let Some(word) = last {
                word.ended = true;
            }
            continue;
        }
        let new = Word {
            left: l.left,
            right: l.right,
            y: l.y,
            size: l.size,
            ended: l.kind == LetterKind::Word,
        };
        match last {
            Some(word) if !new.ended && follows(word, &new, IN_WORD) => {
                word.right = word.right.max(l.right);
                if l.size > word.size {
                    (word.y, word.size) = (l.y, l.size);
                }
            }
            _ => words.push(new),
        }
    }
    words
}

/// Whether `next` stands behind `word` with at most this gap. Raised letters do, too.
fn follows(word: &Word, next: &Word, gap: f64) -> bool {
    let size = word.size.max(next.size);
    let way = (next.left - word.right) / size;
    (-0.3..gap).contains(&way) && beside(word.rows(), next.rows()) > 0.4
}

/// The lines that these letters make, in no order.
pub fn word_lines(letters: impl IntoIterator<Item = Letter>) -> Vec<WordLine> {
    let mut words = words(letters);
    words.sort_by(|a, b| a.left.total_cmp(&b.left));
    let mut lines: Vec<Vec<Word>> = Vec::new();
    for word in words {
        // Some programs write a text twice to make it bold.
        let same = |w: &&mut Word| {
            w.right > word.left
                && beside((w.left, w.right), (word.left, word.right)) > 0.8
                && beside(w.rows(), word.rows()) > 0.8
        };
        if let Some(there) = lines.iter_mut().flatten().find(same) {
            there.right = there.right.max(word.right);
            continue;
        }
        let gap = |line: &Vec<Word>| {
            let last = line.last()?;
            follows(last, &word, IN_LINE).then_some(word.left - last.right)
        };
        let found = lines.iter_mut().filter_map(|line| Some((gap(line)?, line)));
        match found.min_by(|a, b| a.0.total_cmp(&b.0)) {
            Some((_, line)) => line.push(word),
            None => lines.push(vec![word]),
        }
    }
    let line = |line: Vec<Word>| {
        // One large letter at the start does not make a high line.
        let width = |w: &&Word| w.right - w.left;
        let usual = line.iter().max_by(|a, b| width(a).total_cmp(&width(b)))?;
        let (top, bottom) = usual.rows();
        let mut words: Vec<[f64; 2]> = Vec::new();
        let mut before: Option<&Word> = None;
        for word in &line {
            // Another font begins inside of a word.
            let goes_on = before.is_some_and(|b| !b.ended && follows(b, word, IN_WORD));
            match words.last_mut().filter(|_| goes_on) {
                Some(last) => last[1] = last[1].max(word.right),
                None => words.push([word.left, word.right]),
            }
            before = Some(word);
        }
        Some(WordLine { top, bottom, words })
    };
    lines.into_iter().filter_map(line).collect()
}

/// The words from one place to another, in one box for each line. `None` if there is no text at
/// `from`.
pub fn words_between(lines: &[WordLine], from: (f64, f64), to: (f64, f64)) -> Option<Vec<BoxRect>> {
    let above = |line: &WordLine, y: f64| (line.top - y).max(y - line.bottom).max(0.0);
    let nearest = |(x, y): (f64, f64), column: Option<&WordLine>| {
        // The line on the same row, however short it is.
        let away = |line: &WordLine| line.nearest_word(x).1 + above(line, y) * 100.0;
        let in_column = |line: &&WordLine| {
            column.is_none_or(|c| line.left() < c.right() && c.left() < line.right())
                || line.nearest_word(x).1 == 0.0
        };
        let all = lines.iter().enumerate().filter(|(_, line)| in_column(line));
        let (i, line) = all.min_by(|a, b| away(a.1).total_cmp(&away(b.1)))?;
        Some((i, line.nearest_word(x).0))
    };
    let start = nearest(from, None)?;
    let first = &lines[start.0];
    let reach = (first.bottom - first.top) * 0.3;
    if above(first, from.1) > reach || first.nearest_word(from.0).1 > reach {
        return None;
    }
    let end = nearest(to, Some(first))?;

    // The lines of the column, or of the columns, in the order of reading.
    let last = &lines[end.0];
    let (left, right) = (
        first.left().min(last.left()),
        first.right().max(last.right()),
    );
    let middle = |line: &WordLine| (line.top + line.bottom) / 2.0;
    let mut rows: Vec<Vec<usize>> = Vec::new();
    let mut order: Vec<usize> = (0..lines.len())
        .filter(|i| lines[*i].left() < right && left < lines[*i].right())
        .collect();
    order.sort_by(|a, b| middle(&lines[*a]).total_cmp(&middle(&lines[*b])));
    for i in order {
        let row = rows.last_mut().filter(|row| {
            let (a, b) = (&lines[row[0]], &lines[i]);
            beside((a.top, a.bottom), (b.top, b.bottom)) > 0.5
        });
        match row {
            Some(row) => row.push(i),
            None => rows.push(vec![i]),
        }
    }
    for row in &mut rows {
        row.sort_by(|a, b| lines[*a].left().total_cmp(&lines[*b].left()));
    }
    let order: Vec<usize> = rows.into_iter().flatten().collect();
    let place = |(line, word): (usize, usize)| {
        let at = order.iter().position(|i| *i == line);
        at.map(|at| (at, word))
    };
    let (a, b) = (place(start)?, place(end)?);
    let (a, b) = (a.min(b), a.max(b));
    let boxes = (a.0..=b.0).map(|at| {
        let line = &lines[order[at]];
        let first = if at == a.0 { a.1 } else { 0 };
        let last = if at == b.0 { b.1 } else { line.words.len() - 1 };
        let x = line.words[first][0];
        BoxRect {
            x,
            y: line.top,
            w: line.words[last][1] - x,
            h: line.bottom - line.top,
        }
    });
    Some(boxes.collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Letters half as wide as high.
    fn write(text: &str, x: f64, y: f64, size: f64) -> Vec<Letter> {
        let letter = |(i, c): (usize, char)| Letter {
            left: x + i as f64 * size * 0.5,
            right: x + (i + 1) as f64 * size * 0.5,
            y,
            size,
            kind: c.into(),
        };
        text.chars().enumerate().map(letter).collect()
    }

    fn marked(lines: &[WordLine], from: (f64, f64), to: (f64, f64)) -> Vec<[f64; 3]> {
        let mut boxes = words_between(lines, from, to).unwrap_or_default();
        boxes.sort_by(|a, b| (a.y, a.x).partial_cmp(&(b.y, b.x)).unwrap());
        let rounded = |b: BoxRect| [b.x, b.x + b.w, (b.y + b.h).round()];
        boxes.into_iter().map(rounded).collect()
    }

    #[test]
    fn whole_words_are_marked_from_one_place_to_another() {
        // Two columns, the right one a little lower. The first line is there twice, and has a
        // small raised letter and no blank before its last word.
        let mut letters = write("one two", 100., 100., 20.);
        letters.extend(write("one two", 100.4, 100., 20.));
        letters.extend(write("2", 170., 93., 10.));
        letters.extend(write("six", 190., 100., 20.));
        letters.extend(write("three four", 100., 125., 20.));
        letters.extend(write("five", 100., 150., 20.));
        letters.extend(write("right side", 300., 103., 20.));
        letters.extend(write("of page", 300., 128., 20.));
        let lines = word_lines(letters);
        assert_eq!(lines.len(), 5);

        // A tap marks one word, the raised letter with it.
        assert_eq!(
            marked(&lines, (145., 95.), (145., 95.)),
            [[140., 175., 105.]]
        );
        // Down the left column, and the same way back up.
        let down = marked(&lines, (145., 95.), (160., 120.));
        assert_eq!(down, [[140., 220., 105.], [100., 200., 130.]]);
        assert_eq!(down, marked(&lines, (160., 120.), (145., 95.)));
        // Right of a short line, on its row: up to its end.
        let end = marked(&lines, (165., 120.), (260., 146.));
        assert_eq!(end, [[160., 200., 130.], [100., 140., 155.]]);
        // Into the other column of the same row.
        let across = marked(&lines, (195., 95.), (310., 98.));
        assert_eq!(across, [[190., 220., 105.], [300., 350., 108.]]);
        // Beside the text the highlighter draws freely.
        assert!(words_between(&lines, (250., 95.), (110., 95.)).is_none());
        assert!(words_between(&lines, (110., 180.), (110., 95.)).is_none());
        assert!(words_between(&[], (1., 1.), (1., 1.)).is_none());
    }
}
