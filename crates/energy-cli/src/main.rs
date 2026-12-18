mod sample;
mod store;

use std::io::IsTerminal;
use std::path::PathBuf;

use anyhow::{Context, Result};
use clap::{Parser, Subcommand};
use energy_core::{
    aggregate::{daily_totals, hourly_profile, monthly_totals, seasonal_averages},
    alert::{self, AlertConfig, Level},
    forecast::forecast,
    Reading,
};

#[derive(Parser)]
#[command(name = "energy", about = "Electricity consumption forecast and alerts")]
struct Cli {
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Generate synthetic hourly sample data (CSV: timestamp,kwh).
    GenSample {
        #[arg(long, default_value = "data/sample_hourly.csv")]
        out: PathBuf,
        #[arg(long, default_value_t = 2022)]
        start_year: i32,
        #[arg(long, default_value_t = 3)]
        years: i32,
        #[arg(long, default_value_t = 42)]
        seed: u64,
    },
    /// Import an hourly CSV into the SQLite database (upsert by timestamp).
    Import {
        #[arg(long)]
        csv: PathBuf,
        #[arg(long, default_value = "energy.db")]
        db: PathBuf,
    },
    /// Summarise history, forecast the next 12 months and print alerts.
    Forecast {
        /// Read from the SQLite database...
        #[arg(long, default_value = "energy.db", conflicts_with = "csv")]
        db: PathBuf,
        /// ...or straight from a CSV file.
        #[arg(long)]
        csv: Option<PathBuf>,
        /// Monthly limit in kWh (default: 110% of the highest past month).
        #[arg(long)]
        max_monthly_kwh: Option<f64>,
        /// Warn when forecast annual growth exceeds this percentage.
        #[arg(long, default_value_t = 8.0)]
        yoy_pct: f64,
        /// Robust z-score for anomalous past days.
        #[arg(long, default_value_t = 4.0)]
        anomaly_z: f64,
    },
}

fn main() -> Result<()> {
    match Cli::parse().cmd {
        Cmd::GenSample { out, start_year, years, seed } => {
            anyhow::ensure!((1..=20).contains(&years), "--years must be 1..=20");
            anyhow::ensure!((1900..=9000).contains(&start_year), "--start-year must be 1900..=9000");
            if let Some(dir) = out.parent().filter(|d| !d.as_os_str().is_empty()) {
                std::fs::create_dir_all(dir)?;
            }
            let f = std::fs::File::create(&out).with_context(|| format!("creating {}", out.display()))?;
            let rows = sample::write_csv(std::io::BufWriter::new(f), start_year, years, seed)?;
            println!("wrote {rows} hourly rows to {}", out.display());
        }
        Cmd::Import { csv, db } => {
            let readings = store::read_csv(&csv)?;
            let n = store::import(&db, &readings)?;
            println!("imported {n} rows into {}", db.display());
        }
        Cmd::Forecast { db, csv, max_monthly_kwh, yoy_pct, anomaly_z } => {
            let positive = |v: f64| v.is_finite() && v > 0.0;
            anyhow::ensure!(max_monthly_kwh.is_none_or(positive), "--max-monthly-kwh must be a positive number");
            anyhow::ensure!(positive(yoy_pct), "--yoy-pct must be a positive number");
            anyhow::ensure!(positive(anomaly_z), "--anomaly-z must be a positive number");
            let cfg = AlertConfig { max_monthly_kwh, yoy_pct, anomaly_z };
            let readings = match csv {
                Some(p) => store::read_csv(&p)?,
                None => store::load(&db)?,
            };
            report(&readings, &cfg)?;
        }
    }
    Ok(())
}

fn report(readings: &[Reading], cfg: &AlertConfig) -> Result<()> {
    let monthly = monthly_totals(readings).context("aggregating monthly totals")?;
    let fc = forecast(&monthly, 12).context("forecasting")?;
    let first = &monthly[0];
    let last = monthly.last().unwrap();
    println!(
        "History: {}-{:02} .. {}-{:02} ({} months, {} hourly readings)\n",
        first.year, first.month, last.year, last.month, monthly.len(), readings.len()
    );

    println!("Average monthly kWh by season");
    for (s, avg) in seasonal_averages(&monthly) {
        println!("  {:<18}{:>9.0}", s.name(), avg);
    }

    let prof = hourly_profile(readings);
    println!("\nAverage kWh per hour by time of day");
    for (name, range) in [("Night 00-05", 0..6), ("Morning 06-11", 6..12), ("Afternoon 12-17", 12..18), ("Evening 18-23", 18..24)] {
        let avg = range.clone().map(|h| prof[h]).sum::<f64>() / range.len() as f64;
        println!("  {:<18}{:>9.3}", name, avg);
    }

    println!("\nYearly totals (kWh)");
    let mut by_year: std::collections::BTreeMap<i32, (f64, u32)> = Default::default();
    for m in &monthly {
        let e = by_year.entry(m.year).or_default();
        e.0 += m.kwh;
        e.1 += 1;
    }
    for (y, (kwh, n)) in &by_year {
        println!("  {y}{:>12.0}{}", kwh, if *n < 12 { format!("  ({n} months)") } else { String::new() });
    }

    let n = monthly.len();
    println!("\nForecast for the next 12 months (kWh, ~95% band, last year in brackets)");
    for (k, m) in fc.months.iter().enumerate() {
        let prev = if n >= 12 { format!("{:>7.0}", monthly[n - 12 + k].kwh) } else { "-".into() };
        println!("  {}-{:02}{:>9.0}  [{:>6.0} .. {:>6.0}]  ({prev})", m.year, m.month, m.kwh, m.low, m.high);
    }
    let total: f64 = fc.months.iter().map(|m| m.kwh).sum();
    println!(
        "  total{:>9.0}   model: Holt-Winters a={} b={} g={}, RMSE {:.1} kWh/month",
        total, fc.params.alpha, fc.params.beta, fc.params.gamma, fc.rmse
    );

    let alerts = alert::evaluate(&monthly, &fc, &daily_totals(readings), cfg);
    let color = std::io::stdout().is_terminal();
    println!("\nAlerts");
    if alerts.is_empty() {
        println!("  none");
    }
    for a in &alerts {
        let (tag, code) = match a.level {
            Level::Critical => ("CRITICAL", "31;1"),
            Level::Warning => ("WARNING ", "33;1"),
            Level::Info => ("INFO    ", "36"),
        };
        if color {
            println!("  \x1b[{code}m[{tag}]\x1b[0m {}", a.message);
        } else {
            println!("  [{tag}] {}", a.message);
        }
    }
    Ok(())
}
