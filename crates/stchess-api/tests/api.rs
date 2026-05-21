use axum::body::{to_bytes, Body};
use axum::http::{Request, StatusCode};
use serde_json::{json, Value};
use tower::ServiceExt;

async fn request(method: &str, uri: &str, body: Option<Value>) -> (StatusCode, Value) {
    let request = Request::builder()
        .method(method)
        .uri(uri)
        .header("content-type", "application/json")
        .body(body.map_or_else(Body::empty, |value| Body::from(value.to_string())))
        .unwrap();

    let response = stchess_api::router().oneshot(request).await.unwrap();
    let status = response.status();
    let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    let payload = serde_json::from_slice(&bytes).unwrap_or_else(|_| json!({}));
    (status, payload)
}

#[tokio::test]
async fn health_endpoint_reports_ok() {
    let (status, payload) = request("GET", "/healthz", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(payload["status"], "ok");
}

#[tokio::test]
async fn legal_moves_endpoint_returns_startpos_moves() {
    let (status, payload) = request(
        "POST",
        "/v1/moves/legal",
        Some(json!({ "fen": "startpos" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(payload["count"], 20);
    assert!(payload["moves"]
        .as_array()
        .unwrap()
        .iter()
        .any(|entry| entry["uci"] == "e2e4"));
}

#[tokio::test]
async fn apply_move_rejects_illegal_moves() {
    let (status, payload) = request(
        "POST",
        "/v1/moves/apply",
        Some(json!({ "fen": "startpos", "move": "e2e5" })),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(payload["error"].as_str().unwrap().contains("not legal"));
}

#[tokio::test]
async fn perft_endpoint_returns_reference_nodes() {
    let (status, payload) = request(
        "POST",
        "/v1/perft",
        Some(json!({ "fen": "startpos", "depth": 2, "divide": true })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(payload["nodes"], 400);
    assert_eq!(payload["divide"].as_array().unwrap().len(), 20);
}

#[tokio::test]
async fn search_endpoint_returns_tt_and_quiescence_stats() {
    let (status, payload) = request(
        "POST",
        "/v1/search",
        Some(json!({ "fen": "startpos", "depth": 2 })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(payload["best_move"].is_string());
    assert!(payload["nodes"].as_u64().unwrap() > 0);
    assert!(payload["qnodes"].as_u64().unwrap() > 0);
    assert!(payload["tt_filled"].as_u64().unwrap() > 0);
    assert_eq!(payload["workers"], 1);
    assert!(payload["stop_reason"].is_string());
}

#[tokio::test]
async fn search_endpoint_accepts_elo_and_time_seconds() {
    let (status, payload) = request(
        "POST",
        "/v1/search",
        Some(json!({
            "fen": "startpos",
            "depth": 2,
            "time_seconds": 1.0,
            "elo": 1000,
            "rng_seed": 42
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(payload["best_move"].is_string());
    assert_eq!(payload["strength"]["requested_elo"], 1000);
    assert_eq!(payload["strength"]["effective_elo"], 1000);
    assert_eq!(payload["strength"]["rng_seed"], 42);
    assert!(payload["strength"]["candidate_count"].as_u64().unwrap() > 0);
}

#[tokio::test]
async fn search_endpoint_accepts_thread_and_time_controls() {
    let (status, payload) = request(
        "POST",
        "/v1/search",
        Some(json!({
            "fen": "startpos",
            "depth": 2,
            "threads": 2,
            "remaining_time_ms": 60000,
            "increment_ms": 1000,
            "moves_to_go": 30
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(payload["best_move"].is_string());
    assert!(payload["workers"].as_u64().unwrap() >= 1);
    assert!(payload["completed_workers"].as_u64().unwrap() >= 1);
    assert!(payload["soft_time_ms"].as_u64().unwrap() > 0);
    assert!(payload["hard_time_ms"].as_u64().unwrap() >= payload["soft_time_ms"].as_u64().unwrap());
}

#[tokio::test]
async fn search_endpoint_rejects_invalid_time_seconds() {
    let (status, payload) = request(
        "POST",
        "/v1/search",
        Some(json!({ "fen": "startpos", "time_seconds": 0.0 })),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(payload["error"].as_str().unwrap().contains("time_seconds"));
}

#[tokio::test]
async fn search_endpoint_rejects_excessive_limits() {
    let (status, payload) = request(
        "POST",
        "/v1/search",
        Some(json!({ "fen": "startpos", "depth": 64 })),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(payload["error"].as_str().unwrap().contains("depth"));

    let (status, payload) = request(
        "POST",
        "/v1/search",
        Some(json!({ "fen": "startpos", "time_ms": 300001 })),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(payload["error"].as_str().unwrap().contains("time_ms"));
}

#[tokio::test]
async fn perft_endpoint_rejects_excessive_depth() {
    let (status, payload) = request(
        "POST",
        "/v1/perft",
        Some(json!({ "fen": "startpos", "depth": 7 })),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(payload["error"].as_str().unwrap().contains("perft depth"));
}

#[tokio::test]
async fn openapi_contract_is_served() {
    let request = Request::builder()
        .method("GET")
        .uri("/openapi.yaml")
        .body(Body::empty())
        .unwrap();
    let response = stchess_api::router().oneshot(request).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    let body = String::from_utf8(bytes.to_vec()).unwrap();
    assert!(body.contains("openapi: 3.1.0"));
    assert!(body.contains("/v1/search"));
}
