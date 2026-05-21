use crate::contracts::{
    ApplyMoveRequest, ApplyMoveResponse, DivideEntry, ErrorResponse, EvaluateResponse, FenRequest,
    HealthResponse, LegalMovesResponse, MoveInfo, PerftRequest, PerftResponse, SearchRequest,
    SearchResponse, ValidateResponse,
};
use axum::extract::DefaultBodyLimit;
use axum::http::header;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use stchess_core::{divide, legal_moves, perft, Move, MoveFlag, Position};
use stchess_search::{evaluate, evaluate_white, Engine, SearchLimits};

const MIN_REQUEST_ELO: u16 = 100;
const MAX_REQUEST_ELO: u16 = 3_200;
const MAX_JSON_BODY_BYTES: usize = 16 * 1024;
const MAX_FEN_BYTES: usize = 1_024;
const MAX_UCI_BYTES: usize = 5;
const MAX_PERFT_DEPTH: u32 = 6;
const MAX_SEARCH_DEPTH: u8 = 16;
const MAX_SEARCH_TIME_MS: u64 = 300_000;
const MAX_SEARCH_NODES: u64 = 100_000_000;
const MAX_SEARCH_THREADS: usize = 32;
const MAX_REMAINING_TIME_MS: u64 = 7_200_000;
const MAX_INCREMENT_MS: u64 = 120_000;
const MAX_MOVES_TO_GO: u16 = 120;

pub fn router() -> Router {
    Router::new()
        .route("/healthz", get(healthz))
        .route("/openapi.yaml", get(openapi_yaml))
        .route("/v1/position/validate", post(validate_position))
        .route("/v1/moves/legal", post(legal_moves_route))
        .route("/v1/moves/apply", post(apply_move_route))
        .route("/v1/perft", post(perft_route))
        .route("/v1/evaluate", post(evaluate_route))
        .route("/v1/search", post(search_route))
        .layer(DefaultBodyLimit::max(MAX_JSON_BODY_BYTES))
}

async fn healthz() -> Json<HealthResponse> {
    Json(HealthResponse { status: "ok" })
}

async fn openapi_yaml() -> impl IntoResponse {
    (
        [(header::CONTENT_TYPE, "application/yaml; charset=utf-8")],
        include_str!("../../../openapi/stchess-api.yaml"),
    )
}

async fn validate_position(Json(request): Json<FenRequest>) -> ApiResult<Json<ValidateResponse>> {
    let position = parse_position(&request.fen)?;
    Ok(Json(ValidateResponse {
        valid: true,
        normalized_fen: position.to_fen(),
        status: position.status(),
        hash: position.hash,
    }))
}

async fn legal_moves_route(Json(request): Json<FenRequest>) -> ApiResult<Json<LegalMovesResponse>> {
    let position = parse_position(&request.fen)?;
    let moves = legal_moves(&position)
        .into_iter()
        .map(|chess_move| move_info(&position, chess_move))
        .collect::<Vec<_>>();

    Ok(Json(LegalMovesResponse {
        fen: position.to_fen(),
        count: moves.len(),
        moves,
        status: position.status(),
    }))
}

async fn apply_move_route(
    Json(request): Json<ApplyMoveRequest>,
) -> ApiResult<Json<ApplyMoveResponse>> {
    validate_uci(&request.chess_move)?;
    let position = parse_position(&request.fen)?;
    let next = position
        .apply_uci_move(&request.chess_move)
        .map_err(ApiError::bad_request)?;
    Ok(Json(ApplyMoveResponse {
        played: request.chess_move,
        fen: next.to_fen(),
        status: next.status(),
        hash: next.hash,
    }))
}

async fn perft_route(Json(request): Json<PerftRequest>) -> ApiResult<Json<PerftResponse>> {
    validate_perft_depth(request.depth)?;
    let position = parse_position(&request.fen)?;
    let divide_entries = if request.divide {
        Some(
            divide(&position, request.depth)
                .map_err(ApiError::bad_request)?
                .into_iter()
                .map(|(chess_move, nodes)| DivideEntry {
                    uci: chess_move.uci(),
                    nodes,
                })
                .collect(),
        )
    } else {
        None
    };

    Ok(Json(PerftResponse {
        depth: request.depth,
        nodes: perft(&position, request.depth),
        divide: divide_entries,
    }))
}

async fn evaluate_route(Json(request): Json<FenRequest>) -> ApiResult<Json<EvaluateResponse>> {
    let position = parse_position(&request.fen)?;
    Ok(Json(EvaluateResponse {
        score_cp: evaluate(&position),
        white_score_cp: evaluate_white(&position),
        status: position.status(),
    }))
}

async fn search_route(Json(request): Json<SearchRequest>) -> ApiResult<Json<SearchResponse>> {
    validate_search_request(&request)?;
    let position = parse_position(&request.fen)?;
    let time_ms = resolve_time_ms(&request)?;
    validate_elo(request.elo)?;
    let result = Engine::new().search(
        &position,
        SearchLimits {
            depth: request.depth,
            time_ms,
            nodes: request.nodes,
            elo: request.elo,
            rng_seed: request.rng_seed,
            threads: request.threads,
            soft_time_ms: request.soft_time_ms,
            hard_time_ms: request.hard_time_ms,
            remaining_time_ms: request.remaining_time_ms,
            increment_ms: request.increment_ms,
            moves_to_go: request.moves_to_go,
        },
    );

    Ok(Json(SearchResponse { result }))
}

fn resolve_time_ms(request: &SearchRequest) -> ApiResult<Option<u64>> {
    let seconds_ms = request.time_seconds.map(seconds_to_millis).transpose()?;
    Ok(match (request.time_ms, seconds_ms) {
        (Some(milliseconds), Some(from_seconds)) => Some(milliseconds.min(from_seconds)),
        (Some(milliseconds), None) => Some(milliseconds),
        (None, Some(from_seconds)) => Some(from_seconds),
        (None, None) => None,
    })
}

fn seconds_to_millis(seconds: f64) -> ApiResult<u64> {
    if !seconds.is_finite() || seconds <= 0.0 {
        return Err(ApiError::bad_request(
            "time_seconds must be a positive finite number",
        ));
    }
    let milliseconds = (seconds * 1000.0).ceil();
    if milliseconds > u64::MAX as f64 {
        return Err(ApiError::bad_request("time_seconds is too large"));
    }
    Ok(milliseconds.max(1.0) as u64)
}

fn validate_elo(elo: Option<u16>) -> ApiResult<()> {
    if let Some(elo) = elo {
        if !(MIN_REQUEST_ELO..=MAX_REQUEST_ELO).contains(&elo) {
            return Err(ApiError::bad_request(format!(
                "elo must be between {MIN_REQUEST_ELO} and {MAX_REQUEST_ELO}"
            )));
        }
    }
    Ok(())
}

fn parse_position(fen: &str) -> ApiResult<Position> {
    validate_fen(fen)?;
    Position::from_fen(fen).map_err(ApiError::bad_request)
}

fn validate_fen(fen: &str) -> ApiResult<()> {
    if fen.len() > MAX_FEN_BYTES {
        return Err(ApiError::bad_request(format!(
            "fen must be at most {MAX_FEN_BYTES} bytes"
        )));
    }
    Ok(())
}

fn validate_uci(chess_move: &str) -> ApiResult<()> {
    if chess_move.is_empty() || chess_move.len() > MAX_UCI_BYTES {
        return Err(ApiError::bad_request(format!(
            "move must be a UCI move of at most {MAX_UCI_BYTES} bytes"
        )));
    }
    Ok(())
}

fn validate_perft_depth(depth: u32) -> ApiResult<()> {
    if depth > MAX_PERFT_DEPTH {
        return Err(ApiError::bad_request(format!(
            "perft depth must be at most {MAX_PERFT_DEPTH}"
        )));
    }
    Ok(())
}

fn validate_search_request(request: &SearchRequest) -> ApiResult<()> {
    validate_optional_u8("depth", request.depth, 1, MAX_SEARCH_DEPTH)?;
    validate_optional_u64("time_ms", request.time_ms, 1, MAX_SEARCH_TIME_MS)?;
    validate_optional_seconds(request.time_seconds)?;
    validate_optional_u64("nodes", request.nodes, 1, MAX_SEARCH_NODES)?;
    validate_optional_usize("threads", request.threads, 1, MAX_SEARCH_THREADS)?;
    validate_optional_u64("soft_time_ms", request.soft_time_ms, 1, MAX_SEARCH_TIME_MS)?;
    validate_optional_u64("hard_time_ms", request.hard_time_ms, 1, MAX_SEARCH_TIME_MS)?;
    validate_optional_u64(
        "remaining_time_ms",
        request.remaining_time_ms,
        1,
        MAX_REMAINING_TIME_MS,
    )?;
    validate_optional_u64("increment_ms", request.increment_ms, 0, MAX_INCREMENT_MS)?;
    validate_optional_u16("moves_to_go", request.moves_to_go, 1, MAX_MOVES_TO_GO)?;
    Ok(())
}

fn validate_optional_seconds(value: Option<f64>) -> ApiResult<()> {
    if let Some(seconds) = value {
        if !seconds.is_finite() || seconds <= 0.0 {
            return Err(ApiError::bad_request(
                "time_seconds must be a positive finite number",
            ));
        }
        if seconds > MAX_SEARCH_TIME_MS as f64 / 1000.0 {
            return Err(ApiError::bad_request(format!(
                "time_seconds must be at most {} seconds",
                MAX_SEARCH_TIME_MS / 1000
            )));
        }
    }
    Ok(())
}

fn validate_optional_u8(label: &str, value: Option<u8>, min: u8, max: u8) -> ApiResult<()> {
    if let Some(value) = value {
        if value < min || value > max {
            return Err(ApiError::bad_request(format!(
                "{label} must be between {min} and {max}"
            )));
        }
    }
    Ok(())
}

fn validate_optional_u16(label: &str, value: Option<u16>, min: u16, max: u16) -> ApiResult<()> {
    if let Some(value) = value {
        if value < min || value > max {
            return Err(ApiError::bad_request(format!(
                "{label} must be between {min} and {max}"
            )));
        }
    }
    Ok(())
}

fn validate_optional_u64(label: &str, value: Option<u64>, min: u64, max: u64) -> ApiResult<()> {
    if let Some(value) = value {
        if value < min || value > max {
            return Err(ApiError::bad_request(format!(
                "{label} must be between {min} and {max}"
            )));
        }
    }
    Ok(())
}

fn validate_optional_usize(
    label: &str,
    value: Option<usize>,
    min: usize,
    max: usize,
) -> ApiResult<()> {
    if let Some(value) = value {
        if value < min || value > max {
            return Err(ApiError::bad_request(format!(
                "{label} must be between {min} and {max}"
            )));
        }
    }
    Ok(())
}

fn move_info(position: &Position, chess_move: Move) -> MoveInfo {
    let capture =
        position.piece_at(chess_move.to).is_some() || chess_move.flag == MoveFlag::EnPassant;
    MoveInfo {
        uci: chess_move.uci(),
        from: chess_move.from.name(),
        to: chess_move.to.name(),
        promotion: chess_move
            .promotion
            .map(|piece| format!("{piece:?}").to_ascii_lowercase()),
        flag: chess_move.flag,
        capture,
    }
}

type ApiResult<T> = std::result::Result<T, ApiError>;

#[derive(Debug)]
struct ApiError {
    status: StatusCode,
    message: String,
}

impl ApiError {
    fn bad_request(error: impl std::fmt::Display) -> Self {
        Self {
            status: StatusCode::BAD_REQUEST,
            message: error.to_string(),
        }
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        (
            self.status,
            Json(ErrorResponse {
                error: self.message,
            }),
        )
            .into_response()
    }
}
