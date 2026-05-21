//! Evaluation and search library for STChessEngine.
//!
//! Use this crate with `stchess-core` when embedding the engine directly in a Rust app.

pub mod eval;
pub mod search;
mod tt;

pub use eval::{evaluate, evaluate_white};
pub use search::{Engine, SearchLimits, SearchResult, SearchStopReason, StrengthReport};
