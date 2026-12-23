//! The statistics screen, as rows for a panel.

use gtk4::glib;

use crate::{panel::Row, stats::{Period, Reading, Totals, duration, totals}};

const MONTHS: [&str; 12] = [
    "janeiro", "fevereiro", "março", "abril", "maio", "junho", "julho", "agosto", "setembro", "outubro", "novembro", "dezembro",
];
pub const WEEKDAYS: [&str; 7] = ["segunda", "terça", "quarta", "quinta", "sexta", "sábado", "domingo"];

pub fn period_name(period: Period) -> String {
    match period {
        Period::Month(year, month) => format!("{} de {year}", MONTHS[month as usize - 1]),
        Period::Year(year) => year.to_string(),
        Period::Always => "desde o começo".into(),
    }
}

/// 12345 as "12.345".
pub fn thousands(number: f64) -> String {
    let digits = (number.round() as u64).to_string();
    let mut text = String::new();
    for (i, digit) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            text.push('.');
        }
        text.push(digit);
    }
    text
}

fn peak(values: &[f64]) -> Option<usize> {
    let peak = values.iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1))?;
    (*peak.1 > 0.0).then_some(peak.0)
}

pub fn best_hour(totals: &Totals) -> Option<String> {
    peak(&totals.hours).map(|hour| format!("{hour}h"))
}

pub fn best_day(totals: &Totals) -> Option<&'static str> {
    peak(&totals.weekdays).map(|day| WEEKDAYS[day])
}

pub fn pace_text(pace: Option<f64>) -> String {
    pace.map_or_else(|| "ainda não sei".into(), |pace| format!("{pace:.0} palavras/min"))
}

fn fact(section: &str, name: &str, value: String) -> Row {
    Row { text: name.into(), detail: value, section: section.into(), ..Row::default() }
}

fn bars(section: &str, values: impl Iterator<Item = (String, f64)>) -> Vec<Row> {
    let values: Vec<_> = values.collect();
    let most = values.iter().map(|(_, seconds)| *seconds).fold(1.0, f64::max);
    let row = |(name, seconds): (String, f64)| Row {
        text: glib::markup_escape_text(&name).into(),
        detail: if seconds > 0.0 { duration(seconds) } else { "·".into() },
        section: section.into(),
        bar: Some(100.0 * seconds / most),
        ..Row::default()
    };
    values.into_iter().map(row).collect()
}

fn summary(section: &str, totals: &Totals) -> Vec<Row> {
    vec![
        fact(section, "Tempo de leitura", duration(totals.seconds)),
        fact(section, "Ritmo", pace_text(totals.pace)),
        fact(section, "Palavras", thousands(totals.words)),
        fact(section, "Páginas", thousands(totals.pages as f64)),
        fact(section, "Sessões", totals.sessions.to_string()),
        fact(section, "Maior sessão", duration(totals.longest)),
    ]
}

/// Rows for a period, and the book each one opens.
pub fn general(readings: &[Reading], period: Period) -> (Vec<Row>, Vec<Option<String>>) {
    let totals = totals(readings.iter().filter(|r| period.has(r.at)));
    if totals.pages == 0 {
        return (vec![], vec![]);
    }
    let mut rows = summary(&period_name(period), &totals);
    let mut books = vec![None; rows.len()];
    rows.extend(bars("Livros e artigos", totals.books.iter().map(|book| (book.title.clone(), book.seconds))));
    books.extend(totals.books.iter().map(|book| Some(book.key.clone())));
    let parts = [("Madrugada", 0..6), ("Manhã", 6..12), ("Tarde", 12..18), ("Noite", 18..24)];
    rows.extend(bars("Horário", parts.into_iter().map(|(name, hours)| (name.into(), totals.hours[hours].iter().sum()))));
    rows.extend(bars("Dia da semana", WEEKDAYS.iter().zip(totals.weekdays).map(|(name, seconds)| ((*name).into(), seconds))));
    if let Period::Year(_) = period {
        let month = |i: usize| totals.months.get(&(i as i32 + 1)).copied().unwrap_or(0.0);
        rows.extend(bars("Mês", MONTHS.iter().enumerate().map(|(i, name)| ((*name).into(), month(i)))));
    }
    books.resize(rows.len(), None);
    (rows, books)
}

/// Rows for one book. `left` is the time to its end; `chapters` are names with the files they span.
pub fn book(readings: &[Reading], key: &str, pace: Option<f64>, left: Option<f64>, chapters: &[(String, std::ops::RangeInclusive<usize>)]) -> Vec<Row> {
    let totals = totals(readings.iter().filter(|r| r.book == key));
    if totals.pages == 0 {
        return vec![];
    }
    let mut rows = summary("No total", &Totals { pace, ..totals });
    if let Some(left) = left {
        rows.insert(1, fact("No total", "Falta mais ou menos", duration(left)));
    }
    let time = |files: &std::ops::RangeInclusive<usize>| -> f64 {
        readings.iter().filter(|r| r.book == key && files.contains(&r.chapter)).map(|r| r.seconds).sum()
    };
    let read = chapters.iter().map(|(name, files)| (name.clone(), time(files))).filter(|(_, seconds)| *seconds > 0.0);
    rows.extend(bars("Tempo por capítulo", read));
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_numbers_and_periods() {
        assert_eq!([0.0, 999.0, 1234567.0].map(thousands), ["0", "999", "1.234.567"]);
        assert_eq!(period_name(Period::Month(2026, 3)), "março de 2026");
        assert!(general(&[], Period::Always).0.is_empty());
    }
}
