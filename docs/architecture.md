# Architecture

STChessEngine is split into a pure engine core, a search engine crate, an advisory layer, a desktop app, a static web app, and an API server. This keeps GUI clients, cloud deployment, and engine internals decoupled.

## Crates

- `stchess-core`: board representation, rules, legal moves, FEN, UCI moves, status detection, and perft.
- `stchess-search`: evaluation and alpha-beta search on top of `stchess-core`.
- `stchess-advisor`: reusable app-facing advisory/session facade on top of core and search.
- `stchess-desktop`: local cross-platform GUI desktop app built on `stchess-advisor`.
- `stchess-web`: browser WebAssembly adapter plus static web assets for Azure Storage static website hosting.
- `stchess-api`: stateless HTTP API for local or cloud serving, plus an exported Axum router for embedding.

## Consumption Paths

STChessEngine supports four first-class usage modes:

- HTTP API: run `stchess-api` locally, in Docker, or in cloud hosting and query the OpenAPI-documented endpoints.
- Rust library: depend on `stchess-core` and `stchess-search` directly from an app, or mount `stchess_api::router()` in an existing Axum service.
- Desktop GUI: run `stchess-desktop` locally for a native advisory board app that embeds the engine without an HTTP hop.
- Static web GUI: build `stchess-web` to WebAssembly and serve the generated static bundle from any static host, including Azure Storage static website hosting.

See `docs/library-usage.md` for embedding examples, `docs/desktop-app.md` for desktop build and usage notes, and `docs/web-app.md` for static web build and Azure Storage hosting notes.

## Board Representation

The core uses twelve `u64` bitboards, one for each color and piece kind, plus a 64-square mailbox for direct piece lookup. This hybrid representation keeps set-wise operations fast while avoiding expensive reverse lookups when applying moves or serving API responses.

Squares use `a1 = 0` through `h8 = 63`. White pawns move toward increasing ranks.

## Move Generation And Move Application

Legal move generation now computes king-safety constraints up front instead of applying every pseudo-legal candidate:

1. Build optimized bitboard attack maps from the current occupancy.
2. Find direct checkers on the side-to-move king.
3. Build a check mask: in single check, only capturing the checker or blocking the ray is allowed; in double check, only king moves are generated.
4. Scan rays out from the king to build pinned-piece masks, restricting pinned pieces to the pin ray.
5. Generate moves in stages: king moves, tactical moves, then quiet moves.

Sliding attacks are generated with occupancy-aware bitboard ray scans shared by attack detection, pseudo-legal generation, legal generation, and search move ordering. Perft and search still use the reversible make/unmake primitive for recursion, while legal generation avoids the old clone-and-filter path for ordinary moves. En passant keeps a focused make/unmake king-safety check because the captured pawn is not on the destination square and can expose discovered rook or queen attacks.

## Search

The search is fail-soft negamax alpha-beta with iterative deepening, PVS, quiescence search, SEE-assisted capture ordering, killer moves, history heuristic, soft/hard time management, and a Zobrist-keyed transposition table. The table uses depth-preferred replacement, replaces stale generations, ages entries between iterative-deepening generations, and is shared by opt-in Lazy SMP workers. Move ordering prioritizes TT moves, good SEE captures, killer quiets, history quiets, and finally bad captures.

Strength control is layered on top of exact legal generation. Search limits can request an approximate ELO, deterministic RNG seed, depth, time, or node budget. The engine searches legal root candidates, then applies an ELO profile that combines default depth, centipawn noise, and maximum allowed score loss. High levels at or above the deterministic threshold select the top-ranked root move and can be constrained by wall-clock time or nodes. Lower levels keep shallower default depth and can intentionally choose lower-ranked legal candidates. See `docs/strength-control.md` for the model and calibration notes.

Lazy SMP is off by default and enabled with `SearchLimits::threads` or the API `threads` field. Workers search the same root with shared hash information and deterministic root-order variation, then a simple vote weighted by worker score and depth chooses the final result. Search diagnostics report stop reason, time budgets, worker counts, PVS re-searches, beta cutoffs, killer/history hits, and SEE prunes. See `docs/search.md` for implementation details and research notes.

## API

The API is stateless by default. Requests carry FEN, and future repetition-aware analysis can carry move history because FEN alone cannot encode threefold repetition state. The OpenAPI contract lives at `openapi/stchess-api.yaml` and is served at `GET /openapi.yaml`.

## Desktop App

The desktop app uses `eframe`/`egui` for a native local window on macOS, Windows, and Linux. It consumes `stchess-advisor`, not `stchess-api`, so desktop interaction remains local and library-backed while the HTTP service stays available as a separate serving path. The GUI exposes legal play, FEN/UCI workflows, perft probes, search advice, ELO controls, soft/hard time controls, game-clock controls, and Lazy SMP thread settings.

## Static Web App

The static web app uses a small JSON-over-WASM adapter in `stchess-web` and plain browser assets. The app loads the engine inside a Web Worker, so board play, FEN/UCI workflows, perft probes, and advisory search run locally in the browser without an HTTP API. The browser build uses one worker for Azure Storage static website compatibility; native Lazy SMP remains available through the desktop app and API server.

## Benchmarks

Criterion benchmarks live in `crates/stchess-search/benches/engine_bench.rs`. They cover move generation, perft, static evaluation, and search throughput so optimization work has a stable local baseline.

## GPU Strategy

Classic alpha-beta search is branchy and latency-sensitive, so GPU acceleration is not the foundation. CUDA and Metal work should begin as optional batched evaluation backends and batch APIs where launch overhead can be amortized. CPU search remains the source of truth.
