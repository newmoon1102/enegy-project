# energy-project

Electricity consumption forecast and alerts, written in Rust.
Reads hourly usage (CSV), summarises it by season and time of day, forecasts the next 12 months
(additive Holt-Winters) and prints alerts to the terminal.

## Usage
```bash
cargo run -p energy-cli -- gen-sample                      # data/sample_hourly.csv (3 years, hourly)
cargo run -p energy-cli -- import --csv data/sample_hourly.csv --db energy.db
cargo run -p energy-cli -- forecast --db energy.db         # or: forecast --csv data/sample_hourly.csv
cargo run -p energy-cli -- forecast --db energy.db --max-monthly-kwh 600 --yoy-pct 3
```

CSV format: header `timestamp,kwh`, rows like `2022-01-01 00:00:00,0.391` (start of hour, kWh).
The header line is required. Duplicate timestamps: the last value wins (same as `import`).
`gen-sample` accepts `--years` 1..=20 and `--start-year` 1900..=9000.
Needs at least 24 complete months. Partial months at the start/end are dropped; a gap inside the data is an error.

## Layout
- `crates/energy-core` — aggregation, forecast, alert rules (no I/O, unit-tested)
- `crates/energy-cli` — `energy` binary: `gen-sample`, `import` (SQLite), `forecast`

## Alerts
- CRITICAL: forecast month above the monthly limit (default 110% of the highest past month)
- WARNING: within 10% of an explicit limit; annual growth above `--yoy-pct`; a month >2x that growth vs same month last year
- INFO: past days with unusual usage (robust z-score vs the same calendar month)

The sample data has two injected spike days in the last year (2024-07-17, 2024-11-04).

## Options
`--max-monthly-kwh`, `--yoy-pct` and `--anomaly-z` must be positive, finite numbers (checked before any data is read).

## Forecast accuracy
Backtest on the sample data (train on the first 24 months, forecast the next 12): MAPE 2.45%,
versus 4.61% for the "same month last year" baseline. A test in `crates/energy-cli/tests/cli.rs` guards this.
