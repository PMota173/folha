use std::{fs, path::{Path, PathBuf}};

use gtk4::glib;

use crate::{lang::tr, epub::Epub, state::State};

/// Deep enough for any shelf, and it stops links that point back up.
const MAX_DEPTH: usize = 6;

#[derive(Clone, PartialEq)]
pub struct Entry {
    pub path: PathBuf,
    /// What its position and highlights are saved under.
    pub key: String,
    /// Folder inside ~/Books; empty for books at the top.
    pub shelf: String,
    pub title: String,
    pub author: String,
    /// Missing if the book was never opened.
    pub percent: Option<f64>,
    pub at: u64,
    /// Bytes of text, to tell long books from short ones.
    pub size: u64,
    /// Why the book can't be read, if it can't.
    pub error: Option<String>,
}

pub fn folder() -> PathBuf {
    glib::home_dir().join("Books")
}

fn find(dir: &Path, depth: usize, books: &mut Vec<PathBuf>) {
    for path in fs::read_dir(dir).into_iter().flatten().filter_map(|entry| Some(entry.ok()?.path())) {
        if path.file_name().is_some_and(|name| name.to_string_lossy().starts_with('.')) {
            continue;
        }
        if path.is_dir() {
            if depth < MAX_DEPTH {
                find(&path, depth + 1, books);
            }
        } else if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("epub")) {
            books.push(path);
        }
    }
}

fn entry(root: &Path, path: PathBuf, state: &State) -> Entry {
    let shelf = path
        .parent()
        .and_then(|dir| dir.strip_prefix(root).ok())
        .map_or_else(|| tr("outside ~/Books").into(), |dir| dir.to_string_lossy().into_owned());
    match Epub::open(&path) {
        Ok(book) => {
            let position = state.position(&book.key);
            let Epub { key, title, author, sizes, .. } = book;
            Entry { path, key, shelf, title, author, percent: position.percent, at: position.at, size: sizes.iter().sum(), error: None }
        }
        Err(e) => {
            let title = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
            Entry { path, key: String::new(), shelf, title, author: String::new(), percent: None, at: 0, size: 0, error: Some(e) }
        }
    }
}

/// Every book in the folder, by shelf and title, plus those opened from elsewhere.
// shortcut: opens every file on each scan, cache by modification time if a big library gets slow.
pub fn scan(root: &Path, state: &State) -> Vec<Entry> {
    let mut paths = vec![];
    find(root, 0, &mut paths);
    paths.extend(state.paths().into_iter().filter(|p| !p.starts_with(root) && p.exists()));
    let mut entries: Vec<_> = paths.into_iter().map(|path| entry(root, path, state)).collect();
    entries.sort_by_cached_key(|e| (e.shelf.to_lowercase(), e.title.to_lowercase(), e.path.clone()));
    entries
}

/// Books for the home screen: the last ones read, then those never opened.
pub fn recent(entries: &[Entry]) -> Vec<Entry> {
    let mut books: Vec<_> = entries.iter().filter(|e| e.error.is_none()).cloned().collect();
    books.sort_by_key(|e| (e.percent.is_none(), std::cmp::Reverse(e.at)));
    books
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{epub::tests::{CONTAINER, OPF, write_book}, state};

    #[test]
    fn finds_shelves_progress_and_broken_books() {
        let root = std::env::temp_dir().join(format!("folha-books-{}", std::process::id()));
        fs::create_dir_all(root.join("redes/tcp")).unwrap();
        fs::create_dir_all(root.join(".lixo")).unwrap();
        let book = write_book("library", &[CONTAINER, OPF, ("OPS/cap um.xhtml", "<p/>")]);
        fs::copy(&book, root.join("redes/tcp/a.EPUB")).unwrap();
        fs::copy(&book, root.join(".lixo/b.epub")).unwrap();
        fs::write(root.join("ruim.epub"), "x").unwrap();
        fs::write(root.join("nota.txt"), "x").unwrap();
        let file = root.join("state.json");
        state::save(&file, &book, "x1|Livro", 0, 5, 30.0).unwrap();

        let entries = scan(&root, &state::load(&file).unwrap());
        let seen: Vec<_> = entries.iter().map(|e| (e.shelf.as_str(), e.title.as_str())).collect();
        assert_eq!(seen, [("", "ruim.epub"), ("outside ~/Books", "Livro"), ("redes/tcp", "Livro")]);
        assert!(entries[0].error.is_some());
        assert_eq!(entries[2].percent, Some(30.0));
        assert_eq!(recent(&entries).len(), 2);
        fs::remove_dir_all(root).unwrap();
        fs::remove_file(book).unwrap();
    }

    #[test]
    fn recent_puts_the_last_read_first_and_new_books_last() {
        let book = |title: &str, percent, at| Entry {
            path: PathBuf::new(), key: String::new(), shelf: String::new(), title: title.into(), author: String::new(),
            percent, at, size: 0, error: None,
        };
        let books = [book("novo", None, 0), book("antigo", Some(1.0), 10), book("atual", Some(5.0), 20)];
        let titles: Vec<_> = recent(&books).into_iter().map(|e| e.title).collect();
        assert_eq!(titles, ["atual", "antigo", "novo"]);
    }
}
