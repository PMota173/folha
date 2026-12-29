//! A Markdown note for each book, in the folder the reader chose. Notes only get new text: what is there stays as it was written.

use std::{fs, io, path::{Path, PathBuf}};

use gtk4::glib;
use serde_json::Value;

use crate::{lang::{self, tr}, markdown, state::{self, Highlight, Summary}};

/// Where the notes go. None until the reader chooses. A choice made without Flatpak may be out of its reach.
pub fn folder() -> Option<PathBuf> {
    state::load(&state::file()).unwrap_or_default().name("notes").map(PathBuf::from).filter(|folder| !state::vanishes(folder))
}

fn plain(text: &str) -> String {
    text.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

/// Whether a note's name is the book's title. Books often add a subtitle or an edition.
fn same_title(book: &str, note: &str) -> bool {
    let (book, note) = (plain(book), plain(note));
    !note.is_empty() && (book == note || (note.chars().count() >= 10 && book.starts_with(&note)))
}

fn note(folder: &Path, title: &str) -> Option<PathBuf> {
    let notes = fs::read_dir(folder).ok()?.filter_map(|entry| Some(entry.ok()?.path()));
    let name = |path: &Path| path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
    notes
        .filter(|path| path.extension().is_some_and(|e| e == "md") && same_title(title, &name(path)))
        .max_by_key(|path| name(path).len())
}

/// Lines of the section whose heading starts with `name`, without the heading.
fn section(lines: &[&str], name: &str) -> Option<std::ops::Range<usize>> {
    let mut code = false;
    let mut start = None;
    for (i, line) in lines.iter().enumerate() {
        if line.trim_start().starts_with("```") {
            code = !code;
        }
        let heading = !code && (line.starts_with("# ") || line.starts_with("## "));
        match start {
            None if heading && line.trim_start_matches('#').trim().starts_with(name) => start = Some(i + 1),
            Some(start) if heading => return Some(start..i),
            _ => {}
        }
    }
    start.map(|start| start..lines.len())
}

/// Adds a block at the end of a section, making the section if there is none. It may be there under the name of
/// another language, or `old`, the one the first notes had.
fn add(text: &str, name: &'static str, old: &str, block: &str) -> String {
    let lines: Vec<_> = text.lines().collect();
    let Some(range) = std::iter::once(old).chain(lang::every(name)).find_map(|name| section(&lines, name)) else {
        return format!("{}\n\n## {}\n\n{}\n", text.trim_end(), tr(name), block.trim_end());
    };
    let used = lines[range.clone()].iter().rposition(|line| !line.trim().is_empty()).map_or(range.start, |i| range.start + i + 1);
    let mut result = lines[..used].join("\n");
    result += &format!("\n\n{}\n", block.trim_end());
    if range.end < lines.len() {
        result += &format!("\n{}\n", lines[range.end..].join("\n"));
    }
    result
}

fn today() -> String {
    glib::DateTime::now_local().and_then(|now| now.format("%Y-%m-%d")).map_or_else(|_| String::new(), Into::into)
}

fn paragraphs(summary: &Summary) -> String {
    let filled = summary.answers.iter().filter(|(_, answer)| !answer.trim().is_empty());
    let paragraph = |(question, answer): &(String, String)| {
        let colon = if question.ends_with(char::is_alphanumeric) { ":" } else { "" };
        let question = if question.is_empty() { String::new() } else { format!("**{question}{colon}** ") };
        format!("{question}{}\n", answer.trim())
    };
    filled.map(paragraph).collect::<Vec<_>>().join("\n")
}

/// Changes a note, unless something else changed it meanwhile.
fn change(path: &Path, change: impl FnOnce(&str) -> String) -> io::Result<()> {
    let before = fs::read_to_string(path)?;
    let after = change(&before);
    if after == before {
        return Ok(());
    }
    let temp = path.with_file_name(format!(".folha-{}.tmp", std::process::id()));
    fs::write(&temp, after)?;
    fs::set_permissions(&temp, fs::metadata(path)?.permissions())?;
    if fs::read_to_string(path)? != before {
        fs::remove_file(temp)?;
        return Err(io::Error::other(tr("the note changed while I was saving; try again")));
    }
    fs::rename(temp, path)
}

fn new_note(folder: &Path, source: &Source) -> io::Result<PathBuf> {
    let Source { title, author, address } = source;
    let link = address.map_or(String::new(), |address| format!("link: {}\n", Value::from(address)));
    let name: String = title.chars().map(|c| if "/\\:*?\"<>|#^[]".contains(c) || c.is_control() { ' ' } else { c }).collect();
    let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
    // File systems stop at 255 bytes.
    let name: String = name.trim_start_matches('.').chars().take(80).collect();
    let path = folder.join(format!("{}.md", name.trim_end()));
    // JSON's strings are YAML's too.
    let text = format!("---\nauthor: {}\n{link}created: {}\n---\n\n# {title}\n", Value::from(*author), today());
    // Never over a note that is there under a name we didn't recognize.
    io::Write::write_all(&mut fs::File::create_new(&path)?, text.as_bytes())?;
    Ok(path)
}

/// What is being read. Articles have an address.
pub struct Source<'a> {
    pub title: &'a str,
    pub author: &'a str,
    pub address: Option<&'a str>,
}

/// Writes a chapter's summary and the new highlights. `before` is the block an earlier version of the summary left.
/// Gives back the block written and the name of the note.
pub fn save(
    folder: &Path,
    source: &Source,
    summary: Option<(&Summary, &str)>,
    highlights: &[Highlight],
) -> io::Result<(String, String)> {
    let name = |path: &Path| path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
    let path = match note(folder, source.title) {
        Some(path) => path,
        None => new_note(folder, source)?,
    };
    let mut block = String::new();
    change(&path, |text| {
        let mut text = text.to_owned();
        if let Some((summary, before)) = summary {
            block = paragraphs(summary);
            if !block.is_empty() {
                let date = before.lines().next().and_then(|line| line.strip_prefix("### ")?.get(..10)).map_or_else(today, Into::into);
                block = format!("### {date} · {}\n\n{block}", summary.section);
                text = if !before.is_empty() && text.contains(before) { text.replacen(before, &block, 1) } else { add(&text, "Summary", "Log de leitura", &block) };
            }
        }
        if !highlights.is_empty() {
            text = add(&text, "Highlights", "Citações", &markdown::export(highlights));
        }
        text
    })?;
    Ok((block, name(&path)))
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOTE: &str = "---\ntype: leitura\n---\n# Livro\n\n## Progresso\nmeu texto\n\n## Log de leitura\nRegistros.\n```\n## não é título\n```\n\n## Citações / trechos marcantes\n";

    fn summary(idea: &str) -> Summary {
        let answers = [("", idea), ("Why?", ""), ("Idea", "n8n")].map(|(question, answer)| (question.into(), answer.into()));
        Summary { chapter: 3, section: "4 Módulos".into(), answers: answers.into(), ..Summary::default() }
    }

    fn highlight(text: &str) -> Highlight {
        Highlight { percent: 10.0, text: text.into(), ..Highlight::default() }
    }

    fn place(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("folha-notes-{name}-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        folder
    }

    /// Every line there before must still be there, in the same order.
    fn keeps(before: &str, after: &str) -> bool {
        let mut after = after.lines();
        before.lines().filter(|line| !line.is_empty()).all(|line| after.any(|other| other == line))
    }

    #[test]
    fn adds_to_the_book_note_and_updates_its_own_block() {
        let folder = place("book");
        fs::write(folder.join("Meu Livro Longo.md"), NOTE).unwrap();
        let book = Source { title: "Meu Livro Longo: a edição, 2nd", author: "Ana", address: None };
        let (block, name) = save(&folder, &book, Some((&summary("profundo"), "")), &[highlight("uma frase")]).unwrap();
        let text = fs::read_to_string(folder.join("Meu Livro Longo.md")).unwrap();
        assert_eq!(name, "Meu Livro Longo");
        assert!(keeps(NOTE, &text), "{text}");
        assert!(text.contains("```\n\n### 2") && text.contains("Módulos\n\nprofundo\n\n**Idea:** n8n\n\n## Citações"), "{text}");
        assert!(text.ends_with("## Citações / trechos marcantes\n\n> uma frase\n>\n> — 10%\n"), "{text}");

        save(&folder, &book, Some((&summary("raso"), &block)), &[]).unwrap();
        let text = fs::read_to_string(folder.join("Meu Livro Longo.md")).unwrap();
        assert!(keeps(NOTE, &text) && text.contains("raso") && !text.contains("profundo"));
        assert_eq!(text.matches("### ").count(), 1);
        assert_eq!(fs::read_dir(&folder).unwrap().count(), 1);
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn makes_a_note_for_a_book_without_one() {
        let folder = place("new");
        let book = Source { title: "Livro: novo?", author: "Ana \"Bia\"", address: Some("https://a.com/x") };
        save(&folder, &book, Some((&summary("ideia"), "")), &[]).unwrap();
        let text = fs::read_to_string(folder.join("Livro novo.md")).unwrap();
        assert!(text.starts_with("---\nauthor: \"Ana \\\"Bia\\\"\"\nlink: \"https://a.com/x\"\ncreated: 2") && text.contains("\n---\n\n# Livro: novo?\n\n## Summary\n\n### 2"), "{text}");

        // The same section, though its name was written in another language.
        fs::write(folder.join("Livro novo.md"), "# Livro\n\n## Destaques\n\n> a\n").unwrap();
        save(&folder, &book, None, &[highlight("b")]).unwrap();
        let text = fs::read_to_string(folder.join("Livro novo.md")).unwrap();
        assert!(text.starts_with("# Livro\n\n## Destaques\n\n> a\n\n> b\n") && !text.contains("Highlights"), "{text}");
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn matches_titles() {
        assert!(same_title("Computer Systems: A Programmer's Perspective", "Computer Systems - A Programmer's Perspective"));
        assert!(same_title("Designing Data-Intensive Applications, 2nd Edition", "Designing Data-Intensive Applications"));
        assert!(!same_title("Redes do Brasil", "Redes"));
        assert!(!same_title("AI Engineering", "A Philosophy of Software Design"));
    }
}
