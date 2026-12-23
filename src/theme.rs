use std::{fs, path::PathBuf};

use gtk4::{gdk, glib};

/// Omarchy replaces the `theme` folder in here on every switch.
pub fn dir() -> PathBuf {
    glib::home_dir().join(".local/state/omarchy/current")
}

pub struct Theme {
    pub background: String,
    foreground: String,
    accent: String,
    selection: String,
    muted: String,
    panel: String,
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
        let background = color("background", "#1a1b26");
        let foreground = color("foreground", "#a9b1d6");
        Theme {
            accent: color("accent", &foreground),
            selection: color("selection", "#80808060"),
            muted: color("muted", &foreground),
            panel: color("lighter_background", &background),
            background,
            foreground,
        }
    }

    /// The colors as CSS variables, for both stylesheets.
    fn variables(&self) -> String {
        let Theme { background, foreground, accent, selection, muted, panel } = self;
        format!(
            ":root {{
                --bg: {background}; --fg: {foreground}; --accent: {accent};
                --selection: {selection}; --muted: {muted}; --panel: {panel};
            }}\n"
        )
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
        let theme = Theme::parse("background = \"#ffffff\" # claro\naccent = \"red; } * { display: none\"");
        assert_eq!(theme.background, "#ffffff");
        assert_eq!(theme.accent, theme.foreground);
        assert_eq!(Theme::parse("não é toml").background, "#1a1b26");
    }
}
