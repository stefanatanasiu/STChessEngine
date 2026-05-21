use stchess_core::{legal_moves, perft, Position, Result};
use stchess_search::{evaluate, Engine, SearchLimits};

fn main() -> Result<()> {
    let position = Position::from_fen("startpos")?;
    let legal = legal_moves(&position);
    let after_e4 = position.apply_uci_move("e2e4")?;
    let result = Engine::new().search(
        &after_e4,
        SearchLimits {
            depth: Some(3),
            ..SearchLimits::default()
        },
    );
    let strength_result = Engine::new().search(
        &after_e4,
        SearchLimits {
            elo: Some(1200),
            rng_seed: Some(42),
            ..SearchLimits::default()
        },
    );

    println!("startpos legal moves: {}", legal.len());
    println!("startpos perft depth 2: {}", perft(&position, 2));
    println!("position after e2e4: {}", after_e4.to_fen());
    println!("static eval after e2e4: {} cp", evaluate(&after_e4));
    println!("best move after e2e4: {:?}", result.best_move);
    println!("1200 ELO move after e2e4: {:?}", strength_result.best_move);

    Ok(())
}
