//! Alert rules evaluated on history + forecast.

use std::collections::BTreeMap;

use chrono::{Datelike, Duration, NaiveDate};

use crate::{aggregate::MonthTotal, forecast::Forecast};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level {
    Info,
    Warning,
    Critical,
}

#[derive(Debug, Clone)]
pub struct Alert {
    pub level: Level,
    pub message: String,
}

#[derive(Debug, Clone)]
pub struct AlertConfig {
    /// Monthly limit in kWh (also enables the "within 10% of limit" warning).
    /// `None` = 110% of the highest historical month (critical alerts only).
    pub max_monthly_kwh: Option<f64>,
    /// Warn if forecast annual total grows more than this % vs the last 12 months.
    pub yoy_pct: f64,
    /// Robust z-score above which a past day is reported as anomalous.
    pub anomaly_z: f64,
}

impl Default for AlertConfig {
    fn default() -> Self {
        Self { max_monthly_kwh: None, yoy_pct: 8.0, anomaly_z: 4.0 }
    }
}

fn median(v: &mut [f64]) -> f64 {
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let n = v.len();
    if n % 2 == 1 { v[n / 2] } else { (v[n / 2 - 1] + v[n / 2]) / 2.0 }
}

pub fn evaluate(
    history: &[MonthTotal],
    fc: &Forecast,
    daily: &BTreeMap<NaiveDate, f64>,
    cfg: &AlertConfig,
) -> Vec<Alert> {
    let mut alerts = Vec::new();

    // 1. Forecast month above the monthly limit.
    let hist_max = history.iter().map(|m| m.kwh).fold(0.0, f64::max);
    let limit = cfg.max_monthly_kwh.unwrap_or(hist_max * 1.10);
    for m in &fc.months {
        if m.kwh > limit {
            alerts.push(Alert {
                level: Level::Critical,
                message: format!(
                    "{}-{:02}: forecast {:.0} kWh exceeds the monthly limit {:.0} kWh",
                    m.year, m.month, m.kwh, limit
                ),
            });
        } else if cfg.max_monthly_kwh.is_some() && m.kwh > 0.9 * limit {
            alerts.push(Alert {
                level: Level::Warning,
                message: format!(
                    "{}-{:02}: forecast {:.0} kWh is within 10% of the monthly limit {:.0} kWh",
                    m.year, m.month, m.kwh, limit
                ),
            });
        }
    }

    // 2. Annual growth.
    let n = history.len();
    if n >= 12 {
        let last_year: f64 = history[n - 12..].iter().map(|m| m.kwh).sum();
        let next_year: f64 = fc.months.iter().take(12).map(|m| m.kwh).sum();
        let growth = (next_year / last_year - 1.0) * 100.0;
        if growth > cfg.yoy_pct {
            alerts.push(Alert {
                level: Level::Warning,
                message: format!(
                    "annual consumption forecast to rise {:+.1}% ({:.0} -> {:.0} kWh), above the {:.1}% threshold",
                    growth, last_year, next_year, cfg.yoy_pct
                ),
            });
        }
        // 3. Single month growing much faster than the same month last year.
        for (k, m) in fc.months.iter().take(12).enumerate() {
            let prev = history[n - 12 + k].kwh;
            let g = (m.kwh / prev - 1.0) * 100.0;
            if g > 2.0 * cfg.yoy_pct {
                alerts.push(Alert {
                    level: Level::Warning,
                    message: format!("{}-{:02}: forecast {:+.1}% vs same month last year", m.year, m.month, g),
                });
            }
        }
    }

    // 4. Anomalous days in the last 365 days, judged against the same calendar month.
    if let Some((&last_day, _)) = daily.iter().next_back() {
        let since = last_day - Duration::days(365);
        let mut by_month: BTreeMap<u32, Vec<f64>> = BTreeMap::new();
        for (d, v) in daily {
            by_month.entry(d.month()).or_default().push(*v);
        }
        let mut found: Vec<(f64, NaiveDate, f64)> = Vec::new();
        for (d, v) in daily.range(since..) {
            let mut vals = by_month[&d.month()].clone();
            let med = median(&mut vals);
            let mut dev: Vec<f64> = vals.iter().map(|x| (x - med).abs()).collect();
            let mad = median(&mut dev);
            if mad <= f64::EPSILON { continue; }
            let z = 0.6745 * (v - med) / mad;
            if z > cfg.anomaly_z {
                found.push((z, *d, *v));
            }
        }
        found.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap());
        for (z, d, v) in found.into_iter().take(5) {
            alerts.push(Alert {
                level: Level::Info,
                message: format!("{d}: unusual daily usage {v:.1} kWh (robust z = {z:.1})"),
            });
        }
    }

    alerts.sort_by_key(|a| std::cmp::Reverse(a.level));
    alerts
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::forecast::{MonthForecast, Params};

    fn fc(values: &[f64]) -> Forecast {
        Forecast {
            months: values
                .iter()
                .enumerate()
                .map(|(i, &v)| MonthForecast { year: 2025, month: i as u32 + 1, kwh: v, low: v, high: v })
                .collect(),
            params: Params { alpha: 0.1, beta: 0.1, gamma: 0.1 },
            rmse: 0.0,
        }
    }

    fn hist(v: f64) -> Vec<MonthTotal> {
        (0..24).map(|i| MonthTotal { year: 2023 + i / 12, month: (i % 12) as u32 + 1, kwh: v }).collect()
    }

    #[test]
    fn limit_and_growth() {
        let mut f = vec![500.0; 12];
        f[5] = 1000.0;
        let cfg = AlertConfig { max_monthly_kwh: Some(650.0), ..Default::default() };
        let a = evaluate(&hist(500.0), &fc(&f), &BTreeMap::new(), &cfg);
        assert!(a.iter().any(|x| x.level == Level::Critical && x.message.contains("2025-06")));
        assert!(a.iter().any(|x| x.message.contains("annual consumption")));
    }

    #[test]
    fn quiet_when_flat() {
        let a = evaluate(&hist(500.0), &fc(&[500.0; 12]), &BTreeMap::new(), &AlertConfig::default());
        assert!(a.is_empty(), "{a:?}");
    }
}
