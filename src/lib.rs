//! Caskhead's local application and its adapters.

/// Shared use cases and transaction boundaries for CLI and web clients.
pub mod application {}
/// Business invariants, independent of HTTP and persistence.
pub mod domain {}
/// Local barcode and OCR adapters.
pub mod media {}
/// SQLite and file persistence.
pub mod storage {}

pub mod cli;
pub mod config;
pub mod web;
