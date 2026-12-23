use std::{fs, path::PathBuf};

use gtk4::{gdk, glib};

/// Omarchy replaces the `theme` folder in here on every switch.
pub fn dir() -> PathBuf {
    glib::home_dir().join(".local/state/omarchy/current")
}

/// Ink and paper: everything is drawn with the theme's two basic colors.
pub struct Theme {
    pub background: String,
    pub foreground: String,
}

impl Theme {
    pub fn load() -> Self {
        Self::parse(&fs::read_to_string(dir().join("theme/colors.toml")).unwrap_or_default())
    }

    fn parse(text: &str) -> Self {
        let table: toml::Table = text.parse().unwrap_or_default();
        // Only real colors get through, since they are pasted into CSS.
        let color = |name: &str, fallback: &str| {
            table
                .get(name)
                .and_then(|v| v.as_str())
                .filter(|v| gdk::RGBA::parse(*v).is_ok())
                .unwrap_or(fallback)
                .to_owned()
        };
        Theme { background: color("background", "#1a1b26"), foreground: color("foreground", "#a9b1d6") }
    }

    /// The darker and the lighter of the two colors.
    pub fn tones(&self) -> [[u8; 3]; 2] {
        let mut tones = [&self.background, &self.foreground].map(|color| {
            let color = gdk::RGBA::parse(color).unwrap_or(gdk::RGBA::BLACK);
            [color.red(), color.green(), color.blue()].map(|part| (part * 255.0).round() as u8)
        });
        tones.sort_by_key(|tone| tone.iter().map(|part| u32::from(*part)).sum::<u32>());
        tones
    }

    /// The colors as CSS variables, for both stylesheets.
    fn variables(&self) -> String {
        format!(":root {{ --bg: {}; --fg: {}; }}\n", self.background, self.foreground)
    }

    pub fn window_css(&self) -> String {
        self.variables() + include_str!("window.css")
    }

    pub fn page_css(&self) -> String {
        self.variables() + include_str!("page.css")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn takes_colors_and_rejects_anything_else() {
        let theme = Theme::parse("background = \"#ffffff\" # claro\nforeground = \"red; } * { display: none\"");
        assert_eq!(theme.background, "#ffffff");
        assert_eq!(theme.foreground, "#a9b1d6");
        assert_eq!(theme.tones(), [[0xa9, 0xb1, 0xd6], [255; 3]]);
        assert_eq!(Theme::parse("não é toml").background, "#1a1b26");
    }
}
