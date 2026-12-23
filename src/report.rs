//! Numbers and periods in words.

use gtk4::glib;

use crate::{lang::{self, tr}, stats::{Period, Totals}};

const MONTHS: [[&str; 12]; 3] = [
    ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"],
    ["janeiro", "fevereiro", "março", "abril", "maio", "junho", "julho", "agosto", "setembro", "outubro", "novembro", "dezembro"],
    ["enero", "febrero", "marzo", "abril", "mayo", "junio", "julio", "agosto", "septiembre", "octubre", "noviembre", "diciembre"],
];
const WEEKDAYS: [[&str; 7]; 3] = [
    ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"],
    ["segunda", "terça", "quarta", "quinta", "sexta", "sábado", "domingo"],
    ["lunes", "martes", "miércoles", "jueves", "viernes", "sábado", "domingo"],
];

/// From 1 to 12.
pub fn month(month: i32) -> &'static str {
    lang::pick(MONTHS)[month as usize - 1]
}

/// Monday is 0.
pub fn weekday(day: usize) -> &'static str {
    lang::pick(WEEKDAYS)[day]
}

pub fn period_name(period: Period) -> String {
    match period {
        Period::Month(year, month) => lang::pick(["{} {}", "{} de {}", "{} de {}"]).replacen("{}", self::month(month), 1).replacen("{}", &year.to_string(), 1),
        Period::Year(year) => year.to_string(),
        Period::Always => tr("since the beginning").into(),
    }
}

/// The day of a moment in Unix seconds, with the year if it isn't this one.
pub fn day(at: u64) -> String {
    let Ok(day) = glib::DateTime::from_unix_local(at as i64) else { return String::new() };
    let (number, month) = (day.day_of_month(), month(day.month()));
    let text = lang::pick([format!("{month} {number}"), format!("{number} de {month}"), format!("{number} de {month}")]);
    match glib::DateTime::now_local() {
        Ok(now) if now.year() == day.year() => text,
        _ => text + lang::pick([", ", " de ", " de "]) + &day.year().to_string(),
    }
}

/// 12345 as "12,345".
pub fn thousands(number: f64) -> String {
    let digits = (number.round() as u64).to_string();
    let mut text = String::new();
    for (i, digit) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            text += lang::pick([",", ".", "."]);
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
    peak(&totals.weekdays).map(|day| weekday(day))
}

pub fn pace_text(pace: Option<f64>) -> String {
    pace.map_or_else(|| tr("not known yet").into(), |pace| t!("{} words/min", pace.round()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_numbers_and_periods() {
        assert_eq!([0.0, 999.0, 1234567.0].map(thousands), ["0", "999", "1,234,567"]);
        assert_eq!(period_name(Period::Month(2026, 3)), "March 2026");
    }
}
