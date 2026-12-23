//! The book drawn to scale: one block per chapter, as wide as it is long.

use crate::{epub::{Epub, Part}, pen::{Pattern, Pen, Side}};

#[derive(Clone, Debug, PartialEq)]
pub struct Block {
    pub name: String,
    /// Where it goes in the book, in percent.
    pub start: f64,
    pub end: f64,
}

pub fn blocks(book: &Epub, parts: &[Part]) -> Vec<Block> {
    let block = |part: &Part| Block {
        name: part.name.clone(),
        start: 100.0 * book.progress(*part.files.start(), 0.0),
        end: 100.0 * book.progress(*part.files.end(), 1.0),
    };
    // Covers and title pages would be slivers.
    parts.iter().map(block).filter(|block| block.end - block.start > 0.15).collect()
}

/// The number a chapter's name starts with.
pub fn number(name: &str) -> Option<&str> {
    let name = ["Chapter ", "Capítulo ", "CHAPTER ", "CAPÍTULO "].iter().find_map(|word| name.strip_prefix(word)).unwrap_or(name);
    let end = name.find(|c: char| !c.is_ascii_digit()).unwrap_or(name.len());
    Some(&name[..end]).filter(|number| (1..=3).contains(&number.len()))
}

/// Space above the blocks for the mark of where the reading is.
pub const MARK: f32 = 12.0;

pub fn draw(pen: &Pen, x: f32, width: f32, height: f32, blocks: &[Block], percent: f64, numbers: bool) {
    let whole = [Block { name: String::new(), start: 0.0, end: 100.0 }];
    let blocks = if blocks.is_empty() { &whole } else { blocks };
    let at = |percent: f64| x + width * (percent / 100.0).clamp(0.0, 1.0) as f32;
    let gap = if width / blocks.len() as f32 > 8.0 { 3.0 } else { 1.0 };
    let here = at(percent);
    let mut free = x;
    for block in blocks {
        let (from, to) = (at(block.start), at(block.end) - if block.end < 99.9 { gap } else { 0.0 });
        let to = to.max(from + 1.0);
        let read = here.clamp(from, to);
        pen.pattern(Pattern::Fine, read, MARK, to - read, height);
        if to - from > 4.0 {
            // An outline, so that a short chapter doesn't get lost between two dots.
            let faint = pen.faint(0.4);
            for (x, y, width, height) in [(read, MARK, to - read, 1.0), (read, MARK + height - 1.0, to - read, 1.0), (read, MARK, 1.0, height), (to - 1.0, MARK, 1.0, height)] {
                pen.fill(x, y, width.min(to - read), height, &faint);
            }
        }
        pen.block(from, MARK, read - from, height);
        if let Some(number) = number(&block.name).filter(|_| numbers && from >= free) {
            let current = (block.start..block.end).contains(&percent);
            let color = if current { pen.ink } else { pen.faint(0.65) };
            let wide = pen.write(number, from, MARK + height + 6.0, 13.0, current, Side::Left, &color);
            free = from + wide + 14.0;
        }
    }
    pen.shape(&[(here - 6.0, 0.0), (here + 6.0, 0.0), (here, 8.0)], &pen.ink);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_chapter_numbers() {
        let names = ["4 Modules", "Chapter 12: Errors", "13. Nomes", "1984 foi um ano", "Prefácio", "7"];
        assert_eq!(names.map(number), [Some("4"), Some("12"), Some("13"), None, None, Some("7")]);
    }
}
