//! Additive Holt-Winters (triple exponential smoothing), season length 12 months.

use crate::{aggregate::MonthTotal, Error};

const M: usize = 12;

#[derive(Debug, Clone, Copy)]
pub struct Params {
    pub alpha: f64,
    pub beta: f64,
    pub gamma: f64,
}

#[derive(Debug, Clone)]
pub struct MonthForecast {
    pub year: i32,
    pub month: u32,
    pub kwh: f64,
    /// Approximate 95% band.
    pub low: f64,
    pub high: f64,
}

#[derive(Debug, Clone)]
pub struct Forecast {
    pub months: Vec<MonthForecast>,
    pub params: Params,
    /// In-sample one-step-ahead RMSE (kWh/month).
    pub rmse: f64,
}

struct State {
    level: f64,
    trend: f64,
    seasonal: Vec<f64>,
    sse: f64,
    steps: usize,
}

fn run(y: &[f64], p: Params) -> State {
    let mean = |s: &[f64]| s.iter().sum::<f64>() / s.len() as f64;
    let l0 = mean(&y[..M]);
    let b0 = (mean(&y[M..2 * M]) - l0) / M as f64;
    let mut s: Vec<f64> = y[..M].iter().map(|v| v - l0).collect();
    let (mut l, mut b) = (l0, b0);
    let (mut sse, mut steps) = (0.0, 0);
    for t in M..y.len() {
        let pred = l + b + s[t - M];
        let err = y[t] - pred;
        sse += err * err;
        steps += 1;
        let prev_l = l;
        l = p.alpha * (y[t] - s[t - M]) + (1.0 - p.alpha) * (l + b);
        b = p.beta * (l - prev_l) + (1.0 - p.beta) * b;
        s.push(p.gamma * (y[t] - l) + (1.0 - p.gamma) * s[t - M]);
    }
    State { level: l, trend: b, seasonal: s, sse, steps }
}

/// Fit on the monthly history and forecast the next `horizon` months.
/// Needs at least 24 months.
pub fn forecast(history: &[MonthTotal], horizon: usize) -> Result<Forecast, Error> {
    if history.len() < 2 * M {
        return Err(Error::NotEnoughData { needed: 2 * M, got: history.len() });
    }
    let y: Vec<f64> = history.iter().map(|m| m.kwh).collect();

    // Small grid search on one-step-ahead SSE.
    let mut best: Option<(f64, Params)> = None;
    for &alpha in &[0.1, 0.2, 0.3, 0.5, 0.7] {
        for &beta in &[0.01, 0.05, 0.1] {
            for &gamma in &[0.1, 0.2, 0.3, 0.5] {
                let p = Params { alpha, beta, gamma };
                let sse = run(&y, p).sse;
                if best.map_or(true, |(b, _)| sse < b) {
                    best = Some((sse, p));
                }
            }
        }
    }
    let params = best.expect("grid is non-empty").1;
    let st = run(&y, params);
    let rmse = (st.sse / st.steps as f64).sqrt();

    let last = history.last().unwrap();
    let (mut year, mut month) = (last.year, last.month);
    let n = y.len();
    let months = (1..=horizon)
        .map(|h| {
            if month == 12 { year += 1; month = 1 } else { month += 1 }
            let seas = st.seasonal[n - M + (h - 1) % M];
            let kwh = (st.level + h as f64 * st.trend + seas).max(0.0);
            let band = 1.96 * rmse * (h as f64).sqrt().min(3.0);
            MonthForecast { year, month, kwh, low: (kwh - band).max(0.0), high: kwh + band }
        })
        .collect();
    Ok(Forecast { months, params, rmse })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::PI;

    fn series(years: usize) -> Vec<MonthTotal> {
        (0..years * 12)
            .map(|i| MonthTotal {
                year: 2020 + (i / 12) as i32,
                month: (i % 12) as u32 + 1,
                kwh: 500.0 + 2.0 * i as f64 + 120.0 * (2.0 * PI * i as f64 / 12.0).cos(),
            })
            .collect()
    }

    #[test]
    fn recovers_trend_and_season() {
        let h = series(3);
        let f = forecast(&h, 12).unwrap();
        assert_eq!((f.months[0].year, f.months[0].month), (2023, 1));
        for (k, m) in f.months.iter().enumerate() {
            let i = 36 + k;
            let truth = 500.0 + 2.0 * i as f64 + 120.0 * (2.0 * PI * i as f64 / 12.0).cos();
            assert!((m.kwh - truth).abs() / truth < 0.03, "month {k}: {} vs {truth}", m.kwh);
        }
    }

    #[test]
    fn needs_two_years() {
        assert_eq!(forecast(&series(1), 12).unwrap_err(), Error::NotEnoughData { needed: 24, got: 12 });
    }
}
