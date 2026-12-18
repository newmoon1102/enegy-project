use thiserror::Error;

#[derive(Debug, Error, PartialEq)]
pub enum Error {
    #[error("no readings provided")]
    NoData,
    #[error("missing data for {year}-{month:02} (gap inside the series)")]
    Gap { year: i32, month: u32 },
    #[error("need at least {needed} complete months of history, got {got}")]
    NotEnoughData { needed: usize, got: usize },
}
