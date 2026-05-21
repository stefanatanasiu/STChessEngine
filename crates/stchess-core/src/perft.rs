use crate::{legal_moves, Move, Position, Result};

#[must_use]
pub fn perft(position: &Position, depth: u32) -> u64 {
    let mut position = position.clone();
    perft_mut(&mut position, depth)
}

fn perft_mut(position: &mut Position, depth: u32) -> u64 {
    if depth == 0 {
        return 1;
    }

    let moves = legal_moves(position);
    if depth == 1 {
        return moves.len() as u64;
    }

    let mut nodes = 0;
    for chess_move in moves {
        let undo = position
            .make_move_unchecked(chess_move)
            .expect("legal move must be applicable");
        nodes += perft_mut(position, depth - 1);
        position.unmake_move_unchecked(undo);
    }
    nodes
}

pub fn divide(position: &Position, depth: u32) -> Result<Vec<(Move, u64)>> {
    let mut result = Vec::new();
    let mut position = position.clone();
    for chess_move in legal_moves(&position) {
        let undo = position.make_move_unchecked(chess_move)?;
        result.push((
            chess_move,
            perft_mut(&mut position, depth.saturating_sub(1)),
        ));
        position.unmake_move_unchecked(undo);
    }
    result.sort_by_key(|(chess_move, _)| chess_move.uci());
    Ok(result)
}
