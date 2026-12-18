//! Hold-out backtest for the Holt-Winters forecast.

use crate::{aggregate::MonthTotal, forecast::forecast, Error};

/// Mean absolute percentage error, in percent. Pairs where `actual == 0`
/// are skipped; returns `NaN` when no pair is usable or lengths differ.
pub fn mape(actual: &[f64], predicted: &[f64]) -> f64 {
    if actual.len() != predicted.len() {
        return f64::NAN;
    }
    let (sum, n) = actual
        .iter()
        .zip(predicted)
        .filter(|(a, _)| **a != 0.0)
        .fold((0.0, 0usize), |(s, n), (a, p)| (s + ((a - p) / a).abs(), n + 1));
    if n == 0 { f64::NAN } else { 100.0 * sum / n as f64 }
}

/// Train on the first `train_months` months, forecast `horizon` months and
/// return the MAPE (%) against the actuals that follow.
/// Needs `train_months >= 24`, `horizon >= 1` and `train_months + horizon <= history.len()`.
pub fn backtest(history: &[MonthTotal], train_months: usize, horizon: usize) -> Result<f64, Error> {
    if horizon == 0 {
        return Err(Error::NotEnoughData { needed: train_months + 1, got: history.len() });
    }
    let needed = train_months + horizon;
    if history.len() < needed {
        return Err(Error::NotEnoughData { needed, got: history.len() });
    }
    let f = forecast(&history[..train_months], horizon)?;
    let actual: Vec<f64> = history[train_months..needed].iter().map(|m| m.kwh).collect();
    let pred: Vec<f64> = f.months.iter().map(|m| m.kwh).collect();
    Ok(mape(&actual, &pred))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::PI;

    /// Trend + yearly season + deterministic mild noise (about +/-2%).
    fn noisy_series(months: usize) -> Vec<MonthTotal> {
        let mut x: u64 = 12345;
        (0..months)
            .map(|i| {
                x = x.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
                let u = ((x >> 33) as f64 / (1u64 << 31) as f64) * 2.0 - 1.0; // [-1, 1)
                let base = 500.0 + 2.0 * i as f64 + 120.0 * (2.0 * PI * i as f64 / 12.0).cos();
                MonthTotal {
                    year: 2020 + (i / 12) as i32,
                    month: (i % 12) as u32 + 1,
                    kwh: base * (1.0 + 0.02 * u),
                }
            })
            .collect()
    }

    #[test]
    fn mape_basic() {
        assert!((mape(&[100.0, 200.0], &[110.0, 180.0]) - 10.0).abs() < 1e-9);
        assert_eq!(mape(&[1.0, 2.0], &[1.0, 2.0]), 0.0);
        assert!(mape(&[0.0], &[1.0]).is_nan());
        assert!(mape(&[1.0], &[1.0, 2.0]).is_nan());
        // zero actuals are skipped
        assert!((mape(&[0.0, 100.0], &[5.0, 90.0]) - 10.0).abs() < 1e-9);
    }

    #[test]
    fn seasonal_trend_series_under_5_percent() {
        let h = noisy_series(36);
        let m = backtest(&h, 24, 12).unwrap();
        assert!(m < 5.0, "MAPE {m}%");
    }

    #[test]
    fn not_enough_data() {
        let h = noisy_series(30);
        assert_eq!(backtest(&h, 24, 12).unwrap_err(), Error::NotEnoughData { needed: 36, got: 30 });
        assert_eq!(backtest(&h, 12, 6).unwrap_err(), Error::NotEnoughData { needed: 24, got: 12 });
        assert!(backtest(&h, 24, 0).is_err());
    }
}
