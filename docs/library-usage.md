# Library Usage

STChessEngine can be used without the HTTP server. The library surface is split by responsibility:

- `stchess-core`: positions, pieces, squares, FEN, legal moves, move application, status detection, perft, and divide.
- `stchess-search`: static evaluation and engine search on top of `stchess-core`.
- `stchess-advisor`: app-facing analysis reports, legal-move metadata, perft reports, FEN loading, and UCI move application.
- `stchess-api`: optional Axum router for embedding the same HTTP API into another Rust service.

## Cargo Dependencies

For an app in another repository, use path dependencies while the crates are local:

```toml
[dependencies]
stchess-core = { path = "../STChessEngine/crates/stchess-core" }
stchess-search = { path = "../STChessEngine/crates/stchess-search" }
stchess-advisor = { path = "../STChessEngine/crates/stchess-advisor" }
```

Add `stchess-api` only if you want to mount the HTTP routes inside an existing Axum server:

```toml
[dependencies]
stchess-api = { path = "../STChessEngine/crates/stchess-api" }
```

## Core And Search Example

```rust
use stchess_core::{legal_moves, perft, Position, Result};
use stchess_search::{evaluate, Engine, SearchLimits};

fn main() -> Result<()> {
    let position = Position::from_fen("startpos")?;
    let moves = legal_moves(&position);
    let after_e4 = position.apply_uci_move("e2e4")?;
    let search = Engine::new().search(
        &after_e4,
        SearchLimits {
            depth: Some(3),
            ..SearchLimits::default()
        },
    );

    assert_eq!(moves.len(), 20);
    assert_eq!(perft(&position, 2), 400);
    println!("static eval: {} cp", evaluate(&after_e4));
    println!("best move: {:?}", search.best_move);
    Ok(())
}
```

The checked example lives at `crates/stchess-search/examples/library_usage.rs` and can be run with:

```sh
cargo run -p stchess-search --example library_usage
```

For approximate ELO-style move choice, set `elo`. Legal move generation remains exact; the strength profile affects which searched root move is selected:

```rust
let search = Engine::new().search(
    &after_e4,
    SearchLimits {
        elo: Some(1200),
        rng_seed: Some(42),
        ..SearchLimits::default()
    },
);
```

High-strength searches can be constrained by time, depth, or nodes:

```rust
let search = Engine::new().search(
    &after_e4,
    SearchLimits::for_elo(2600).with_time_seconds(2.0),
);
```

For direct time-control and Lazy SMP worker settings, use the expanded search limits:

```rust
let search = Engine::new().search(
    &after_e4,
    SearchLimits {
        depth: None,
        remaining_time_ms: Some(300_000),
        increment_ms: Some(2_000),
        moves_to_go: Some(30),
        threads: Some(4),
        ..SearchLimits::default()
    },
);
```

See `docs/strength-control.md` for the ELO model and `docs/search.md` for PVS, SEE, killer/history, time-management, and Lazy SMP details.

## Advisor Example

Use `stchess-advisor` when an app wants one call that combines legal moves, static evaluation, and search diagnostics:

```rust
use stchess_advisor::{Advisor, AdvisorSettings};
use stchess_core::{Position, Result};

fn main() -> Result<()> {
    let advisor = Advisor::new();
    let position = Position::from_fen("startpos")?;
    let report = advisor.analyze(
        &position,
        &AdvisorSettings {
            depth: Some(3),
            threads: Some(2),
            ..AdvisorSettings::default()
        },
    );

    println!("legal moves: {}", report.legal_move_count);
    println!("best move: {:?}", report.search.best_move);
    Ok(())
}
```

`AdvisorSettings::default()` starts with depth 3 and one search worker. Set `elo`, time controls, node limits, or `threads` on the settings when your app wants the same strength-control and Lazy SMP features exposed by the API and desktop GUI.

## Embedding The API Router

If your app is already an Axum service, use the exported router instead of running the `stchess-api` binary:

```rust
use axum::{routing::get, Router};

async fn app_health() -> &'static str {
    "ok"
}

fn app() -> Router {
    Router::new()
        .route("/app-health", get(app_health))
        .nest("/chess", stchess_api::router())
}
```

With that nesting, the engine API is available under paths such as `/chess/v1/search`.

## Stability Notes

The crate APIs are usable today but still pre-1.0. Prefer depending on explicit commits or vendoring the workspace until public versioning is formalized.