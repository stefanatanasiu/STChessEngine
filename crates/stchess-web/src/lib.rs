//! Browser WebAssembly adapter for the static STChessEngine web app.
//!
//! The adapter intentionally uses a tiny JSON-over-WASM ABI instead of a JavaScript binding
//! generator. That keeps the static app buildable with Cargo alone once the wasm target is
//! installed, and lets Azure Storage serve the output as plain static files.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use stchess_advisor::{
    legal_move_infos, legal_uci_move, status_label, AdviceReport, Advisor, AdvisorSettings,
    LegalMoveInfo, PerftReport,
};
use stchess_core::{Color, GameStatus, Position};
use stchess_search::evaluate;
use std::slice;

#[derive(Debug, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
enum WebRequest {
    Capabilities,
    Position {
        fen: String,
    },
    ApplyMove {
        fen: String,
        uci: String,
    },
    Analyze {
        fen: String,
        #[serde(default)]
        settings: WebSettings,
    },
    Perft {
        fen: String,
        depth: u8,
    },
}

#[derive(Debug, Clone, Deserialize)]
struct WebSettings {
    #[serde(default = "default_depth")]
    depth: Option<u8>,
    #[serde(default)]
    time_ms: Option<u64>,
    #[serde(default)]
    nodes: Option<u64>,
    #[serde(default)]
    elo: Option<u16>,
    #[serde(default)]
    rng_seed: Option<u64>,
    #[serde(default = "default_threads")]
    threads: Option<usize>,
    #[serde(default)]
    soft_time_ms: Option<u64>,
    #[serde(default)]
    hard_time_ms: Option<u64>,
    #[serde(default)]
    remaining_time_ms: Option<u64>,
    #[serde(default)]
    increment_ms: Option<u64>,
    #[serde(default)]
    moves_to_go: Option<u16>,
}

impl Default for WebSettings {
    fn default() -> Self {
        Self {
            depth: default_depth(),
            time_ms: None,
            nodes: None,
            elo: None,
            rng_seed: None,
            threads: default_threads(),
            soft_time_ms: None,
            hard_time_ms: None,
            remaining_time_ms: None,
            increment_ms: None,
            moves_to_go: None,
        }
    }
}

impl WebSettings {
    fn advisor_settings(self) -> AdvisorSettings {
        AdvisorSettings {
            depth: self.depth,
            time_ms: self.time_ms,
            nodes: self.nodes,
            elo: self.elo,
            rng_seed: self.rng_seed,
            // Browser builds run inside one Web Worker. True Lazy SMP uses native threads and
            // remains available through the desktop app and API server.
            threads: self.threads.map(|_| 1),
            soft_time_ms: self.soft_time_ms,
            hard_time_ms: self.hard_time_ms,
            remaining_time_ms: self.remaining_time_ms,
            increment_ms: self.increment_ms,
            moves_to_go: self.moves_to_go,
        }
    }
}

fn default_depth() -> Option<u8> {
    Some(3)
}

fn default_threads() -> Option<usize> {
    Some(1)
}

#[derive(Debug, Serialize)]
struct WebResponse {
    ok: bool,
    data: Option<Value>,
    error: Option<String>,
}

#[derive(Debug, Serialize)]
struct Capabilities {
    engine_in_browser: bool,
    lazy_smp_threads: bool,
    max_browser_workers: usize,
}

#[derive(Debug, Serialize)]
struct PositionData {
    fen: String,
    side_to_move: Color,
    status: GameStatus,
    status_label: String,
    static_eval_cp: i32,
    legal_move_count: usize,
    legal_moves: Vec<LegalMoveInfo>,
}

#[derive(Debug, Serialize)]
struct ApplyMoveData {
    played: String,
    position: PositionData,
}

#[derive(Debug, Serialize)]
struct AnalyzeData {
    report: AdviceReport,
    status_label: String,
    browser_threads_supported: bool,
}

#[derive(Debug, Serialize)]
struct PerftData {
    report: PerftReport,
}

#[must_use]
pub fn handle_request_json(input: &str) -> String {
    let response = match serde_json::from_str::<WebRequest>(input) {
        Ok(request) => handle_request(request),
        Err(error) => WebResponse::err(format!("invalid request JSON: {error}")),
    };

    serde_json::to_string(&response).expect("web response must serialize")
}

fn handle_request(request: WebRequest) -> WebResponse {
    match request {
        WebRequest::Capabilities => WebResponse::ok(Capabilities {
            engine_in_browser: true,
            lazy_smp_threads: false,
            max_browser_workers: 1,
        }),
        WebRequest::Position { fen } => with_position(&fen, |position| {
            Ok(WebResponse::ok(position_data(position)))
        }),
        WebRequest::ApplyMove { fen, uci } => with_position(&fen, |position| {
            let chess_move = legal_uci_move(position, &uci)?;
            let next = position.after_move_unchecked(chess_move)?;
            Ok(WebResponse::ok(ApplyMoveData {
                played: chess_move.uci(),
                position: position_data(&next),
            }))
        }),
        WebRequest::Analyze { fen, settings } => with_position(&fen, |position| {
            let advisor = Advisor::new();
            let report = advisor.analyze(position, &settings.advisor_settings());
            Ok(WebResponse::ok(AnalyzeData {
                status_label: status_label(&report.status),
                report,
                browser_threads_supported: false,
            }))
        }),
        WebRequest::Perft { fen, depth } => with_position(&fen, |position| {
            let advisor = Advisor::new();
            Ok(WebResponse::ok(PerftData {
                report: advisor.perft_report(position, depth),
            }))
        }),
    }
}

fn with_position(
    fen: &str,
    action: impl FnOnce(&Position) -> stchess_core::Result<WebResponse>,
) -> WebResponse {
    match Position::from_fen(fen).and_then(|position| action(&position)) {
        Ok(response) => response,
        Err(error) => WebResponse::err(error.to_string()),
    }
}

fn position_data(position: &Position) -> PositionData {
    let legal_moves = legal_move_infos(position);
    PositionData {
        fen: position.to_fen(),
        side_to_move: position.side_to_move,
        status: position.status(),
        status_label: status_label(&position.status()),
        static_eval_cp: evaluate(position),
        legal_move_count: legal_moves.len(),
        legal_moves,
    }
}

impl WebResponse {
    fn ok(data: impl Serialize) -> Self {
        Self {
            ok: true,
            data: Some(serde_json::to_value(data).expect("web data must serialize")),
            error: None,
        }
    }

    fn err(error: String) -> Self {
        Self {
            ok: false,
            data: None,
            error: Some(error),
        }
    }
}

/// Allocates a byte buffer in WASM memory for JavaScript to fill.
#[no_mangle]
pub extern "C" fn stchess_alloc(len: usize) -> *mut u8 {
    let mut buffer = Vec::<u8>::with_capacity(len);
    let ptr = buffer.as_mut_ptr();
    std::mem::forget(buffer);
    ptr
}

/// Frees a buffer previously returned by `stchess_alloc` or `stchess_call`.
///
/// # Safety
///
/// `ptr` and `len` must describe a currently allocated buffer returned by this module, and that
/// buffer must not be used after this call.
#[no_mangle]
pub unsafe extern "C" fn stchess_free(ptr: *mut u8, len: usize) {
    if ptr.is_null() || len == 0 {
        return;
    }
    let slice = slice::from_raw_parts_mut(ptr, len);
    drop(Box::from_raw(slice));
}

/// Handles a UTF-8 JSON request and returns a packed `(ptr, len)` pair for the JSON response.
///
/// The low 32 bits contain the response pointer and the high 32 bits contain the response length.
///
/// # Safety
///
/// `ptr` and `len` must describe a valid UTF-8 byte buffer allocated in this module's WASM memory.
#[no_mangle]
pub unsafe extern "C" fn stchess_call(ptr: *const u8, len: usize) -> u64 {
    let input = if ptr.is_null() || len == 0 {
        ""
    } else {
        match std::str::from_utf8(slice::from_raw_parts(ptr, len)) {
            Ok(value) => value,
            Err(error) => {
                return pack_response(WebResponse::err(format!("invalid UTF-8: {error}")))
            }
        }
    };

    pack_string(handle_request_json(input))
}

fn pack_response(response: WebResponse) -> u64 {
    pack_string(serde_json::to_string(&response).expect("web response must serialize"))
}

fn pack_string(value: String) -> u64 {
    let boxed = value.into_bytes().into_boxed_slice();
    let len = boxed.len();
    let ptr = Box::into_raw(boxed) as *mut u8;
    ((len as u64) << 32) | (ptr as u64 & 0xffff_ffff)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request(value: serde_json::Value) -> serde_json::Value {
        let response = handle_request_json(&value.to_string());
        serde_json::from_str(&response).unwrap()
    }

    #[test]
    fn position_request_returns_startpos_legal_moves() {
        let response = request(serde_json::json!({
            "action": "position",
            "fen": "startpos"
        }));

        assert_eq!(response["ok"], true);
        assert_eq!(response["data"]["legal_move_count"], 20);
    }

    #[test]
    fn apply_move_returns_next_position() {
        let response = request(serde_json::json!({
            "action": "apply_move",
            "fen": "startpos",
            "uci": "e2e4"
        }));

        assert_eq!(response["ok"], true);
        assert_eq!(response["data"]["played"], "e2e4");
        assert!(response["data"]["position"]["fen"]
            .as_str()
            .unwrap()
            .starts_with("rnbqkbnr/pppppppp/8/8/4P3"));
    }

    #[test]
    fn analyze_clamps_browser_threads_to_one() {
        let response = request(serde_json::json!({
            "action": "analyze",
            "fen": "startpos",
            "settings": {
                "depth": 1,
                "threads": 8
            }
        }));

        assert_eq!(response["ok"], true);
        assert_eq!(response["data"]["report"]["search"]["workers"], 1);
        assert_eq!(response["data"]["browser_threads_supported"], false);
    }

    #[test]
    fn perft_request_returns_nodes() {
        let response = request(serde_json::json!({
            "action": "perft",
            "fen": "startpos",
            "depth": 2
        }));

        assert_eq!(response["ok"], true);
        assert_eq!(response["data"]["report"]["nodes"], 400);
    }
}
