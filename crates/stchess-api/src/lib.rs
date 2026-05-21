//! Embeddable HTTP API surface for STChessEngine.
//!
//! The `router` function returns an Axum router that can be served directly or nested into a larger app.

pub mod contracts;
pub mod routes;

pub use routes::router;
