# Contributing

STChessEngine is a from-scratch chess engine. Contributions are welcome, but engine logic must stay original to this repository.

## Development Checks

Run these before opening a pull request:

```sh
cargo fmt --check
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace
RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps
./scripts/build-web.sh
```

## From-Scratch Rule

Do not add chess calculation libraries or copy engine code into this repository. Do not depend on crates or packages such as `chess`, `shakmaty`, `pleco`, Stockfish-derived code, Syzygy/tablebase probes, opening-book engines, or precomputed move-generation tables copied from another engine.

Infrastructure dependencies are fine when they are not chess calculators: HTTP servers, serialization, logging, testing, benchmarking, profiling, container tooling, and optional GPU runtime bindings.

## Public API Changes

When changing request or response types, update all of these together:

- `crates/stchess-api/src/contracts.rs`
- `crates/stchess-api/src/routes.rs`
- `openapi/stchess-api.yaml`
- Relevant docs under `docs/`
- API integration tests

## Security

Do not commit secrets, credentials, generated build output, or local environment files. See `SECURITY.md` for vulnerability reporting and deployment notes.