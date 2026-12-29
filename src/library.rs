use std::{ffi::OsString, fs, hash::{BuildHasher, RandomState}, os::unix::ffi::OsStringExt, path::{Path, PathBuf}, sync::atomic::{AtomicUsize, Ordering}, time::SystemTime};

use gtk4::{gio, glib, prelude::*};

use crate::{article, lang::{self, tr}, epub::Epub, state::{self, State}};

/// Deep enough for any shelf, and it stops links that point back up.
const MAX_DEPTH: usize = 6;

#[derive(Clone, PartialEq)]
pub struct Entry {
    pub path: PathBuf,
    /// What its position and highlights are saved under.
    pub key: String,
    /// Folder inside the books folder; empty for books at the top.
    pub shelf: String,
    pub title: String,
    pub author: String,
    /// Missing if the book was never opened.
    pub percent: Option<f64>,
    pub at: u64,
    /// When the file got here, as far as the disk knows.
    pub added: SystemTime,
    /// Bytes of text, to tell long books from short ones.
    pub size: u64,
    /// Why the book can't be read, if it can't.
    pub error: Option<String>,
}

/// The reader's choice, or ~/Books. A choice made without Flatpak may be out of its reach.
pub fn folder() -> PathBuf {
    let state = state::load(&state::file()).unwrap_or_default();
    let chosen = state.name("books").map(PathBuf::from).filter(|folder| !state::vanishes(folder));
    chosen.unwrap_or_else(|| glib::home_dir().join("Books"))
}

/// Whether the reader's folder is out of reach: renamed, or on a disk that isn't connected.
pub fn is_missing() -> bool {
    let folder = folder();
    folder != glib::home_dir().join("Books") && !folder.is_dir()
}

/// GIO writes as \xNN what isn't plain ASCII, and the zero at the end.
fn unescape(text: &str) -> PathBuf {
    let mut parts = text.split("\\x");
    let mut bytes = parts.next().unwrap_or_default().as_bytes().to_vec();
    for part in parts {
        let code = part.get(..2).and_then(|code| u8::from_str_radix(code, 16).ok());
        bytes.extend(code);
        bytes.extend(part.as_bytes().iter().skip(if code.is_some() { 2 } else { 0 }));
    }
    bytes.retain(|byte| *byte != 0);
    PathBuf::from(OsString::from_vec(bytes))
}

/// A path as people write it, with ~ for the home.
pub fn tilde(path: &Path) -> String {
    // Flatpak lends the folders chosen in its dialog under another address, that knows the real one.
    let lent = path.starts_with("/run/user") || path.starts_with("/run/flatpak");
    let real = || {
        let name = "xattr::document-portal.host-path";
        let info = gio::File::for_path(path).query_info(name, gio::FileQueryInfoFlags::NONE, gio::Cancellable::NONE).ok()?;
        Some(unescape(&info.attribute_string(name)?))
    };
    let real = lent.then(real).flatten();
    // Out of reach, it doesn't tell: the name says more than an address that isn't the reader's.
    let name = || path.file_name().filter(|_| lent && state::in_flatpak()).map(Path::new);
    let path = real.as_deref().or_else(name).unwrap_or(path);
    match path.strip_prefix(glib::home_dir()) {
        Ok(rest) if rest.as_os_str().is_empty() => "~".into(),
        Ok(rest) => format!("~/{}", rest.display()),
        Err(_) => path.display().to_string(),
    }
}

/// Where a book stays until it is whole. Each one has its own: two can arrive at once.
fn unfinished(root: &Path) -> PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    root.join(format!(".folha-{}-{}.tmp", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)))
}

/// A classic in the public domain for who has no books, in the app's language: its number in Project Gutenberg and its title.
pub fn free_book() -> (u32, &'static str) {
    lang::pick([(205, "Walden"), (55752, "Dom Casmurro"), (2000, "Don Quijote")])
}

/// Downloads that book into the folder. Says its title and where it is.
pub async fn download_free_book() -> Result<(String, PathBuf), String> {
    let root = folder();
    let half = unfinished(&root);
    fs::create_dir_all(&root).map_err(|e| t!("I couldn't save it: {}", e))?;
    let address = format!("https://www.gutenberg.org/ebooks/{}.epub3.images", free_book().0);
    let curl = ["curl", "-q", "--silent", "--fail", "--location", "--proto", "=https", "--connect-timeout", "15", "--speed-limit", "1",
        "--speed-time", "30", "--max-filesize", "20000000", "--url", &address, "--output"].map(AsRef::as_ref);
    let command: Vec<_> = curl.into_iter().chain([half.as_os_str()]).collect();
    let ran = async { gio::Subprocess::newv(&command, gio::SubprocessFlags::NONE)?.wait_check_future().await }.await;
    let place = || {
        ran.ok()?;
        let book = Epub::open(&half).ok()?;
        let path = article::place(&root, &book.title, &book.key);
        fs::rename(&half, &path).ok()?;
        Some((book.title, path))
    };
    place().ok_or_else(|| {
        fs::remove_file(&half).ok();
        tr("I couldn't download it").into()
    })
}

/// Copies a book into the folder, unless it is there already. Says its title and whether it is new.
pub fn add(root: &Path, file: &Path, known: &[Entry]) -> Result<(String, PathBuf, bool), String> {
    let book = Epub::open(file)?;
    let there = known.iter().find(|entry| entry.key == book.key && entry.path.starts_with(root)).map(|entry| entry.path.clone());
    if let Some(path) = there.or_else(|| file.starts_with(root).then(|| file.to_owned())) {
        return Ok((book.title, path, false));
    }
    let path = article::place(root, &file.file_stem().unwrap_or_default().to_string_lossy(), &book.key);
    if path.exists() {
        return Ok((book.title, path, false));
    }
    // Under another name until it is whole: the folder may be read meanwhile.
    let half = unfinished(root);
    let copied = fs::create_dir_all(root).and_then(|()| fs::copy(file, &half)).and_then(|_| fs::rename(&half, &path));
    if let Err(e) = copied {
        fs::remove_file(half).ok();
        return Err(t!("I couldn't copy it: {}", e));
    }
    Ok((book.title, path, true))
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
        .map_or_else(|| tr("in other folders").into(), |dir| dir.to_string_lossy().into_owned());
    // Not every disk keeps when a file was created.
    let added = fs::metadata(&path).and_then(|file| file.created().or_else(|_| file.modified())).unwrap_or(SystemTime::UNIX_EPOCH);
    match Epub::open(&path) {
        Ok(book) => {
            let position = state.position(&book.key);
            let Epub { key, title, author, sizes, .. } = book;
            Entry { path, key, shelf, title, author, percent: position.percent, at: position.at, added, size: sizes.iter().sum(), error: None }
        }
        Err(e) => {
            let title = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
            Entry { path, key: String::new(), shelf, title, author: String::new(), percent: None, at: 0, added, size: 0, error: Some(e) }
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

/// The orders of the library.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Order {
    /// By shelf too, as `scan` leaves them. The others mix the shelves.
    Title,
    Added,
    Read,
    Shuffled,
}

impl Order {
    const ALL: [Order; 4] = [Order::Title, Order::Added, Order::Read, Order::Shuffled];

    /// The one some steps away, going around.
    pub fn moved(self, step: isize) -> Self {
        Self::ALL[(self as isize + step).rem_euclid(Self::ALL.len() as isize) as usize]
    }

    pub fn name(self) -> &'static str {
        match self {
            Order::Title => tr("by title"),
            Order::Added => tr("recently added"),
            Order::Read => tr("recently read"),
            Order::Shuffled => tr("shuffled"),
        }
    }
}

/// What `scan` found in another order. The same `chance` always shuffles the same way.
pub fn ordered(entries: &[Entry], order: Order, chance: &RandomState) -> Vec<Entry> {
    let mut books = entries.to_vec();
    match order {
        Order::Title => {}
        Order::Added => books.sort_by_key(|e| std::cmp::Reverse(e.added)),
        Order::Read => books.sort_by_key(|e| (e.percent.is_none(), std::cmp::Reverse(e.at))),
        // Nobody wants to rediscover a file that doesn't open.
        Order::Shuffled => books.sort_by_cached_key(|e| (e.error.is_some(), chance.hash_one(&e.path))),
    }
    books
}

/// Text to search in, or for: without accents or capitals, and with the apostrophe that keyboards type.
pub fn plain(text: &str) -> String {
    let apart = glib::normalize(text, glib::NormalizeMode::Default);
    apart.chars().filter(|c| !('\u{300}'..='\u{36f}').contains(c)).flat_map(char::to_lowercase).map(|c| match c { '’' => '\'', 'ς' => 'σ', c => c }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{epub::tests::{CONTAINER, OPF, write_book}, state};

    #[test]
    fn reads_the_names_flatpak_gives() {
        assert_eq!(unescape(r"/home/ana/Livros & Fic\xc3\xa7\xc3\xa3o\x00"), Path::new("/home/ana/Livros & Ficção"));
        assert_eq!(unescape(r"/a\x5cx41/b\x"), Path::new(r"/a\x41/b"));
    }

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
        assert_eq!(seen, [("", "ruim.epub"), ("in other folders", "Livro"), ("redes/tcp", "Livro")]);
        assert!(entries[0].error.is_some());
        assert_eq!(entries[2].percent, Some(30.0));
        assert_eq!(recent(&entries).len(), 2);
        assert!(entries.iter().all(|e| e.added > SystemTime::UNIX_EPOCH));
        assert!(ordered(&entries, Order::Shuffled, &RandomState::new())[2].error.is_some());

        let shelf = root.join("novos");
        let (title, path, new) = add(&shelf, &book, &entries).unwrap();
        assert_eq!((title.as_str(), new, path.parent()), ("Livro", true, Some(shelf.as_path())));
        assert!(!add(&shelf, &book, &[]).unwrap().2 && !add(&root, &book, &entries).unwrap().2);
        assert!(add(&shelf, &root.join("ruim.epub"), &[]).is_err());
        assert_eq!(fs::read_dir(&shelf).unwrap().count(), 1);
        fs::remove_dir_all(root).unwrap();
        fs::remove_file(book).unwrap();
    }

    fn book(title: &str, percent: Option<f64>, at: u64, added: u64) -> Entry {
        Entry {
            path: title.into(), key: String::new(), shelf: String::new(), title: title.into(), author: String::new(),
            percent, at, added: SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(added), size: 0, error: None,
        }
    }

    fn titles(books: Vec<Entry>) -> Vec<String> {
        books.into_iter().map(|e| e.title).collect()
    }

    #[test]
    fn puts_the_last_read_or_the_last_added_first() {
        let books = [book("novo", None, 0, 2), book("antigo", Some(1.0), 10, 3), book("atual", Some(5.0), 20, 1)];
        let by = |order| titles(ordered(&books, order, &RandomState::new()));
        assert_eq!(titles(recent(&books)), ["atual", "antigo", "novo"]);
        assert_eq!(by(Order::Read), ["atual", "antigo", "novo"]);
        assert_eq!(by(Order::Added), ["antigo", "novo", "atual"]);
        assert_eq!(by(Order::Title), ["novo", "antigo", "atual"]);
    }

    #[test]
    fn a_shuffle_lasts_until_the_next_one() {
        let mut books: Vec<_> = (0..50).map(|i| book(&i.to_string(), None, 0, 0)).collect();
        let shuffled = |books: &[Entry], chance: &RandomState| titles(ordered(books, Order::Shuffled, chance));
        let chance = RandomState::new();
        let before = shuffled(&books, &chance);
        assert_ne!(before, shuffled(&books, &RandomState::new()));
        books[7].percent = Some(3.0);
        assert_eq!(before, shuffled(&books, &chance));
    }

    #[test]
    fn the_orders_go_around_both_ways() {
        assert_eq!([1, 2, 3, 4].map(|step| Order::Title.moved(step)), [Order::Added, Order::Read, Order::Shuffled, Order::Title]);
        assert_eq!(Order::Title.moved(-1), Order::Shuffled);
    }

    #[test]
    fn copies_books_that_arrive_together() {
        let root = std::env::temp_dir().join(format!("folha-together-{}", std::process::id()));
        let from = root.join("from");
        fs::create_dir_all(&from).unwrap();
        let books: Vec<_> = (0..8).map(|n| {
            let text = format!("<p>{}</p>", n.to_string().repeat(500_000 * (n + 1)));
            let file = from.join(format!("{n}.epub"));
            fs::rename(write_book(&format!("together-{n}"), &[CONTAINER, OPF, ("OPS/cap um.xhtml", &text)]), &file).unwrap();
            file
        }).collect();
        let to = root.join("to");
        std::thread::scope(|all| for book in &books {
            let to = &to;
            all.spawn(move || {
                let (_, path, new) = add(to, book, &[]).unwrap();
                assert!(new && fs::read(path).unwrap() == fs::read(book).unwrap());
            });
        });
        assert_eq!(fs::read_dir(&to).unwrap().count(), 8);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn searches_without_accents() {
        assert_eq!(plain("Le Vrai RÉGIME d’Ação"), "le vrai regime d'acao");
        assert_eq!(plain("Кий"), plain("КИЙ"));
        assert_eq!(plain("Όμηρος"), plain("ΟΜΗΡΟΣ"));
    }
}
