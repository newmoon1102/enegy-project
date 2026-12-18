use std::path::Path;

use anyhow::{Context, Result};
use chrono::NaiveDateTime;
use energy_core::{model::TS_FORMAT, Reading};
use rusqlite::{params, Connection};

pub fn read_csv(path: &Path) -> Result<Vec<Reading>> {
    let mut rdr = csv::Reader::from_path(path).with_context(|| format!("opening {}", path.display()))?;
    let header_ok = {
        let h = rdr.headers()?;
        h.len() == 2 && h[0].trim() == "timestamp" && h[1].trim() == "kwh"
    };
    anyhow::ensure!(header_ok, "{}: first line must be the header `timestamp,kwh`", path.display());
    let mut out = Vec::new();
    for (i, rec) in rdr.records().enumerate() {
        let rec = rec?;
        let line = i + 2;
        let ts = NaiveDateTime::parse_from_str(rec.get(0).unwrap_or(""), TS_FORMAT)
            .with_context(|| format!("line {line}: bad timestamp (expected YYYY-MM-DD HH:MM:SS)"))?;
        let kwh: f64 = rec
            .get(1)
            .unwrap_or("")
            .parse()
            .with_context(|| format!("line {line}: bad kwh value"))?;
        anyhow::ensure!(kwh >= 0.0 && kwh.is_finite(), "line {line}: kwh must be a non-negative number");
        out.push(Reading { ts, kwh });
    }
    // Duplicate timestamps: last value wins, like the database upsert.
    Ok(energy_core::aggregate::dedupe(&out))
}

fn open(db: &Path) -> Result<Connection> {
    let conn = Connection::open(db).with_context(|| format!("opening {}", db.display()))?;
    conn.execute_batch("CREATE TABLE IF NOT EXISTS readings (ts TEXT PRIMARY KEY, kwh REAL NOT NULL);")?;
    Ok(conn)
}

/// Insert or replace readings; returns the number of rows written.
pub fn import(db: &Path, readings: &[Reading]) -> Result<usize> {
    let mut conn = open(db)?;
    let tx = conn.transaction()?;
    {
        let mut st = tx.prepare("INSERT OR REPLACE INTO readings (ts, kwh) VALUES (?1, ?2)")?;
        for r in readings {
            st.execute(params![r.ts.format(TS_FORMAT).to_string(), r.kwh])?;
        }
    }
    tx.commit()?;
    Ok(readings.len())
}

pub fn load(db: &Path) -> Result<Vec<Reading>> {
    anyhow::ensure!(db.exists(), "database {} not found (run `energy import` first)", db.display());
    let conn = open(db)?;
    let mut st = conn.prepare("SELECT ts, kwh FROM readings ORDER BY ts")?;
    let rows = st.query_map([], |row| Ok((row.get::<_, String>(0)?, row.get::<_, f64>(1)?)))?;
    let mut out = Vec::new();
    for row in rows {
        let (ts, kwh) = row?;
        out.push(Reading { ts: NaiveDateTime::parse_from_str(&ts, TS_FORMAT)?, kwh });
    }
    Ok(out)
}
