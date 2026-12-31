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
        let Theme { background, foreground, .. } = Theme::named(NAMES[before]);
        fs::create_dir_all(own().parent().expect("it is in a folder"))?;
        fs::write(own(), format!("background = \"{background}\"\nforeground = \"{foreground}\"\n"))?;
    }
    state::save_setting(&state::file(), "theme", NAMES[chosen()])
}

/// What the system asks for, where there is no Omarchy.
pub fn set_dark(dark: bool) {
    DARK.store(dark, Relaxed);
}

/// The colors in use, including any changes the reader made to an Omarchy theme.
pub fn omarchy() -> PathBuf {
    glib::home_dir().join(".local/state/omarchy/current/theme/colors.toml")
}

/// The reader's own theme, in the same two lines as Omarchy's.
pub fn own() -> PathBuf {
    state::place(".config", glib::user_config_dir()).join("theme.toml")
}

/// Where the colors of the ones that aren't fixed come from.
pub fn about(theme: usize) -> String {
    match theme {
        AUTOMATIC if omarchy().exists() => tr("follows your Omarchy theme").into(),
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

/// Colors of a theme. Built-in themes are two colors (ink on paper);
/// Omarchy's automatic theme (and any theme file with extra keys) uses the full palette.
#[derive(Clone, Debug, PartialEq)]
pub struct Theme {
    pub background: String,
    pub foreground: String,
    pub surface: String,
    pub surface_alt: String,
    pub bright: String,
    pub dim: String,
    pub muted: String,
    pub accent: String,
    pub accent_text: String,
    pub on_accent: String,
    pub selection: String,
    pub highlight: String,
    pub link: String,
    pub palette: Vec<String>,
    pub rich: bool,
}

impl Theme {
    /// The one chosen.
    pub fn load() -> Self {
        Self::named(NAMES[chosen()])
    }

    pub fn named(name: &str) -> Self {
        let fixed = |theme: usize| {
            let [background, foreground] = COLORS[theme - 1].map(str::to_owned);
            Self::two_color(background, foreground)
        };
        let automatic = || match fs::read_to_string(omarchy()) {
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
        Self::two_color("#ffffff".into(), "#000000".into())
    }

    fn two_color(background: String, foreground: String) -> Self {
        Theme {
            surface: background.clone(),
            surface_alt: background.clone(),
            bright: foreground.clone(),
            dim: foreground.clone(),
            muted: foreground.clone(),
            accent: foreground.clone(),
            accent_text: foreground.clone(),
            on_accent: background.clone(),
            selection: background.clone(),
            highlight: foreground.clone(),
            link: foreground.clone(),
            palette: vec![],
            rich: false,
            background,
            foreground,
        }
    }

    fn parse(text: &str, other: Theme) -> Self {
        let table: toml::Table = text.parse().unwrap_or_default();
        // Only real colors get through, since they are pasted into CSS.
        let get = |name: &str| {
            table.get(name).and_then(|v| v.as_str()).filter(|v| gdk::RGBA::parse(*v).is_ok()).map(str::to_owned)
        };
        let background = get("background").unwrap_or(other.background);
        let foreground = get("foreground").unwrap_or(other.foreground);

        const RICH_KEYS: [&str; 16] = [
            "accent", "selection", "muted", "lighter_background", "dark_background", "darker_background",
            "dark_foreground", "bright_foreground", "red", "yellow", "green", "blue", "cyan", "magenta", "orange", "brown",
        ];
        if !RICH_KEYS.iter().any(|key| get(key).is_some()) {
            return Self::two_color(background, foreground);
        }

        let (bg, fg) = (rgba(&background), rgba(&foreground));
        let surface = get("lighter_background").unwrap_or_else(|| hex(blend(bg, fg, 0.06)));
        let surface_alt = get("dark_background")
            .or_else(|| get("darker_background"))
            .unwrap_or_else(|| hex(blend(bg, fg, 0.04)));
        let darker = get("darker_background").map(|c| rgba(&c)).unwrap_or_else(|| rgba(&surface_alt));
        let bright = get("bright_foreground").or_else(|| get("light_foreground")).unwrap_or_else(|| foreground.clone());
        let bright_rgba = rgba(&bright);

        let dim_raw = get("dark_foreground")
            .or_else(|| get("muted"))
            .map(|c| rgba(&c))
            .unwrap_or_else(|| blend(fg, bg, 0.35));
        let dim = hex(ensure_contrast(dim_raw, bg, fg, 3.8));

        let muted_raw = get("muted")
            .or_else(|| get("dark_foreground"))
            .map(|c| rgba(&c))
            .unwrap_or_else(|| blend(fg, bg, 0.52));
        let muted = hex(ensure_contrast(muted_raw, bg, fg, 1.9));

        let accent = get("accent").or_else(|| get("blue")).unwrap_or_else(|| foreground.clone());
        let accent_rgba = rgba(&accent);
        let accent_text = hex(ensure_contrast(accent_rgba, bg, bright_rgba, 3.8));
        let on_accent = hex(best_on(accent_rgba, &[darker, bg, bright_rgba, fg]));
        let selection = get("selection").unwrap_or_else(|| hex(blend(bg, accent_rgba, 0.24)));

        let highlight = get("yellow").or_else(|| get("orange")).unwrap_or_else(|| accent.clone());
        let link_raw = ["blue", "cyan", "bright_blue", "bright_cyan"]
            .into_iter()
            .filter_map(&get)
            .map(|c| rgba(&c))
            .find(|c| contrast(*c, bg) >= 3.5)
            .unwrap_or_else(|| get("blue").or_else(|| get("cyan")).map(|c| rgba(&c)).unwrap_or(accent_rgba));
        let link = hex(ensure_contrast(link_raw, bg, bright_rgba, 3.8));

        let mut palette: Vec<gdk::RGBA> = vec![];
        let slots = [
            ("accent", None),
            ("blue", Some("bright_blue")),
            ("cyan", Some("bright_cyan")),
            ("green", Some("bright_green")),
            ("yellow", Some("bright_yellow")),
            ("magenta", Some("bright_magenta")),
            ("orange", Some("bright_yellow")),
            ("red", Some("bright_red")),
            ("brown", None),
        ];
        for (primary, bright_alt) in slots {
            let Some(raw) = get(primary) else { continue };
            let mut candidate = rgba(&raw);
            if contrast(candidate, bg) < 2.3 {
                if let Some(alt) = bright_alt.and_then(&get).map(|c| rgba(&c)).filter(|c| contrast(*c, bg) > contrast(candidate, bg)) {
                    candidate = alt;
                } else {
                    candidate = ensure_contrast(candidate, bg, fg, 2.3);
                }
            }
            if !palette.iter().any(|existing| distance(*existing, candidate) < 26.0) {
                palette.push(candidate);
            }
        }
        if palette.is_empty() {
            palette.push(accent_rgba);
        }

        Theme {
            background,
            foreground,
            surface,
            surface_alt,
            bright,
            dim,
            muted,
            accent,
            accent_text,
            on_accent,
            selection,
            highlight,
            link,
            palette: palette.into_iter().map(hex).collect(),
            rich: true,
        }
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
        if !self.rich {
            return format!(
                ":root {{ --bg: {bg}; --fg: {fg}; --surface: {bg}; --surface-alt: color-mix(in srgb, {fg} 8%, transparent); \
                 --bright: {fg}; --dim: color-mix(in srgb, {fg} 65%, transparent); --muted: color-mix(in srgb, {fg} 45%, transparent); \
                 --accent: {fg}; --accent-text: {fg}; --on-accent: {bg}; --selection: color-mix(in srgb, {fg} 10%, transparent); \
                 --highlight: color-mix(in srgb, {fg} 24%, transparent); --link: {fg}; \
                 --frame: {fg}; --border: {fg}; --border-subtle: color-mix(in srgb, {fg} 40%, transparent); \
                 --shadow: color-mix(in srgb, {fg} 45%, transparent); }}\n",
                bg = self.background, fg = self.foreground,
            );
        }
        format!(
            ":root {{ --bg: {bg}; --fg: {fg}; --surface: {surface}; --surface-alt: {surface_alt}; \
             --bright: {bright}; --dim: {dim}; --muted: {muted}; \
             --accent: {accent}; --accent-text: {accent_text}; --on-accent: {on_accent}; \
             --selection: {selection}; --highlight: color-mix(in srgb, {highlight} 34%, transparent); --link: {link}; \
             --frame: {muted}; --border: {accent}; --border-subtle: color-mix(in srgb, {muted} 58%, transparent); \
             --shadow: color-mix(in srgb, {accent} 42%, transparent); }}\n",
            bg = self.background,
            fg = self.foreground,
            surface = self.surface,
            surface_alt = self.surface_alt,
            bright = self.bright,
            dim = self.dim,
            muted = self.muted,
            accent = self.accent,
            accent_text = self.accent_text,
            on_accent = self.on_accent,
            selection = self.selection,
            highlight = self.highlight,
            link = self.link,
        )
    }

    pub fn window_css(&self) -> String {
        // Out of the file: `scoped` only knows plain rules.
        const FALL: &str = "@keyframes fall { from { transform: translateY(-560px); } 72% { transform: none; } 86% { transform: translateY(-7px); } }\n";
        self.variables() + FALL + &scoped(include_str!("window.css"))
    }

    pub fn page_css(&self) -> String {
        self.variables() + include_str!("page.css")
    }
}

fn rgba(text: &str) -> gdk::RGBA {
    gdk::RGBA::parse(text).unwrap_or(gdk::RGBA::BLACK)
}

fn hex(c: gdk::RGBA) -> String {
    let [r, g, b] = [c.red(), c.green(), c.blue()].map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8);
    format!("#{r:02x}{g:02x}{b:02x}")
}

fn luminance(c: gdk::RGBA) -> f32 {
    let lin = |v: f32| if v <= 0.03928 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) };
    0.2126 * lin(c.red()) + 0.7152 * lin(c.green()) + 0.0722 * lin(c.blue())
}

fn contrast(a: gdk::RGBA, b: gdk::RGBA) -> f32 {
    let (la, lb) = (luminance(a), luminance(b));
    (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
}

fn blend(a: gdk::RGBA, b: gdk::RGBA, t: f32) -> gdk::RGBA {
    gdk::RGBA::new(
        a.red() + (b.red() - a.red()) * t,
        a.green() + (b.green() - a.green()) * t,
        a.blue() + (b.blue() - a.blue()) * t,
        1.0,
    )
}

fn distance(a: gdk::RGBA, b: gdk::RGBA) -> f32 {
    let (dr, dg, db) = ((a.red() - b.red()) * 255.0, (a.green() - b.green()) * 255.0, (a.blue() - b.blue()) * 255.0);
    (dr * dr + dg * dg + db * db).sqrt()
}

/// Nudges `color` toward `target` only as much as needed to reach `min` contrast against `against`.
fn ensure_contrast(color: gdk::RGBA, against: gdk::RGBA, target: gdk::RGBA, min: f32) -> gdk::RGBA {
    if contrast(color, against) >= min {
        return color;
    }
    for step in 1..=10 {
        let mixed = blend(color, target, step as f32 / 10.0);
        if contrast(mixed, against) >= min {
            return mixed;
        }
    }
    target
}

/// Picks the most legible text color on `background`, preferring the theme's own tones.
fn best_on(background: gdk::RGBA, candidates: &[gdk::RGBA]) -> gdk::RGBA {
    let best = candidates
        .iter()
        .copied()
        .max_by(|a, b| contrast(*a, background).total_cmp(&contrast(*b, background)))
        .unwrap_or(gdk::RGBA::BLACK);
    if contrast(best, background) >= 4.5 {
        return best;
    }
    [best, gdk::RGBA::BLACK, gdk::RGBA::WHITE]
        .into_iter()
        .max_by(|a, b| contrast(*a, background).total_cmp(&contrast(*b, background)))
        .unwrap_or(best)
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

    #[test]
    fn parses_full_omarchy_palette_with_readable_contrast() {
        let omarchy = r##"
            mode = "dark"
            accent = "#a855f7"
            selection = "#35294d"
            muted = "#717591"
            background = "#1a1c26"
            dark_background = "#13151d"
            darker_background = "#0e1017"
            lighter_background = "#242736"
            foreground = "#eef0f8"
            dark_foreground = "#8b8fa8"
            bright_foreground = "#ffffff"
            red = "#f43f8e"
            yellow = "#f472b6"
            green = "#c084fc"
            blue = "#3b82f6"
            cyan = "#38bdf8"
            magenta = "#a855f7"
            orange = "#ec4899"
            brown = "#7c3aed"
        "##;
        let theme = Theme::parse(omarchy, Theme::named("Tokyo Night"));
        assert!(theme.rich);
        assert_eq!(theme.accent, "#a855f7");
        assert_eq!(theme.surface, "#242736");
        assert_eq!(theme.surface_alt, "#13151d");
        assert_eq!(theme.selection, "#35294d");
        assert_eq!(theme.bright, "#ffffff");
        // Duplicate magenta (#a855f7) is collapsed with accent (#a855f7).
        assert!(theme.palette.len() >= 6 && theme.palette.iter().filter(|c| c.as_str() == "#a855f7").count() == 1);
        assert!(contrast(rgba(&theme.on_accent), rgba(&theme.accent)) >= 4.5);
        assert!(contrast(rgba(&theme.dim), rgba(&theme.background)) >= 3.5);
        assert!(contrast(rgba(&theme.link), rgba(&theme.background)) >= 3.5);
        assert!(contrast(rgba(&theme.accent_text), rgba(&theme.background)) >= 3.5);
        assert!(theme.window_css().contains("--accent: #a855f7;"));

        // Light monochrome theme with low-contrast dark_foreground still produces readable dim text.
        let light = r##"
            mode = "light"
            accent = "#6e6e6e"
            selection = "#c0c0c0"
            muted = "#808080"
            background = "#ffffff"
            dark_background = "#f5f5f5"
            lighter_background = "#e8e8e8"
            foreground = "#000000"
            dark_foreground = "#c0c0c0"
            bright_foreground = "#000000"
        "##;
        let light = Theme::parse(light, Theme::named("Paper"));
        assert!(light.rich);
        assert!(contrast(rgba(&light.dim), rgba(&light.background)) >= 3.8);
        assert!(contrast(rgba(&light.on_accent), rgba(&light.accent)) >= 4.5);

        // Two-color themes stay non-rich, and invalid CSS injection in rich keys is rejected.
        let bad = Theme::parse("background = '#101010'\nforeground = '#eeeeee'\naccent = 'red; } * { color: blue'", Theme::named("Tokyo Night"));
        assert!(!bad.rich);
        assert_eq!(bad.accent, "#eeeeee");
    }
}
