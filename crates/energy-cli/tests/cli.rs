use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};

static COUNTER: AtomicUsize = AtomicUsize::new(0);

/// Temp directory removed on drop (even if the test panics).
struct TempDir(PathBuf);

impl TempDir {
    fn new(tag: &str) -> Self {
        let n = COUNTER.fetch_add(1, Ordering::SeqCst);
        let p = std::env::temp_dir().join(format!("energy-cli-{}-{}-{}", std::process::id(), tag, n));
        fs::create_dir_all(&p).unwrap();
        TempDir(p)
    }
    fn path(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn energy(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_energy"))
        .current_dir(dir)
        .args(args)
        .output()
        .expect("run energy binary")
}

fn stdout(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).into_owned()
}

fn stderr(o: &Output) -> String {
    String::from_utf8_lossy(&o.stderr).into_owned()
}

fn gen_sample(tmp: &TempDir) -> PathBuf {
    let csv = tmp.path("sample.csv");
    let o = energy(&tmp.0, &["gen-sample", "--out", csv.to_str().unwrap()]);
    assert!(o.status.success(), "gen-sample failed: {}", stderr(&o));
    assert!(csv.exists());
    csv
}

#[test]
fn gen_sample_then_forecast_csv() {
    let tmp = TempDir::new("csv");
    let csv = gen_sample(&tmp);
    let o = energy(&tmp.0, &["forecast", "--csv", csv.to_str().unwrap()]);
    assert!(o.status.success(), "forecast failed: {}", stderr(&o));
    let out = stdout(&o);
    assert!(out.contains("Forecast for the next 12 months"), "{out}");
    assert!(out.contains("Alerts"), "{out}");
}

#[test]
fn import_then_forecast_db() {
    let tmp = TempDir::new("db");
    let csv = gen_sample(&tmp);
    let db = tmp.path("energy.db");
    let o = energy(&tmp.0, &["import", "--csv", csv.to_str().unwrap(), "--db", db.to_str().unwrap()]);
    assert!(o.status.success(), "import failed: {}", stderr(&o));
    assert!(stdout(&o).contains("imported"));
    let o = energy(&tmp.0, &["forecast", "--db", db.to_str().unwrap()]);
    assert!(o.status.success(), "forecast failed: {}", stderr(&o));
    let out = stdout(&o);
    assert!(out.contains("Forecast for the next 12 months"), "{out}");
    assert!(out.contains("Alerts"), "{out}");
}

#[test]
fn six_months_is_rejected() {
    let tmp = TempDir::new("short");
    let csv = tmp.path("short.csv");
    let mut s = String::from("timestamp,kwh\n");
    for (m, days) in [(1, 31), (2, 28), (3, 31), (4, 30), (5, 31), (6, 30)] {
        for d in 1..=days {
            for h in 0..24 {
                s.push_str(&format!("2023-{m:02}-{d:02} {h:02}:00:00,0.5\n"));
            }
        }
    }
    fs::write(&csv, s).unwrap();
    let o = energy(&tmp.0, &["forecast", "--csv", csv.to_str().unwrap()]);
    assert!(!o.status.success());
    assert!(stderr(&o).contains("at least 24"), "stderr: {}", stderr(&o));
}

#[test]
fn bad_timestamp_names_the_line() {
    let tmp = TempDir::new("badts");
    let csv = tmp.path("bad.csv");
    fs::write(&csv, "timestamp,kwh\n2023-01-01 00:00:00,0.5\nnot-a-date,0.5\n").unwrap();
    let o = energy(&tmp.0, &["forecast", "--csv", csv.to_str().unwrap()]);
    assert!(!o.status.success());
    let err = stderr(&o);
    assert!(err.contains("line 3") && err.contains("bad timestamp"), "stderr: {err}");
}

#[test]
fn missing_header_is_rejected() {
    let tmp = TempDir::new("nohdr");
    let csv = tmp.path("nh.csv");
    fs::write(&csv, "2023-01-01 00:00:00,0.5\n").unwrap();
    let o = energy(&tmp.0, &["forecast", "--csv", csv.to_str().unwrap()]);
    assert!(!o.status.success());
    assert!(stderr(&o).contains("header"), "stderr: {}", stderr(&o));
}

#[test]
fn duplicated_csv_gives_same_report_as_original() {
    let tmp = TempDir::new("dup");
    let csv = gen_sample(&tmp);
    let text = fs::read_to_string(&csv).unwrap();
    let dup = tmp.path("dup.csv");
    let body = text.split_once('\n').unwrap().1;
    fs::write(&dup, format!("{text}{body}")).unwrap();
    let a = energy(&tmp.0, &["forecast", "--csv", csv.to_str().unwrap()]);
    let b = energy(&tmp.0, &["forecast", "--csv", dup.to_str().unwrap()]);
    assert!(a.status.success() && b.status.success());
    assert_eq!(stdout(&a), stdout(&b));
}

#[test]
fn invalid_options_are_rejected() {
    let tmp = TempDir::new("opts");
    let csv = gen_sample(&tmp);
    let o = energy(&tmp.0, &["forecast", "--csv", csv.to_str().unwrap(), "--max-monthly-kwh=-5"]);
    assert!(!o.status.success());
    assert!(stderr(&o).contains("positive"), "stderr: {}", stderr(&o));
    let out = tmp.path("x.csv");
    let o = energy(&tmp.0, &["gen-sample", "--out", out.to_str().unwrap(), "--start-year", "999999999"]);
    assert!(!o.status.success());
    assert!(!stderr(&o).contains("panicked"), "stderr: {}", stderr(&o));
}

#[test]
fn backtest_on_sample_data_beats_5_percent_and_the_naive_baseline() {
    use energy_core::{aggregate::monthly_totals, backtest::{backtest, mape}, Reading};
    let tmp = TempDir::new("bt");
    let csv = gen_sample(&tmp);
    let readings: Vec<Reading> = fs::read_to_string(&csv)
        .unwrap()
        .lines()
        .skip(1)
        .map(|l| {
            let (ts, kwh) = l.split_once(',').unwrap();
            Reading {
                ts: chrono::NaiveDateTime::parse_from_str(ts, "%Y-%m-%d %H:%M:%S").unwrap(),
                kwh: kwh.parse().unwrap(),
            }
        })
        .collect();
    let monthly = monthly_totals(&readings).unwrap();
    assert_eq!(monthly.len(), 36);
    let model = backtest(&monthly, 24, 12).unwrap();
    // Seasonal-naive baseline: same month of the previous year.
    let actual: Vec<f64> = monthly[24..].iter().map(|m| m.kwh).collect();
    let naive: Vec<f64> = monthly[12..24].iter().map(|m| m.kwh).collect();
    let baseline = mape(&actual, &naive);
    println!("backtest MAPE {model:.2}% (baseline {baseline:.2}%)");
    assert!(model < 5.0, "MAPE {model}");
    assert!(model < baseline, "model {model} should beat baseline {baseline}");
}

#[test]
fn bad_option_is_reported_even_when_database_is_missing() {
    let tmp = TempDir::new("optfirst");
    let o = energy(&tmp.0, &["forecast", "--db", tmp.path("nope.db").to_str().unwrap(), "--yoy-pct=-1"]);
    assert!(!o.status.success());
    assert!(stderr(&o).contains("--yoy-pct"), "stderr: {}", stderr(&o));
}
