//! Deterministic synthetic hourly data for a household.

use std::f64::consts::PI;
use std::io::Write;

use anyhow::Result;
use chrono::{Datelike, Duration, NaiveDate, Weekday};
use energy_core::model::TS_FORMAT;

struct Rng(u64);
impl Rng {
    fn next_f64(&mut self) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as f64 / (1u64 << 53) as f64
    }
    /// Roughly N(0,1).
    fn normal(&mut self) -> f64 {
        (0..4).map(|_| self.next_f64()).sum::<f64>() * 3f64.sqrt() - 2.0 * 3f64.sqrt()
    }
}

fn gauss(x: f64, mu: f64, sigma: f64) -> f64 {
    (-((x - mu) / sigma).powi(2) / 2.0).exp()
}

/// Write `years` full years of hourly data starting 1 Jan `start_year`.
/// In the final year two days (day-of-year 199 and 309) get a 2.2x usage spike.
pub fn write_csv<W: Write>(out: W, start_year: i32, years: i32, seed: u64) -> Result<usize> {
    let mut w = csv::Writer::from_writer(out);
    w.write_record(["timestamp", "kwh"])?;
    let mut rng = Rng(seed.max(1));
    let year_ok = |y: i32| NaiveDate::from_ymd_opt(y, 1, 1).ok_or_else(|| anyhow::anyhow!("year {y} is out of range"));
    let start = year_ok(start_year)?;
    let end = year_ok(start_year.checked_add(years).ok_or_else(|| anyhow::anyhow!("--start-year too large"))?)?;
    let mut rows = 0;
    let mut day = start;
    while day < end {
        let doy = day.ordinal() as f64;
        let c = (2.0 * PI * (doy - 15.0) / 365.0).cos();
        let season = 0.85 + 0.30 * c.max(0.0) + 0.25 * (-c).max(0.0);
        let growth = 1.04f64.powf((day - start).num_days() as f64 / 365.0);
        let weekend = if matches!(day.weekday(), Weekday::Sat | Weekday::Sun) { 1.08 } else { 1.0 };
        let spike = day.year() == end.year() - 1 && matches!(day.ordinal(), 199 | 309);
        let spike = if spike { 2.2 } else { 1.0 };
        for hour in 0..24u32 {
            let h = hour as f64;
            let shape = 0.35 + 0.5 * gauss(h, 7.0, 1.5) + 0.9 * gauss(h, 19.5, 2.2);
            let noise = 1.0 + 0.08 * rng.normal();
            let kwh = (shape * season * growth * weekend * spike * noise).max(0.02);
            let ts = day.and_hms_opt(hour, 0, 0).unwrap();
            w.write_record([ts.format(TS_FORMAT).to_string(), format!("{kwh:.3}")])?;
            rows += 1;
        }
        day += Duration::days(1);
    }
    w.flush()?;
    Ok(rows)
}
