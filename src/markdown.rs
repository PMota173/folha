use crate::state::Highlight;

fn quote(text: &str) -> String {
    text.lines().map(|line| format!("> {line}").trim_end().to_owned() + "\n").collect()
}

/// A book's highlights, ready to paste in a note.
pub fn export(highlights: &[Highlight]) -> String {
    let blocks: Vec<_> = highlights
        .iter()
        .map(|h| {
            let mut block = if h.text.contains('\n') {
                // Only code keeps its line breaks. The fence must be longer than any inside it.
                let mut fence = "```".to_owned();
                while h.text.contains(&fence) {
                    fence.push('`');
                }
                quote(&format!("{fence}\n{}\n{fence}", h.text))
            } else {
                quote(&h.text)
            };
            let section = if h.section.is_empty() { String::new() } else { format!("{}, ", h.section) };
            block += &format!(">\n> — {section}{:.0}%\n", h.percent);
            if !h.note.is_empty() {
                block += &format!("\n{}\n", h.note);
            }
            block
        })
        .collect();
    blocks.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quotes_text_code_and_notes() {
        let highlight = |text: &str, section: &str, note: &str| Highlight {
            chapter: 0, offset: 0, len: 1, percent: 12.4,
            section: section.into(), text: text.into(), note: note.into(), ..Highlight::default()
        };
        let all = [highlight("Uma frase.", "Módulos", "lembra o n8n"), highlight("if x:\n\n    y()", "", "")];
        assert_eq!(
            export(&all),
            "> Uma frase.\n>\n> — Módulos, 12%\n\nlembra o n8n\n\n\
             > ```\n> if x:\n>\n>     y()\n> ```\n>\n> — 12%\n"
        );
    }
}
