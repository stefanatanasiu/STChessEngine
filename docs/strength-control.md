# Strength Control

STChessEngine supports approximate ELO-style move choice through `stchess-search` and the `/v1/search` endpoint. Legal move generation remains exact: the engine never hides legal moves or invents illegal ones. The strength setting changes which legal root move is selected after search.

## Research Findings

Common chess engines separate rule-correct move generation from playing strength. Weakening move generation itself is dangerous because it creates illegal behavior and breaks perft, search, and GUI assumptions. The safer design is to generate all legal moves, search them, then select a move using a strength model.

Practical strength controls usually combine several levers:

- Search effort: lower levels use lower default depth or node budgets. Higher levels can search until constrained by time, depth, or nodes.
- Root move scoring: the engine evaluates root candidates, not just the single best move.
- Controlled imprecision: lower levels add more centipawn noise and allow larger score drops from the best candidate.
- Reproducibility: seeded randomness lets API and library callers reproduce a move choice when needed.
- Calibration: a requested ELO is an approximation until it is tuned through match-play against rated engines or human test pools.

## Current Model

The public search limits now include:

- `depth`: maximum search depth. If set, it wins over the ELO default depth.
- `time_ms`: wall-clock search budget in milliseconds.
- `soft_time_ms` and `hard_time_ms`: preferred and absolute wall-clock limits.
- `remaining_time_ms`, `increment_ms`, and `moves_to_go`: game-clock style time allocation.
- `nodes`: maximum searched nodes.
- `elo`: requested playing strength.
- `rng_seed`: optional deterministic seed for strength sampling.
- `threads`: optional Lazy SMP worker count for high-strength searches.

The HTTP API additionally accepts `time_seconds`; when both `time_ms` and `time_seconds` are supplied, the tighter limit is used.

Requested ELO is accepted from 100 through 3200 by the API. The current strength model clamps internally to 400 through 2800 and reports both `requested_elo` and `effective_elo`.

For public-service safety, the API validates expensive search controls: depth is capped at 16, fixed/soft/hard time inputs are capped at 300 seconds, nodes are capped at 100,000,000, and Lazy SMP workers are capped at 32. Library callers can still choose their own limits directly through `SearchLimits`.

Default depth by effective ELO:

| Effective ELO | Default depth |
| --- | --- |
| 400-799 | 1 |
| 800-1199 | 2 |
| 1200-1599 | 3 |
| 1600-1999 | 4 |
| 2000-2299 | 5 |
| 2300-2800 | 6 |

When an explicit `time_ms`, `time_seconds`, or `nodes` limit is supplied without an explicit depth, levels at or above 2200 can search iteratively up to the time or node budget. Lower levels keep their ELO depth cap so a low-ELO request does not become strong just because a long time limit was supplied.

For ELO below 2600, root candidates are sampled with deterministic centipawn noise and a maximum allowed loss from the best searched candidate. Both the noise and allowed loss shrink as ELO increases. At 2600 and above, the sampler uses zero noise and selects the top-ranked root candidate.

## API Example

```sh
curl -s http://127.0.0.1:8080/v1/search \
  -H 'content-type: application/json' \
  -d '{
    "fen": "startpos",
    "elo": 1200,
    "time_seconds": 1.5,
    "rng_seed": 42
  }'
```

The response includes the normal search result plus `strength` metadata:

```json
{
  "best_move": "b1c3",
  "depth": 3,
  "strength": {
    "requested_elo": 1200,
    "effective_elo": 1200,
    "default_depth": 3,
    "noise_cp": 400,
    "max_loss_cp": 835,
    "candidate_count": 20,
    "selected_move_rank": 4,
    "estimated_loss_cp": 32,
    "rng_seed": 42
  }
}
```

Exact values vary with position, depth, time budget, and seed.

## Library Example

```rust
use stchess_core::Position;
use stchess_search::{Engine, SearchLimits};

fn main() -> stchess_core::Result<()> {
  let position = Position::from_fen("startpos")?;
  let result = Engine::new().search(
    &position,
    SearchLimits::for_elo(1200).with_time_seconds(1.5),
  );

  println!("move: {:?}", result.best_move);
  println!("strength: {:?}", result.strength);
  Ok(())
}
```

Use `rng_seed` when you want reproducible weaker-level move choices:

```rust
let result = Engine::new().search(
    &position,
    SearchLimits {
        elo: Some(900),
        rng_seed: Some(42),
        ..SearchLimits::default()
    },
);
```

## Calibration Path

The implementation is deterministic, documented, and test-covered, but the label "ELO" remains approximate. To make it statistically meaningful, the next calibration step is to run gauntlets against rated reference engines or bot pools, fit the noise/depth table from game outcomes, and version the resulting strength model.
