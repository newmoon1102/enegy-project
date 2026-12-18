# Session 2026-12-18 — tech stack proposal
- User stated goal: electricity consumption mgmt, seasonal/time-based history, next-year forecast + alerts, Rust.
- Proposed: Cargo workspace; polars (data), chrono, linfa/augurs or custom Holt-Winters (forecast), axum+sqlx+SQLite/Postgres (service), clap (CLI), tracing, serde, thiserror, criterion/proptest.
- Awaiting user choice: CLI-only vs web API; data source/format; alert channel.
