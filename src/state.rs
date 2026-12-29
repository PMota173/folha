use std::{fs, io, os::unix::fs::MetadataExt, path::{Path, PathBuf}, time::{SystemTime, UNIX_EPOCH}};

use gtk4::glib;
use serde_json::{Value, json};

pub fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

pub fn in_flatpak() -> bool {
    Path::new("/.flatpak-info").exists()
}

/// Whether what is saved there would vanish with the window. Flatpak puts an empty folder in memory in place of the
/// ones it doesn't lend, and writing to it seems to work.
pub fn vanishes(path: &Path) -> bool {
    let device = |path: &Path| fs::metadata(path).ok().map(|about| about.dev());
    in_flatpak() && (path.starts_with("/tmp") || path.ancestors().find_map(device) == device(Path::new("/")))
}

/// folha's folder in one of the home's. Flatpak moves those, but lends folha the usual ones: the reading and the
/// settings are the same with and without it.
pub fn place(usual: &str, moved: PathBuf) -> PathBuf {
    let usual = glib::home_dir().join(usual).join("folha");
    if in_flatpak() && usual.exists() { usual } else { moved.join("folha") }
}

pub fn file() -> PathBuf {
    let moved = std::env::var_os("XDG_STATE_HOME").map_or_else(|| glib::home_dir().join(".local/state"), PathBuf::from);
    place(".local/state", moved).join("state.json")
}

/// Where each book was left, by its key.
#[derive(Default)]
pub struct State(Value);

#[derive(Default)]
pub struct Position {
    pub chapter: usize,
    /// Offset into the chapter's text.
    pub offset: u64,
    /// How much was read, from 0 to 100. Missing if the book was never opened.
    pub percent: Option<f64>,
    /// When it was last read, in Unix seconds.
    pub at: u64,
}

/// A bookmark, with the words it was put on.
#[derive(Clone, Debug, PartialEq)]
pub struct Mark {
    pub chapter: usize,
    pub offset: u64,
    pub percent: f64,
    pub text: String,
}

/// A passage kept from a book.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Highlight {
    pub chapter: usize,
    pub offset: u64,
    pub len: u64,
    pub percent: f64,
    pub section: String,
    pub text: String,
    pub note: String,
    pub at: u64,
    /// Whether it is already in the book's note.
    pub sent: bool,
}

/// What the reader wrote about a chapter.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Summary {
    pub chapter: usize,
    /// The chapter's name.
    pub section: String,
    /// Each question with its answer. The free field has no question.
    pub answers: Vec<(String, String)>,
    pub at: u64,
    /// What it became in the book's note, to find it there again.
    pub block: String,
}

pub fn load(file: &Path) -> io::Result<State> {
    match fs::read(file) {
        Ok(data) => Ok(State(serde_json::from_slice(&data).unwrap_or_else(|e| {
            // Keep the damaged file: the next save would replace it.
            eprintln!("folha: {} is damaged ({e}), kept as .bad", file.display());
            let _ = fs::rename(file, file.with_extension("json.bad"));
            json!({})
        }))),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(State(json!({}))),
        Err(e) => Err(e),
    }
}

impl State {
    pub fn position(&self, key: &str) -> Position {
        let saved = &self.0["positions"][key];
        Position {
            chapter: saved["chapter"].as_u64().unwrap_or(0) as usize,
            offset: saved["offset"].as_u64().unwrap_or(0),
            // Positions from before the library had no percentage.
            percent: saved["percent"].as_f64().or(saved.is_object().then_some(0.0)),
            at: saved["at"].as_u64().unwrap_or(0),
        }
    }

    pub fn marks(&self, key: &str) -> Vec<Mark> {
        let marks = self.0["marks"][key].as_array();
        marks
            .into_iter()
            .flatten()
            .filter_map(|mark| {
                Some(Mark {
                    chapter: mark["chapter"].as_u64()? as usize,
                    offset: mark["offset"].as_u64()?,
                    percent: mark["percent"].as_f64()?,
                    text: mark["text"].as_str()?.to_owned(),
                })
            })
            .collect()
    }

    pub fn highlights(&self, key: &str) -> Vec<Highlight> {
        let highlights = self.0["highlights"][key].as_array();
        highlights
            .into_iter()
            .flatten()
            .filter_map(|saved| {
                let text = |field: &str| saved[field].as_str().unwrap_or_default().to_owned();
                Some(Highlight {
                    chapter: saved["chapter"].as_u64()? as usize,
                    offset: saved["offset"].as_u64()?,
                    len: saved["len"].as_u64()?,
                    percent: saved["percent"].as_f64().unwrap_or(0.0),
                    section: text("section"),
                    text: text("text"),
                    note: text("note"),
                    at: saved["at"].as_u64().unwrap_or(0),
                    sent: saved["sent"] == true,
                })
            })
            .collect()
    }

    pub fn summaries(&self, key: &str) -> Vec<Summary> {
        let summaries = self.0["summaries"][key].as_object();
        summaries
            .into_iter()
            .flatten()
            .filter_map(|(chapter, saved)| {
                let text = |field: &str| saved[field].as_str().unwrap_or_default().to_owned();
                let pair = |pair: &Value| Some((pair[0].as_str()?.to_owned(), pair[1].as_str()?.to_owned()));
                let answers = match saved["answers"].as_array() {
                    Some(answers) => answers.iter().filter_map(pair).collect(),
                    // The three questions everyone had at first, named as in the notes.
                    None => [("Ideia", "idea"), ("Trade-off", "tradeoff"), ("Onde já vi isso", "seen")]
                        .map(|(question, field)| (question.to_owned(), text(field))).into_iter().filter(|(_, answer)| !answer.is_empty()).collect(),
                };
                Some(Summary {
                    chapter: chapter.parse().ok()?,
                    section: text("section"),
                    answers,
                    at: saved["at"].as_u64().unwrap_or(0),
                    block: text("block"),
                })
            })
            .collect()
    }

    pub fn setting(&self, name: &str) -> Option<usize> {
        self.0["settings"][name].as_u64().map(|value| value as usize)
    }

    /// A setting saved by name, where the order of the options may change.
    pub fn name(&self, name: &str) -> Option<&str> {
        self.0["settings"][name].as_str()
    }

    /// All the settings, to tell whether any changed.
    pub fn settings(&self) -> &Value {
        &self.0["settings"]
    }

    /// What the reader wants to be asked in a summary.
    pub fn questions(&self) -> Vec<String> {
        self.0["settings"]["questions"].as_array().into_iter().flatten().filter_map(|question| Some(question.as_str()?.to_owned())).collect()
    }

    /// Files read before, which may live outside the library.
    pub fn paths(&self) -> Vec<PathBuf> {
        let positions = self.0["positions"].as_object();
        positions
            .into_iter()
            .flat_map(|positions| positions.values())
            .filter_map(|saved| saved["path"].as_str().map(PathBuf::from))
            .collect()
    }
}

pub fn save(file: &Path, book: &Path, key: &str, chapter: usize, offset: u64, percent: f64) -> io::Result<()> {
    let State(mut state) = load(file)?;
    ensure_object(&mut state, "positions");
    let at = now();
    state["positions"][key] =
        json!({ "chapter": chapter, "offset": offset, "percent": percent, "at": at, "path": book });
    write(file, &state)
}

pub fn save_marks(file: &Path, key: &str, marks: &[Mark]) -> io::Result<()> {
    let State(mut state) = load(file)?;
    ensure_object(&mut state, "marks");
    state["marks"][key] = marks
        .iter()
        .map(|mark| json!({ "chapter": mark.chapter, "offset": mark.offset, "percent": mark.percent, "text": mark.text }))
        .collect();
    write(file, &state)
}

/// Saves what `change` makes of the book's highlights, in reading order.
pub fn change_highlights(file: &Path, key: &str, change: impl FnOnce(&mut Vec<Highlight>)) -> io::Result<()> {
    let state = load(file)?;
    let mut highlights = state.highlights(key);
    change(&mut highlights);
    highlights.sort_by_key(|h| (h.chapter, h.offset));
    let State(mut state) = state;
    ensure_object(&mut state, "highlights");
    state["highlights"][key] = highlights
        .iter()
        .map(|h| {
            json!({
                "chapter": h.chapter, "offset": h.offset, "len": h.len, "percent": h.percent,
                "section": h.section, "text": h.text, "note": h.note, "at": h.at, "sent": h.sent,
            })
        })
        .collect();
    write(file, &state)
}

pub fn save_summary(file: &Path, key: &str, summary: &Summary) -> io::Result<()> {
    let State(mut state) = load(file)?;
    ensure_object(&mut state, "summaries");
    let Summary { chapter, section, answers, at, block } = summary;
    state["summaries"][key][chapter.to_string()] =
        json!({ "section": section, "answers": answers, "at": at, "block": block });
    write(file, &state)
}

pub fn save_setting(file: &Path, name: &str, value: impl Into<Value>) -> io::Result<()> {
    let State(mut state) = load(file)?;
    ensure_object(&mut state, "settings");
    state["settings"][name] = value.into();
    write(file, &state)
}

fn ensure_object(state: &mut Value, field: &str) {
    if !state.is_object() {
        *state = json!({});
    }
    if !state[field].is_object() {
        state[field] = json!({});
    }
}

fn write(file: &Path, state: &Value) -> io::Result<()> {
    fs::create_dir_all(file.parent().unwrap_or(Path::new(".")))?;
    // Write aside and rename, so a crash never leaves half a file.
    let temp = file.with_extension("json.tmp");
    fs::write(&temp, serde_json::to_vec_pretty(state)?)?;
    fs::rename(temp, file)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remembers_each_book_and_survives_damage() {
        let dir = std::env::temp_dir().join(format!("folha-state-{}", std::process::id()));
        let file = dir.join("state.json");
        assert!(load(&file).unwrap().position("a").percent.is_none());
        save(&file, Path::new("/a.epub"), "a", 3, 120, 40.0).unwrap();
        save(&file, Path::new("/b.epub"), "b", 1, 7, 2.0).unwrap();
        let state = load(&file).unwrap();
        let a = state.position("a");
        assert_eq!((a.chapter, a.offset, a.percent), (3, 120, Some(40.0)));
        assert!(a.at > 0);
        assert_eq!(state.paths(), [Path::new("/a.epub"), Path::new("/b.epub")]);

        let marks = [Mark { chapter: 1, offset: 9, percent: 12.5, text: "aqui".into() }];
        save_marks(&file, "a", &marks).unwrap();
        save(&file, Path::new("/a.epub"), "a", 3, 121, 41.0).unwrap();
        let state = load(&file).unwrap();
        assert_eq!(state.marks("a"), marks);
        assert_eq!(state.position("a").offset, 121);
        assert!(state.marks("b").is_empty());

        let highlight = |chapter, text: &str| Highlight {
            chapter, offset: 5, len: 3, percent: 7.5, section: "Um".into(), text: text.into(), note: "nota".into(), at: 9, sent: true,
        };
        change_highlights(&file, "a", |all| all.push(highlight(2, "depois"))).unwrap();
        change_highlights(&file, "a", |all| all.push(highlight(1, "antes"))).unwrap();
        let summary = Summary { chapter: 7, answers: vec![("".into(), "profundo".into()), ("Why?".into(), "so".into())], at: 3, ..Summary::default() };
        save_summary(&file, "a", &summary).unwrap();
        assert_eq!(load(&file).unwrap().summaries("a"), [summary]);
        save_setting(&file, "size", 4).unwrap();
        save_setting(&file, "questions", vec!["Why?".to_owned()]).unwrap();
        assert_eq!(load(&file).unwrap().questions(), ["Why?"]);
        let state = load(&file).unwrap();
        assert_eq!(state.highlights("a"), [highlight(1, "antes"), highlight(2, "depois")]);
        assert_eq!((state.setting("size"), state.setting("font")), (Some(4), None));
        assert_eq!(state.marks("a").len(), 1);

        fs::write(&file, "{ metade").unwrap();
        save(&file, Path::new("/a.epub"), "a", 4, 1, 50.0).unwrap();
        assert_eq!(load(&file).unwrap().position("a").chapter, 4);
        assert_eq!(fs::read_to_string(dir.join("state.json.bad")).unwrap(), "{ metade");
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn reads_the_first_version_of_the_file() {
        let state = State(json!({ "last": "/a.epub", "positions": { "a": { "chapter": 2, "offset": 9 } } }));
        let a = state.position("a");
        assert_eq!((a.chapter, a.offset, a.percent, a.at), (2, 9, Some(0.0), 0));
        assert!(state.paths().is_empty() && state.questions().is_empty());
        let state = State(json!({ "summaries": { "a": { "3": { "idea": "x", "tradeoff": "", "seen": "y" } } } }));
        assert_eq!(state.summaries("a")[0].answers, [("Ideia".into(), "x".into()), ("Onde já vi isso".to_owned(), "y".to_owned())]);
    }
}
