use stchess_core::{legal_moves, Position};
use stchess_search::{Engine, SearchLimits};

#[test]
fn elo_search_returns_legal_move_and_strength_report() {
    let position = Position::from_fen("startpos").unwrap();
    let result = Engine::new().search(
        &position,
        SearchLimits {
            depth: Some(2),
            elo: Some(1_000),
            rng_seed: Some(42),
            ..SearchLimits::default()
        },
    );

    let best_move = result
        .best_move
        .as_deref()
        .expect("move should be selected");
    let legal = legal_moves(&position)
        .into_iter()
        .map(|chess_move| chess_move.uci())
        .collect::<Vec<_>>();
    let strength = result.strength.expect("strength report should be present");

    assert!(legal.iter().any(|uci| uci == best_move));
    assert_eq!(strength.requested_elo, 1_000);
    assert_eq!(strength.effective_elo, 1_000);
    assert_eq!(strength.rng_seed, 42);
    assert!(strength.candidate_count > 0);
    assert!(strength.selected_move_rank.is_some());
}

#[test]
fn elo_without_depth_uses_profile_depth() {
    let position = Position::from_fen("startpos").unwrap();
    let result = Engine::new().search(&position, SearchLimits::for_elo(800));

    assert_eq!(result.depth, 2);
    assert_eq!(result.strength.unwrap().default_depth, 2);
}

#[test]
fn high_elo_strength_keeps_top_ranked_candidate() {
    let position = Position::from_fen("startpos").unwrap();
    let result = Engine::new().search(
        &position,
        SearchLimits {
            depth: Some(2),
            elo: Some(2_800),
            rng_seed: Some(7),
            ..SearchLimits::default()
        },
    );
    let strength = result.strength.expect("strength report should be present");

    assert_eq!(strength.noise_cp, 0);
    assert_eq!(strength.selected_move_rank, Some(1));
    assert_eq!(strength.estimated_loss_cp, Some(0));
}
