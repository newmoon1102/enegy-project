use chrono::NaiveDateTime;

/// Timestamp format used in CSV files and the database.
pub const TS_FORMAT: &str = "%Y-%m-%d %H:%M:%S";

/// One hourly electricity reading.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Reading {
    /// Start of the hour.
    pub ts: NaiveDateTime,
    pub kwh: f64,
}
