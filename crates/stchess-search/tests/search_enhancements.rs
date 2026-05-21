use stchess_core::{legal_moves, Position};
use stchess_search::{Engine, SearchLimits, SearchStopReason};

#[test]
fn search_reports_new_ordering_and_time_fields() {
    let position = Position::from_fen("startpos").unwrap();
    let result = Engine::new().search(
        &position,
        SearchLimits {
            depth: Some(3),
            soft_time_ms: Some(1_000),
            hard_time_ms: Some(2_000),
            ..SearchLimits::default()
        },
    );

    assert!(result.best_move.is_some());
    assert_eq!(result.soft_time_ms, Some(1_000));
    assert_eq!(result.hard_time_ms, Some(2_000));
    assert_eq!(result.workers, 1);
    assert_eq!(result.completed_workers, 1);
    assert!(matches!(
        result.stop_reason,
        SearchStopReason::DepthLimit | SearchStopReason::SoftTime | SearchStopReason::HardTime
    ));
    assert!(result.beta_cutoffs > 0);
}

#[test]
fn lazy_smp_returns_a_legal_move_when_requested() {
    let position = Position::from_fen("startpos").unwrap();
    let result = Engine::new().search(
        &position,
        SearchLimits {
            depth: Some(2),
            threads: Some(2),
            ..SearchLimits::default()
        },
    );
    let best_move = result.best_move.as_deref().expect("best move should exist");
    let legal = legal_moves(&position)
        .into_iter()
        .map(|chess_move| chess_move.uci())
        .collect::<Vec<_>>();

    assert!(legal.iter().any(|uci| uci == best_move));
    assert!(result.workers >= 1);
    assert_eq!(result.completed_workers, result.workers);
    assert!(result.nodes > 0);
}

#[test]
fn remaining_time_control_sets_soft_and_hard_limits() {
    let position = Position::from_fen("startpos").unwrap();
    let result = Engine::new().search(
        &position,
        SearchLimits {
            depth: Some(2),
            remaining_time_ms: Some(60_000),
            increment_ms: Some(1_000),
            moves_to_go: Some(30),
            ..SearchLimits::default()
        },
    );

    assert!(result.soft_time_ms.unwrap() > 0);
    assert!(result.hard_time_ms.unwrap() >= result.soft_time_ms.unwrap());
}
