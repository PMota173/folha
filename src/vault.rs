//! Reading notes in the Obsidian vault. Notes only get new text: what is there stays as it was written.

use std::{fs, io, path::{Path, PathBuf}};

use gtk4::glib;
use serde_json::Value;

use crate::{lang::tr, markdown, state::{Highlight, Summary}};

/// Folder with a note for each book, and the reading list.
const FOLDER: &str = "Leituras";
const LIST: &str = "Trilha.md";

/// The readings folder of the vault that is open, or was last.
pub fn folder() -> Option<PathBuf> {
    let known = fs::read_to_string(glib::user_config_dir().join("obsidian/obsidian.json")).ok()?;
    let known: Value = serde_json::from_str(&known).ok()?;
    let vaults = known["vaults"].as_object()?.values();
    let mut folders: Vec<_> = vaults
        .filter_map(|vault| {
            let folder = Path::new(vault["path"].as_str()?).join(FOLDER);
            let open = vault["open"].as_bool().unwrap_or(false);
            folder.is_dir().then_some((open, vault["ts"].as_u64(), folder))
        })
        .collect();
    folders.sort();
    folders.pop().map(|(.., folder)| folder)
}

fn plain(text: &str) -> String {
    text.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

/// Whether a note's name is the book's title. Books often add a subtitle or an edition.
pub fn same_title(book: &str, note: &str) -> bool {
    let (book, note) = (plain(book), plain(note));
    !note.is_empty() && (book == note || (note.chars().count() >= 10 && book.starts_with(&note)))
}

pub fn same_address(one: &str, other: &str) -> bool {
    let bare = |url: &str| {
        let url = url.split('#').next().unwrap_or_default();
        let url = url.trim_start_matches("https://").trim_start_matches("http://").trim_start_matches("www.");
        url.trim_end_matches('/').to_owned()
    };
    bare(one) == bare(other)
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

/// Adds a block at the end of a section, making the section if there is none.
fn add(text: &str, name: &str, block: &str) -> String {
    let lines: Vec<_> = text.lines().collect();
    let Some(range) = section(&lines, name) else {
        return format!("{}\n\n## {name}\n\n{}\n", text.trim_end(), block.trim_end());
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

fn sentences(summary: &Summary, indent: &str) -> String {
    let parts = [("Ideia", &summary.idea), ("Trade-off", &summary.tradeoff), ("Onde já vi isso", &summary.seen)];
    let filled = parts.iter().filter(|(_, text)| !text.trim().is_empty());
    filled.map(|(name, text)| format!("{indent}- **{name}:** {}\n", text.split_whitespace().collect::<Vec<_>>().join(" "))).collect()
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

fn new_note(folder: &Path, title: &str, author: &str) -> io::Result<PathBuf> {
    let name: String = title.chars().map(|c| if "/\\:*?\"<>|#^[]".contains(c) || c.is_control() { ' ' } else { c }).collect();
    let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
    let path = folder.join(format!("{}.md", name.trim_start_matches('.')));
    let text = format!(
        "---\ntags: [leitura/tecnico]\ntype: leitura\nstatus: lendo\nautor: {}\ncreated: {}\n---\n\n# {title}\n**Índice:** [[_Livros]]\n\
         **Autor:** {author}\n\n## Log de leitura\n\n## Citações / trechos marcantes\n",
        Value::from(author), today(),
    );
    // Never over a note that is there under a name we didn't recognize.
    io::Write::write_all(&mut fs::File::create_new(&path)?, text.as_bytes())?;
    Ok(path)
}

/// What is being read. Articles have an address and live in the reading list; books have notes of their own.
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
    let list = folder.join(LIST);
    let name = |path: &Path| path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
    if let Some(address) = source.address.filter(|_| list.is_file()) {
        let mut block = String::new();
        change(&list, |text| {
            let (after, added) = read_article(text, source.title, address, summary, highlights);
            block = added;
            after
        })?;
        return Ok((block, name(&list)));
    }
    let path = match note(folder, source.title) {
        Some(path) => path,
        None => new_note(folder, source.title, source.author)?,
    };
    let mut block = String::new();
    change(&path, |text| {
        let mut text = text.to_owned();
        if let Some((summary, before)) = summary {
            block = sentences(summary, "");
            if !block.is_empty() {
                let date = before.lines().next().and_then(|line| line.strip_prefix("### ")?.get(..10)).map_or_else(today, Into::into);
                block = format!("### {date} · {}\n{block}", summary.section);
                text = if !before.is_empty() && text.contains(before) { text.replacen(before, &block, 1) } else { add(&text, "Log de leitura", &block) };
            }
        }
        if !highlights.is_empty() {
            text = add(&text, if text.contains("\n## Citações") { "Citações" } else { "Citações / trechos marcantes" }, &markdown::export(highlights));
        }
        text
    })?;
    Ok((block, name(&path)))
}

/// Moves an article to the ones read, as the list itself asks, with the sentences below it.
fn read_article(text: &str, title: &str, address: &str, summary: Option<(&Summary, &str)>, highlights: &[Highlight]) -> (String, String) {
    let mut below = summary.map(|(summary, _)| sentences(summary, "  ")).unwrap_or_default();
    if let Some((_, before)) = summary.filter(|(_, before)| !before.is_empty() && !below.is_empty() && text.contains(before)) {
        let quotes = markdown::export(highlights).lines().map(|line| format!("  {line}").trim_end().to_owned() + "\n").collect::<String>();
        return (text.replacen(before, &format!("{below}{quotes}"), 1), below);
    }
    let block = below.clone();
    if !highlights.is_empty() {
        below += &markdown::export(highlights).lines().map(|line| format!("  {line}").trim_end().to_owned() + "\n").collect::<String>();
    }
    if below.is_empty() {
        return (text.to_owned(), block);
    }
    let mut lines: Vec<_> = text.lines().collect();
    let read = section(&lines, "Lidos");
    let place = lines.iter().position(|line| {
        line.trim_start().starts_with("- [") && links(line).any(|(name, url)| same_address(&url, address) || plain(&name) == plain(title))
    });
    if let Some(i) = place.filter(|i| read.as_ref().is_some_and(|read| read.contains(i))) {
        lines.insert(i + 1, below.trim_end());
        return (lines.join("\n") + "\n", block);
    }
    let item = match place {
        Some(i) => lines.remove(i).trim_start().replacen("- [ ]", "- [x]", 1),
        None => format!("- [x] [{}]({address})", title.replace(['[', ']'], "")),
    };
    (add(&(lines.join("\n") + "\n"), "Lidos", &format!("{item}\n{below}")), block)
}

/// Links in a line, as name and address. The address of a link to another note is empty.
fn links(line: &str) -> impl Iterator<Item = (String, String)> {
    line.match_indices('[').filter_map(move |(i, _)| {
        let rest = &line[i + 1..];
        if let Some(note) = rest.strip_prefix('[') {
            let name = note.split("]]").next()?.split('|').next()?;
            return Some((name.rsplit('/').next()?.to_owned(), String::new()));
        }
        let (name, rest) = rest.split_once("](")?;
        Some((name.to_owned(), rest.split(')').next()?.to_owned())).filter(|(name, _)| !name.contains('['))
    })
}

/// What the reading list says to read now, as in `links`.
pub fn reading_now(folder: &Path) -> Vec<(String, String)> {
    let text = fs::read_to_string(folder.join(LIST)).unwrap_or_default();
    let lines: Vec<_> = text.lines().collect();
    let now = section(&lines, "Agora").unwrap_or_default();
    lines[now].iter().filter(|line| line.trim_start().starts_with("- [ ]")).filter_map(|line| links(line).next()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOTE: &str = "---\ntype: leitura\n---\n# Livro\n\n## Progresso\nmeu texto\n\n## Log de leitura\nRegistros.\n```\n## não é título\n```\n\n## Citações / trechos marcantes\n";
    const LISTED: &str = "# Trilha\n\n## Agora\n- [ ] Livro: [[Meu Livro Longo]]\n- [ ] [HNSW](https://a.com/hnsw/) (Pinecone): rápido\n- [x] [Velho](https://a.com/v)\n\n## Fila\n- [ ] [Outro](https://b.com)\n\n## Lidos\nescreva três frases:\n\n- **Ideia:**\n\n## Onde achar mais\n- [Blog](https://c.com)\n";

    fn summary(idea: &str) -> Summary {
        Summary { chapter: 3, section: "4 Módulos".into(), idea: idea.into(), seen: "no\nn8n".into(), ..Summary::default() }
    }

    fn highlight(text: &str) -> Highlight {
        Highlight { percent: 10.0, text: text.into(), ..Highlight::default() }
    }

    fn vault(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("folha-vault-{name}-{}", std::process::id()));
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
        let folder = vault("book");
        fs::write(folder.join("Meu Livro Longo.md"), NOTE).unwrap();
        let book = Source { title: "Meu Livro Longo: a edição, 2nd", author: "Ana", address: None };
        let (block, name) = save(&folder, &book, Some((&summary("profundo"), "")), &[highlight("uma frase")]).unwrap();
        let text = fs::read_to_string(folder.join("Meu Livro Longo.md")).unwrap();
        assert_eq!(name, "Meu Livro Longo");
        assert!(keeps(NOTE, &text), "{text}");
        assert!(text.contains("```\n\n### 2") && text.contains("- **Ideia:** profundo\n- **Onde já vi isso:** no n8n\n\n## Citações"), "{text}");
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
        let folder = vault("new");
        let book = Source { title: "Livro: novo?", author: "Ana \"Bia\"", address: None };
        save(&folder, &book, Some((&summary("ideia"), "")), &[]).unwrap();
        let text = fs::read_to_string(folder.join("Livro novo.md")).unwrap();
        assert!(text.contains("autor: \"Ana \\\"Bia\\\"\"") && text.contains("- **Ideia:** ideia"));
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn moves_articles_to_the_ones_read() {
        let folder = vault("list");
        fs::write(folder.join(LIST), LISTED).unwrap();
        assert_eq!(reading_now(&folder), [("Meu Livro Longo".into(), "".into()), ("HNSW".into(), "https://a.com/hnsw/".into())]);
        let article = Source { title: "Hierarchical", author: "", address: Some("http://www.a.com/hnsw") };
        let (block, _) = save(&folder, &article, Some((&summary("camadas"), "")), &[highlight("frase")]).unwrap();
        let text = fs::read_to_string(folder.join(LIST)).unwrap();
        let item = "- [ ] [HNSW](https://a.com/hnsw/) (Pinecone): rápido\n";
        assert!(keeps(&LISTED.replace(item, ""), &text), "{text}");
        assert!(text.contains("- **Ideia:**\n\n- [x] [HNSW](https://a.com/hnsw/) (Pinecone): rápido\n  - **Ideia:** camadas\n"), "{text}");
        assert!(text.contains("  > frase\n") && !text.contains(item));
        save(&folder, &article, Some((&summary("grafos"), &block)), &[]).unwrap();
        let text = fs::read_to_string(folder.join(LIST)).unwrap();
        assert!(text.contains("  - **Ideia:** grafos\n") && !text.contains("camadas") && text.contains("  > frase\n"));

        let other = Source { title: "Fora [da] lista", author: "", address: Some("https://z.com/x") };
        save(&folder, &other, Some((&summary("x"), "")), &[]).unwrap();
        let text = fs::read_to_string(folder.join(LIST)).unwrap();
        assert!(text.contains("- [x] [Fora da lista](https://z.com/x)\n") && text.contains("## Onde achar mais\n- [Blog]"));
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn matches_titles() {
        assert!(same_title("Computer Systems: A Programmer's Perspective", "Computer Systems - A Programmer's Perspective"));
        assert!(same_title("Designing Data-Intensive Applications, 2nd Edition", "Designing Data-Intensive Applications"));
        assert!(!same_title("Trilhas do Brasil", "Trilha"));
        assert!(!same_title("AI Engineering", "A Philosophy of Software Design"));
    }
}
