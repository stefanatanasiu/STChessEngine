use stchess_core::{Color, PieceKind, Position, Square};

pub const PAWN_VALUE: i32 = 100;
pub const KNIGHT_VALUE: i32 = 320;
pub const BISHOP_VALUE: i32 = 330;
pub const ROOK_VALUE: i32 = 500;
pub const QUEEN_VALUE: i32 = 900;
pub const KING_VALUE: i32 = 0;

#[must_use]
pub fn evaluate(position: &Position) -> i32 {
    let score = evaluate_white(position);
    match position.side_to_move {
        Color::White => score,
        Color::Black => -score,
    }
}

#[must_use]
pub fn evaluate_white(position: &Position) -> i32 {
    let mut score = 0;

    for index in 0..64 {
        let square = Square::new_unchecked(index as u8);
        let Some(piece) = position.piece_at(square) else {
            continue;
        };

        let sign = match piece.color {
            Color::White => 1,
            Color::Black => -1,
        };
        score +=
            sign * (piece_value(piece.kind) + piece_square_bonus(piece.kind, piece.color, square));
    }

    score += bishop_pair(position, Color::White);
    score -= bishop_pair(position, Color::Black);
    score
}

#[must_use]
pub const fn piece_value(kind: PieceKind) -> i32 {
    match kind {
        PieceKind::Pawn => PAWN_VALUE,
        PieceKind::Knight => KNIGHT_VALUE,
        PieceKind::Bishop => BISHOP_VALUE,
        PieceKind::Rook => ROOK_VALUE,
        PieceKind::Queen => QUEEN_VALUE,
        PieceKind::King => KING_VALUE,
    }
}

fn bishop_pair(position: &Position, color: Color) -> i32 {
    if position
        .piece_bitboard(color, PieceKind::Bishop)
        .count_ones()
        >= 2
    {
        35
    } else {
        0
    }
}

fn piece_square_bonus(kind: PieceKind, color: Color, square: Square) -> i32 {
    let rank = match color {
        Color::White => square.rank() as i32,
        Color::Black => 7 - square.rank() as i32,
    };
    let file = square.file() as i32;
    let center_distance =
        (file - 3).abs().min((file - 4).abs()) + (rank - 3).abs().min((rank - 4).abs());
    let center_bonus = 14 - center_distance * 3;

    match kind {
        PieceKind::Pawn => rank * 6 - (file - 3).abs(),
        PieceKind::Knight => center_bonus * 2,
        PieceKind::Bishop => center_bonus,
        PieceKind::Rook => rank * 2,
        PieceKind::Queen => center_bonus / 2,
        PieceKind::King => {
            if rank <= 1 {
                12 - (file - 6).abs() * 2
            } else {
                -center_bonus
            }
        }
    }
}
