//! What the reading log means. The log is raw, so these rules can change without losing anything.

use std::{collections::BTreeMap, fs, ops::Range, path::Path};

use gtk4::glib;
use serde_json::Value;

/// Words per minute, until there is enough reading to know better.
pub const USUAL_PACE: f64 = 200.0;
/// Pages needed before a pace is worth showing.
const ENOUGH_PAGES: usize = 5;
/// A longer pause starts another session.
const PAUSE: f64 = 600.0;

/// One page, with only the time that counts as reading.
#[derive(Clone, Debug)]
pub struct Reading {
    /// When it ended.
    pub at: u64,
    pub book: String,
    pub title: String,
    pub chapter: usize,
    pub seconds: f64,
    pub words: f64,
    pub percent: f64,
    /// Words per minute, for the pages fit to measure it.
    pace: Option<f64>,
    started: f64,
}

fn median(mut values: Vec<f64>) -> Option<f64> {
    values.sort_by(f64::total_cmp);
    let middle = values.len() / 2;
    Some(if values.len() % 2 == 1 { values[middle] } else { (values.get(middle.checked_sub(1)?)? + values[middle]) / 2.0 })
}

/// shortcut: reads the whole log each time, fine for years of reading; keep monthly totals if it gets slow.
pub fn load(file: &Path) -> Vec<Reading> {
    clean(&fs::read_to_string(file).unwrap_or_default())
}

fn clean(log: &str) -> Vec<Reading> {
    let visits: Vec<Value> = log.lines().filter_map(|line| serde_json::from_str(line).ok()).collect();
    let number = |visit: &Value, name: &str| visit[name].as_f64().unwrap_or(0.0);
    // Only pages of plain text tell the pace: code and figures take their own time.
    let measured = |visit: &Value| {
        let (words, seconds) = (number(visit, "words"), number(visit, "seconds"));
        let text = words >= 60.0 && number(visit, "code") <= words * 0.2 && number(visit, "figures") <= 1.0;
        Some(words / seconds * 60.0).filter(|pace| text && (60.0..=800.0).contains(pace))
    };
    let pace = median(visits.iter().filter_map(measured).collect()).unwrap_or(USUAL_PACE);
    let mut readings: Vec<_> = visits
        .iter()
        .map(|visit| {
            let (words, code, spent) = (number(visit, "words"), number(visit, "code"), number(visit, "seconds"));
            let expected = expected(words, code, number(visit, "figures"), pace);
            // Much faster than usual is leafing through; much slower is having left it open.
            let leafed = words + code >= 30.0 && spent < expected / 4.0;
            let limit = (expected * 3.0).max(60.0);
            let at = visit["at"].as_u64().unwrap_or(0);
            Reading {
                at,
                book: visit["book"].as_str().unwrap_or_default().into(),
                title: visit["title"].as_str().unwrap_or_default().into(),
                chapter: visit["place"][0].as_u64().unwrap_or(0) as usize,
                seconds: if leafed { 0.0 } else { spent.min(limit) },
                words: if leafed { 0.0 } else { words + code },
                percent: number(visit, "percent"),
                pace: measured(visit).filter(|_| !leafed && spent <= limit),
                started: at as f64 - spent,
            }
        })
        .collect();
    readings.sort_by_key(|reading| reading.at);
    readings
}

/// Seconds a stretch of the book should take.
pub fn expected(words: f64, code: f64, figures: f64, pace: f64) -> f64 {
    // Code reads slower than text, and a figure asks for a look.
    (words + code / 0.6) / pace * 60.0 + figures * 20.0
}

/// Words per minute in a book, or in everything while the book has few pages. `None` when it is too early to tell.
pub fn pace(readings: &[Reading], book: Option<&str>) -> Option<f64> {
    let of = |book: Option<&str>| {
        let paces: Vec<_> = readings.iter().filter(|r| book.is_none_or(|book| r.book == book)).filter_map(|r| r.pace).collect();
        if paces.len() >= ENOUGH_PAGES { median(paces) } else { None }
    };
    of(book).or_else(|| of(None))
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Period {
    Month(i32, i32),
    Year(i32),
    Always,
}

impl Period {
    pub fn this_month() -> Self {
        glib::DateTime::now_local().map_or(Period::Always, |now| Period::Month(now.year(), now.month()))
    }

    pub fn year(self) -> Self {
        match (self, Self::this_month()) {
            (Period::Month(year, _), _) | (Period::Year(year), _) | (_, Period::Month(year, _)) => Period::Year(year),
            _ => self,
        }
    }

    pub fn moved(self, step: i32) -> Self {
        match self {
            Period::Month(year, month) => {
                let months = year * 12 + month - 1 + step;
                Period::Month(months.div_euclid(12), months.rem_euclid(12) + 1)
            }
            Period::Year(year) => Period::Year(year + step),
            Period::Always => self,
        }
    }

    /// From its first second to the one after its last. Finding the date of each visit instead is slow with years of them.
    pub fn span(self) -> Range<u64> {
        let start = |year, month| glib::DateTime::from_local(year, month, 1, 0, 0, 0.0).map_or(0, |day| day.to_unix().max(0) as u64);
        match (self, self.moved(1)) {
            (Period::Month(year, month), Period::Month(next, after)) => start(year, month)..start(next, after),
            (Period::Year(year), _) => start(year, 1)..start(year + 1, 1),
            // The last year GLib knows.
            _ => 0..start(9999, 1),
        }
    }
}

/// When each session started and how long was really read in it.
pub fn sessions(readings: &[Reading]) -> Vec<(f64, f64)> {
    let mut sessions: Vec<(f64, f64)> = vec![];
    let mut last = f64::NEG_INFINITY;
    for reading in readings.iter().filter(|r| r.seconds > 0.0) {
        match sessions.last_mut().filter(|_| reading.started - last <= PAUSE) {
            Some((_, seconds)) => *seconds += reading.seconds,
            None => sessions.push((reading.started, reading.seconds)),
        }
        last = reading.at as f64;
    }
    sessions
}

/// The pace of each day with enough pages to tell.
pub fn daily_paces(readings: &[Reading]) -> Vec<f64> {
    let mut days: BTreeMap<(i32, i32), Vec<f64>> = BTreeMap::new();
    for reading in readings {
        if let (Some(pace), Ok(day)) = (reading.pace, glib::DateTime::from_unix_local(reading.at as i64)) {
            days.entry((day.year(), day.day_of_year())).or_default().push(pace);
        }
    }
    days.into_values().filter(|paces| paces.len() >= 3).filter_map(median).collect()
}

#[derive(Default, Debug)]
pub struct Book {
    pub key: String,
    pub title: String,
    pub seconds: f64,
    pub finished: bool,
}

#[derive(Default, Debug)]
pub struct Totals {
    pub seconds: f64,
    pub words: f64,
    pub pages: usize,
    pub pace: Option<f64>,
    pub sessions: usize,
    pub longest: f64,
    /// Seconds by hour of the day, and by day of the week from Monday.
    pub hours: [f64; 24],
    pub weekdays: [f64; 7],
    /// Seconds by day of the month and by month, from 1.
    pub days: BTreeMap<i32, f64>,
    pub months: BTreeMap<i32, f64>,
    /// Longest read first.
    pub books: Vec<Book>,
    pub chapters: BTreeMap<usize, f64>,
}

pub fn totals<'a>(readings: impl Iterator<Item = &'a Reading>) -> Totals {
    let readings: Vec<Reading> = readings.filter(|r| r.seconds > 0.0).cloned().collect();
    let mut totals = Totals { pages: readings.len(), pace: pace(&readings, None), ..Totals::default() };
    let (mut last, mut session) = (f64::NEG_INFINITY, 0.0);
    for reading in &readings {
        totals.seconds += reading.seconds;
        totals.words += reading.words;
        if reading.started - last > PAUSE {
            totals.sessions += 1;
            session = 0.0;
        }
        session += reading.seconds;
        totals.longest = totals.longest.max(session);
        last = reading.at as f64;
        if let Ok(day) = glib::DateTime::from_unix_local(reading.started as i64) {
            totals.hours[day.hour() as usize] += reading.seconds;
            totals.weekdays[day.day_of_week() as usize - 1] += reading.seconds;
            *totals.days.entry(day.day_of_month()).or_default() += reading.seconds;
            *totals.months.entry(day.month()).or_default() += reading.seconds;
        }
        *totals.chapters.entry(reading.chapter).or_default() += reading.seconds;
        let i = totals.books.iter().position(|book| book.key == reading.book).unwrap_or_else(|| {
            totals.books.push(Book { key: reading.book.clone(), title: reading.title.clone(), ..Book::default() });
            totals.books.len() - 1
        });
        totals.books[i].seconds += reading.seconds;
        // The last pages are often an index or an advertisement.
        totals.books[i].finished |= reading.percent >= 95.0;
    }
    totals.books.sort_by(|a, b| b.seconds.total_cmp(&a.seconds));
    totals
}

/// "3h 05" or "12 min".
pub fn duration(seconds: f64) -> String {
    let minutes = (seconds / 60.0).round() as u64;
    match minutes {
        0 if seconds > 0.0 => "<1 min".into(),
        0..60 => format!("{minutes} min"),
        _ => format!("{}h {:02}", minutes / 60, minutes % 60),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn visit(at: u64, book: &str, words: u64, code: u64, seconds: f64) -> String {
        json!({ "at": at, "book": book, "title": book, "place": [2, 0], "words": words, "code": code, "figures": 0,
            "seconds": seconds, "percent": 96.0 }).to_string() + "\n"
    }

    #[test]
    fn ignores_leafing_and_forgotten_pages() {
        let start = 1_800_000_000;
        let mut log: String = (0..9).map(|i| visit(start + i * 80, "a", 240, 0, 60.0 + i as f64)).collect();
        log += &visit(start + 900, "a", 240, 0, 2.0);
        log += &visit(start + 9000, "a", 240, 0, 7000.0);
        log += &visit(start + 20000, "b", 10, 90, 50.0);
        log += "linha estragada\n";
        let readings = clean(&log);
        let pace = pace(&readings, Some("a")).unwrap();
        assert!((220.0..=240.0).contains(&pace), "{pace}");
        assert_eq!(readings[9].seconds, 0.0);
        assert!((150.0..220.0).contains(&readings[10].seconds), "{}", readings[10].seconds);
        assert_eq!(super::pace(&readings, Some("b")), Some(pace));

        let totals = totals(readings.iter());
        assert_eq!((totals.pages, totals.books.len(), totals.books[0].title.as_str()), (11, 2, "a"));
        assert!(totals.books[0].finished);
        assert_eq!(totals.sessions, 3);
        let sessions = sessions(&readings);
        assert_eq!(sessions.len(), 3);
        assert!((sessions.iter().map(|(_, seconds)| seconds).sum::<f64>() - totals.seconds).abs() < 0.01);
        assert_eq!(daily_paces(&readings).len(), 1);
        assert!((totals.hours.iter().sum::<f64>() - totals.seconds).abs() < 0.01);
        assert_eq!(super::pace(&readings[..3], None), None);
    }

    #[test]
    fn walks_through_periods() {
        let december = Period::Month(2026, 12).span();
        assert_eq!(december.end, Period::Month(2027, 1).span().start);
        assert_eq!(december.end, Period::Year(2026).span().end);
        let day = |at: u64| glib::DateTime::from_unix_local(at as i64).unwrap().format("%F %T").unwrap();
        assert_eq!((day(december.start), day(december.end - 1)), ("2026-12-01 00:00:00".into(), "2026-12-31 23:59:59".into()));
        assert!(Period::Always.span().contains(&december.start));
        assert_eq!(Period::Month(2026, 12).moved(1), Period::Month(2027, 1));
        assert_eq!(Period::Month(2026, 1).moved(-1), Period::Month(2025, 12));
        assert_eq!([20.0, 60.0 * 42.0, 3600.0 * 3.0 + 300.0].map(duration), ["<1 min", "42 min", "3h 05"]);
    }
}
