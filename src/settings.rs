use std::path::Path;

use gtk4::glib;
use serde_json::Value;

use crate::{assistant, lang::{self, tr}, library, notes, state, theme};

/// A choice the reader can make about the page, and what each option means in CSS.
struct Choice {
    key: &'static str,
    name: &'static str,
    options: &'static [(&'static str, &'static str)],
    default: usize,
}

const CHOICES: [Choice; 12] = [
    Choice {
        key: "font",
        name: "Font",
        options: &[
            ("the book's", ""),
            ("serif", "'Noto Serif', serif"),
            ("sans serif", "'Noto Sans', sans-serif"),
            ("mono", "monospace"),
            ("typewriter", "'Courier Prime', 'Liberation Mono', monospace"),
        ],
        default: 0,
    },
    Choice {
        key: "size",
        name: "Size",
        options: &[
            ("14", "14px"), ("15", "15px"), ("16", "16px"), ("17", "17px"), ("18", "18px"), ("19", "19px"),
            ("20", "20px"), ("21", "21px"), ("22", "22px"), ("24", "24px"), ("26", "26px"), ("28", "28px"),
        ],
        default: 5,
    },
    Choice {
        key: "margin",
        name: "Margins",
        options: &[("narrow", "54rem"), ("normal", "42rem"), ("wide", "34rem")],
        default: 1,
    },
    Choice {
        key: "leading",
        name: "Line spacing",
        options: &[("1.4", "1.4"), ("1.5", "1.5"), ("1.6", "1.6"), ("1.8", "1.8"), ("2.0", "2")],
        default: 2,
    },
    // Two only where they fit: see `page.css`.
    Choice { key: "pages", name: "Pages", options: &[("one", "1"), ("two side by side", "2")], default: 0 },
    // See `ink` in `reader.js`.
    Choice { key: "figures", name: "Figures", options: &[("in the theme's ink", "ink"), ("in color", "color")], default: 0 },
    Choice { key: "footer", name: "Footer", options: &[("shown", ""), ("hidden", "")], default: 0 },
    // What can be done, under the page. See `show_status` in `reader.rs`.
    Choice { key: "bar", name: "Reading bar", options: &[("always", ""), ("when the mouse moves", ""), ("only with tab", "")], default: 0 },
    // See `arrow` in `panel.rs`.
    Choice { key: "vim", name: "Vim mode", options: &[("off", ""), ("on", "")], default: 0 },
    // In the order of the words in `lang`.
    Choice { key: "language", name: "Language", options: &[("English", ""), ("Português", ""), ("Español", "")], default: 0 },
    // For the dictionary and the AI. The codes are the dictionaries'.
    Choice {
        key: "translation",
        name: "Translate to",
        options: &[("English", "en"), ("Português", "pt"), ("Español", "es"), ("Français", "fr"), ("Deutsch", "de"), ("Italiano", "it")],
        default: 0,
    },
    // See `wants_summary` in `reader.rs`.
    Choice { key: "summary", name: "Summary", options: &[("only with r", ""), ("at the end of each chapter", "")], default: 0 },
];

pub const SIZE: usize = 1;
pub const FOOTER: usize = 6;
const BAR: usize = 7;
const VIM: usize = 8;
const LANGUAGE: usize = 9;
const TRANSLATION: usize = 10;
/// The row of the books folder: the theme comes before the choices, and it comes after them.
pub const BOOKS: usize = CHOICES.len() + 1;
pub const NOTES: usize = BOOKS + 1;
pub const DICTIONARIES: usize = NOTES + 1;
pub const QUESTIONS: usize = DICTIONARIES + 1;
/// The first steps again.
pub const WELCOME: usize = QUESTIONS + 1;
pub const ASSISTANT: usize = WELCOME + 1;
pub const SET_UP: usize = ASSISTANT + 1;
pub const AI_LANGUAGE: usize = SET_UP + 1;

// Rows of choices: the theme is the first one.
pub const SIZE_ROW: usize = SIZE + 1;
pub const LEADING_ROW: usize = 4;
pub const PAGES_ROW: usize = 5;
pub const FIGURES_ROW: usize = 6;
const FOOTER_ROW: usize = FOOTER + 1;
const BAR_ROW: usize = BAR + 1;
pub const VIM_ROW: usize = VIM + 1;
pub const LANGUAGE_ROW: usize = LANGUAGE + 1;
pub const TRANSLATION_ROW: usize = TRANSLATION + 1;
pub const SUMMARY_ROW: usize = CHOICES.len();

/// The rows of the settings, by what they are about.
pub const GROUPS: [(&str, &[usize]); 5] = [
    ("Appearance", &[0, 1, SIZE_ROW, 3, LEADING_ROW, PAGES_ROW, FIGURES_ROW]),
    ("Reading", &[FOOTER_ROW, BAR_ROW, VIM_ROW, SUMMARY_ROW, QUESTIONS]),
    ("Books and notes", &[BOOKS, NOTES]),
    ("Languages", &[LANGUAGE_ROW, TRANSLATION_ROW, AI_LANGUAGE, DICTIONARIES]),
    ("Help", &[ASSISTANT, SET_UP, WELCOME]),
];

/// Whether a row leads somewhere instead of having options.
pub fn opens(row: usize) -> bool {
    row >= BOOKS && row != ASSISTANT
}

/// What a row is for, in English.
pub fn about(row: usize) -> &'static str {
    const ABOUT: [&str; AI_LANGUAGE + 1] = [
        "The paper and the ink of the whole app. Automatic follows your system.",
        "For the text of the books. The app keeps its own.",
        "In pixels. While reading, + and - do the same.",
        "Wide margins make shorter lines.",
        "The room between one line and the next.",
        "Two only when they fit in the window.",
        "Pictures and diagrams in one tone, or as they are in the book.",
        "The ruler and the line under the page. The z key does the same.",
        "The keys that work on the page, under it.",
        "h j k l work as arrows in the whole app. The arrows still work.",
        "The language of the app.",
        "For the dictionary, and for the AI if it has no language of its own.",
        "Whether it opens by itself when a chapter ends.",
        "Where folha looks for books, and keeps the ones you drop on it.",
        "Highlights and summaries go here, in one Markdown file for each book.",
        "From English to five languages. They work without internet.",
        "Your own, to answer in the summary of each chapter.",
        "What you saw the first time you opened folha.",
        "Who explains and translates the passages you pick.",
        "It opens in the terminal, asks how you read and changes the settings with you.",
        "The language it explains and translates in. Write any one.",
    ];
    ABOUT[row]
}

/// When the reading bar is in sight.
#[derive(Clone, Copy, PartialEq)]
pub enum Bar {
    Always,
    Mouse,
    Tab,
}

/// The chosen option of each choice.
#[derive(Clone, Copy, PartialEq)]
pub struct Settings([usize; CHOICES.len()]);

impl Settings {
    pub fn load(file: &Path) -> Self {
        let state = state::load(file).unwrap_or_default();
        Settings(std::array::from_fn(|i| {
            let Choice { key, options, default, .. } = &CHOICES[i];
            let default = match i {
                LANGUAGE => lang::of_system(),
                TRANSLATION => options.iter().position(|(_, code)| lang::system_is(code)).unwrap_or(*default),
                _ => *default,
            };
            state.setting(key).filter(|chosen| *chosen < options.len()).unwrap_or(default)
        }))
    }

    /// Moves a choice to its next or previous option, stopping at the ends.
    pub fn change(&mut self, choice: usize, step: isize, file: &Path) -> std::io::Result<()> {
        let last = CHOICES[choice].options.len() - 1;
        self.0[choice] = self.0[choice].saturating_add_signed(step).min(last);
        state::save_setting(file, CHOICES[choice].key, self.0[choice])
    }

    /// The option chosen in a row of choices.
    pub fn chosen(&self, row: usize) -> usize {
        self.0[row - 1]
    }

    pub fn language(&self) -> usize {
        self.0[LANGUAGE]
    }

    /// Whether the ruler and the status line are out of sight.
    pub fn hides_footer(&self) -> bool {
        self.0[FOOTER] == 1
    }

    pub fn bar(&self) -> Bar {
        [Bar::Always, Bar::Mouse, Bar::Tab][self.0[BAR]]
    }

    /// Whether h, j, k and l work as arrows.
    pub fn vim(&self) -> bool {
        self.0[VIM] == 1
    }

    /// Name and current option of each choice.
    pub fn rows(&self) -> impl Iterator<Item = (&'static str, &'static str)> {
        CHOICES.iter().zip(self.0).map(|(choice, chosen)| (tr(choice.name), tr(choice.options[chosen].0)))
    }

    /// Name, options and the chosen one of each choice.
    pub fn choices(&self) -> impl Iterator<Item = (&'static str, Vec<&'static str>, usize)> {
        CHOICES.iter().zip(self.0).map(|(choice, chosen)| (tr(choice.name), choice.options.iter().map(|(name, _)| tr(name)).collect(), chosen))
    }

    /// What the page is made of, to draw a sample: font, size, width and line spacing, in pixels.
    pub fn sample(&self) -> (String, f32, f32, f32) {
        let [font, size, width, leading, ..]: [&str; CHOICES.len()] = std::array::from_fn(|i| CHOICES[i].options[self.0[i]].1);
        let number = |css: &str| css.trim_end_matches(char::is_alphabetic).parse::<f32>().unwrap_or(1.0);
        // With the fallbacks, as in page.css: not every system has these fonts.
        let font = if font.is_empty() { "Noto Serif, serif".into() } else { font.replace('\'', "") };
        (font, number(size), number(size) * number(width), number(leading))
    }

    pub fn css(&self) -> String {
        let [font, size, width, leading, pages, figures, ..]: [&str; CHOICES.len()] = std::array::from_fn(|i| CHOICES[i].options[self.0[i]].1);
        let mut css = format!(":root {{ --size: {size}; --width: {width}; --leading: {leading}; --wanted: {pages}; --figures: {figures}; }}\n");
        if !font.is_empty() {
            // Books name fonts all over; code keeps the monospaced one.
            css += &format!(
                "body, body :not(pre, code, kbd, samp, tt, :is(pre, code, kbd, samp, tt) *) {{ font-family: {font} !important; }}\n"
            );
        }
        css
    }
}

/// The language the reader wants translations in, as a code.
pub fn translation() -> &'static str {
    CHOICES[TRANSLATION].options[Settings::load(&state::file()).0[TRANSLATION]].1
}

/// The language the reader wrote for the AI, if any.
pub fn ai_language() -> Option<String> {
    state::load(&state::file()).ok()?.name("ai_language").filter(|language| !language.is_empty()).map(str::to_owned)
}

/// The name of a language of translations.
pub fn language_name(code: &str) -> &'static str {
    CHOICES[TRANSLATION].options.iter().find(|(_, other)| *other == code).map_or("", |(name, _)| name)
}

pub fn translate_to(code: &str) -> std::io::Result<()> {
    let place = CHOICES[TRANSLATION].options.iter().position(|(_, other)| *other == code).unwrap_or(0);
    state::save_setting(&state::file(), CHOICES[TRANSLATION].key, place)
}

/// `folha config`: lists the settings or changes one, from the terminal. In English, as the names that are saved.
pub fn command(args: &[String], file: &Path) -> Result<String, String> {
    let state = state::load(file).map_err(|e| e.to_string())?;
    let choices = Settings::load(file);
    let assistants = assistant::TOOLS.map(|(command, _)| command);
    let Some((name, value)) = args.split_first() else {
        let mut lines = vec![
            format!("theme = {}\n    {}", state.name("theme").unwrap_or(theme::NAMES[0]), theme::NAMES.join(" | ")),
        ];
        lines.extend(CHOICES.iter().zip(choices.0).map(|(choice, chosen)| {
            format!("{} = {}\n    {}", choice.key, choice.options[chosen].0, choice.options.iter().map(|(name, _)| *name).collect::<Vec<_>>().join(" | "))
        }));
        lines.push(format!("books = {}\n    a folder", library::folder().display()));
        lines.push(format!("notes = {}\n    a folder", notes::folder().map_or("none".into(), |folder| folder.display().to_string())));
        lines.push(format!("questions = {}\n    one argument for each, or \"\" for none", Value::from(state.questions())));
        lines.push(format!("assistant = {}\n    {}", assistant::chosen().map_or("none", |tool| assistants[tool]), assistants.join(" | ")));
        lines.push(format!("ai_language = {}\n    any language, or \"\" for the ones above", state.name("ai_language").unwrap_or_default()));
        return Ok(lines.join("\n"));
    };
    let wanted = value.join(" ");
    let pick = |options: &[&str]| {
        let place = options.iter().position(|option| option.to_lowercase() == wanted.to_lowercase());
        place.ok_or_else(|| format!("{name} can be: {}", options.join(" | ")))
    };
    if value.is_empty() {
        return Err(format!("say what {name} should be; `folha config` lists the options"));
    }
    let new: Value = match name.as_str() {
        "theme" => {
            theme::restore();
            let before = theme::chosen();
            theme::choose(pick(&theme::NAMES)?);
            theme::keep(before).map_err(|e| e.to_string())?;
            return Ok(format!("theme = {}", theme::NAMES[theme::chosen()]));
        }
        "books" | "notes" => {
            let path = wanted.strip_prefix("~/").map_or_else(|| wanted.clone().into(), |rest| glib::home_dir().join(rest));
            let path = path.canonicalize().ok().filter(|path| path.is_dir() && !state::vanishes(path)).ok_or_else(|| {
                if state::in_flatpak() { format!("Flatpak hides {wanted} from folha: choose it in the settings, in the app") } else { format!("there is no folder {wanted}") }
            })?;
            path.to_str().ok_or("the name of that folder isn't UTF-8")?.into()
        }
        "questions" => value.iter().map(|question| question.trim()).filter(|question| !question.is_empty()).collect(),
        "ai_language" => wanted.trim().into(),
        "assistant" => assistants[pick(&assistants)?].into(),
        _ => match CHOICES.iter().find(|choice| choice.key == name) {
            Some(choice) => pick(&choice.options.iter().map(|(name, _)| *name).collect::<Vec<_>>())?.into(),
            None => return Err(format!("there is no setting {name}; `folha config` lists them")),
        },
    };
    let said = if let Some(choice) = CHOICES.iter().find(|choice| choice.key == name) { choice.options[new.as_u64().unwrap_or(0) as usize].0.into() } else { new.to_string() };
    state::save_setting(file, name, new).map_err(|e| e.to_string())?;
    Ok(format!("{name} = {said}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_row_is_in_one_group() {
        let mut rows: Vec<_> = GROUPS.iter().flat_map(|(_, rows)| rows.iter().copied()).collect();
        rows.sort_unstable();
        assert_eq!(rows, (0..=AI_LANGUAGE).collect::<Vec<_>>());
        let named = [(SIZE_ROW, "Size"), (LEADING_ROW, "Line spacing"), (PAGES_ROW, "Pages"), (FIGURES_ROW, "Figures"), (VIM_ROW, "Vim mode"), (SUMMARY_ROW, "Summary")];
        assert!(named.iter().all(|(row, name)| CHOICES[row - 1].name == *name));
    }

    #[test]
    fn stops_at_the_ends_and_ignores_unknown_options() {
        let file = std::env::temp_dir().join(format!("folha-settings-{}.json", std::process::id()));
        state::save_setting(&file, "leading", 99).unwrap();
        let mut settings = Settings::load(&file);
        assert!(settings.css().contains("--leading: 1.6;") && !settings.css().contains("font-family"));
        for _ in 0..20 {
            settings.change(SIZE, 1, &file).unwrap();
        }
        settings.change(0, -1, &file).unwrap();
        settings.change(0, 1, &file).unwrap();
        let css = Settings::load(&file).css();
        assert!(css.contains("--size: 28px;") && css.contains("'Noto Serif'"));
        assert_eq!(Settings::load(&file).sample(), ("Noto Serif, serif".into(), 28.0, 28.0 * 42.0, 1.6));
        std::fs::remove_file(file).unwrap();
    }

    #[test]
    fn changes_from_the_terminal_only_to_what_exists() {
        let file = std::env::temp_dir().join(format!("folha-config-{}.json", std::process::id()));
        let run = |line: &[&str]| command(&line.iter().map(|word| (*word).to_owned()).collect::<Vec<_>>(), &file);
        assert_eq!(run(&["font", "Sans", "serif"]).unwrap(), "font = sans serif");
        assert_eq!(run(&["books", "/tmp"]).unwrap(), "books = \"/tmp\"");
        run(&["questions", "Why?", "", "So what?"]).unwrap();
        assert_eq!(run(&["ai_language", "Tiếng", "Việt"]).unwrap(), "ai_language = \"Tiếng Việt\"");
        assert!(run(&[]).unwrap().contains("ai_language = Tiếng Việt\n"));
        run(&["ai_language", ""]).unwrap();
        for wrong in [&["size", "99"][..], &["books", "/nowhere/at/all"], &["highlights", "x"], &["size"], &["assistant", "sh"]] {
            assert!(run(wrong).is_err(), "{wrong:?}");
        }
        let state = state::load(&file).unwrap();
        assert_eq!((state.setting("font"), state.setting("size"), state.name("books")), (Some(2), None, Some("/tmp")));
        assert_eq!(state.questions(), ["Why?", "So what?"]);
        assert!(run(&[]).unwrap().contains("font = sans serif\n    the book's | serif"));
        std::fs::remove_file(file).unwrap();
    }
}
