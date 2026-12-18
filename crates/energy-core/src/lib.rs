//! Core logic: aggregation, seasonal forecast and alert rules.
//! No I/O here, so everything is unit-testable.

pub mod aggregate;
pub mod alert;
pub mod backtest;
pub mod error;
pub mod forecast;
pub mod model;

pub use error::Error;
pub use model::Reading;
