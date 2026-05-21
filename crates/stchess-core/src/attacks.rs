use crate::{Bitboard, Color, Piece, PieceKind, Position, Square};

const KNIGHT_OFFSETS: [(i8, i8); 8] = [
    (1, 2),
    (2, 1),
    (2, -1),
    (1, -2),
    (-1, -2),
    (-2, -1),
    (-2, 1),
    (-1, 2),
];

const KING_OFFSETS: [(i8, i8); 8] = [
    (1, 0),
    (1, 1),
    (0, 1),
    (-1, 1),
    (-1, 0),
    (-1, -1),
    (0, -1),
    (1, -1),
];

pub const BISHOP_DIRECTIONS: [(i8, i8); 4] = [(1, 1), (1, -1), (-1, 1), (-1, -1)];
pub const ROOK_DIRECTIONS: [(i8, i8); 4] = [(1, 0), (-1, 0), (0, 1), (0, -1)];
pub const QUEEN_DIRECTIONS: [(i8, i8); 8] = [
    (1, 1),
    (1, -1),
    (-1, 1),
    (-1, -1),
    (1, 0),
    (-1, 0),
    (0, 1),
    (0, -1),
];

#[must_use]
pub fn is_square_attacked(position: &Position, target: Square, by_color: Color) -> bool {
    is_square_attacked_with_occupancy(position, target, by_color, position.occupied())
}

#[must_use]
pub fn piece_attacks_square(
    position: &Position,
    from: Square,
    piece: Piece,
    target: Square,
) -> bool {
    if from == target {
        return false;
    }

    let occupied = position.occupied();
    let target_bit = target.bit();
    match piece.kind {
        PieceKind::Pawn => pawn_attacks(from, piece.color) & target_bit != 0,
        PieceKind::Knight => knight_attacks(from) & target_bit != 0,
        PieceKind::Bishop => bishop_attacks(from, occupied) & target_bit != 0,
        PieceKind::Rook => rook_attacks(from, occupied) & target_bit != 0,
        PieceKind::Queen => queen_attacks(from, occupied) & target_bit != 0,
        PieceKind::King => king_attacks(from) & target_bit != 0,
    }
}

#[must_use]
pub fn is_square_attacked_with_occupancy(
    position: &Position,
    target: Square,
    by_color: Color,
    occupied: Bitboard,
) -> bool {
    attackers_to_with_occupancy(position, target, by_color, occupied) != 0
}

#[must_use]
pub fn attackers_to_with_occupancy(
    position: &Position,
    target: Square,
    by_color: Color,
    occupied: Bitboard,
) -> Bitboard {
    let pawns = position.piece_bitboard(by_color, PieceKind::Pawn);
    let knights = position.piece_bitboard(by_color, PieceKind::Knight);
    let bishops = position.piece_bitboard(by_color, PieceKind::Bishop);
    let rooks = position.piece_bitboard(by_color, PieceKind::Rook);
    let queens = position.piece_bitboard(by_color, PieceKind::Queen);
    let kings = position.piece_bitboard(by_color, PieceKind::King);

    (pawn_attackers_to(target, by_color) & pawns)
        | (knight_attacks(target) & knights)
        | (bishop_attacks(target, occupied) & (bishops | queens))
        | (rook_attacks(target, occupied) & (rooks | queens))
        | (king_attacks(target) & kings)
}

#[must_use]
pub fn pawn_attackers_to(target: Square, by_color: Color) -> Bitboard {
    let source_rank = target.rank() as i8 - by_color.pawn_direction();
    if !(0..=7).contains(&source_rank) {
        return 0;
    }

    let mut attackers = 0;
    for file_delta in [-1, 1] {
        let file = target.file() as i8 + file_delta;
        if (0..=7).contains(&file) {
            attackers |= Square::from_coords(file as u8, source_rank as u8)
                .expect("pawn attacker stays on board")
                .bit();
        }
    }
    attackers
}

#[must_use]
pub fn pawn_attacks(from: Square, color: Color) -> Bitboard {
    let target_rank = from.rank() as i8 + color.pawn_direction();
    if !(0..=7).contains(&target_rank) {
        return 0;
    }

    let mut attacks = 0;
    for file_delta in [-1, 1] {
        let file = from.file() as i8 + file_delta;
        if (0..=7).contains(&file) {
            attacks |= Square::from_coords(file as u8, target_rank as u8)
                .expect("pawn attack stays on board")
                .bit();
        }
    }
    attacks
}

#[must_use]
pub fn knight_attacks(from: Square) -> Bitboard {
    jump_attacks(from, &KNIGHT_OFFSETS)
}

#[must_use]
pub fn king_attacks(from: Square) -> Bitboard {
    jump_attacks(from, &KING_OFFSETS)
}

#[must_use]
pub fn bishop_attacks(from: Square, occupied: Bitboard) -> Bitboard {
    sliding_attacks(from, occupied, &BISHOP_DIRECTIONS)
}

#[must_use]
pub fn rook_attacks(from: Square, occupied: Bitboard) -> Bitboard {
    sliding_attacks(from, occupied, &ROOK_DIRECTIONS)
}

#[must_use]
pub fn queen_attacks(from: Square, occupied: Bitboard) -> Bitboard {
    sliding_attacks(from, occupied, &QUEEN_DIRECTIONS)
}

#[must_use]
pub fn sliding_attacks(from: Square, occupied: Bitboard, directions: &[(i8, i8)]) -> Bitboard {
    let mut attacks = 0;
    for (file_step, rank_step) in directions {
        let mut file = from.file() as i8 + file_step;
        let mut rank = from.rank() as i8 + rank_step;
        while (0..=7).contains(&file) && (0..=7).contains(&rank) {
            let square =
                Square::from_coords(file as u8, rank as u8).expect("slider target stays on board");
            attacks |= square.bit();
            if occupied & square.bit() != 0 {
                break;
            }
            file += file_step;
            rank += rank_step;
        }
    }
    attacks
}

fn jump_attacks(from: Square, offsets: &[(i8, i8)]) -> Bitboard {
    let mut attacks = 0;
    for (file_delta, rank_delta) in offsets {
        let file = from.file() as i8 + file_delta;
        let rank = from.rank() as i8 + rank_delta;
        if (0..=7).contains(&file) && (0..=7).contains(&rank) {
            attacks |= Square::from_coords(file as u8, rank as u8)
                .expect("jump target stays on board")
                .bit();
        }
    }
    attacks
}
