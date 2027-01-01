//! Where the reading time went: each session at its day and hour, and the books it went to.

use std::{cell::{Cell, RefCell}, rc::Rc};

use gtk4::{self as gtk, glib, prelude::*};

use crate::{
    lang::tr,
    panel::{clickable, foot, header, hint},
    epub::Part,
    pen::{self, Canvas, Pattern, Pen, Side},
    poster::{days_in, plural},
    report,
    stats::{self, Period, Reading, Totals, duration},
};

/// More books than this share the last piece.
const PIECES: usize = 7;

#[derive(Default)]
struct Facts {
    totals: Totals,
    /// Day since the period began, hour it started and hours it took.
    sessions: Vec<(i32, f32, f32)>,
    /// Name and first day of each division under the days.
    marks: Vec<(String, i32)>,
    days: i32,
    of_book: bool,
    today: Option<i32>,
    paces: Vec<f64>,
    /// Name, seconds and key; the last may gather several.
    pieces: Vec<(String, f64, Option<String>)>,
}

pub struct Time {
    pub widget: gtk::Box,
    name: gtk::Label,
    tabs: gtk::Label,
    canvas: Canvas,
    facts: RefCell<Facts>,
    piece: Cell<usize>,
    hint: gtk::Label,
    /// Whether it shows a single book.
    of_book: Cell<bool>,
}

/// Days from the first of January of year 1, to count between dates.
fn day_number(day: &glib::DateTime) -> i32 {
    let year = day.year() - 1;
    year * 365 + year / 4 - year / 100 + year / 400 + day.day_of_year()
}

fn first_day(period: Period, readings: &[Reading]) -> Option<glib::DateTime> {
    let (year, month) = match period {
        Period::Month(year, month) => (year, month),
        Period::Year(year) => (year, 1),
        Period::Always => {
            let day = glib::DateTime::from_unix_local(readings.first()?.at as i64).ok()?;
            (day.year(), day.month())
        }
    };
    glib::DateTime::from_local(year, month, 1, 12, 0, 0.0).ok()
}

fn facts(period: Period, readings: &[Reading]) -> Facts {
    let totals = stats::totals(readings.iter());
    let now = glib::DateTime::now_local().ok();
    let Some(first) = first_day(period, readings) else { return Facts::default() };
    let start = day_number(&first);
    let today = now.as_ref().map(|now| day_number(now) - start);
    let days = match period {
        Period::Month(year, month) => days_in(year, month),
        Period::Year(year) => if days_in(year, 2) == 29 { 366 } else { 365 },
        Period::Always => today.unwrap_or(0).max(29) + 1,
    };
    // Up to two months there is room for the days.
    let marks = if days <= 62 {
        (0..days).filter_map(|day| Some((first.add_days(day).ok()?.day_of_month().to_string(), day))).collect()
    } else {
        let months = (0..).map_while(|i| first.add_months(i).ok()).map(|month| (month.month(), month.year(), day_number(&month) - start));
        months.take_while(|(.., day)| *day < days).map(|(month, year, day)| {
            let name = &report::month(month)[..3];
            (if month == 1 && period == Period::Always { year.to_string() } else { name.into() }, day)
        }).collect()
    };
    let sessions = stats::sessions(readings).into_iter().filter_map(|(at, seconds)| {
        let day = glib::DateTime::from_unix_local(at as i64).ok()?;
        let hour = day.hour() as f32 + day.minute() as f32 / 60.0;
        Some((day_number(&day) - start, hour, seconds as f32 / 3600.0))
    }).collect();
    let mut pieces: Vec<_> = totals.books.iter().map(|book| (book.title.clone(), book.seconds, Some(book.key.clone()))).collect();
    if pieces.len() > PIECES {
        let rest = pieces.split_off(PIECES - 1);
        pieces.push((t!("{} more", rest.len()), rest.iter().map(|(_, seconds, _)| seconds).sum(), None));
    }
    Facts { sessions, marks, days, today: today.filter(|day| (0..days).contains(day)), paces: stats::daily_paces(readings), pieces, totals, of_book: false }
}

/// When most of the reading happens, in words.
fn habit(totals: &Totals) -> String {
    let parts = [(tr("before dawn"), 0..6), (tr("in the morning"), 6..12), (tr("in the afternoon"), 12..18), (tr("in the evening"), 18..24)];
    let part = parts.into_iter().map(|(name, hours)| (name, totals.hours[hours].iter().sum::<f64>())).max_by(|a, b| a.1.total_cmp(&b.1));
    match part {
        Some((name, seconds)) if totals.sessions > 2 && seconds >= totals.seconds * 0.7 => t!("reading, almost always {}", name),
        Some((name, seconds)) if totals.sessions > 2 && seconds >= totals.seconds * 0.45 => t!("reading, mostly {}", name),
        _ => tr("reading").into(),
    }
}

fn draw(pen: &Pen, width: f32, height: f32, facts: &Facts, piece: usize) {
    let totals = &facts.totals;
    let k = pen.scale;
    let faint = pen.secondary(0.68);
    let big = (height * 0.17).clamp(56.0, 132.0);
    let line = 21.0 * k;
    // Where the numbers stand, whatever the font.
    let stands = big * 0.88;
    pen.write(&duration(totals.seconds), -big * 0.05, stands - pen.stands(big / k, true), big / k, true, Side::Left, &pen.bright);
    let under = big * 1.08;
    pen.write(&habit(totals), 0.0, under, 18.0, false, Side::Left, &faint);
    let sessions = plural(totals.sessions, tr("session"), tr("sessions")).unwrap_or_default();
    let more = t!("{}, the longest {}", sessions, duration(totals.longest));
    pen.write(&more, 0.0, under + line + 4.0, 15.0, false, Side::Left, &faint);

    if width > 720.0 {
        let pace = totals.pace.map_or_else(|| tr("pace: not known yet").into(), |pace| t!("{} words per minute", pace.round()));
        pen.write(&pace, width, big * 0.1, 18.0, true, Side::Right, &pen.accent_text);
        let read = t!("{} words, {}", report::thousands(totals.words), plural(totals.pages, tr("page"), tr("pages")).unwrap_or_default());
        pen.write(&read, width, under + line + 4.0, 15.0, false, Side::Right, &faint);
        if facts.paces.len() > 2 {
            let (low, high) = facts.paces.iter().fold((f64::MAX, 0.0f64), |(low, high), pace| (low.min(*pace), high.max(*pace)));
            let (top, tall) = (big * 0.1 + line + 12.0, (under - big * 0.1 - line - 16.0).max(16.0));
            let step = (280.0 / (facts.paces.len() - 1) as f32).min(28.0);
            let from = width - 5.0 - step * (facts.paces.len() - 1) as f32;
            let points: Vec<_> = facts.paces.iter().enumerate().map(|(i, pace)| {
                (from + step * i as f32, top + tall * (1.0 - ((pace - low) / (high - low).max(1.0)) as f32))
            }).collect();
            pen.line_in(&points, 2.0, &pen.link);
            points.last().inspect(|(x, y)| pen.fill(x - 4.0, y - 4.0, 8.0, 8.0, &pen.accent));
        }
    }

    // The calendar: days across, hours down.
    let names = height - 44.0 * k;
    let strip = names - 38.0;
    let caption = strip - 28.0 * k;
    let (left, top, bottom) = (48.0 * k, under + 2.0 * line + 34.0, caption - 48.0 * k);
    let early = facts.sessions.iter().map(|(_, hour, _)| *hour).fold(6.0, f32::min);
    let from = if early < 6.0 { 0.0 } else { 6.0 };
    let y = |hour: f32| top + (bottom - top) * (hour - from) / (24.0 - from);
    let tall = bottom - top;
    for hour in [0, 6, 12, 18, 24].into_iter().filter(|hour| *hour as f32 >= from) {
        pen.dotted(left, y(hour as f32), width - left);
        pen.write(&format!("{hour}h"), left - 12.0, y(hour as f32) - 9.0 * k, 14.0, false, Side::Right, &faint);
    }
    let step = (width - left) / facts.days.max(1) as f32;
    let gap = if step > 12.0 { step * 0.2 } else { 0.0 };
    if let Some(today) = facts.today.filter(|_| step > 12.0) {
        let tint = if pen.rich { pen::alpha(pen.selection, 0.72) } else { pen.faint(0.07) };
        pen.fill(left + step * today as f32 + gap / 2.0, top, step - gap, tall, &tint);
    }
    for (day, hour, hours) in &facts.sessions {
        let (from, to) = (y(*hour), y((hour + hours).min(24.0)));
        pen.fill(left + step * *day as f32 + gap / 2.0, from, (step - gap).max(3.0), (to - from).max(3.0), &pen.accent);
    }
    let mut free = left;
    for (name, day) in &facts.marks {
        let single = facts.marks.len() == facts.days as usize;
        let x = left + step * (*day as f32 + if single { 0.5 } else { 0.0 });
        let is_today = single && facts.today == Some(*day);
        let layout = pen.layout(name, 14.0, is_today);
        let wide = layout.pixel_size().0 as f32;
        let at = if single { x - wide / 2.0 } else { x };
        if at >= free || is_today {
            pen.put(&layout, at, bottom + 10.0, if is_today { &pen.accent_text } else { &faint });
            free = at + wide + 5.0;
        }
        if is_today {
            pen.fill(at, bottom + 10.0 + 18.0 * k, wide, 2.0, &pen.accent);
        }
    }

    if facts.pieces.is_empty() {
        return;
    }
    pen.write(if facts.of_book { tr("Time per chapter") } else { tr("Where the time went") }, 0.0, caption, 15.0, true, Side::Left, &pen.bright);
    let coats = [None, Some(Pattern::Hatch), Some(Pattern::Columns), Some(Pattern::Gray), Some(Pattern::Dots), Some(Pattern::Lines), Some(Pattern::Fine)];
    let places = places(&facts.pieces, width);
    for (i, (from, to)) in places.iter().copied().enumerate() {
        let wide = to - from;
        let color = pen.series_color(i);
        let tint = if pen.rich { pen::mix(pen.surface, color, 0.24) } else { pen.paper };
        match coats[i % coats.len()] {
            Some(coat) => pen.pattern_in(coat, from, strip, wide, 30.0, color, tint),
            None => pen.fill(from, strip, wide, 30.0, &color),
        }
        pen.frame_in(from, strip, wide, 30.0, 1.0, &color);
        if i == piece {
            pen.fill(from, strip + 34.0, wide, 3.0, &color);
        }
    }
    // The chosen one has its name in full, over any other in the way.
    let long = |i: usize| {
        let (name, seconds, _) = &facts.pieces[i];
        pen.layout(name, 14.0, true).pixel_size().0.max(pen.layout(&duration(*seconds), 14.0, false).pixel_size().0) as f32
    };
    let taken = places.get(piece).map_or((0.0, 0.0), |(from, _)| {
        let from = from.min(width - long(piece)).max(0.0);
        (from, from + long(piece))
    });
    for (i, (from, to)) in places.iter().enumerate() {
        let (name, seconds, _) = &facts.pieces[i];
        let (x, wide, ink) = if i == piece { (taken.0, width, &pen.bright) } else { (*from, to - from - 8.0, &faint) };
        if i != piece && (wide < 52.0 || (x < taken.1 + 10.0 && x + wide.min(long(i)) > taken.0 - 10.0)) {
            continue;
        }
        for (text, y, bold) in [(name.as_str(), names + 2.0, i == piece), (&duration(*seconds), names + 2.0 + 18.0 * k, false)] {
            let layout = pen.layout(text, 14.0, bold);
            layout.set_width(wide as i32 * gtk::pango::SCALE);
            layout.set_ellipsize(gtk::pango::EllipsizeMode::End);
            pen.put(&layout, x, y, ink);
        }
    }
}

/// From and to of each piece of the strip, none too thin to see.
fn places(pieces: &[(String, f64, Option<String>)], width: f32) -> Vec<(f32, f32)> {
    let whole: f64 = pieces.iter().map(|(_, seconds, _)| seconds).sum();
    let (least, gap) = (12.0, 4.0);
    let free = width - (least + gap) * pieces.len() as f32 + gap;
    let mut x = 0.0;
    pieces.iter().map(|(_, seconds, _)| {
        let from = x;
        let to = from + least + free * (seconds / whole.max(1.0)) as f32;
        x = to + gap;
        (from, to)
    }).collect()
}

impl Time {
    pub fn new(open: impl Fn(&str) + 'static) -> Rc<Self> {
        let widget = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical).css_classes(["screen", "panel"]).visible(false).build();
        let (top, name, tabs) = header("");
        tabs.remove_css_class("dim");
        tabs.add_css_class("tabs");
        tabs.set_use_markup(true);
        clickable(&tabs);
        let canvas = Canvas::new(-1, 420);
        canvas.set_vexpand(true);
        canvas.set_focusable(true);
        canvas.set_accessible_role(gtk::AccessibleRole::Img);
        widget.append(&top);
        widget.append(&canvas);
        let hint = foot("status");
        widget.append(&hint);
        let time = Rc::new(Time { widget, name, tabs, canvas, facts: RefCell::default(), piece: Cell::new(0), hint, of_book: Cell::new(false) });
        let weak = Rc::downgrade(&time);
        time.canvas.set_draw(move |pen, width, height| {
            let Some(time) = weak.upgrade() else { return };
            let facts = time.facts.borrow();
            if facts.totals.pages == 0 {
                pen.write(tr("Nothing read here"), 0.0, height * 0.3, 40.0, true, Side::Left, &pen.bright);
                pen.write(tr("the clock starts by itself when you open a book"), 0.0, height * 0.3 + 60.0 * pen.scale, 17.0, false, Side::Left, &pen.secondary(0.68));
                return;
            }
            draw(pen, width, height, &facts, time.piece.get());
        });
        let click = gtk::GestureClick::new();
        let weak = Rc::downgrade(&time);
        click.connect_released(move |_, _, x, y| {
            let Some(time) = weak.upgrade() else { return };
            time.canvas.grab_focus();
            let (width, height) = (time.canvas.width() as f32, time.canvas.height());
            let places = places(&time.facts.borrow().pieces, width);
            let hit = places.iter().position(|(from, to)| (*from..=*to).contains(&(x as f32)));
            if let Some(piece) = hit.filter(|_| y > f64::from(height) - 130.0) {
                time.piece.set(piece);
                time.canvas.queue_draw();
                let key = time.chosen();
                key.inspect(|key| open(key));
            }
        });
        time.canvas.add_controller(click);
        time
    }

    pub fn is_open(&self) -> bool {
        self.widget.is_visible()
    }

    pub fn show(&self, period: Period) {
        let span = period.span();
        let readings: Vec<_> = stats::load(&crate::log::file()).into_iter().filter(|r| r.seconds > 0.0 && span.contains(&r.at)).collect();
        self.facts.replace(facts(period, &readings));
        self.piece.set(0);
        let name = report::period_name(period);
        self.name.set_text(&(name[..1].to_uppercase() + &name[1..]));
        let tab = |name: &str, key: &str, on: bool| if on { format!("<b>[{name}]</b>") } else { format!("<a href='{key}'><b>{key}</b> {name}</a>") };
        self.tabs.set_markup(&[
            tab(tr("month"), "m", matches!(period, Period::Month(..))),
            tab(tr("year"), "a", matches!(period, Period::Year(_))),
            tab(tr("all"), "t", period == Period::Always),
        ].join("   "));
        self.hint.set_markup(&hint(tr("← → change the period · ↑ ↓ choose the book · enter opens · r review · esc back")));
        self.present(&name, false);
    }

    /// One book since it was opened for the first time. `left` is the time to its end.
    pub fn show_book(&self, key: &str, title: &str, left: Option<f64>, chapters: &[Part]) {
        let readings: Vec<_> = stats::load(&crate::log::file()).into_iter().filter(|r| r.seconds > 0.0 && r.book == key).collect();
        let mut facts = facts(Period::Always, &readings);
        let time = |part: &Part| readings.iter().filter(|r| part.files.contains(&r.chapter)).map(|r| r.seconds).sum::<f64>();
        facts.pieces = chapters.iter().map(|part| (part.name.clone(), time(part), None)).filter(|(_, seconds, _)| *seconds > 0.0).collect();
        facts.of_book = true;
        self.facts.replace(facts);
        self.piece.set(0);
        self.name.set_text(title);
        self.tabs.set_text(&left.map_or(String::new(), |left| t!("~{} to the end", duration(left))));
        self.hint.set_markup(&hint(tr("↑ ↓ choose the chapter · esc back")));
        self.present(title, true);
    }

    pub fn is_of_book(&self) -> bool {
        self.of_book.get()
    }

    fn present(&self, name: &str, of_book: bool) {
        self.of_book.set(of_book);
        let totals = &self.facts.borrow().totals;
        let spoken = format!("{name}: {}, {}", duration(totals.seconds), report::pace_text(totals.pace));
        self.canvas.update_property(&[gtk::accessible::Property::Label(&spoken)]);
        self.widget.set_visible(true);
        self.focus();
        self.canvas.queue_draw();
    }

    pub fn focus(&self) {
        self.widget.set_can_focus(true);
        self.canvas.grab_focus();
    }

    pub fn step(&self, step: isize) {
        let last = self.facts.borrow().pieces.len().saturating_sub(1);
        self.piece.set(self.piece.get().saturating_add_signed(step).min(last));
        self.canvas.queue_draw();
    }

    /// The chosen book's key.
    pub fn chosen(&self) -> Option<String> {
        self.facts.borrow().pieces.get(self.piece.get())?.2.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_days_across_years() {
        let day = |year, month, day| day_number(&glib::DateTime::from_local(year, month, day, 12, 0, 0.0).unwrap());
        assert_eq!(day(2027, 1, 1) - day(2026, 12, 23), 9);
        assert_eq!(day(2028, 3, 1) - day(2028, 2, 1), 29);
        assert_eq!(day(2029, 1, 1) - day(2028, 1, 1), 366);
    }

    #[test]
    fn the_strip_fills_the_width() {
        let pieces = [("a".to_owned(), 5000.0, None), ("b".to_owned(), 1.0, None)];
        let places = places(&pieces, 500.0);
        assert!((places[1].1 - 500.0).abs() < 0.1 && places[1].1 - places[1].0 >= 12.0, "{places:?}");
    }
}
