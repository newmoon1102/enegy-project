use std::collections::BTreeMap;

use chrono::{Datelike, NaiveDate, Timelike};

use crate::{Error, Reading};

#[derive(Debug, Clone, PartialEq)]
pub struct MonthTotal {
    pub year: i32,
    pub month: u32,
    pub kwh: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Season {
    Winter,
    Spring,
    Summer,
    Autumn,
}

impl Season {
    /// Northern-hemisphere meteorological seasons.
    pub fn of_month(month: u32) -> Season {
        match month {
            12 | 1 | 2 => Season::Winter,
            3..=5 => Season::Spring,
            6..=8 => Season::Summer,
            _ => Season::Autumn,
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Season::Winter => "Winter (Dec-Feb)",
            Season::Spring => "Spring (Mar-May)",
            Season::Summer => "Summer (Jun-Aug)",
            Season::Autumn => "Autumn (Sep-Nov)",
        }
    }
}

pub fn days_in_month(year: i32, month: u32) -> u32 {
    let (ny, nm) = if month == 12 { (year + 1, 1) } else { (year, month + 1) };
    let first = NaiveDate::from_ymd_opt(year, month, 1).expect("valid month");
    let next = NaiveDate::from_ymd_opt(ny, nm, 1).expect("valid month");
    (next - first).num_days() as u32
}

/// Sort by timestamp and keep the last value for duplicate timestamps
/// (same semantics as `INSERT OR REPLACE` in the database).
pub fn dedupe(readings: &[Reading]) -> Vec<Reading> {
    let map: BTreeMap<_, _> = readings.iter().map(|r| (r.ts, r.kwh)).collect();
    map.into_iter().map(|(ts, kwh)| Reading { ts, kwh }).collect()
}

/// Sum readings per calendar month.
///
/// * Months covered by < 95% of their hours at the start/end of the data are
///   dropped (partial months).
/// * Months with 95-100% coverage are scaled up to a full month.
/// * A gap in the middle of the series is an error.
pub fn monthly_totals(readings: &[Reading]) -> Result<Vec<MonthTotal>, Error> {
    if readings.is_empty() {
        return Err(Error::NoData);
    }
    let mut acc: BTreeMap<(i32, u32), (f64, u32)> = BTreeMap::new();
    for r in &dedupe(readings) {
        let e = acc.entry((r.ts.year(), r.ts.month())).or_insert((0.0, 0));
        e.0 += r.kwh;
        e.1 += 1;
    }
    let complete = |(y, m): (i32, u32), hours: u32| hours as f64 >= 0.95 * (days_in_month(y, m) * 24) as f64;

    let mut keys: Vec<(i32, u32)> = acc.keys().copied().collect();
    while let Some(&k) = keys.first() {
        if complete(k, acc[&k].1) { break; }
        keys.remove(0);
    }
    while let Some(&k) = keys.last() {
        if complete(k, acc[&k].1) { break; }
        keys.pop();
    }
    if keys.is_empty() {
        return Err(Error::NoData);
    }

    let mut out = Vec::new();
    let (mut y, mut m) = keys[0];
    let last = *keys.last().unwrap();
    loop {
        let (sum, hours) = *acc.get(&(y, m)).ok_or(Error::Gap { year: y, month: m })?;
        if !complete((y, m), hours) {
            return Err(Error::Gap { year: y, month: m });
        }
        let expected = (days_in_month(y, m) * 24) as f64;
        out.push(MonthTotal { year: y, month: m, kwh: sum * expected / hours as f64 });
        if (y, m) == last { break; }
        if m == 12 { y += 1; m = 1 } else { m += 1 }
    }
    Ok(out)
}

/// Average monthly consumption for each season.
pub fn seasonal_averages(monthly: &[MonthTotal]) -> Vec<(Season, f64)> {
    let mut acc: BTreeMap<Season, (f64, u32)> = BTreeMap::new();
    for m in monthly {
        let e = acc.entry(Season::of_month(m.month)).or_insert((0.0, 0));
        e.0 += m.kwh;
        e.1 += 1;
    }
    acc.into_iter().map(|(s, (sum, n))| (s, sum / n as f64)).collect()
}

/// Average kWh for each hour of the day (index 0..24).
pub fn hourly_profile(readings: &[Reading]) -> [f64; 24] {
    let mut sum = [0.0; 24];
    let mut n = [0u32; 24];
    for r in &dedupe(readings) {
        let h = r.ts.hour() as usize;
        sum[h] += r.kwh;
        n[h] += 1;
    }
    let mut out = [0.0; 24];
    for h in 0..24 {
        if n[h] > 0 { out[h] = sum[h] / n[h] as f64; }
    }
    out
}

/// Daily totals; days with fewer than 24 readings are skipped.
pub fn daily_totals(readings: &[Reading]) -> BTreeMap<NaiveDate, f64> {
    let mut acc: BTreeMap<NaiveDate, (f64, u32)> = BTreeMap::new();
    for r in &dedupe(readings) {
        let e = acc.entry(r.ts.date()).or_insert((0.0, 0));
        e.0 += r.kwh;
        e.1 += 1;
    }
    acc.into_iter().filter(|(_, (_, n))| *n == 24).map(|(d, (s, _))| (d, s)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDateTime;

    fn hours(year: i32, month: u32, count: u32, kwh: f64) -> Vec<Reading> {
        let start = NaiveDate::from_ymd_opt(year, month, 1).unwrap().and_hms_opt(0, 0, 0).unwrap();
        (0..count)
            .map(|i| Reading { ts: start + chrono::Duration::hours(i as i64), kwh })
            .collect()
    }

    #[test]
    fn drops_partial_edges_and_sums() {
        let mut r = hours(2024, 1, 100, 1.0); // partial
        r.extend(hours(2024, 2, 29 * 24, 1.0));
        r.extend(hours(2024, 3, 31 * 24, 2.0));
        r.extend(hours(2024, 4, 10, 1.0)); // partial
        let m = monthly_totals(&r).unwrap();
        assert_eq!(m.len(), 2);
        assert_eq!((m[0].year, m[0].month), (2024, 2));
        assert!((m[0].kwh - 696.0).abs() < 1e-9);
        assert!((m[1].kwh - 1488.0).abs() < 1e-9);
    }

    #[test]
    fn interior_gap_is_error() {
        let mut r = hours(2024, 1, 31 * 24, 1.0);
        r.extend(hours(2024, 3, 31 * 24, 1.0));
        assert_eq!(monthly_totals(&r), Err(Error::Gap { year: 2024, month: 2 }));
    }

    #[test]
    fn duplicates_do_not_count_as_coverage() {
        // Half of January written twice must not look like a full month.
        let mut r = hours(2024, 1, 372, 1.0);
        r.extend(hours(2024, 1, 372, 1.0));
        r.extend(hours(2024, 2, 29 * 24, 1.0));
        let m = monthly_totals(&r).unwrap();
        assert_eq!(m.len(), 1);
        assert_eq!((m[0].year, m[0].month), (2024, 2));
    }

    #[test]
    fn daily_and_hourly_ignore_duplicates() {
        let mut r = hours(2024, 1, 24, 1.0);
        r.extend(hours(2024, 1, 24, 1.0)); // every hour of day 1 twice
        let d = daily_totals(&r);
        assert_eq!(d.len(), 1);
        assert!((d.values().next().unwrap() - 24.0).abs() < 1e-9);
        assert!(hourly_profile(&r).iter().all(|v| (v - 1.0).abs() < 1e-9));
    }

    #[test]
    fn dedupe_keeps_last_and_sorts() {
        let mut r = hours(2024, 1, 3, 1.0);
        r.push(Reading { ts: r[1].ts, kwh: 9.0 });
        let d = dedupe(&r);
        assert_eq!(d.len(), 3);
        assert_eq!(d[1].kwh, 9.0);
    }

    #[test]
    fn seasons() {
        assert_eq!(Season::of_month(12), Season::Winter);
        assert_eq!(Season::of_month(7), Season::Summer);
        let _: Option<NaiveDateTime> = None;
    }
}
