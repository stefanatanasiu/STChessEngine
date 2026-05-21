use crate::{CastlingRights, Piece, Square};

const SEED: u64 = 0x9e37_79b9_7f4a_7c15;

fn splitmix64(mut value: u64) -> u64 {
    value = value.wrapping_add(SEED);
    let mut z = value;
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}

#[must_use]
pub fn piece_square(piece: Piece, square: Square) -> u64 {
    let index = (piece.bitboard_index() as u64) * 64 + square.index() as u64;
    splitmix64(index)
}

#[must_use]
pub fn side_to_move() -> u64 {
    splitmix64(12 * 64 + 1)
}

#[must_use]
pub fn castling(rights: CastlingRights) -> u64 {
    splitmix64(12 * 64 + 2 + rights.bits() as u64)
}

#[must_use]
pub fn en_passant_file(file: u8) -> u64 {
    splitmix64(12 * 64 + 32 + file as u64)
}
