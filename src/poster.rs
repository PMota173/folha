//! A month or a year of reading on one printed page.

use gtk4::{self as gtk, gdk, glib, graphene, gsk, pango, prelude::*};

use crate::{report, stats::{Period, Totals, duration}, theme::Theme};

const WIDTH: f32 = 1080.0;
const HEIGHT: f32 = 1350.0;
const MARGIN: f32 = 76.0;
const INNER: f32 = WIDTH - 2.0 * MARGIN;
pub const COVER_HEIGHT: i32 = 290;

pub struct Poster {
    pub period: Period,
    pub totals: Totals,
    pub articles: usize,
    /// The most read ones, with their covers if they have any.
    pub covers: Vec<(String, Option<gdk::Texture>)>,
    /// A sentence from the period, and where it is from.
    pub quote: Option<(String, String)>,
}

struct Pen {
    snapshot: gtk::Snapshot,
    context: pango::Context,
    ink: gdk::RGBA,
    paper: gdk::RGBA,
}

/// Where the text goes in relation to its x.
#[derive(Clone, Copy)]
enum Side {
    Left,
    Middle,
    Right,
}

impl Pen {
    fn fill(&self, x: f32, y: f32, width: f32, height: f32, color: &gdk::RGBA) {
        self.snapshot.append_color(color, &graphene::Rect::new(x, y, width, height));
    }

    fn frame(&self, x: f32, y: f32, width: f32, height: f32, line: f32) {
        self.fill(x, y, width, line, &self.ink);
        self.fill(x, y + height - line, width, line, &self.ink);
        self.fill(x, y, line, height, &self.ink);
        self.fill(x + width - line, y, line, height, &self.ink);
    }

    fn stripes(&self, x: f32, y: f32, width: f32) {
        (0..5).for_each(|i| self.fill(x, y + 7.0 * i as f32, width, 2.0, &self.ink));
    }

    fn layout(&self, text: &str, size: f64, bold: bool) -> pango::Layout {
        let mut font = pango::FontDescription::new();
        font.set_family("Courier Prime, monospace");
        // Not points, which the desktop's text scaling would change.
        font.set_absolute_size(size * f64::from(pango::SCALE));
        if bold {
            font.set_weight(pango::Weight::Bold);
        }
        let layout = pango::Layout::new(&self.context);
        layout.set_font_description(Some(&font));
        layout.set_text(text);
        layout
    }

    fn put(&self, layout: &pango::Layout, x: f32, y: f32) {
        self.snapshot.save();
        self.snapshot.translate(&graphene::Point::new(x, y));
        self.snapshot.append_layout(layout, &self.ink);
        self.snapshot.restore();
    }

    /// Gives back the width.
    fn text(&self, text: &str, x: f32, y: f32, size: f64, bold: bool, side: Side) -> f32 {
        let layout = self.layout(text, size, bold);
        let width = layout.pixel_size().0 as f32;
        let shift = match side {
            Side::Left => 0.0,
            Side::Middle => width / 2.0,
            Side::Right => width,
        };
        self.put(&layout, x - shift, y);
        width
    }

    fn paragraph(&self, text: &str, x: f32, y: f32, width: f32, lines: i32, size: f64) {
        let layout = self.layout(text, size, false);
        layout.set_width((width * pango::SCALE as f32) as i32);
        layout.set_wrap(pango::WrapMode::WordChar);
        layout.set_height(-lines);
        layout.set_ellipsize(pango::EllipsizeMode::End);
        self.put(&layout, x, y);
    }
}

fn plural(count: usize, one: &str, many: &str) -> Option<String> {
    (count > 0).then(|| format!("{count} {}", if count == 1 { one } else { many }))
}

fn days_in(year: i32, month: i32) -> i32 {
    (28..=31).rev().find(|day| glib::DateTime::from_local(year, month, *day, 12, 0, 0.0).is_ok()).unwrap_or(30)
}

pub fn draw(window: &gtk::ApplicationWindow, theme: &Theme, poster: &Poster) -> Option<gdk::Texture> {
    let color = |text: &str, other| gdk::RGBA::parse(text).unwrap_or(other);
    let pen = Pen {
        snapshot: gtk::Snapshot::new(),
        context: window.create_pango_context(),
        ink: color(&theme.foreground, gdk::RGBA::BLACK),
        paper: color(&theme.background, gdk::RGBA::WHITE),
    };
    let totals = &poster.totals;
    pen.fill(0.0, 0.0, WIDTH, HEIGHT, &pen.paper);
    pen.frame(30.0, 30.0, WIDTH - 60.0, HEIGHT - 60.0, 4.0);

    let name = pen.text("folha", MARGIN, 66.0, 44.0, true, Side::Left);
    let when = pen.text(&report::period_name(poster.period), WIDTH - MARGIN, 72.0, 36.0, true, Side::Right);
    pen.stripes(MARGIN + name + 24.0, 74.0, INNER - name - when - 48.0);
    pen.fill(MARGIN, 128.0, INNER, 4.0, &pen.ink);

    pen.text(&duration(totals.seconds), MARGIN - 6.0, 160.0, 150.0, true, Side::Left);
    let books = plural(totals.books.len() - poster.articles, "livro", "livros");
    let articles = plural(poster.articles, "artigo", "artigos");
    let what: Vec<_> = [books, articles].into_iter().flatten().collect();
    pen.text(&format!("de leitura em {}", what.join(" e ")), MARGIN, 312.0, 34.0, false, Side::Left);

    let mut x = MARGIN;
    let (top, height) = (386.0, COVER_HEIGHT as f32);
    for (title, cover) in &poster.covers {
        let width = cover.as_ref().map_or(196.0, |cover| (cover.width() as f32).min(290.0));
        if x + width > WIDTH - MARGIN {
            break;
        }
        pen.fill(x + 9.0, top + 9.0, width, height, &gdk::RGBA::new(pen.ink.red(), pen.ink.green(), pen.ink.blue(), 0.35));
        pen.fill(x, top, width, height, &pen.paper);
        match cover {
            Some(cover) => pen.snapshot.append_texture(cover, &graphene::Rect::new(x, top, width, height)),
            None => pen.paragraph(title, x + 18.0, top + 24.0, width - 36.0, 9, 23.0),
        }
        pen.frame(x, top, width, height, 2.0);
        x += width + 32.0;
    }

    let columns: Vec<(String, f64)> = match poster.period {
        Period::Month(year, month) => (1..=days_in(year, month))
            .map(|day| {
                let name = if day == 1 || day % 5 == 0 { day.to_string() } else { String::new() };
                (name, totals.days.get(&day).copied().unwrap_or(0.0))
            })
            .collect(),
        _ => "JFMAMJJASOND".chars().zip(1..).map(|(name, month)| (name.into(), totals.months.get(&month).copied().unwrap_or(0.0))).collect(),
    };
    let most = columns.iter().map(|(_, seconds)| *seconds).fold(1.0, f64::max);
    let (base, step) = (868.0, INNER / columns.len() as f32);
    for (i, (name, seconds)) in columns.iter().enumerate() {
        let x = MARGIN + step * i as f32;
        let tall = (130.0 * seconds / most) as f32;
        let wide = step * 0.7;
        if tall > 0.0 {
            pen.fill(x + (step - wide) / 2.0, base - tall.max(4.0), wide, tall.max(4.0), &pen.ink);
        }
        pen.text(name, x + step / 2.0, base + 12.0, 21.0, false, Side::Middle);
    }
    pen.fill(MARGIN, base, INNER, 3.0, &pen.ink);

    let finished = totals.books.iter().filter(|book| book.finished).count();
    let facts = [
        ("horário preferido", report::best_hour(totals).unwrap_or_default()),
        ("dia preferido", report::best_day(totals).unwrap_or_default().to_owned()),
        ("maior sessão", duration(totals.longest)),
        ("ritmo", report::pace_text(totals.pace)),
        ("palavras lidas", report::thousands(totals.words)),
        ("chegou ao fim de", plural(finished, "leitura", "leituras").unwrap_or_else(|| "nenhuma ainda".into())),
    ];
    for (i, (name, value)) in facts.iter().enumerate() {
        let (x, y) = (MARGIN + (i % 2) as f32 * INNER / 2.0, 936.0 + (i / 2) as f32 * 88.0);
        pen.text(name, x, y, 23.0, false, Side::Left);
        pen.text(value, x, y + 27.0, 36.0, true, Side::Left);
    }

    pen.fill(MARGIN, 1206.0, INNER, 2.0, &pen.ink);
    match &poster.quote {
        Some((text, from)) => {
            pen.paragraph(&format!("“{text}”"), MARGIN, 1220.0, INNER, 2, 25.0);
            pen.paragraph(&format!("— {from}"), MARGIN, 1279.0, INNER, 1, 21.0);
        }
        None => pen.stripes(MARGIN, 1244.0, INNER),
    }

    let page = graphene::Rect::new(0.0, 0.0, WIDTH, HEIGHT);
    let node: gsk::RenderNode = pen.snapshot.to_node()?;
    Some(window.renderer()?.render_texture(&node, Some(&page)))
}
