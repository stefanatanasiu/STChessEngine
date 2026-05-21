# STChessEngine

STChessEngine is a from-scratch chess engine designed for four consumption paths: a local desktop GUI, a static browser GUI, a queryable HTTP API, and Rust library crates that can be incorporated directly into an app. The desktop and web crates embed the engine locally, the server crate exposes local or cloud-friendly endpoints, and the core/search/advisor crates expose reusable engine primitives for embedded use.

## Current Implementation Slice

- Rust Cargo workspace with separate core, search, advisor, desktop, and API crates.
- Local cross-platform desktop GUI crate for macOS, Windows, and Linux builds.
- Static browser GUI built from WebAssembly and plain static assets for hosts such as Azure Storage static websites.
- Direct Rust library usage through `stchess-core`, `stchess-search`, and `stchess-advisor`.
- Reusable `stchess-advisor` crate for app-facing analysis, legal-move metadata, perft reports, FEN loading, and UCI move application.
- Optional Axum router embedding through `stchess-api::router()`.
- Bitboard plus mailbox board representation.
- Strict FEN parsing, serialization, and metadata consistency checks.
- UCI move formatting/parsing.
- Legal move generation for standard chess rules.
- Perft and divide support for move generator validation.
- Reversible make/unmake move path for allocation-light search and perft recursion.
- Mask-aware legal generation with pinned-piece masks, check masks, staged move generation, and occupancy-based sliding attacks.
- Handcrafted evaluation with iterative PVS alpha-beta, quiescence search, SEE, killer/history ordering, soft/hard time management, a Zobrist-keyed transposition table, opt-in Lazy SMP, and ELO-style strength-controlled move choice.
- Stateless REST API for validation, legal moves, move application, perft, evaluation, and search.
- Checked-in OpenAPI contract and API integration tests.
- Criterion benchmark target for movegen, perft, evaluation, and search nodes per second.
- Dockerfile and CI scaffolding.

## From-Scratch Rule

Do not add chess calculation libraries or copy engine code into this repository. In particular, do not depend on crates or packages such as `chess`, `shakmaty`, `pleco`, Stockfish-derived code, Syzygy/tablebase probes, opening-book engines, or precomputed move-generation tables copied from another engine.

Infrastructure dependencies are allowed when they are not chess calculators: HTTP servers, serialization, logging, testing, benchmarking, profiling, container tooling, and optional GPU runtime bindings.

## Desktop GUI

Run the local desktop app on macOS with:

```sh
cargo run -p stchess-desktop --release
```

Build the same GUI crate on Windows and Linux with:

```sh
cargo build -p stchess-desktop --release
```

The GUI embeds the engine through `stchess-advisor`; it does not require the HTTP server. It supports legal board play, FEN and UCI workflows, engine advice, ELO controls, time controls, Lazy SMP thread controls, move history, legal move lists, and perft probes. See `docs/desktop-app.md` for details.

## Static Web GUI

Build a static browser app that runs the engine locally through WebAssembly:

```sh
rustup target add wasm32-unknown-unknown
./scripts/build-web.sh
```

The generated site is written to `dist/stchess-web` and can be served from Azure Storage static website hosting, Azure Static Web Apps, any static file host, or a local preview server. The web app has the same board, FEN/UCI, advice, ELO, time-control, move-list, best-move, and perft workflows as the desktop app. The browser build runs search inside one Web Worker; native Lazy SMP remains available through the desktop app and API server. See `docs/web-app.md` for build, preview, and Azure Storage upload commands.

## Local API

When Rust is installed, run:

```sh
cargo run -p stchess-api --release
```

The server listens on `127.0.0.1:8080` by default. Override with:

```sh
STCHESS_BIND=0.0.0.0:8080 cargo run -p stchess-api --release
```

The API is intentionally unauthenticated. Keep the default localhost bind for local use. If you expose it from a container or cloud host, put authentication, authorization, rate limiting, request logging, and TLS termination in front of it. The API also applies conservative request size, depth, time, node, and thread limits to reduce accidental runaway workloads.

## Endpoints

- `GET /healthz`
- `GET /openapi.yaml`
- `POST /v1/position/validate`
- `POST /v1/moves/legal`
- `POST /v1/moves/apply`
- `POST /v1/perft`
- `POST /v1/evaluate`
- `POST /v1/search`

Example:

```sh
curl -s http://127.0.0.1:8080/v1/moves/legal \
  -H 'content-type: application/json' \
  -d '{"fen":"startpos"}'
```

Search can request approximate playing strength, time controls, and opt-in Lazy SMP workers:

```sh
curl -s http://127.0.0.1:8080/v1/search \
  -H 'content-type: application/json' \
  -d '{"fen":"startpos","elo":1200,"time_seconds":1.5,"threads":2,"rng_seed":42}'
```

Legal move generation remains exact. ELO affects the selected root move from `/v1/search`; see `docs/strength-control.md` for the model, caveats, and calibration path.
Search internals and diagnostics are documented in `docs/search.md`.

## Library Usage

Use the engine directly from Rust when you want to embed it in an app without running an HTTP server. In this repository, add path dependencies from your app crate:

```toml
[dependencies]
stchess-core = { path = "path/to/STChessEngine/crates/stchess-core" }
stchess-search = { path = "path/to/STChessEngine/crates/stchess-search" }
stchess-advisor = { path = "path/to/STChessEngine/crates/stchess-advisor" }
```

Minimal example:

```rust
use stchess_core::{legal_moves, perft, Position, Result};
use stchess_search::{Engine, SearchLimits};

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

  println!("legal moves: {}", moves.len());
  println!("perft depth 2: {}", perft(&position, 2));
  println!("best move after e4: {:?}", search.best_move);
  Ok(())
}
```

There is also a checked example you can run:

```sh
cargo run -p stchess-search --example library_usage
```

For GUI or app workflows that need legal-move metadata, analysis reports, FEN loading, UCI move application, and perft reports from one facade, prefer `stchess-advisor`; see `docs/library-usage.md`.

If your app already uses Axum and you want to embed the HTTP surface instead of spawning the binary, depend on `stchess-api` and mount `stchess_api::router()` into your own router.

## Verification

```sh
cargo check --workspace
cargo fmt --check
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace
cargo test -p stchess-core perft
RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps
cargo build --release -p stchess-desktop
cargo build --release -p stchess-api
./scripts/build-web.sh
```

## Benchmarks

```sh
cargo bench -p stchess-search --bench engine_bench
```

The benchmark target covers legal move generation, reference perft positions, static evaluation, and depth-limited search throughput.

## API Contract

The OpenAPI contract is checked in at `openapi/stchess-api.yaml` and is also served by the API at `GET /openapi.yaml`.

## Docker

Docker is optional. Use Cargo directly for local engine, desktop, and API development. The Dockerfile builds the API server image for repeatable container builds and cloud deployment targets that expect an HTTP service image:

```sh
docker build -t stchess-api .
docker run --rm -p 8080:8080 stchess-api
```

The container is suitable for local or private deployment testing. Add an ingress, gateway, or reverse proxy for public deployments.

## Public Repository Notes

- See `CONTRIBUTING.md` for contribution rules and required checks.
- See `SECURITY.md` for vulnerability reporting and deployment security notes.
- Generated build outputs in `target/` and `dist/` are ignored and should not be committed.
- Choose and add a license file before accepting external contributions.

## Performance Direction

The first priority is a correct CPU engine with stable benchmarks. Apple Silicon optimization will continue to focus on allocation-free hot paths, compact move lists, cache-friendly transposition tables, and native release builds. NVIDIA CUDA and Apple Metal remain planned as optional feature-gated batch evaluation backends after CPU baselines are mature.
