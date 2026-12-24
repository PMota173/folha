//! The app's own words in each language. English is what the code is written in.

use std::{cell::RefCell, collections::HashMap, sync::{LazyLock, atomic::{AtomicUsize, Ordering::Relaxed}}};

use gtk4::{glib, prelude::*};

/// Which of the settings' languages is on. Articles are saved in another thread, and say what went wrong too.
static CHOSEN: AtomicUsize = AtomicUsize::new(0);

thread_local! {
    /// Writes the texts that stay on screen again. False once the widget is gone.
    static WRITERS: RefCell<Vec<Box<dyn Fn() -> bool>>> = RefCell::default();
}

/// English, Portuguese and Spanish, as in the settings.
const WORDS: &[[&str; 3]] = &include!("words.rs");

static INDEX: LazyLock<HashMap<&str, &[&str; 3]>> = LazyLock::new(|| WORDS.iter().map(|words| (words[0], words)).collect());

pub fn set(language: usize) {
    if CHOSEN.swap(language, Relaxed) != language {
        // Taken out while they run: a widget may register another one.
        let mut writers = WRITERS.take();
        writers.retain(|write| write());
        WRITERS.with_borrow_mut(|new| new.extend(writers));
    }
}

/// The one the desktop is in, if the app has it.
pub fn of_system() -> usize {
    let names = glib::language_names();
    closest(names.first().map_or("", |name| name.as_str()))
}

/// Whether the desktop is in the language with this code.
pub fn system_is(code: &str) -> bool {
    glib::language_names().first().is_some_and(|name| name.split(['_', '.', '@']).next() == Some(code))
}

fn closest(name: &str) -> usize {
    match name.split(['_', '.', '@']).next() {
        Some("pt") => 1,
        Some("es") => 2,
        _ => 0,
    }
}

/// Picks one of three: for English, Portuguese and Spanish.
pub fn pick<T>(options: [T; 3]) -> T {
    options.into_iter().nth(CHOSEN.load(Relaxed)).expect("one for each language")
}

/// The text in the chosen language.
pub fn tr(text: &'static str) -> &'static str {
    INDEX.get(text).map_or(text, |words| pick(**words))
}

/// The text in all the languages.
pub fn every(text: &'static str) -> [&'static str; 3] {
    INDEX.get(text).map_or([text; 3], |words| **words)
}

/// Puts each part in its `{}`.
pub fn fill(text: &str, parts: &[&dyn std::fmt::Display]) -> String {
    let mut parts = parts.iter();
    let mut pieces = text.split("{}");
    let mut full = pieces.next().unwrap_or_default().to_owned();
    for piece in pieces {
        full += &parts.next().map(ToString::to_string).unwrap_or_default();
        full += piece;
    }
    full
}

/// Writes a widget's text now and whenever the language changes.
pub fn follow<W: IsA<glib::Object>>(widget: &W, write: impl Fn(&W) + 'static) {
    write(widget);
    let widget = widget.downgrade();
    WRITERS.with_borrow_mut(|writers| {
        writers.push(Box::new(move || widget.upgrade().inspect(&write).is_some()));
    });
}

/// `tr` for a text with parts to fill in.
macro_rules! t {
    ($text:literal $(, $part:expr)* $(,)?) => { $crate::lang::fill($crate::lang::tr($text), &[$(&$part),*]) };
}

#[cfg(test)]
mod tests {
    use super::*;

    const SOURCES: [&str; 18] = [
        include_str!("app.rs"), include_str!("card.rs"), include_str!("confirm.rs"), include_str!("article.rs"), include_str!("assistant.rs"), include_str!("epub.rs"),
        include_str!("form.rs"), concat!(include_str!("home.rs"), include_str!("options.rs")), include_str!("library.rs"), include_str!("panel.rs"),
        include_str!("poster.rs"), include_str!("quotes.rs"), include_str!("reader.rs"), include_str!("report.rs"), include_str!("settings.rs"),
        include_str!("shelf.rs"), concat!(include_str!("theme.rs"), include_str!("themes.rs"), include_str!("welcome.rs")), concat!(include_str!("time.rs"), include_str!("notes.rs"), include_str!("dictionary.rs")),
    ];

    #[test]
    fn every_text_is_in_every_language() {
        assert_eq!(INDEX.len(), WORDS.len(), "repeated");
        for words in WORDS {
            let holes = words.map(|text| text.matches("{}").count());
            assert!(holes[0] == holes[1] && holes[1] == holes[2] && words.iter().all(|text| !text.is_empty()), "{words:?}");
            let quoted = format!("\"{}\"", words[0]);
            assert!(SOURCES.iter().any(|source| source.contains(&quoted)), "nobody uses {quoted}");
        }
        for source in SOURCES {
            for call in ["tr(\"", "t!(\"", "header(\""] {
                for (i, _) in source.match_indices(call) {
                    if source[..i].ends_with(char::is_alphanumeric) {
                        continue;
                    }
                    let text = source[i + call.len()..].split('"').next().unwrap();
                    assert!(text.is_empty() || INDEX.contains_key(text), "no translation for {text:?}");
                }
            }
        }
    }

    #[test]
    fn knows_the_systems_language() {
        assert_eq!(["pt_BR.UTF-8", "pt", "es_AR", "de_DE", "C", ""].map(closest), [1, 1, 2, 0, 0, 0]);
    }

    #[test]
    fn fills_the_holes_in_order() {
        assert_eq!(fill("{} of {}!", &[&"{}", &"b"]), "{} of b!");
    }
}
