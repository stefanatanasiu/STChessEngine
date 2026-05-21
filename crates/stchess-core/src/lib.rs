//! Core chess rules, board representation, move generation, and perft.

pub mod attacks;
pub mod clock;
pub mod error;
pub mod fen;
pub mod movegen;
pub mod perft;
pub mod position;
pub mod types;
pub mod zobrist;

pub use error::{ChessError, Result};
pub use movegen::{legal_moves, pseudo_legal_moves};
pub use perft::{divide, perft};
pub use position::Position;
pub use types::{
    Bitboard, CastlingRights, Color, GameStatus, Move, MoveFlag, Piece, PieceKind, Square,
};
