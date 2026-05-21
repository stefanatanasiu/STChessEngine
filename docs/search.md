# Search

STChessEngine search is a fail-soft negamax alpha-beta engine with iterative deepening. This document records the current implementation choices for the PVS, SEE, killer/history, time management, and Lazy SMP pass.

## Research Summary

The implementation follows standard chess-engine search practice, summarized from established engine literature and Chessprogramming Wiki references for Principal Variation Search, Static Exchange Evaluation, Killer Heuristic, History Heuristic, Time Management, and Lazy SMP.

- Principal Variation Search searches the first ordered move with the full alpha-beta window, then searches later moves with a null window around alpha. A full-window re-search is only needed when a scout search proves a move may improve alpha.
- Static Exchange Evaluation estimates whether a capture sequence on one square wins or loses material. It is useful for separating good and bad captures in move ordering and for pruning losing captures in quiescence.
- Killer moves are quiet moves that caused beta cutoffs at the same ply in nearby sibling nodes. They are ordered after the transposition-table move and good captures.
- History heuristic records quiet moves that cause cutoffs across positions. Depth-scaled bonuses and maluses keep good quiet moves high without saturating the table.
- Time management is safer with a soft bound and a hard bound. Iterative deepening checks the soft bound between completed depths so the engine can return a complete previous iteration; the hard bound is checked inside search.
- Lazy SMP runs multiple search workers on the same root with shared hash information and slightly varied root ordering, then uses worker voting to choose a final move.

## Implemented Search Stack

Current `stchess-search` includes:

- Iterative deepening over fail-soft negamax.
- PVS in the root and main negamax loops.
- Quiescence search with stand-pat evaluation.
- SEE-assisted move ordering and conservative SEE pruning for losing quiescence captures.
- Transposition-table move priority, TT bounds, depth-preferred replacement, and generation aging.
- Two-slot killer table indexed by ply.
- Color/from/to history table with gravity-style bounded updates.
- Soft and hard time limits, including derived limits from remaining time, increment, and moves to go.
- Opt-in Lazy SMP through `SearchLimits::threads`, using a shared transposition table and worker voting.

Legal move generation remains exact and is not weakened by any search heuristic.

## Search Limits

`SearchLimits` supports:

- `depth`: explicit maximum depth.
- `time_ms`: fixed hard wall-clock budget.
- `soft_time_ms`: preferred stop point between completed iterative-deepening depths.
- `hard_time_ms`: absolute stop point checked inside the search.
- `remaining_time_ms`: game-clock time remaining for the engine side.
- `increment_ms`: per-move increment used with remaining time.
- `moves_to_go`: moves remaining before the next time control; defaults internally to 30 when omitted.
- `nodes`: maximum node budget.
- `elo` and `rng_seed`: strength control.
- `threads`: requested Lazy SMP worker count. The engine clamps it to available hardware and an internal maximum.

If both `time_ms` and `hard_time_ms` are supplied, the tighter hard limit is used. If `time_ms` is supplied without `soft_time_ms`, the soft limit is 70 percent of `time_ms`. If only remaining-clock inputs are supplied, the engine reserves a small time buffer, allocates a soft budget from remaining time divided by moves to go plus half the increment, and caps the hard budget at roughly three times that soft budget.

The HTTP API adds conservative request guardrails for public-service safety: 16 KiB JSON bodies, FEN strings up to 1,024 bytes, search depth up to 16, fixed/soft/hard time inputs up to 300 seconds, nodes up to 100,000,000, threads up to 32, remaining clock up to 7,200,000 ms, increment up to 120,000 ms, moves-to-go up to 120, and perft depth up to 6. Direct library callers can use lower or higher limits appropriate to their embedding environment.

## Lazy SMP Notes

Lazy SMP is opt-in. The default remains one worker, preserving deterministic single-thread behavior for existing callers. When multiple workers are requested, workers search the same root with a shared transposition table and deterministic root-order jitter. The final result uses a simple voting rule weighted by worker score and completed depth.

This is intentionally conservative. It gives the engine a parallel-search path without introducing a large synchronization framework. Future tuning can add deeper shared root-move state, more sophisticated thread voting, and NUMA-aware TT layout.

## Diagnostics

`SearchResult` reports:

- `stop_reason`
- `soft_time_ms` and `hard_time_ms`
- `workers` and `completed_workers`
- `pvs_researches`
- `beta_cutoffs`
- `killer_hits`
- `history_hits`
- `see_prunes`

These are meant for benchmarking, API observability, and future tuning.
