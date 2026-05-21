use serde::{Deserialize, Serialize};
use stchess_core::{GameStatus, MoveFlag};
use stchess_search::SearchResult;

#[derive(Debug, Serialize)]
pub struct ErrorResponse {
    pub error: String,
}

#[derive(Debug, Serialize)]
pub struct HealthResponse {
    pub status: &'static str,
}

#[derive(Debug, Deserialize)]
pub struct FenRequest {
    pub fen: String,
}

#[derive(Debug, Serialize)]
pub struct ValidateResponse {
    pub valid: bool,
    pub normalized_fen: String,
    pub status: GameStatus,
    pub hash: u64,
}

#[derive(Debug, Serialize)]
pub struct MoveInfo {
    pub uci: String,
    pub from: String,
    pub to: String,
    pub promotion: Option<String>,
    pub flag: MoveFlag,
    pub capture: bool,
}

#[derive(Debug, Serialize)]
pub struct LegalMovesResponse {
    pub fen: String,
    pub count: usize,
    pub moves: Vec<MoveInfo>,
    pub status: GameStatus,
}

#[derive(Debug, Deserialize)]
pub struct ApplyMoveRequest {
    pub fen: String,
    #[serde(rename = "move")]
    pub chess_move: String,
}

#[derive(Debug, Serialize)]
pub struct ApplyMoveResponse {
    pub played: String,
    pub fen: String,
    pub status: GameStatus,
    pub hash: u64,
}

#[derive(Debug, Deserialize)]
pub struct PerftRequest {
    pub fen: String,
    pub depth: u32,
    #[serde(default)]
    pub divide: bool,
}

#[derive(Debug, Serialize)]
pub struct DivideEntry {
    pub uci: String,
    pub nodes: u64,
}

#[derive(Debug, Serialize)]
pub struct PerftResponse {
    pub depth: u32,
    pub nodes: u64,
    pub divide: Option<Vec<DivideEntry>>,
}

#[derive(Debug, Serialize)]
pub struct EvaluateResponse {
    pub score_cp: i32,
    pub white_score_cp: i32,
    pub status: GameStatus,
}

#[derive(Debug, Deserialize)]
pub struct SearchRequest {
    pub fen: String,
    pub depth: Option<u8>,
    pub time_ms: Option<u64>,
    pub time_seconds: Option<f64>,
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

#[derive(Debug, Serialize)]
pub struct SearchResponse {
    #[serde(flatten)]
    pub result: SearchResult,
}
