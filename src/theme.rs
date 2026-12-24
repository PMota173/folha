use std::{fs, io, path::PathBuf, sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed}};

use gtk4::{self as gtk, gdk, glib};

use crate::{lang::tr, library, pen, state};

/// What the reader can choose from. The names are saved, so they stay as they are.
pub const NAMES: [&str; 15] = [
    "Automatic", "Paper", "Sepia", "White", "Rosé Pine Dawn", "Catppuccin Latte", "Tokyo Night", "Catppuccin", "Gruvbox", "Nord",
    "Everforest", "Kanagawa", "Retro 82", "Black", "Yours",
];
/// Paper and ink of each, but the first, that follows the system, and the last, that comes from a file.
const COLORS: [[&str; 2]; NAMES.len() - 2] = [
    ["#fffcf0", "#100f0f"], ["#f4ecd8", "#4a3a2a"], ["#ffffff", "#000000"], ["#faf4ed", "#575279"], ["#eff1f5", "#4c4f69"],
    ["#1a1b26", "#a9b1d6"], ["#1e1e2e", "#cdd6f4"], ["#282828", "#d4be98"], ["#2e3440", "#d8dee9"], ["#2d353b", "#d3c6aa"],
    ["#1f1f28", "#dcd7ba"], ["#05182e", "#f6dcac"], ["#000000", "#ffffff"],
];
const AUTOMATIC: usize = 0;
const PAPER: usize = 1;
const NIGHT: usize = 6;
const YOURS: usize = NAMES.len() - 1;

/// Covers are drawn in another thread, in the theme's colors too.
static CHOSEN: AtomicUsize = AtomicUsize::new(AUTOMATIC);
static DARK: AtomicBool = AtomicBool::new(false);

thread_local! {
    static STYLE: gtk::CssProvider = {
        let style = gtk::CssProvider::new();
        // Above the user's gtk.css, where Omarchy asks for a blur that terminals don't have.
        if let Some(display) = gdk::Display::default() {
            gtk::style_context_add_provider_for_display(&display, &style, gtk::STYLE_PROVIDER_PRIORITY_USER + 1);
        }
        style
    };
}

pub fn chosen() -> usize {
    CHOSEN.load(Relaxed)
}

pub fn choose(theme: usize) {
    CHOSEN.store(theme, Relaxed);
}

/// Takes up the one saved.
pub fn restore() {
    let state = state::load(&state::file()).unwrap_or_default();
    choose(state.name("theme").and_then(|saved| NAMES.iter().position(|name| *name == saved)).unwrap_or(AUTOMATIC));
}

/// Saves the one chosen. For the reader's own, there is a file to change from then on.
pub fn keep(before: usize) -> io::Result<()> {
    if chosen() == YOURS && !own().exists() {
        let Theme { background, foreground } = Theme::named(NAMES[before]);
        fs::create_dir_all(own().parent().expect("it is in a folder"))?;
        fs::write(own(), format!("background = \"{background}\"\nforeground = \"{foreground}\"\n"))?;
    }
    state::save_setting(&state::file(), "theme", NAMES[chosen()])
}

/// What the system asks for, where there is no Omarchy.
pub fn set_dark(dark: bool) {
    DARK.store(dark, Relaxed);
}

/// Omarchy replaces the `theme` folder in here on every switch.
pub fn dir() -> PathBuf {
    glib::home_dir().join(".local/state/omarchy/current")
}

/// The reader's own theme, in the same two lines as Omarchy's.
pub fn own() -> PathBuf {
    glib::user_config_dir().join("folha/theme.toml")
}

/// Where the colors of the ones that aren't fixed come from.
pub fn about(theme: usize) -> String {
    match theme {
        AUTOMATIC if dir().join("theme/colors.toml").exists() => tr("follows your Omarchy theme").into(),
        AUTOMATIC => tr("follows the system's light or dark mode").into(),
        YOURS => t!("two colors of your choice, in {}", library::tilde(&own())),
        _ => String::new(),
    }
}

/// Keeps the rules inside the app's window: GTK's own dialogs would come out unreadable with them.
fn scoped(css: &str) -> String {
    let bare: String = css.split("/*").enumerate().map(|(i, part)| if i == 0 { part } else { part.split_once("*/").map_or("", |(_, rest)| rest) }).collect();
    let rule = |rule: &str| {
        let (selectors, body) = rule.split_once('{')?;
        let inside = |selector: &str| match selector.trim() {
            "window" => "window.folha".to_owned(),
            selector => format!(".folha {selector}"),
        };
        Some(format!("{} {{{body}}}\n", selectors.split(',').map(inside).collect::<Vec<_>>().join(", ")))
    };
    bare.split('}').filter_map(rule).collect()
}

/// Colors the window and everything drawn from now on.
pub fn paint() {
    let theme = Theme::load();
    pen::set_theme(&theme);
    STYLE.with(|style| style.load_from_string(&theme.window_css()));
}

/// Ink and paper: everything is drawn with the theme's two basic colors.
#[derive(Clone, Debug, PartialEq)]
pub struct Theme {
    pub background: String,
    pub foreground: String,
}

impl Theme {
    /// The one chosen.
    pub fn load() -> Self {
        Self::named(NAMES[chosen()])
    }

    pub fn named(name: &str) -> Self {
        let fixed = |theme: usize| {
            let [background, foreground] = COLORS[theme - 1].map(str::to_owned);
            Theme { background, foreground }
        };
        let automatic = || match fs::read_to_string(dir().join("theme/colors.toml")) {
            Ok(text) => Self::parse(&text, fixed(NIGHT)),
            Err(_) => fixed(if DARK.load(Relaxed) { NIGHT } else { PAPER }),
        };
        match NAMES.iter().position(|other| *other == name) {
            Some(YOURS) => fs::read_to_string(own()).map_or_else(|_| automatic(), |text| Self::parse(&text, automatic())),
            None | Some(AUTOMATIC) => automatic(),
            Some(theme) => fixed(theme),
        }
    }

    /// Black on white.
    pub fn plain() -> Self {
        Theme { background: "#ffffff".into(), foreground: "#000000".into() }
    }

    fn parse(text: &str, other: Theme) -> Self {
        let table: toml::Table = text.parse().unwrap_or_default();
        // Only real colors get through, since they are pasted into CSS.
        let color = |name: &str, other: String| {
            table.get(name).and_then(|v| v.as_str()).filter(|v| gdk::RGBA::parse(*v).is_ok()).map_or(other, str::to_owned)
        };
        Theme { background: color("background", other.background), foreground: color("foreground", other.foreground) }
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
        // Out of the file: `scoped` only knows plain rules.
        const FALL: &str = "@keyframes fall { from { transform: translateY(-560px); animation-timing-function: ease-in; } 72% { transform: none; } 86% { transform: translateY(-7px); } }\n";
        self.variables() + FALL + &scoped(include_str!("window.css"))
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
        let night = || Theme::named("Tokyo Night");
        let theme = Theme::parse("background = \"#ffffff\" # claro\nforeground = \"red; } * { display: none\"", night());
        assert_eq!(theme.background, "#ffffff");
        assert_eq!(theme.foreground, "#a9b1d6");
        assert_eq!(theme.tones(), [[0xa9, 0xb1, 0xd6], [255; 3]]);
        assert_eq!(Theme::parse("não é toml", night()), night());
    }

    #[test]
    fn styles_only_the_apps_window() {
        assert_eq!(scoped("/* a, b */\nwindow { x: y; }\n.a, b:focus .c { z: f(1, 2); }\n"), "window.folha { x: y; }\n.folha .a, .folha b:focus .c { z: f(1, 2); }\n");
        let css = scoped(include_str!("window.css"));
        assert_eq!(css.matches('{').count(), include_str!("window.css").matches('{').count());
    }

    #[test]
    fn every_ready_theme_has_real_colors() {
        for name in &NAMES[1..YOURS] {
            let [dark, light] = Theme::named(name).tones().map(|tone| tone.iter().map(|part| u32::from(*part)).sum::<u32>());
            assert!(light > dark + 200, "{name}: too close to read");
        }
        assert_eq!((NAMES[PAPER], NAMES[NIGHT]), ("Paper", "Tokyo Night"));
    }
}
