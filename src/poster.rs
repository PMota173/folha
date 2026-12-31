//! A month or a year of reading on one printed page.

use gtk4::{self as gtk, gdk, glib, graphene, gsk, prelude::*};

use crate::{lang::tr, pen::{Pen, Side}, report, stats::{Period, Totals, duration}, theme::Theme};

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

fn stripes(pen: &Pen, x: f32, y: f32, width: f32) {
    let color = if pen.rich { &pen.accent } else { &pen.ink };
    (0..5).for_each(|i| pen.fill(x, y + 7.0 * i as f32, width, 2.0, color));
}

pub fn plural(count: usize, one: &str, many: &str) -> Option<String> {
    (count > 0).then(|| format!("{count} {}", if count == 1 { one } else { many }))
}

pub fn days_in(year: i32, month: i32) -> i32 {
    (28..=31).rev().find(|day| glib::DateTime::from_local(year, month, *day, 12, 0, 0.0).is_ok()).unwrap_or(30)
}

pub fn draw(window: &gtk::ApplicationWindow, theme: &Theme, poster: &Poster) -> Option<gdk::Texture> {
    let pen = Pen::for_picture(window, theme);
    let totals = &poster.totals;
    let rule = if pen.rich { pen.muted } else { pen.ink };
    pen.fill(0.0, 0.0, WIDTH, HEIGHT, &pen.paper);
    pen.frame_in(30.0, 30.0, WIDTH - 60.0, HEIGHT - 60.0, 4.0, &pen.accent);

    let name = pen.write("folha", MARGIN, 66.0, 44.0, true, Side::Left, &pen.accent_text);
    let when = pen.write(&report::period_name(poster.period), WIDTH - MARGIN, 72.0, 36.0, true, Side::Right, &pen.bright);
    stripes(&pen, MARGIN + name + 24.0, 74.0, INNER - name - when - 48.0);
    pen.fill(MARGIN, 128.0, INNER, 4.0, &rule);

    pen.write(&duration(totals.seconds), MARGIN - 6.0, 284.0 - pen.stands(150.0, true), 150.0, true, Side::Left, &pen.bright);
    let books = plural(totals.books.len() - poster.articles, tr("book"), tr("books"));
    let articles = plural(poster.articles, tr("article"), tr("articles"));
    let what: Vec<_> = [books, articles].into_iter().flatten().collect();
    pen.write(&t!("of reading in {}", what.join(tr(" and "))), MARGIN, 312.0, 34.0, false, Side::Left, &pen.secondary(1.0));

    let mut x = MARGIN;
    let (top, height) = (386.0, COVER_HEIGHT as f32);
    for (title, cover) in &poster.covers {
        let width = cover.as_ref().map_or(196.0, |cover| (cover.width() as f32).min(290.0));
        if x + width > WIDTH - MARGIN {
            break;
        }
        pen.fill(x + 9.0, top + 9.0, width, height, &pen.subtle(0.35));
        pen.fill(x, top, width, height, if pen.rich && cover.is_none() { &pen.surface } else { &pen.paper });
        match cover {
            Some(cover) => pen.snapshot.append_texture(cover, &graphene::Rect::new(x, top, width, height)),
            None => pen.paragraph_in(title, x + 18.0, top + 24.0, width - 36.0, 9, 23.0, false, &pen.bright),
        }
        pen.frame_in(x, top, width, height, 2.0, &rule);
        x += width + 32.0;
    }

    let columns: Vec<(String, f64)> = match poster.period {
        Period::Month(year, month) => (1..=days_in(year, month))
            .map(|day| {
                let name = if day == 1 || day % 5 == 0 { day.to_string() } else { String::new() };
                (name, totals.days.get(&day).copied().unwrap_or(0.0))
            })
            .collect(),
        _ => (1..=12).map(|month| (report::month(month)[..1].to_uppercase(), totals.months.get(&month).copied().unwrap_or(0.0))).collect(),
    };
    let most = columns.iter().map(|(_, seconds)| *seconds).fold(1.0, f64::max);
    let (base, step) = (868.0, INNER / columns.len() as f32);
    for (i, (name, seconds)) in columns.iter().enumerate() {
        let x = MARGIN + step * i as f32;
        let tall = (130.0 * seconds / most) as f32;
        let wide = step * 0.7;
        if tall > 0.0 {
            pen.fill(x + (step - wide) / 2.0, base - tall.max(4.0), wide, tall.max(4.0), &pen.accent);
        }
        pen.write(name, x + step / 2.0, base + 12.0, 21.0, false, Side::Middle, &pen.secondary(1.0));
    }
    pen.fill(MARGIN, base, INNER, 3.0, &rule);

    let finished = totals.books.iter().filter(|book| book.finished).count();
    let facts = [
        (tr("favorite hour"), report::best_hour(totals).unwrap_or_default()),
        (tr("favorite day"), report::best_day(totals).unwrap_or_default().to_owned()),
        (tr("longest session"), duration(totals.longest)),
        (tr("pace"), report::pace_text(totals.pace)),
        (tr("words read"), report::thousands(totals.words)),
        (tr("finished"), plural(finished, tr("book or article"), tr("books and articles")).unwrap_or_else(|| tr("nothing yet").into())),
    ];
    for (i, (name, value)) in facts.iter().enumerate() {
        let (x, y) = (MARGIN + (i % 2) as f32 * INNER / 2.0, 936.0 + (i / 2) as f32 * 88.0);
        pen.write(name, x, y, 23.0, false, Side::Left, &pen.secondary(1.0));
        pen.write(value, x, y + 27.0, 36.0, true, Side::Left, &pen.bright);
    }

    pen.fill(MARGIN, 1206.0, INNER, 2.0, &rule);
    match &poster.quote {
        Some((text, from)) => {
            pen.paragraph(&format!("“{text}”"), MARGIN, 1213.0, INNER, 2, 23.0, false);
            pen.paragraph_in(&format!("— {from}"), MARGIN, 1277.0, INNER, 1, 20.0, false, &pen.accent_text);
        }
        None => stripes(&pen, MARGIN, 1244.0, INNER),
    }

    let page = graphene::Rect::new(0.0, 0.0, WIDTH, HEIGHT);
    let node: gsk::RenderNode = pen.snapshot.to_node()?;
    Some(window.renderer()?.render_texture(&node, Some(&page)))
}
