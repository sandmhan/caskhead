//! Caskhead's local application and its adapters.

/// Shared use cases and transaction boundaries for CLI and web clients.
pub mod application;
/// Business invariants, independent of HTTP and persistence.
pub mod domain;
pub mod media;
pub mod retail;
pub mod storage;

pub mod cli;
pub mod config;
pub mod desktop;
pub mod web;
