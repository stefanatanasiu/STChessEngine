# Desktop App

The local GUI is provided by the `stchess-desktop` crate. It is a native Rust desktop app built with `eframe`/`egui`, so it runs locally on macOS and can be built on Windows and Linux from the same source.

## Architecture

The desktop app does not call the HTTP API internally. It embeds the engine through a reusable library stack:

- `stchess-core`: board state, legal move generation, FEN, UCI, status, and perft.
- `stchess-search`: evaluation, PVS alpha-beta, quiescence, SEE, killer/history heuristics, time controls, ELO controls, and Lazy SMP.
- `stchess-advisor`: app-facing advisory facade for legal-move metadata, search settings, analysis reports, FEN loading, UCI move application, and perft reports.
- `stchess-desktop`: native GUI and local user workflow.
- `stchess-api`: remains a separate optional HTTP surface for local or cloud serving.

This keeps engine logic, advisory/session logic, desktop UI, and API serving separate.

## Run On macOS

```sh
cargo run -p stchess-desktop --release
```

For a reusable local binary:

```sh
cargo build -p stchess-desktop --release
./target/release/stchess-desktop
```

Run the binary from the workspace root with the `./target/release/stchess-desktop` path shown above, or change into `target/release` before running `./stchess-desktop`.

## Build On Windows And Linux

Build on the target platform with the same package command:

```sh
cargo build -p stchess-desktop --release
```

Windows produces `target/release/stchess-desktop.exe`. Linux produces `target/release/stchess-desktop`. Linux systems need the usual native windowing and graphics development packages for `winit`/`egui` applications, such as X11 or Wayland and OpenGL stack packages from the distribution.

## Current GUI Features

- Local board play with exact legal move validation.
- Click-to-move piece interaction with legal-target highlighting.
- UCI move input.
- FEN load and current-FEN refresh.
- Move history and legal move list.
- Promotion selection.
- Board orientation toggle.
- Engine analysis with best move, principal variation, score, nodes, NPS, stop reason, worker counts, PVS re-searches, beta cutoffs, killer/history hits, and SEE prunes.
- ELO, depth, node, fixed time, soft/hard time, game-clock, increment, moves-to-go, RNG seed, and Lazy SMP thread controls.
- The desktop ELO control uses the engine's effective strength range, 400 through 2800; the HTTP API accepts 100 through 3200 and reports the internally clamped effective value.
- One-click best-move application.
- Perft probe for local move-generation validation.

## Tests

The desktop crate includes unit coverage for board-orientation mapping and default app state. The advisor crate covers analysis reports, legal UCI validation, and perft reporting. Run all tests with:

```sh
cargo test --workspace
```