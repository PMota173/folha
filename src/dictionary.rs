//! Dictionaries from English, downloaded one by one. `tools/dictionary.py` builds them.

use std::{fs, io::{self, Cursor, Read}, path::PathBuf, sync::{Arc, LazyLock, Mutex}};

use gtk4::{gio, glib};

use crate::{lang::tr, settings};

/// Each release has its own address: an old folha keeps finding the files it knows.
const RELEASE: &str = "https://github.com/PMota173/folha/releases/download/dictionaries-1";

pub struct Dictionary {
    /// The language of the meanings, as in the settings.
    pub code: &'static str,
    pub bytes: u64,
    pub words: usize,
    sum: &'static str,
}

pub static ALL: LazyLock<Vec<Dictionary>> = LazyLock::new(|| {
    let row = |line: &'static str| {
        let mut fields = line.split('\t');
        let mut next = || fields.next().expect("four fields");
        Dictionary { code: next(), bytes: next().parse().expect("bytes"), words: next().parse().expect("words"), sum: next() }
    };
    include_str!("../data/dictionary/list.tsv").lines().map(row).collect()
});

/// The last one read, and its text.
static READ: Mutex<Option<(&str, Arc<String>)>> = Mutex::new(None);

impl Dictionary {
    fn file(&self) -> PathBuf {
        glib::user_data_dir().join(format!("folha/dictionaries/en-{}.zip", self.code))
    }

    // shortcut: any version of the file will do, compare the sum once there is a second release.
    pub fn is_here(&self) -> bool {
        self.file().exists()
    }

    /// How much of it has been downloaded, from 0 to 100.
    pub fn progress(&self) -> u64 {
        fs::metadata(self.file().with_extension("part")).map_or(0, |part| part.len() * 100 / self.bytes).min(100)
    }

    pub async fn download(&self) -> Result<(), String> {
        let failed = |e: io::Error| t!("I couldn't save it: {}", e);
        let (file, part) = (self.file(), self.file().with_extension("part"));
        fs::create_dir_all(file.parent().expect("it has a folder")).map_err(failed)?;
        // What comes is checked against the list, wherever it comes from.
        let from = std::env::var("FOLHA_DICTIONARIES").unwrap_or(RELEASE.into());
        let address = format!("{from}/en-{}.zip", self.code);
        let limit = self.bytes.to_string();
        let curl = ["curl", "-q", "--silent", "--fail", "--location", "--proto", "=http,https", "--connect-timeout", "15", "--speed-limit", "1",
            "--speed-time", "30", "--max-filesize", &limit, "--url", &address, "--output"].map(AsRef::as_ref);
        let command: Vec<_> = curl.into_iter().chain([part.as_os_str()]).collect();
        let ran = async { gio::Subprocess::newv(&command, gio::SubprocessFlags::NONE)?.wait_check_future().await }.await;
        let whole = ran.is_ok() && fs::read(&part).is_ok_and(|data| self.is_whole(&data));
        if !whole {
            fs::remove_file(&part).ok();
            return Err(match ran {
                Ok(()) => tr("the dictionary came broken, try again").into(),
                Err(_) => tr("I couldn't download it").into(),
            });
        }
        fs::rename(part, file).map_err(failed)
    }

    fn is_whole(&self, data: &[u8]) -> bool {
        glib::compute_checksum_for_data(glib::ChecksumType::Sha256, data).is_some_and(|sum| sum == self.sum)
    }

    pub fn remove(&self) -> io::Result<()> {
        fs::remove_file(self.file())
    }

    fn read(&self) -> Option<Arc<String>> {
        let mut last = READ.lock().ok()?;
        if let Some((_, text)) = last.as_ref().filter(|(code, _)| *code == self.code) {
            return Some(text.clone());
        }
        let mut text = String::new();
        let mut archive = zip::ZipArchive::new(Cursor::new(fs::read(self.file()).ok()?)).ok()?;
        archive.by_index(0).ok()?.read_to_string(&mut text).ok()?;
        let text = Arc::new(text);
        *last = Some((self.code, text.clone()));
        Some(text)
    }
}

/// The one in the language the reader wants translations in or, without it, any that is here.
pub fn chosen() -> Option<&'static Dictionary> {
    let wanted = settings::translation();
    ALL.iter().filter(|dictionary| dictionary.is_here()).max_by_key(|dictionary| dictionary.code == wanted)
}

/// The name of the language the reader wants translations in, if there is no dictionary for it. English needs none.
pub fn missing() -> Option<&'static str> {
    let wanted = settings::translation();
    (wanted != "en" && ALL.iter().all(|dictionary| dictionary.code != wanted)).then(|| settings::language_name(wanted))
}

/// The text of the chosen dictionary, read out of the way of the interface.
pub async fn open() -> Option<Arc<String>> {
    gio::spawn_blocking(|| chosen()?.read()).await.ok()?
}

const ENDINGS: [(&str, &[&str]); 10] = [
    ("ies", &["y"]),
    ("es", &["", "e"]),
    ("s", &[""]),
    ("ied", &["y"]),
    ("ed", &["", "e"]),
    ("ing", &["", "e"]),
    ("ier", &["y"]),
    ("er", &["", "e"]),
    ("est", &["", "e"]),
    ("ly", &[""]),
];

/// The line of a word: its name and what follows. They are in order.
fn line<'a>(text: &'a str, word: &str) -> Option<(&'a str, &'a str)> {
    let bytes = text.as_bytes();
    let (mut low, mut high) = (0, text.len());
    while low < high {
        let middle = low + (high - low) / 2;
        let start = bytes[low..middle].iter().rposition(|byte| *byte == b'\n').map_or(low, |i| low + i + 1);
        let end = bytes[middle..high].iter().position(|byte| *byte == b'\n').map_or(high, |i| middle + i);
        let (name, rest) = text[start..end].split_once('\t')?;
        match name.cmp(word) {
            std::cmp::Ordering::Less => low = end + 1,
            std::cmp::Ordering::Greater => high = start,
            std::cmp::Ordering::Equal => return Some((name, rest)),
        }
    }
    None
}

/// The word as the dictionary has it and its meanings, then the word it is a form of: "left" is also from "leave".
pub fn find<'a>(text: &'a str, word: &str) -> Vec<(&'a str, Vec<&'a str>)> {
    let word = word.to_lowercase().replace('’', "'");
    let word = word.trim_end_matches("'s").trim_matches(['\'', '-']);
    let own = |name: &'a str, rest: &'a str| (name, rest.split(" | ").filter(|meaning| !meaning.starts_with('=')).collect::<Vec<_>>());
    let get = |word: &str| {
        let (name, rest) = line(text, word)?;
        let bases = rest.split(" | ").filter_map(|meaning| line(text, meaning.strip_prefix('=')?));
        Some(std::iter::once((name, rest)).chain(bases).map(|(name, rest)| own(name, rest)).filter(|(_, meanings)| !meanings.is_empty()).collect())
    };
    let without_ending = || {
        ENDINGS.iter().find_map(|(ending, replacements)| {
            let stem = word.strip_suffix(ending).filter(|stem| stem.len() > 1)?;
            let doubled = || {
                let mut letters = stem.chars().rev();
                let last = letters.next()?;
                (letters.next() == Some(last)).then(|| get(&stem[..stem.len() - last.len_utf8()]))?
            };
            replacements.iter().find_map(|end| get(&format!("{stem}{end}"))).or_else(doubled)
        })
    };
    get(word).or_else(without_ending).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_words_and_their_forms() {
        let text = "drop\tcair | (s.) gota\nleave\tsair | deixar\nleft\t(adj.) esquerdo | =leave\nmodule\tmódulo\nshallow\traso\ntrade-off\tdilema\nunderstand\tentender\nunderstood\t=understand\n";
        let names = |word: &str| find(text, word).into_iter().map(|(name, _)| name).collect::<Vec<_>>();
        for name in ["drop", "leave", "module", "shallow", "trade-off", "understand"] {
            assert_eq!(names(name), [name]);
        }
        assert_eq!(names("Shallow"), ["shallow"]);
        assert_eq!(names("trade-offs"), ["trade-off"]);
        assert_eq!(names("understood"), ["understand"]);
        assert_eq!(names("module’s"), ["module"]);
        assert_eq!(names("dropping"), ["drop"]);
        assert_eq!(find(text, "left"), [("left", vec!["(adj.) esquerdo"]), ("leave", vec!["sair", "deixar"])]);
        for none in ["xyzzyq", "ção", "", "a", "zzz"] {
            assert!(names(none).is_empty() && find("", none).is_empty(), "{none}");
        }
    }

    #[test]
    fn takes_only_the_file_on_the_list() {
        assert_eq!(ALL.len(), 5);
        assert!(ALL.iter().all(|dictionary| dictionary.sum.len() == 64 && dictionary.bytes < 5_000_000 && !dictionary.is_whole(b"another")));
        let abc = Dictionary { code: "xx", bytes: 3, words: 0, sum: "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad" };
        assert!(abc.is_whole(b"abc"));
    }
}
