use std::path::Path;

use crate::state;

/// A choice the reader can make about the page, and what each option means in CSS.
struct Choice {
    key: &'static str,
    name: &'static str,
    options: &'static [(&'static str, &'static str)],
    default: usize,
}

const CHOICES: [Choice; 4] = [
    Choice {
        key: "font",
        name: "Fonte",
        options: &[
            ("do livro", ""),
            ("serifa", "'Noto Serif', serif"),
            ("sem serifa", "'Noto Sans', sans-serif"),
            ("mono", "monospace"),
            ("máquina", "'Courier Prime', monospace"),
        ],
        default: 0,
    },
    Choice {
        key: "size",
        name: "Tamanho",
        options: &[
            ("14", "14px"), ("15", "15px"), ("16", "16px"), ("17", "17px"), ("18", "18px"), ("19", "19px"),
            ("20", "20px"), ("21", "21px"), ("22", "22px"), ("24", "24px"), ("26", "26px"), ("28", "28px"),
        ],
        default: 5,
    },
    Choice {
        key: "margin",
        name: "Margens",
        options: &[("estreitas", "54rem"), ("normais", "42rem"), ("largas", "34rem")],
        default: 1,
    },
    Choice {
        key: "leading",
        name: "Entrelinha",
        options: &[("1,4", "1.4"), ("1,5", "1.5"), ("1,6", "1.6"), ("1,8", "1.8"), ("2,0", "2")],
        default: 2,
    },
];

pub const SIZE: usize = 1;

/// The chosen option of each choice.
#[derive(Clone, Copy)]
pub struct Settings([usize; CHOICES.len()]);

impl Settings {
    pub fn load(file: &Path) -> Self {
        let state = state::load(file).unwrap_or_default();
        Settings(std::array::from_fn(|i| {
            let Choice { key, options, default, .. } = &CHOICES[i];
            state.setting(key).filter(|chosen| *chosen < options.len()).unwrap_or(*default)
        }))
    }

    /// Moves a choice to its next or previous option, stopping at the ends.
    pub fn change(&mut self, choice: usize, step: isize, file: &Path) -> std::io::Result<()> {
        let last = CHOICES[choice].options.len() - 1;
        self.0[choice] = self.0[choice].saturating_add_signed(step).min(last);
        state::save_setting(file, CHOICES[choice].key, self.0[choice])
    }

    /// Name and current option of each choice.
    pub fn rows(&self) -> impl Iterator<Item = (&'static str, &'static str)> {
        CHOICES.iter().zip(self.0).map(|(choice, chosen)| (choice.name, choice.options[chosen].0))
    }

    pub fn css(&self) -> String {
        let [font, size, width, leading] = std::array::from_fn(|i| CHOICES[i].options[self.0[i]].1);
        let mut css = format!(":root {{ --size: {size}; --width: {width}; --leading: {leading}; }}\n");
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
        std::fs::remove_file(file).unwrap();
    }
}
