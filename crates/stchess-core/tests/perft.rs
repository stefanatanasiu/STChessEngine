use stchess_core::{perft, Color, GameStatus, Position};

#[test]
fn fen_round_trips_startpos() {
    let position = Position::from_fen("startpos").unwrap();
    assert_eq!(
        position.to_fen(),
        "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1"
    );
}

#[test]
fn perft_startpos() {
    let position = Position::from_fen("startpos").unwrap();
    assert_eq!(perft(&position, 1), 20);
    assert_eq!(perft(&position, 2), 400);
    assert_eq!(perft(&position, 3), 8_902);
    assert_eq!(perft(&position, 4), 197_281);
}

#[test]
fn perft_kiwipete_first_two_depths() {
    let position =
        Position::from_fen("r3k2r/p1ppqpb1/bn2pnp1/3PN3/1p2P3/2N2Q1p/PPPBBPPP/R3K2R w KQkq - 0 1")
            .unwrap();
    assert_eq!(perft(&position, 1), 48);
    assert_eq!(perft(&position, 2), 2_039);
    assert_eq!(perft(&position, 3), 97_862);
}

#[test]
fn perft_reference_positions_cover_special_rules() {
    let cases = [
        (
            "8/2p5/3p4/KP5r/1R3p1k/8/4P1P1/8 w - - 0 1",
            &[(1, 14), (2, 191), (3, 2_812), (4, 43_238)][..],
        ),
        (
            "r3k2r/Pppp1ppp/1b3nbN/nP6/BBP1P3/q4N2/Pp1P2PP/R2Q1RK1 w kq - 0 1",
            &[(1, 6), (2, 264), (3, 9_467)][..],
        ),
        (
            "rnbq1k1r/pp1Pbppp/2p5/8/2B5/8/PPP1NnPP/RNBQK2R w KQ - 1 8",
            &[(1, 44), (2, 1_486), (3, 62_379)][..],
        ),
        (
            "r4rk1/1pp1qppp/p1np1n2/2b1p1B1/2B1P1b1/P1NP1N2/1PP1QPPP/R4RK1 w - - 0 10",
            &[(1, 46), (2, 2_079), (3, 89_890)][..],
        ),
    ];

    for (fen, expected_depths) in cases {
        let position = Position::from_fen(fen).unwrap();
        for (depth, expected_nodes) in expected_depths {
            assert_eq!(
                perft(&position, *depth),
                *expected_nodes,
                "{fen} depth {depth}"
            );
        }
    }
}

#[test]
fn apply_move_updates_fen() {
    let position = Position::from_fen("startpos").unwrap();
    let after = position.apply_uci_move("e2e4").unwrap();
    assert_eq!(
        after.to_fen(),
        "rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR b KQkq e3 0 1"
    );
}

#[test]
fn make_unmake_restores_position() {
    for fen in [
        "startpos",
        "r3k2r/p1ppqpb1/bn2pnp1/3PN3/1p2P3/2N2Q1p/PPPBBPPP/R3K2R w KQkq - 0 1",
        "7k/8/8/3pP3/8/8/8/4K3 w - d6 0 1",
    ] {
        let mut position = Position::from_fen(fen).unwrap();
        let original_fen = position.to_fen();
        let original_hash = position.hash;
        let original_history_len = position.history.len();

        for chess_move in position.legal_moves() {
            let undo = position.make_move_unchecked(chess_move).unwrap();
            position.unmake_move_unchecked(undo);
            assert_eq!(position.to_fen(), original_fen, "{fen} after {chess_move}");
            assert_eq!(position.hash, original_hash, "{fen} after {chess_move}");
            assert_eq!(
                position.history.len(),
                original_history_len,
                "{fen} after {chess_move}"
            );
        }
    }
}

#[test]
fn special_moves_update_position_state() {
    let castling = Position::from_fen("r3k2r/8/8/8/8/8/8/R3K2R w KQkq - 0 1").unwrap();
    assert_eq!(
        castling.apply_uci_move("e1g1").unwrap().to_fen(),
        "r3k2r/8/8/8/8/8/8/R4RK1 b kq - 1 1"
    );

    let en_passant = Position::from_fen("7k/8/8/3pP3/8/8/8/4K3 w - d6 0 1").unwrap();
    assert_eq!(
        en_passant.apply_uci_move("e5d6").unwrap().to_fen(),
        "7k/8/3P4/8/8/8/8/4K3 b - - 0 1"
    );

    let promotion = Position::from_fen("7k/P7/8/8/8/8/8/4K3 w - - 0 1").unwrap();
    assert_eq!(
        promotion.apply_uci_move("a7a8q").unwrap().to_fen(),
        "Q6k/8/8/8/8/8/8/4K3 b - - 0 1"
    );
}

#[test]
fn legal_generation_respects_pins_and_check_masks() {
    let pinned = Position::from_fen("4r2k/8/8/8/8/8/4N3/4K3 w - - 0 1").unwrap();
    assert!(pinned
        .legal_moves()
        .into_iter()
        .all(|chess_move| chess_move.from.name() != "e2"));

    let single_check = Position::from_fen("4r2k/8/8/8/8/8/8/4KB2 w - - 0 1").unwrap();
    let single_check_moves = single_check
        .legal_moves()
        .into_iter()
        .map(|chess_move| chess_move.uci())
        .collect::<Vec<_>>();
    assert!(single_check_moves.iter().any(|uci| uci == "f1e2"));
    assert!(!single_check_moves.iter().any(|uci| uci == "f1g2"));

    let double_check = Position::from_fen("4r2k/8/8/8/1b6/8/8/4K3 w - - 0 1").unwrap();
    assert!(double_check
        .legal_moves()
        .into_iter()
        .all(|chess_move| chess_move.from.name() == "e1"));
}

#[test]
fn en_passant_still_checks_discovered_king_safety() {
    let position = Position::from_fen("4r2k/8/8/3pP3/8/8/8/4K3 w - d6 0 1").unwrap();
    assert!(!position
        .legal_moves()
        .into_iter()
        .any(|chess_move| chess_move.uci() == "e5d6"));
}

#[test]
fn status_detection_handles_terminal_and_draw_states() {
    let checkmate = Position::from_fen("7k/6Q1/6K1/8/8/8/8/8 b - - 0 1").unwrap();
    assert_eq!(
        checkmate.status(),
        GameStatus::Checkmate {
            winner: Color::White
        }
    );

    let stalemate = Position::from_fen("7k/5Q2/6K1/8/8/8/8/8 b - - 0 1").unwrap();
    assert_eq!(stalemate.status(), GameStatus::Stalemate);

    let insufficient = Position::from_fen("8/8/8/8/8/8/8/K6k w - - 0 1").unwrap();
    assert_eq!(insufficient.status(), GameStatus::DrawInsufficientMaterial);

    let fifty_move = Position::from_fen("8/8/8/8/8/8/8/K6k w - - 100 1").unwrap();
    assert_eq!(fifty_move.status(), GameStatus::DrawFiftyMove);
}

#[test]
fn fen_validation_rejects_inconsistent_metadata() {
    assert!(Position::from_fen("4k3/8/8/8/8/8/8/4K3 w KK - 0 1").is_err());
    assert!(Position::from_fen("4k3/8/8/8/8/8/8/4K3 w K - 0 1").is_err());
    assert!(Position::from_fen("P3k3/8/8/8/8/8/8/4K3 w - - 0 1").is_err());
    assert!(Position::from_fen("4k3/8/8/8/8/8/8/4K3 w - e3 0 1").is_err());
    assert!(Position::from_fen("4k3/8/8/8/8/8/4K3/4k3 w - - 0 1").is_err());
}
