//! Reusable advisory layer for local apps built on STChessEngine.
//!
//! This crate keeps GUI clients independent from the HTTP API while still exposing the same
//! engine features: legal moves, FEN handling, evaluation, search limits, ELO controls, time
//! controls, and Lazy SMP worker settings.

use serde::{Deserialize, Serialize};
use stchess_core::clock::Instant;
use stchess_core::{legal_moves, perft, Color, GameStatus, Move, MoveFlag, PieceKind, Position};
use stchess_core::{ChessError, Result};
use stchess_search::{evaluate, Engine, SearchLimits, SearchResult};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AdvisorSettings {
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

impl Default for AdvisorSettings {
    fn default() -> Self {
        Self {
            depth: Some(3),
            time_ms: None,
            nodes: None,
            elo: None,
            rng_seed: None,
            threads: Some(1),
            soft_time_ms: None,
            hard_time_ms: None,
            remaining_time_ms: None,
            increment_ms: None,
            moves_to_go: None,
        }
    }
}

impl AdvisorSettings {
    #[must_use]
    pub fn search_limits(&self) -> SearchLimits {
        SearchLimits {
            depth: self.depth,
            time_ms: self.time_ms,
            nodes: self.nodes,
            elo: self.elo,
            rng_seed: self.rng_seed,
            threads: self.threads,
            soft_time_ms: self.soft_time_ms,
            hard_time_ms: self.hard_time_ms,
            remaining_time_ms: self.remaining_time_ms,
            increment_ms: self.increment_ms,
            moves_to_go: self.moves_to_go,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AdviceReport {
    pub fen: String,
    pub side_to_move: Color,
    pub status: GameStatus,
    pub static_eval_cp: i32,
    pub legal_move_count: usize,
    pub legal_moves: Vec<LegalMoveInfo>,
    pub search: SearchResult,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct LegalMoveInfo {
    pub uci: String,
    pub from: String,
    pub to: String,
    pub promotion: Option<PieceKind>,
    pub flag: MoveFlag,
    pub is_capture: bool,
    pub gives_check: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PerftReport {
    pub depth: u8,
    pub nodes: u64,
    pub elapsed_ms: u128,
}

#[derive(Debug, Default, Clone)]
pub struct Advisor {
    engine: Engine,
}

impl Advisor {
    #[must_use]
    pub fn new() -> Self {
        Self {
            engine: Engine::new(),
        }
    }

    #[must_use]
    pub fn analyze(&self, position: &Position, settings: &AdvisorSettings) -> AdviceReport {
        let legal_moves = legal_move_infos(position);
        let search = self.engine.search(position, settings.search_limits());

        AdviceReport {
            fen: position.to_fen(),
            side_to_move: position.side_to_move,
            status: position.status(),
            static_eval_cp: evaluate(position),
            legal_move_count: legal_moves.len(),
            legal_moves,
            search,
        }
    }

    pub fn apply_uci_move(&self, position: &Position, uci: &str) -> Result<Position> {
        position.apply_uci_move(uci)
    }

    pub fn load_fen(&self, fen: &str) -> Result<Position> {
        Position::from_fen(fen)
    }

    #[must_use]
    pub fn perft_report(&self, position: &Position, depth: u8) -> PerftReport {
        let started_at = Instant::now();
        let nodes = perft(position, u32::from(depth));

        PerftReport {
            depth,
            nodes,
            elapsed_ms: started_at.elapsed().as_millis(),
        }
    }
}

#[must_use]
pub fn legal_move_infos(position: &Position) -> Vec<LegalMoveInfo> {
    legal_moves(position)
        .into_iter()
        .map(|chess_move| legal_move_info(position, chess_move))
        .collect()
}

#[must_use]
pub fn legal_move_info(position: &Position, chess_move: Move) -> LegalMoveInfo {
    let gives_check = position
        .after_move_unchecked(chess_move)
        .is_ok_and(|next| next.is_in_check(next.side_to_move));

    LegalMoveInfo {
        uci: chess_move.uci(),
        from: chess_move.from.name(),
        to: chess_move.to.name(),
        promotion: chess_move.promotion,
        flag: chess_move.flag,
        is_capture: chess_move.flag == MoveFlag::EnPassant
            || position.piece_at(chess_move.to).is_some(),
        gives_check,
    }
}

#[must_use]
pub fn status_label(status: &GameStatus) -> String {
    match status {
        GameStatus::Ongoing => "ongoing".to_owned(),
        GameStatus::Checkmate { winner } => format!("checkmate, {winner:?} wins"),
        GameStatus::Stalemate => "stalemate".to_owned(),
        GameStatus::DrawFiftyMove => "draw by fifty-move rule".to_owned(),
        GameStatus::DrawInsufficientMaterial => "draw by insufficient material".to_owned(),
        GameStatus::DrawThreefoldRepetition => "draw by threefold repetition".to_owned(),
    }
}

pub fn legal_uci_move(position: &Position, uci: &str) -> Result<Move> {
    let requested = Move::from_uci(uci)?;
    legal_moves(position)
        .into_iter()
        .find(|candidate| candidate.same_uci_intent(requested))
        .ok_or_else(|| ChessError::InvalidMove(format!("move '{uci}' is not legal")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn analyze_startpos_reports_legal_moves_and_search() {
        let advisor = Advisor::new();
        let position = Position::from_fen("startpos").unwrap();
        let report = advisor.analyze(
            &position,
            &AdvisorSettings {
                depth: Some(1),
                ..AdvisorSettings::default()
            },
        );

        assert_eq!(report.legal_move_count, 20);
        assert!(report.search.best_move.is_some());
        assert_eq!(report.search.workers, 1);
    }

    #[test]
    fn legal_uci_move_rejects_illegal_move() {
        let position = Position::from_fen("startpos").unwrap();

        assert!(legal_uci_move(&position, "e2e4").is_ok());
        assert!(legal_uci_move(&position, "e2e5").is_err());
    }

    #[test]
    fn perft_report_uses_core_perft() {
        let advisor = Advisor::new();
        let position = Position::from_fen("startpos").unwrap();
        let report = advisor.perft_report(&position, 2);

        assert_eq!(report.depth, 2);
        assert_eq!(report.nodes, 400);
    }
}
