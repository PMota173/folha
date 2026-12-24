use std::path::Path;

use crate::{lang::{self, tr}, state};

/// A choice the reader can make about the page, and what each option means in CSS.
struct Choice {
    key: &'static str,
    name: &'static str,
    options: &'static [(&'static str, &'static str)],
    default: usize,
}

const CHOICES: [Choice; 9] = [
    Choice {
        key: "font",
        name: "Font",
        options: &[
            ("the book's", ""),
            ("serif", "'Noto Serif', serif"),
            ("sans serif", "'Noto Sans', sans-serif"),
            ("mono", "monospace"),
            ("typewriter", "'Courier Prime'"),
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
    // In the order of the words in `lang`.
    Choice { key: "language", name: "Language", options: &[("English", ""), ("Português", ""), ("Español", "")], default: 0 },
    // See `wants_summary` in `reader.rs`.
    Choice { key: "summary", name: "Summary", options: &[("only with r", ""), ("at the end of each chapter", "")], default: 0 },
];

pub const SIZE: usize = 1;
pub const FOOTER: usize = 6;
const LANGUAGE: usize = 7;
/// The row of the books folder: the theme comes before the choices, and it comes after them.
pub const BOOKS: usize = CHOICES.len() + 1;
pub const NOTES: usize = BOOKS + 1;
pub const QUESTIONS: usize = NOTES + 1;

/// The chosen option of each choice.
#[derive(Clone, Copy)]
pub struct Settings([usize; CHOICES.len()]);

impl Settings {
    pub fn load(file: &Path) -> Self {
        let state = state::load(file).unwrap_or_default();
        Settings(std::array::from_fn(|i| {
            let Choice { key, options, default, .. } = &CHOICES[i];
            let default = if i == LANGUAGE { lang::of_system() } else { *default };
            state.setting(key).filter(|chosen| *chosen < options.len()).unwrap_or(default)
        }))
    }

    /// Moves a choice to its next or previous option, stopping at the ends.
    pub fn change(&mut self, choice: usize, step: isize, file: &Path) -> std::io::Result<()> {
        let last = CHOICES[choice].options.len() - 1;
        self.0[choice] = self.0[choice].saturating_add_signed(step).min(last);
        state::save_setting(file, CHOICES[choice].key, self.0[choice])
    }

    pub fn language(&self) -> usize {
        self.0[LANGUAGE]
    }

    /// Whether the ruler and the status line are out of sight.
    pub fn hides_footer(&self) -> bool {
        self.0[FOOTER] == 1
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
    pub fn sample(&self) -> (&'static str, f32, f32, f32) {
        let [font, size, width, leading, ..]: [&str; CHOICES.len()] = std::array::from_fn(|i| CHOICES[i].options[self.0[i]].1);
        let number = |css: &str| css.trim_end_matches(char::is_alphabetic).parse::<f32>().unwrap_or(1.0);
        let font = font.split('\'').nth(1).unwrap_or(if font.is_empty() { "Noto Serif" } else { font });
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

#[cfg(test)]
mod tests {
    use super::*;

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
        assert_eq!(Settings::load(&file).sample(), ("Noto Serif", 28.0, 28.0 * 42.0, 1.6));
        std::fs::remove_file(file).unwrap();
    }
}
