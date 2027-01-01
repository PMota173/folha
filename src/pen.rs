//! Drawing with the theme's colors: text, frames, and patterns of dots.

use std::{cell::RefCell, collections::HashMap};

use gtk4::{self as gtk, gdk, glib, graphene, gsk, pango, prelude::*, subclass::prelude::*};

use crate::theme::Theme;

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum Pattern {
    Dots,
    Gray,
    Fine,
    Hatch,
    Lines,
    Columns,
}

impl Pattern {
    /// Side of the square that repeats, and whether a dot of it has ink.
    fn tile(self) -> (usize, fn(usize, usize) -> bool) {
        match self {
            Pattern::Dots => (4, |x, y| x < 2 && y < 2),
            Pattern::Gray => (4, |x, y| (x < 2) == (y < 2)),
            Pattern::Fine => (6, |x, y| x < 2 && y < 2),
            Pattern::Hatch => (6, |x, y| (x + y) % 6 < 2),
            Pattern::Lines => (5, |_, y| y < 2),
            Pattern::Columns => (5, |x, _| x < 2),
        }
    }
}

/// Where the text goes in relation to its x.
#[derive(Clone, Copy)]
pub enum Side {
    Left,
    Middle,
    Right,
}

#[derive(Clone)]
struct Palette {
    ink: gdk::RGBA,
    paper: gdk::RGBA,
    surface: gdk::RGBA,
    surface_alt: gdk::RGBA,
    bright: gdk::RGBA,
    dim: gdk::RGBA,
    muted: gdk::RGBA,
    accent: gdk::RGBA,
    accent_text: gdk::RGBA,
    on_accent: gdk::RGBA,
    selection: gdk::RGBA,
    highlight: gdk::RGBA,
    link: gdk::RGBA,
    series: Vec<gdk::RGBA>,
    rich: bool,
}

impl Default for Palette {
    fn default() -> Self {
        Self::from_theme(&Theme::plain())
    }
}

impl Palette {
    fn from_theme(theme: &Theme) -> Self {
        let color = |text: &str, other| gdk::RGBA::parse(text).unwrap_or(other);
        let ink = color(&theme.foreground, gdk::RGBA::BLACK);
        let paper = color(&theme.background, gdk::RGBA::WHITE);
        Palette {
            ink,
            paper,
            surface: color(&theme.surface, paper),
            surface_alt: color(&theme.surface_alt, paper),
            bright: color(&theme.bright, ink),
            dim: color(&theme.dim, ink),
            muted: color(&theme.muted, ink),
            accent: color(&theme.accent, ink),
            accent_text: color(&theme.accent_text, ink),
            on_accent: color(&theme.on_accent, paper),
            selection: color(&theme.selection, paper),
            highlight: color(&theme.highlight, ink),
            link: color(&theme.link, ink),
            series: theme.palette.iter().filter_map(|c| gdk::RGBA::parse(c).ok()).collect(),
            rich: theme.rich,
        }
    }

    /// Colors for drawings that sit on an accent-filled focused row.
    fn on_accent_surface(&self) -> Self {
        let fg = self.on_accent;
        let bg = self.accent;
        let faint = |a: f32| gdk::RGBA::new(fg.red(), fg.green(), fg.blue(), a);
        Palette {
            ink: fg,
            paper: bg,
            surface: bg,
            surface_alt: bg,
            bright: fg,
            dim: faint(0.8),
            muted: faint(0.55),
            accent: fg,
            accent_text: fg,
            on_accent: bg,
            selection: bg,
            highlight: fg,
            link: fg,
            series: vec![],
            rich: false,
        }
    }
}

thread_local! {
    static COLORS: RefCell<Palette> = RefCell::new(Palette::default());
    static TILES: RefCell<HashMap<(Pattern, [u8; 6]), gdk::Texture>> = RefCell::default();
}

/// The colors every canvas draws with from now on.
pub fn set_theme(theme: &Theme) {
    COLORS.replace(Palette::from_theme(theme));
    TILES.take();
}

fn bytes(color: gdk::RGBA) -> [u8; 3] {
    [color.red(), color.green(), color.blue()].map(|part| (part * 255.0).round() as u8)
}

pub fn mix(a: gdk::RGBA, b: gdk::RGBA, t: f32) -> gdk::RGBA {
    gdk::RGBA::new(
        a.red() + (b.red() - a.red()) * t,
        a.green() + (b.green() - a.green()) * t,
        a.blue() + (b.blue() - a.blue()) * t,
        1.0,
    )
}

pub fn alpha(c: gdk::RGBA, a: f32) -> gdk::RGBA {
    gdk::RGBA::new(c.red(), c.green(), c.blue(), a)
}

pub struct Pen {
    pub snapshot: gtk::Snapshot,
    context: pango::Context,
    pub ink: gdk::RGBA,
    pub paper: gdk::RGBA,
    pub surface: gdk::RGBA,
    pub surface_alt: gdk::RGBA,
    pub bright: gdk::RGBA,
    pub dim: gdk::RGBA,
    pub muted: gdk::RGBA,
    pub accent: gdk::RGBA,
    pub accent_text: gdk::RGBA,
    pub on_accent: gdk::RGBA,
    pub selection: gdk::RGBA,
    pub highlight: gdk::RGBA,
    pub link: gdk::RGBA,
    pub series: Vec<gdk::RGBA>,
    pub rich: bool,
    /// The desktop's text scaling.
    pub scale: f32,
}

impl Pen {
    fn from_palette(snapshot: gtk::Snapshot, context: pango::Context, palette: Palette, scale: f32) -> Self {
        Pen {
            snapshot,
            context,
            ink: palette.ink,
            paper: palette.paper,
            surface: palette.surface,
            surface_alt: palette.surface_alt,
            bright: palette.bright,
            dim: palette.dim,
            muted: palette.muted,
            accent: palette.accent,
            accent_text: palette.accent_text,
            on_accent: palette.on_accent,
            selection: palette.selection,
            highlight: palette.highlight,
            link: palette.link,
            series: palette.series,
            rich: palette.rich,
            scale,
        }
    }

    /// For a picture: sizes stay as they are, whatever the desktop's text scaling.
    pub fn for_picture(widget: &impl IsA<gtk::Widget>, theme: &Theme) -> Self {
        Self::from_palette(gtk::Snapshot::new(), widget.create_pango_context(), Palette::from_theme(theme), 1.0)
    }

    pub fn inverted(&self) -> Self {
        let (ink, paper) = if self.rich { (self.on_accent, self.accent) } else { (self.paper, self.ink) };
        Pen {
            snapshot: self.snapshot.clone(),
            context: self.context.clone(),
            ink,
            paper,
            surface: paper,
            surface_alt: paper,
            bright: ink,
            dim: alpha(ink, 0.8),
            muted: alpha(ink, 0.55),
            accent: ink,
            accent_text: ink,
            on_accent: paper,
            selection: paper,
            highlight: ink,
            link: ink,
            series: vec![],
            rich: false,
            scale: self.scale,
        }
    }

    /// The same pen with another theme's colors.
    pub fn wearing(&self, theme: &Theme) -> Self {
        Self::from_palette(self.snapshot.clone(), self.context.clone(), Palette::from_theme(theme), self.scale)
    }

    pub fn faint(&self, strength: f32) -> gdk::RGBA {
        gdk::RGBA::new(self.ink.red(), self.ink.green(), self.ink.blue(), strength)
    }

    /// Secondary text color: the theme's dim tone when rich, or faded ink otherwise.
    pub fn secondary(&self, strength: f32) -> gdk::RGBA {
        if self.rich { self.dim } else { self.faint(strength) }
    }

    /// Quiet chrome color: the theme's muted tone when rich, or faded ink otherwise.
    pub fn subtle(&self, strength: f32) -> gdk::RGBA {
        if self.rich { self.muted } else { self.faint(strength) }
    }

    /// A distinct color from the theme's palette, or ink for two-color themes.
    pub fn series_color(&self, index: usize) -> gdk::RGBA {
        if self.series.is_empty() { self.ink } else { self.series[index % self.series.len()] }
    }

    pub fn fill(&self, x: f32, y: f32, width: f32, height: f32, color: &gdk::RGBA) {
        self.snapshot.append_color(color, &graphene::Rect::new(x, y, width.max(0.0), height.max(0.0)));
    }

    pub fn block(&self, x: f32, y: f32, width: f32, height: f32) {
        self.fill(x, y, width, height, &self.ink);
    }

    pub fn frame(&self, x: f32, y: f32, width: f32, height: f32, line: f32) {
        self.frame_in(x, y, width, height, line, &self.ink);
    }

    pub fn frame_in(&self, x: f32, y: f32, width: f32, height: f32, line: f32, color: &gdk::RGBA) {
        self.fill(x, y, width, line, color);
        self.fill(x, y + height - line, width, line, color);
        self.fill(x, y, line, height, color);
        self.fill(x + width - line, y, line, height, color);
    }

    pub fn pattern(&self, pattern: Pattern, x: f32, y: f32, width: f32, height: f32) {
        self.pattern_in(pattern, x, y, width, height, self.ink, self.paper);
    }

    #[allow(clippy::too_many_arguments)]
    pub fn pattern_in(&self, pattern: Pattern, x: f32, y: f32, width: f32, height: f32, fg: gdk::RGBA, bg: gdk::RGBA) {
        if width < 1.0 || height < 1.0 {
            return;
        }
        let (side, lit) = pattern.tile();
        let (ink, paper) = (bytes(fg), bytes(bg));
        let key = (pattern, [ink[0], ink[1], ink[2], paper[0], paper[1], paper[2]]);
        let tile = TILES.with_borrow_mut(|tiles| {
            let draw = || {
                let dots = (0..side * side).flat_map(|i| if lit(i % side, i / side) { ink } else { paper });
                let dots = glib::Bytes::from_owned(dots.collect::<Vec<u8>>());
                gdk::MemoryTexture::new(side as i32, side as i32, gdk::MemoryFormat::R8g8b8, &dots, side * 3).upcast()
            };
            tiles.entry(key).or_insert_with(draw).clone()
        });
        let (x, y) = (x.round(), y.round());
        let one = graphene::Rect::new(x, y, side as f32, side as f32);
        self.snapshot.push_repeat(&graphene::Rect::new(x, y, width, height), Some(&one));
        self.snapshot.append_scaled_texture(&tile, gsk::ScalingFilter::Nearest, &one);
        self.snapshot.pop();
    }

    pub fn shape(&self, points: &[(f32, f32)], color: &gdk::RGBA) {
        let path = path(points);
        path.close();
        self.snapshot.append_fill(&path.to_path(), gsk::FillRule::Winding, color);
    }

    pub fn line(&self, points: &[(f32, f32)], width: f32) {
        self.line_in(points, width, &self.ink);
    }

    pub fn line_in(&self, points: &[(f32, f32)], width: f32, color: &gdk::RGBA) {
        self.snapshot.append_stroke(&path(points).to_path(), &gsk::Stroke::new(width), color);
    }

    /// Dots from side to side.
    pub fn dotted(&self, x: f32, y: f32, width: f32) {
        let color = if self.rich { alpha(self.muted, 0.55) } else { self.faint(0.35) };
        (0..(width / 6.0) as usize).for_each(|i| self.fill(x + 6.0 * i as f32, y, 2.0, 1.0, &color));
    }

    pub fn layout(&self, text: &str, size: f32, bold: bool) -> pango::Layout {
        let mut font = pango::FontDescription::new();
        font.set_family("Courier Prime, monospace");
        // Not points, which the desktop's text scaling would change.
        font.set_absolute_size(f64::from(size * self.scale) * f64::from(pango::SCALE));
        if bold {
            font.set_weight(pango::Weight::Bold);
        }
        let layout = pango::Layout::new(&self.context);
        layout.set_font_description(Some(&font));
        layout.set_text(text);
        layout
    }

    pub fn put(&self, layout: &pango::Layout, x: f32, y: f32, color: &gdk::RGBA) {
        self.snapshot.save();
        self.snapshot.translate(&graphene::Point::new(x, y));
        self.snapshot.append_layout(layout, color);
        self.snapshot.restore();
    }

    /// From the top down, with the top of the letters to the right.
    pub fn put_down(&self, layout: &pango::Layout, x: f32, y: f32) {
        self.put_down_in(layout, x, y, &self.ink);
    }

    pub fn put_down_in(&self, layout: &pango::Layout, x: f32, y: f32, color: &gdk::RGBA) {
        self.snapshot.save();
        self.snapshot.translate(&graphene::Point::new(x, y));
        self.snapshot.rotate(90.0);
        self.snapshot.append_layout(layout, color);
        self.snapshot.restore();
    }

    /// Gives back the width.
    pub fn text(&self, text: &str, x: f32, y: f32, size: f32, bold: bool, side: Side) -> f32 {
        self.write(text, x, y, size, bold, side, &self.ink)
    }

    /// How far under its top a text stands. Fonts differ a lot in the room they leave over the letters.
    pub fn stands(&self, size: f32, bold: bool) -> f32 {
        self.layout("0", size, bold).baseline() as f32 / pango::SCALE as f32
    }

    #[allow(clippy::too_many_arguments)]
    pub fn write(&self, text: &str, x: f32, y: f32, size: f32, bold: bool, side: Side, color: &gdk::RGBA) -> f32 {
        let layout = self.layout(text, size, bold);
        let width = layout.pixel_size().0 as f32;
        let shift = match side {
            Side::Left => 0.0,
            Side::Middle => width / 2.0,
            Side::Right => width,
        };
        self.put(&layout, x - shift, y, color);
        width
    }

    #[allow(clippy::too_many_arguments)]
    pub fn paragraph(&self, text: &str, x: f32, y: f32, width: f32, lines: i32, size: f32, bold: bool) {
        self.paragraph_in(text, x, y, width, lines, size, bold, &self.ink);
    }

    #[allow(clippy::too_many_arguments)]
    pub fn paragraph_in(&self, text: &str, x: f32, y: f32, width: f32, lines: i32, size: f32, bold: bool, color: &gdk::RGBA) {
        let layout = self.layout(text, size, bold);
        layout.set_width((width.max(1.0) * pango::SCALE as f32) as i32);
        layout.set_wrap(pango::WrapMode::WordChar);
        layout.set_height(-lines);
        layout.set_ellipsize(pango::EllipsizeMode::End);
        self.put(&layout, x, y, color);
    }
}

fn path(points: &[(f32, f32)]) -> gsk::PathBuilder {
    let path = gsk::PathBuilder::new();
    for (i, (x, y)) in points.iter().enumerate() {
        if i == 0 { path.move_to(*x, *y) } else { path.line_to(*x, *y) }
    }
    path
}

type Draw = Box<dyn Fn(&Pen, f32, f32)>;
type Resized = Box<dyn Fn(i32, i32)>;

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct Canvas {
        pub draw: RefCell<Option<Draw>>,
        pub resized: RefCell<Option<Resized>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Canvas {
        const NAME: &'static str = "FolhaCanvas";
        type Type = super::Canvas;
        type ParentType = gtk::Widget;
    }

    impl ObjectImpl for Canvas {}

    impl WidgetImpl for Canvas {
        fn snapshot(&self, snapshot: &gtk::Snapshot) {
            let widget = self.obj();
            let palette = COLORS.with_borrow(Clone::clone);
            // On a selected row the letters are on-accent, and so is the drawing.
            let focused = (widget.color() == palette.on_accent && palette.on_accent != palette.ink)
                || widget.ancestor(gtk::ListBoxRow::static_type()).is_some_and(|row| row.is_focus());
            let palette = if focused { palette.on_accent_surface() } else { palette };
            let dpi = widget.settings().gtk_xft_dpi();
            let pen = Pen::from_palette(
                snapshot.clone(),
                widget.create_pango_context(),
                palette,
                if dpi > 0 { dpi as f32 / 1024.0 / 96.0 } else { 1.0 },
            );
            if let Some(draw) = &*self.draw.borrow() {
                draw(&pen, widget.width() as f32, widget.height() as f32);
            }
        }

        fn size_allocate(&self, width: i32, height: i32, baseline: i32) {
            self.parent_size_allocate(width, height, baseline);
            if let Some(resized) = &*self.resized.borrow() {
                resized(width, height);
            }
        }
    }
}

glib::wrapper! {
    /// A widget that is one drawing.
    pub struct Canvas(ObjectSubclass<imp::Canvas>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Canvas {
    pub fn new(width: i32, height: i32) -> Self {
        glib::Object::builder().property("width-request", width).property("height-request", height).build()
    }

    pub fn set_draw(&self, draw: impl Fn(&Pen, f32, f32) + 'static) {
        self.imp().draw.replace(Some(Box::new(draw)));
        self.queue_draw();
    }

    pub fn connect_resized(&self, resized: impl Fn(i32, i32) + 'static) {
        self.imp().resized.replace(Some(Box::new(resized)));
    }
}
