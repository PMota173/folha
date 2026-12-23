use std::{fs, io, path::{Path, PathBuf}, time::{SystemTime, UNIX_EPOCH}};

use gtk4::glib;
use serde_json::{Value, json};

pub fn file() -> PathBuf {
    std::env::var_os("XDG_STATE_HOME")
        .map_or_else(|| glib::home_dir().join(".local/state"), PathBuf::from)
        .join("folha/state.json")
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

pub fn load(file: &Path) -> io::Result<State> {
    match fs::read(file) {
        Ok(data) => Ok(State(serde_json::from_slice(&data).unwrap_or_else(|e| {
            // Keep the damaged file: the next save would replace it.
            eprintln!("folha: {} está danificado ({e}), guardei como .bad", file.display());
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
    if !state["positions"].is_object() {
        state = json!({ "positions": {} });
    }
    let at = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
    state["positions"][key] =
        json!({ "chapter": chapter, "offset": offset, "percent": percent, "at": at, "path": book });
    fs::create_dir_all(file.parent().unwrap_or(Path::new(".")))?;
    // Write aside and rename, so a crash never leaves half a file.
    let temp = file.with_extension("json.tmp");
    fs::write(&temp, serde_json::to_vec_pretty(&state)?)?;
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
        assert!(state.paths().is_empty());
    }
}
