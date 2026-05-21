use crate::eval::{evaluate, piece_value, PAWN_VALUE};
use crate::tt::{Bound, TranspositionTable};
use serde::{Deserialize, Serialize};
use stchess_core::clock::{Duration, Instant};
use stchess_core::{legal_moves, Color, GameStatus, Move, MoveFlag, PieceKind, Position, Square};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::thread;

const INF: i32 = 1_000_000;
const MATE_SCORE: i32 = 30_000;
const DEFAULT_MAX_DEPTH: u8 = 4;
const TIME_BOUND_MAX_DEPTH: u8 = 64;
const STRENGTH_MIN_ELO: u16 = 400;
const STRENGTH_MAX_ELO: u16 = 2_800;
const TIME_BOUND_ELO: u16 = 2_200;
const MAX_PLY: usize = 128;
const KILLER_SLOTS: usize = 2;
const MAX_HISTORY: i32 = 32_000;
const MAX_THREADS: usize = 32;

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct SearchLimits {
    pub depth: Option<u8>,
    pub time_ms: Option<u64>,
    pub nodes: Option<u64>,
    pub elo: Option<u16>,
    pub rng_seed: Option<u64>,
    pub threads: Option<usize>,
    pub soft_time_ms: Option<u64>,
    pub hard_time_ms: Option<u64>,
    pub remaining_time_ms: Option<u64>,
    pub increment_ms: Option<u64>,
    pub moves_to_go: Option<u16>,
}

impl Default for SearchLimits {
    fn default() -> Self {
        Self {
            depth: Some(DEFAULT_MAX_DEPTH),
            time_ms: None,
            nodes: None,
            elo: None,
            rng_seed: None,
            threads: None,
            soft_time_ms: None,
            hard_time_ms: None,
            remaining_time_ms: None,
            increment_ms: None,
            moves_to_go: None,
        }
    }
}

impl SearchLimits {
    #[must_use]
    pub fn for_elo(elo: u16) -> Self {
        Self {
            depth: None,
            elo: Some(elo),
            ..Self::default()
        }
    }

    #[must_use]
    pub fn with_time_seconds(mut self, seconds: f64) -> Self {
        if seconds.is_finite() && seconds > 0.0 {
            self.time_ms = Some((seconds * 1000.0).ceil().max(1.0) as u64);
        }
        self
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StrengthReport {
    pub requested_elo: u16,
    pub effective_elo: u16,
    pub default_depth: u8,
    pub noise_cp: i32,
    pub max_loss_cp: i32,
    pub candidate_count: usize,
    pub selected_move_rank: Option<usize>,
    pub selected_move_score_cp: Option<i32>,
    pub best_move_score_cp: Option<i32>,
    pub estimated_loss_cp: Option<i32>,
    pub rng_seed: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SearchStopReason {
    DepthLimit,
    SoftTime,
    HardTime,
    NodeLimit,
    NoLegalMoves,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SearchResult {
    pub best_move: Option<String>,
    pub pv: Vec<String>,
    pub score_cp: i32,
    pub depth: u8,
    pub nodes: u64,
    pub qnodes: u64,
    pub tt_hits: u64,
    pub tt_filled: usize,
    pub elapsed_ms: u128,
    pub nps: u64,
    pub status: GameStatus,
    pub strength: Option<StrengthReport>,
    pub stop_reason: SearchStopReason,
    pub soft_time_ms: Option<u64>,
    pub hard_time_ms: Option<u64>,
    pub workers: usize,
    pub completed_workers: usize,
    pub pvs_researches: u64,
    pub beta_cutoffs: u64,
    pub killer_hits: u64,
    pub history_hits: u64,
    pub see_prunes: u64,
}

#[derive(Debug, Default, Clone)]
pub struct Engine;

impl Engine {
    #[must_use]
    pub fn new() -> Self {
        Self
    }

    #[must_use]
    pub fn search(&self, position: &Position, limits: SearchLimits) -> SearchResult {
        let workers = requested_workers(&limits);
        if workers <= 1 {
            Searcher::new(limits).search(position)
        } else {
            lazy_smp_search(position, limits, workers)
        }
    }
}

struct Searcher {
    limits: SearchLimits,
    strength: Option<StrengthProfile>,
    time: TimeManager,
    started_at: Instant,
    table: SearchTable,
    killers: KillerTable,
    history: HistoryTable,
    worker_id: usize,
    workers: usize,
    nodes: u64,
    qnodes: u64,
    tt_hits: u64,
    pvs_researches: u64,
    beta_cutoffs: u64,
    killer_hits: u64,
    history_hits: u64,
    see_prunes: u64,
    stopped: bool,
    stop_reason: Option<SearchStopReason>,
}

impl Searcher {
    fn new(limits: SearchLimits) -> Self {
        Self::with_table(limits, SearchTable::local(), 0, 1)
    }

    fn with_table(
        limits: SearchLimits,
        table: SearchTable,
        worker_id: usize,
        workers: usize,
    ) -> Self {
        let strength = limits.elo.map(StrengthProfile::new);
        Self {
            limits,
            strength,
            time: TimeManager::new(limits),
            started_at: Instant::now(),
            table,
            killers: KillerTable::default(),
            history: HistoryTable::default(),
            worker_id,
            workers,
            nodes: 0,
            qnodes: 0,
            tt_hits: 0,
            pvs_researches: 0,
            beta_cutoffs: 0,
            killer_hits: 0,
            history_hits: 0,
            see_prunes: 0,
            stopped: false,
            stop_reason: None,
        }
    }

    fn search(&mut self, position: &Position) -> SearchResult {
        let max_depth = self.max_depth();
        let mut root = position.clone();
        let mut best_move = None;
        let mut best_score = evaluate(position);
        let mut completed_depth = 0;
        let mut completed_root_moves = Vec::new();

        for depth in 1..=max_depth {
            if completed_depth > 0 && self.time.soft_expired(self.started_at) {
                self.stop_reason = Some(SearchStopReason::SoftTime);
                break;
            }

            self.table.next_generation();
            let outcome = self.search_root(&mut root, depth);

            if outcome.no_legal_moves {
                best_score = outcome.score;
                completed_depth = depth;
                self.stop_reason = Some(SearchStopReason::NoLegalMoves);
                break;
            }

            if self.stopped && best_move.is_some() {
                break;
            }

            if outcome.best_move.is_some() {
                best_score = outcome.score;
                best_move = outcome.best_move;
                completed_depth = depth;
                completed_root_moves = outcome.root_moves;
            }

            if completed_depth > 0 && self.time.soft_expired(self.started_at) {
                self.stop_reason.get_or_insert(SearchStopReason::SoftTime);
                break;
            }

            if self.should_stop() {
                break;
            }
        }

        let strength = self.strength.map(|profile| {
            let seed = profile.seed(position.hash, self.limits.rng_seed);
            let selection = select_strength_move(profile, &completed_root_moves, seed);
            if let Some(selected) = selection.selected {
                best_move = Some(selected.root.chess_move);
                best_score = selected.root.score;
            }
            selection.report
        });

        self.build_result(position, best_move, best_score, completed_depth, strength)
    }

    fn build_result(
        &self,
        position: &Position,
        best_move: Option<Move>,
        best_score: i32,
        completed_depth: u8,
        strength: Option<StrengthReport>,
    ) -> SearchResult {
        let elapsed = self.started_at.elapsed();
        let elapsed_ms = elapsed.as_millis();
        let nps = if elapsed_ms == 0 {
            self.nodes
        } else {
            self.nodes.saturating_mul(1000) / elapsed_ms as u64
        };
        let pv = self.principal_variation(position, best_move, completed_depth);

        SearchResult {
            best_move: best_move.map(Move::uci),
            pv,
            score_cp: best_score,
            depth: completed_depth,
            nodes: self.nodes,
            qnodes: self.qnodes,
            tt_hits: self.tt_hits,
            tt_filled: self.table.filled(),
            elapsed_ms,
            nps,
            status: position.status(),
            strength,
            stop_reason: self.stop_reason.unwrap_or(SearchStopReason::DepthLimit),
            soft_time_ms: self.time.soft_ms(),
            hard_time_ms: self.time.hard_ms(),
            workers: self.workers,
            completed_workers: 1,
            pvs_researches: self.pvs_researches,
            beta_cutoffs: self.beta_cutoffs,
            killer_hits: self.killer_hits,
            history_hits: self.history_hits,
            see_prunes: self.see_prunes,
        }
    }

    fn max_depth(&self) -> u8 {
        if let Some(depth) = self.limits.depth {
            return depth.max(1);
        }

        if self.limits.time_ms.is_some()
            || self.limits.nodes.is_some()
            || self.limits.hard_time_ms.is_some()
            || self.limits.remaining_time_ms.is_some()
        {
            match self.strength {
                Some(profile) if profile.effective_elo < TIME_BOUND_ELO => {}
                _ => return TIME_BOUND_MAX_DEPTH,
            }
        }

        self.strength
            .map_or(DEFAULT_MAX_DEPTH, |profile| profile.default_depth)
            .max(1)
    }

    fn search_root(&mut self, position: &mut Position, depth: u8) -> RootSearchOutcome {
        let mut moves = legal_moves(position);
        if moves.is_empty() {
            return RootSearchOutcome {
                score: terminal_score(position, 0),
                best_move: None,
                root_moves: Vec::new(),
                no_legal_moves: true,
            };
        }

        let tt_move = self.probe_best_move(position.hash);
        self.order_moves(position, &mut moves, tt_move, 0, true);
        let original_alpha = -INF;
        let mut alpha = -INF;
        let beta = INF;
        let mut best_score = -INF;
        let mut best_move = None;
        let mut root_moves = Vec::with_capacity(moves.len());
        for (searched_moves, chess_move) in moves.into_iter().enumerate() {
            if self.should_stop() {
                break;
            }

            let undo = position
                .make_move_unchecked(chess_move)
                .expect("legal root move must apply");
            let mut score = if searched_moves == 0 {
                -self.negamax(position, depth.saturating_sub(1), -beta, -alpha, 1)
            } else {
                let scout_score =
                    -self.negamax(position, depth.saturating_sub(1), -alpha - 1, -alpha, 1);
                if scout_score > alpha && scout_score < beta && !self.stopped {
                    self.pvs_researches += 1;
                    -self.negamax(position, depth.saturating_sub(1), -beta, -alpha, 1)
                } else {
                    scout_score
                }
            };
            position.unmake_move_unchecked(undo);

            if self.stopped {
                score = evaluate(position);
            }

            root_moves.push(RootMove { chess_move, score });
            if score > best_score {
                best_score = score;
                best_move = Some(chess_move);
            }
            alpha = alpha.max(score);
        }

        if !self.stopped {
            let bound = classify_bound(best_score, original_alpha, beta);
            self.table
                .store(position.hash, depth, best_score, bound, best_move);
        }

        RootSearchOutcome {
            score: best_score,
            best_move,
            root_moves,
            no_legal_moves: false,
        }
    }

    fn negamax(
        &mut self,
        position: &mut Position,
        depth: u8,
        mut alpha: i32,
        beta: i32,
        ply: usize,
    ) -> i32 {
        if self.should_stop() {
            return evaluate(position);
        }
        self.nodes += 1;

        if let Some(node_limit) = self.limits.nodes {
            if self.nodes >= node_limit {
                self.set_stop(SearchStopReason::NodeLimit);
                return evaluate(position);
            }
        }

        let original_alpha = alpha;
        let key = position.hash;
        if let Some(entry) = self.table.probe(key) {
            self.tt_hits += 1;
            if entry.depth >= depth {
                match entry.bound {
                    Bound::Exact => return entry.score,
                    Bound::Lower => alpha = alpha.max(entry.score),
                    Bound::Upper => {
                        if entry.score <= alpha {
                            return entry.score;
                        }
                    }
                }
                if alpha >= beta {
                    return entry.score;
                }
            }
        }

        if depth == 0 {
            return self.quiescence(position, alpha, beta, ply);
        }

        let mut moves = legal_moves(position);
        if moves.is_empty() {
            return terminal_score(position, ply as i32);
        }

        let tt_move = self.probe_best_move(key);
        self.order_moves(position, &mut moves, tt_move, ply, false);
        let mut best_score = -INF;
        let mut best_move = None;
        let mut quiets_searched = Vec::new();
        let is_pv_node = beta - alpha > 1;

        for (searched_moves, chess_move) in moves.into_iter().enumerate() {
            let quiet = is_quiet(position, chess_move);
            let undo = position
                .make_move_unchecked(chess_move)
                .expect("legal child move must apply");

            let mut score = if searched_moves == 0 {
                -self.negamax(position, depth - 1, -beta, -alpha, ply + 1)
            } else {
                let scout_score = -self.negamax(position, depth - 1, -alpha - 1, -alpha, ply + 1);
                if is_pv_node && scout_score > alpha && scout_score < beta && !self.stopped {
                    self.pvs_researches += 1;
                    -self.negamax(position, depth - 1, -beta, -alpha, ply + 1)
                } else {
                    scout_score
                }
            };

            position.unmake_move_unchecked(undo);

            if self.stopped {
                score = evaluate(position);
            }

            if score > best_score {
                best_score = score;
                best_move = Some(chess_move);
            }

            if score >= beta {
                self.beta_cutoffs += 1;
                if quiet {
                    self.record_quiet_cutoff(
                        position.side_to_move,
                        chess_move,
                        &quiets_searched,
                        depth,
                        ply,
                    );
                }
                if !self.stopped {
                    self.table
                        .store(key, depth, score, Bound::Lower, Some(chess_move));
                }
                return score;
            }

            if score > alpha {
                alpha = score;
            }

            if quiet {
                quiets_searched.push(chess_move);
            }
            if self.should_stop() {
                break;
            }
        }

        if !self.stopped {
            self.table.store(
                key,
                depth,
                best_score,
                classify_bound(best_score, original_alpha, beta),
                best_move,
            );
        }

        best_score
    }

    fn quiescence(
        &mut self,
        position: &mut Position,
        mut alpha: i32,
        beta: i32,
        ply: usize,
    ) -> i32 {
        if self.should_stop() {
            return evaluate(position);
        }
        self.nodes += 1;
        self.qnodes += 1;

        if let Some(node_limit) = self.limits.nodes {
            if self.nodes >= node_limit {
                self.set_stop(SearchStopReason::NodeLimit);
                return evaluate(position);
            }
        }

        let in_check = position.is_in_check(position.side_to_move);
        let stand_pat = evaluate(position);
        if !in_check {
            if stand_pat >= beta {
                return beta;
            }
            alpha = alpha.max(stand_pat);
        }

        let mut moves = legal_moves(position);
        if moves.is_empty() {
            return if in_check {
                terminal_score(position, ply as i32)
            } else {
                alpha
            };
        }

        if !in_check {
            let before = moves.len();
            moves.retain(|chess_move| {
                is_tactical(position, *chess_move)
                    && static_exchange_eval(position, *chess_move) >= 0
            });
            self.see_prunes += before.saturating_sub(moves.len()) as u64;
            if moves.is_empty() {
                return alpha;
            }
        }

        self.order_moves(position, &mut moves, None, ply, false);
        for chess_move in moves {
            let undo = position
                .make_move_unchecked(chess_move)
                .expect("legal quiescence move must apply");
            let score = -self.quiescence(position, -beta, -alpha, ply + 1);
            position.unmake_move_unchecked(undo);
            if score >= beta {
                return beta;
            }
            alpha = alpha.max(score);
            if self.should_stop() {
                break;
            }
        }

        alpha
    }

    fn order_moves(
        &mut self,
        position: &Position,
        moves: &mut [Move],
        tt_move: Option<Move>,
        ply: usize,
        root_node: bool,
    ) {
        let mut scored = moves
            .iter()
            .copied()
            .map(|chess_move| {
                let score = self.move_order_score(position, chess_move, tt_move, ply, root_node);
                (chess_move, score)
            })
            .collect::<Vec<_>>();
        scored.sort_by(|left, right| {
            right
                .1
                .cmp(&left.1)
                .then_with(|| move_key(left.0).cmp(&move_key(right.0)))
        });
        for (slot, (chess_move, _)) in moves.iter_mut().zip(scored) {
            *slot = chess_move;
        }
    }

    fn move_order_score(
        &mut self,
        position: &Position,
        chess_move: Move,
        tt_move: Option<Move>,
        ply: usize,
        root_node: bool,
    ) -> i32 {
        let root_jitter = if root_node {
            root_order_jitter(chess_move, self.worker_id)
        } else {
            0
        };

        if tt_move.is_some_and(|candidate| candidate.same_uci_intent(chess_move)) {
            return 1_000_000 + root_jitter;
        }

        if is_tactical(position, chess_move) {
            let see = static_exchange_eval(position, chess_move);
            let capture = captured_value_for_move(position, chess_move);
            let attacker = position
                .piece_at(chess_move.from)
                .map_or(PieceKind::Pawn, |piece| piece.kind);
            let mvv_lva = capture * 10 - piece_value(attacker);
            let promotion = chess_move.promotion.map_or(0, piece_value);
            if see >= 0 {
                800_000 + see * 16 + mvv_lva + promotion + root_jitter
            } else {
                80_000 + see * 16 + mvv_lva + promotion + root_jitter
            }
        } else if let Some(slot) = self.killers.slot(ply, chess_move) {
            self.killer_hits += 1;
            700_000 - slot as i32 * 10_000 + root_jitter
        } else {
            let history = self.history.score(position.side_to_move, chess_move);
            if history > 0 {
                self.history_hits += 1;
            }
            300_000 + history + root_jitter
        }
    }

    fn record_quiet_cutoff(
        &mut self,
        side: Color,
        chess_move: Move,
        quiets_searched: &[Move],
        depth: u8,
        ply: usize,
    ) {
        self.killers.add(ply, chess_move);
        let bonus = i32::from(depth) * i32::from(depth) * 64;
        self.history.update(side, chess_move, bonus);
        for quiet in quiets_searched {
            self.history.update(side, *quiet, -bonus / 2);
        }
    }

    fn probe_best_move(&mut self, key: u64) -> Option<Move> {
        self.table.probe(key).and_then(|entry| {
            self.tt_hits += 1;
            entry.best_move
        })
    }

    fn principal_variation(
        &self,
        position: &Position,
        first_move: Option<Move>,
        max_depth: u8,
    ) -> Vec<String> {
        let mut line = Vec::new();
        let mut position = position.clone();
        let mut next_move = first_move;

        for _ in 0..max_depth {
            let Some(candidate) = next_move else {
                break;
            };
            let legal = legal_moves(&position)
                .into_iter()
                .find(|legal_move| legal_move.same_uci_intent(candidate));
            let Some(chess_move) = legal else {
                break;
            };
            line.push(chess_move.uci());
            if position.make_move_unchecked(chess_move).is_err() {
                break;
            }
            next_move = self
                .table
                .probe(position.hash)
                .and_then(|entry| entry.best_move);
        }

        line
    }

    fn should_stop(&mut self) -> bool {
        if self.stopped {
            return true;
        }
        if self.time.hard_expired(self.started_at) {
            self.set_stop(SearchStopReason::HardTime);
            return true;
        }
        false
    }

    fn set_stop(&mut self, reason: SearchStopReason) {
        self.stopped = true;
        self.stop_reason.get_or_insert(reason);
    }
}

#[derive(Debug, Clone, Copy)]
struct RootMove {
    chess_move: Move,
    score: i32,
}

struct RootSearchOutcome {
    score: i32,
    best_move: Option<Move>,
    root_moves: Vec<RootMove>,
    no_legal_moves: bool,
}

#[derive(Clone)]
enum SearchTable {
    Local(TranspositionTable),
    Shared(Arc<Mutex<TranspositionTable>>),
}

impl SearchTable {
    fn local() -> Self {
        Self::Local(TranspositionTable::default())
    }

    fn shared() -> Self {
        Self::Shared(Arc::new(Mutex::new(TranspositionTable::default())))
    }

    fn next_generation(&mut self) {
        match self {
            Self::Local(table) => table.next_generation(),
            Self::Shared(table) => table
                .lock()
                .expect("shared TT lock is healthy")
                .next_generation(),
        }
    }

    fn probe(&self, key: u64) -> Option<crate::tt::TranspositionEntry> {
        match self {
            Self::Local(table) => table.probe(key),
            Self::Shared(table) => table.lock().expect("shared TT lock is healthy").probe(key),
        }
    }

    fn store(&mut self, key: u64, depth: u8, score: i32, bound: Bound, best_move: Option<Move>) {
        match self {
            Self::Local(table) => table.store(key, depth, score, bound, best_move),
            Self::Shared(table) => table
                .lock()
                .expect("shared TT lock is healthy")
                .store(key, depth, score, bound, best_move),
        }
    }

    fn filled(&self) -> usize {
        match self {
            Self::Local(table) => table.filled(),
            Self::Shared(table) => table.lock().expect("shared TT lock is healthy").filled(),
        }
    }
}

#[derive(Clone)]
struct KillerTable {
    moves: [[Option<Move>; KILLER_SLOTS]; MAX_PLY],
}

impl KillerTable {
    fn add(&mut self, ply: usize, chess_move: Move) {
        let Some(slots) = self.moves.get_mut(ply) else {
            return;
        };
        if slots[0].is_some_and(|candidate| candidate.same_uci_intent(chess_move)) {
            return;
        }
        slots[1] = slots[0];
        slots[0] = Some(chess_move);
    }

    fn slot(&self, ply: usize, chess_move: Move) -> Option<usize> {
        self.moves.get(ply).and_then(|slots| {
            slots.iter().position(|candidate| {
                candidate.is_some_and(|stored| stored.same_uci_intent(chess_move))
            })
        })
    }
}

impl Default for KillerTable {
    fn default() -> Self {
        Self {
            moves: [[None; KILLER_SLOTS]; MAX_PLY],
        }
    }
}

#[derive(Clone)]
struct HistoryTable {
    values: [[[i32; 64]; 64]; 2],
}

impl HistoryTable {
    fn score(&self, side: Color, chess_move: Move) -> i32 {
        self.values[side.index()][chess_move.from.index()][chess_move.to.index()]
    }

    fn update(&mut self, side: Color, chess_move: Move, bonus: i32) {
        let entry = &mut self.values[side.index()][chess_move.from.index()][chess_move.to.index()];
        let clamped = bonus.clamp(-MAX_HISTORY, MAX_HISTORY);
        *entry += clamped - (*entry * clamped.abs() / MAX_HISTORY);
    }
}

impl Default for HistoryTable {
    fn default() -> Self {
        Self {
            values: [[[0; 64]; 64]; 2],
        }
    }
}

#[derive(Clone, Copy)]
struct TimeManager {
    soft_limit: Option<Duration>,
    hard_limit: Option<Duration>,
}

impl TimeManager {
    fn new(limits: SearchLimits) -> Self {
        let fixed_hard = min_nonzero(limits.time_ms, limits.hard_time_ms);
        let time_control = limits.remaining_time_ms.map(|remaining| {
            time_control_limits(remaining, limits.increment_ms, limits.moves_to_go)
        });

        let mut hard_ms = fixed_hard.or_else(|| time_control.map(|limits| limits.1));
        let mut soft_ms = limits
            .soft_time_ms
            .or_else(|| {
                limits
                    .time_ms
                    .map(|milliseconds| milliseconds.saturating_mul(7) / 10)
            })
            .or_else(|| time_control.map(|limits| limits.0));

        if let (Some(soft), Some(hard)) = (soft_ms, hard_ms) {
            if soft > hard {
                soft_ms = Some(hard);
            }
        }

        if hard_ms.is_none() && soft_ms.is_some() {
            hard_ms = soft_ms.map(|soft| soft.saturating_mul(2).max(soft));
        }

        Self {
            soft_limit: soft_ms.map(Duration::from_millis),
            hard_limit: hard_ms.map(Duration::from_millis),
        }
    }

    fn soft_expired(self, started_at: Instant) -> bool {
        self.soft_limit
            .is_some_and(|soft_limit| started_at.elapsed() >= soft_limit)
    }

    fn hard_expired(self, started_at: Instant) -> bool {
        self.hard_limit
            .is_some_and(|hard_limit| started_at.elapsed() >= hard_limit)
    }

    fn soft_ms(self) -> Option<u64> {
        self.soft_limit.map(duration_millis)
    }

    fn hard_ms(self) -> Option<u64> {
        self.hard_limit.map(duration_millis)
    }
}

#[derive(Debug, Clone, Copy)]
struct StrengthProfile {
    requested_elo: u16,
    effective_elo: u16,
    default_depth: u8,
    noise_cp: i32,
    max_loss_cp: i32,
}

impl StrengthProfile {
    fn new(requested_elo: u16) -> Self {
        let effective_elo = requested_elo.clamp(STRENGTH_MIN_ELO, STRENGTH_MAX_ELO);
        let default_depth = match effective_elo {
            0..=799 => 1,
            800..=1_199 => 2,
            1_200..=1_599 => 3,
            1_600..=1_999 => 4,
            2_000..=2_299 => 5,
            _ => 6,
        };

        let weakness = (STRENGTH_MAX_ELO - effective_elo) as i64;
        let span = (STRENGTH_MAX_ELO - STRENGTH_MIN_ELO) as i64;
        let weakness_squared = weakness * weakness;
        let span_squared = span * span;
        let noise_cp = if effective_elo >= 2_600 {
            0
        } else {
            ((weakness_squared * 900) / span_squared) as i32
        };
        let max_loss_cp = if noise_cp == 0 {
            0
        } else {
            35 + ((weakness_squared * 1_800) / span_squared) as i32
        };

        Self {
            requested_elo,
            effective_elo,
            default_depth,
            noise_cp,
            max_loss_cp,
        }
    }

    fn seed(self, position_hash: u64, rng_seed: Option<u64>) -> u64 {
        rng_seed.unwrap_or_else(|| {
            position_hash
                ^ ((u64::from(self.requested_elo)) << 48)
                ^ ((u64::from(self.effective_elo)) << 32)
                ^ 0x9e37_79b9_7f4a_7c15
        })
    }

    fn report(self, rng_seed: u64) -> StrengthReport {
        StrengthReport {
            requested_elo: self.requested_elo,
            effective_elo: self.effective_elo,
            default_depth: self.default_depth,
            noise_cp: self.noise_cp,
            max_loss_cp: self.max_loss_cp,
            candidate_count: 0,
            selected_move_rank: None,
            selected_move_score_cp: None,
            best_move_score_cp: None,
            estimated_loss_cp: None,
            rng_seed,
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct RankedRootMove {
    root: RootMove,
    rank: usize,
}

struct StrengthSelection {
    selected: Option<RankedRootMove>,
    report: StrengthReport,
}

fn lazy_smp_search(position: &Position, limits: SearchLimits, workers: usize) -> SearchResult {
    let started_at = Instant::now();
    let shared_table = SearchTable::shared();
    let mut handles = Vec::with_capacity(workers);

    for worker_id in 0..workers {
        let worker_position = position.clone();
        let worker_table = shared_table.clone();
        handles.push(thread::spawn(move || {
            Searcher::with_table(limits, worker_table, worker_id, workers).search(&worker_position)
        }));
    }

    let results = handles
        .into_iter()
        .filter_map(|handle| handle.join().ok())
        .collect::<Vec<_>>();

    if results.is_empty() {
        return Searcher::new(limits).search(position);
    }

    let mut selected = select_lazy_smp_result(&results);
    let elapsed_ms = started_at.elapsed().as_millis();
    selected.nodes = results.iter().map(|result| result.nodes).sum();
    selected.qnodes = results.iter().map(|result| result.qnodes).sum();
    selected.tt_hits = results.iter().map(|result| result.tt_hits).sum();
    selected.pvs_researches = results.iter().map(|result| result.pvs_researches).sum();
    selected.beta_cutoffs = results.iter().map(|result| result.beta_cutoffs).sum();
    selected.killer_hits = results.iter().map(|result| result.killer_hits).sum();
    selected.history_hits = results.iter().map(|result| result.history_hits).sum();
    selected.see_prunes = results.iter().map(|result| result.see_prunes).sum();
    selected.tt_filled = shared_table.filled();
    selected.elapsed_ms = elapsed_ms;
    selected.nps = if elapsed_ms == 0 {
        selected.nodes
    } else {
        selected.nodes.saturating_mul(1000) / elapsed_ms as u64
    };
    selected.workers = workers;
    selected.completed_workers = results.len();
    selected
}

fn select_lazy_smp_result(results: &[SearchResult]) -> SearchResult {
    let worst_score = results
        .iter()
        .map(|result| result.score_cp)
        .min()
        .unwrap_or(0);
    let mut votes = HashMap::<String, i64>::new();

    for result in results {
        if let Some(best_move) = &result.best_move {
            let weight =
                i64::from(result.score_cp - worst_score + 10) * i64::from(result.depth.max(1));
            *votes.entry(best_move.clone()).or_default() += weight.max(1);
        }
    }

    results
        .iter()
        .max_by(|left, right| {
            let left_vote = left
                .best_move
                .as_ref()
                .and_then(|best_move| votes.get(best_move))
                .copied()
                .unwrap_or_default();
            let right_vote = right
                .best_move
                .as_ref()
                .and_then(|best_move| votes.get(best_move))
                .copied()
                .unwrap_or_default();
            left_vote
                .cmp(&right_vote)
                .then_with(|| left.depth.cmp(&right.depth))
                .then_with(|| left.score_cp.cmp(&right.score_cp))
                .then_with(|| left.nodes.cmp(&right.nodes))
        })
        .expect("at least one worker result exists")
        .clone()
}

fn requested_workers(limits: &SearchLimits) -> usize {
    let requested = limits.threads.unwrap_or(1).max(1);
    if requested == 1 {
        return 1;
    }
    let available = thread::available_parallelism().map_or(1, usize::from);
    requested.min(available).clamp(1, MAX_THREADS)
}

fn select_strength_move(
    profile: StrengthProfile,
    root_moves: &[RootMove],
    seed: u64,
) -> StrengthSelection {
    let ranked = ranked_root_moves(root_moves);
    let mut report = profile.report(seed);
    let Some(best) = ranked.first().copied() else {
        return StrengthSelection {
            selected: None,
            report,
        };
    };

    let candidates = ranked
        .into_iter()
        .filter(|entry| {
            profile.noise_cp == 0
                || best.root.score.saturating_sub(entry.root.score) <= profile.max_loss_cp
        })
        .collect::<Vec<_>>();
    report.candidate_count = candidates.len();
    report.best_move_score_cp = Some(best.root.score);

    let selected = if profile.noise_cp == 0 {
        best
    } else {
        let mut rng = SplitMix64::new(seed);
        let mut selected = candidates[0];
        let mut selected_score = selected.root.score + rng.centered(profile.noise_cp);
        for candidate in candidates.iter().copied().skip(1) {
            let sampled_score = candidate.root.score + rng.centered(profile.noise_cp);
            if sampled_score > selected_score
                || (sampled_score == selected_score && candidate.rank < selected.rank)
            {
                selected = candidate;
                selected_score = sampled_score;
            }
        }
        selected
    };

    report.selected_move_rank = Some(selected.rank);
    report.selected_move_score_cp = Some(selected.root.score);
    report.estimated_loss_cp = Some(best.root.score.saturating_sub(selected.root.score));

    StrengthSelection {
        selected: Some(selected),
        report,
    }
}

fn ranked_root_moves(root_moves: &[RootMove]) -> Vec<RankedRootMove> {
    let mut sorted = root_moves.to_vec();
    sorted.sort_by(|left, right| {
        right
            .score
            .cmp(&left.score)
            .then_with(|| move_key(left.chess_move).cmp(&move_key(right.chess_move)))
    });
    sorted
        .into_iter()
        .enumerate()
        .map(|(index, root)| RankedRootMove {
            root,
            rank: index + 1,
        })
        .collect()
}

fn static_exchange_eval(position: &Position, chess_move: Move) -> i32 {
    let Some(attacker) = position.piece_at(chess_move.from) else {
        return 0;
    };

    let capture = captured_value_for_move(position, chess_move);
    let promotion = promotion_delta(attacker.kind, chess_move.promotion);
    if capture == 0 && promotion == 0 {
        return 0;
    }

    let mut next = position.clone();
    if next.make_move_unchecked(chess_move).is_err() {
        return capture + promotion;
    }
    capture + promotion - see_recaptures(&next, chess_move.to, 0)
}

fn see_recaptures(position: &Position, target: Square, depth: usize) -> i32 {
    if depth >= 16 {
        return 0;
    }
    let Some(target_piece) = position.piece_at(target) else {
        return 0;
    };

    let mut captures = legal_moves(position)
        .into_iter()
        .filter(|chess_move| {
            chess_move.to == target && position.piece_at(chess_move.from).is_some()
        })
        .collect::<Vec<_>>();
    captures.sort_by_key(|chess_move| attacker_value(position, *chess_move));

    let Some(chess_move) = captures.first().copied() else {
        return 0;
    };

    let Some(attacker) = position.piece_at(chess_move.from) else {
        return 0;
    };
    let mut next = position.clone();
    if next.make_move_unchecked(chess_move).is_err() {
        return 0;
    }

    let gain = piece_value(target_piece.kind)
        + promotion_delta(attacker.kind, chess_move.promotion)
        - see_recaptures(&next, target, depth + 1);
    gain.max(0)
}

fn attacker_value(position: &Position, chess_move: Move) -> i32 {
    position
        .piece_at(chess_move.from)
        .map_or(PAWN_VALUE, |piece| piece_value(piece.kind))
}

fn captured_value_for_move(position: &Position, chess_move: Move) -> i32 {
    if chess_move.flag == MoveFlag::EnPassant {
        return PAWN_VALUE;
    }
    position
        .piece_at(chess_move.to)
        .map_or(0, |piece| piece_value(piece.kind))
}

fn promotion_delta(attacker: PieceKind, promotion: Option<PieceKind>) -> i32 {
    promotion.map_or(0, |promotion| {
        piece_value(promotion) - piece_value(attacker)
    })
}

fn terminal_score(position: &Position, ply: i32) -> i32 {
    if position.is_in_check(position.side_to_move) {
        -MATE_SCORE + ply
    } else {
        0
    }
}

fn classify_bound(score: i32, original_alpha: i32, beta: i32) -> Bound {
    if score <= original_alpha {
        Bound::Upper
    } else if score >= beta {
        Bound::Lower
    } else {
        Bound::Exact
    }
}

fn is_tactical(position: &Position, chess_move: Move) -> bool {
    chess_move.promotion.is_some()
        || chess_move.flag == MoveFlag::EnPassant
        || position.piece_at(chess_move.to).is_some()
}

fn is_quiet(position: &Position, chess_move: Move) -> bool {
    !is_tactical(position, chess_move)
}

fn move_key(chess_move: Move) -> (usize, usize, usize) {
    (
        chess_move.from.index(),
        chess_move.to.index(),
        chess_move.promotion.map_or(0, |piece| piece.index() + 1),
    )
}

fn root_order_jitter(chess_move: Move, worker_id: usize) -> i32 {
    if worker_id == 0 {
        return 0;
    }
    let mut value = move_key_u64(chess_move) ^ ((worker_id as u64) << 32);
    value = value.wrapping_mul(0x9e37_79b9_7f4a_7c15);
    ((value >> 48) as i32 % 4_001) - 2_000
}

fn move_key_u64(chess_move: Move) -> u64 {
    chess_move.from.index() as u64
        | ((chess_move.to.index() as u64) << 6)
        | ((chess_move.promotion.map_or(0, |piece| piece.index() + 1) as u64) << 12)
}

fn min_nonzero(left: Option<u64>, right: Option<u64>) -> Option<u64> {
    match (left, right) {
        (Some(left), Some(right)) => Some(left.min(right).max(1)),
        (Some(value), None) | (None, Some(value)) => Some(value.max(1)),
        (None, None) => None,
    }
}

fn time_control_limits(
    remaining_ms: u64,
    increment_ms: Option<u64>,
    moves_to_go: Option<u16>,
) -> (u64, u64) {
    let moves = u64::from(moves_to_go.unwrap_or(30).max(1));
    let increment = increment_ms.unwrap_or_default();
    let reserve = remaining_ms / 20;
    let spendable = remaining_ms.saturating_sub(reserve).max(1);
    let soft = (spendable / moves).saturating_add(increment / 2).max(1);
    let hard = soft
        .saturating_mul(3)
        .min(remaining_ms.saturating_sub(10).max(1))
        .max(soft);
    (soft, hard)
}

fn duration_millis(duration: Duration) -> u64 {
    duration.as_millis().min(u128::from(u64::MAX)) as u64
}

struct SplitMix64 {
    state: u64,
}

impl SplitMix64 {
    fn new(seed: u64) -> Self {
        Self { state: seed }
    }

    fn centered(&mut self, magnitude: i32) -> i32 {
        if magnitude <= 0 {
            return 0;
        }
        let width = (magnitude as u64) * 2 + 1;
        (self.next_u64() % width) as i32 - magnitude
    }

    fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut value = self.state;
        value = (value ^ (value >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        value = (value ^ (value >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        value ^ (value >> 31)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn high_elo_strength_selects_the_best_ranked_move() {
        let profile = StrengthProfile::new(2_800);
        let moves = sample_root_moves();
        let selection = select_strength_move(profile, &moves, 1);
        let selected = selection.selected.expect("root move exists");

        assert_eq!(selected.rank, 1);
        assert_eq!(selection.report.noise_cp, 0);
        assert_eq!(selection.report.estimated_loss_cp, Some(0));
    }

    #[test]
    fn low_elo_strength_can_select_a_lower_ranked_move() {
        let profile = StrengthProfile::new(400);
        let moves = sample_root_moves();
        let selection = (0..1_000)
            .map(|seed| select_strength_move(profile, &moves, seed))
            .find(|selection| selection.selected.is_some_and(|selected| selected.rank > 1))
            .expect("low ELO sampling should be able to choose weaker candidates");
        let selected = selection.selected.expect("selected move exists");

        assert!(selected.rank > 1);
        assert!(selection.report.noise_cp > 0);
        assert!(selection.report.estimated_loss_cp.unwrap_or_default() > 0);
    }

    #[test]
    fn see_identifies_losing_and_winning_captures() {
        let losing = Position::from_fen("k3r3/8/8/8/8/8/4p3/K3Q3 w - - 0 1").unwrap();
        let winning = Position::from_fen("k7/8/8/8/8/8/4r3/K3Q3 w - - 0 1").unwrap();

        assert!(static_exchange_eval(&losing, Move::from_uci("e1e2").unwrap()) < 0);
        assert!(static_exchange_eval(&winning, Move::from_uci("e1e2").unwrap()) > 0);
    }

    #[test]
    fn time_control_allocates_soft_and_hard_limits() {
        let time = TimeManager::new(SearchLimits {
            depth: None,
            remaining_time_ms: Some(60_000),
            increment_ms: Some(1_000),
            moves_to_go: Some(30),
            ..SearchLimits::default()
        });

        assert!(time.soft_ms().unwrap() > 0);
        assert!(time.hard_ms().unwrap() >= time.soft_ms().unwrap());
    }

    fn sample_root_moves() -> [RootMove; 3] {
        [
            RootMove {
                chess_move: test_move("a2", "a3"),
                score: 120,
            },
            RootMove {
                chess_move: test_move("b2", "b3"),
                score: 80,
            },
            RootMove {
                chess_move: test_move("c2", "c3"),
                score: -40,
            },
        ]
    }

    fn test_move(from: &str, to: &str) -> Move {
        Move::new(
            Square::from_name(from).expect("from square is valid"),
            Square::from_name(to).expect("to square is valid"),
            MoveFlag::Normal,
        )
    }
}
