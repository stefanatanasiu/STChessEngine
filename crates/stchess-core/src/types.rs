use crate::error::{ChessError, Result};
use serde::{Deserialize, Serialize};
use std::fmt;

pub type Bitboard = u64;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Color {
    White,
    Black,
}

impl Color {
    #[must_use]
    pub const fn opposite(self) -> Self {
        match self {
            Color::White => Color::Black,
            Color::Black => Color::White,
        }
    }

    #[must_use]
    pub const fn index(self) -> usize {
        match self {
            Color::White => 0,
            Color::Black => 1,
        }
    }

    #[must_use]
    pub const fn pawn_direction(self) -> i8 {
        match self {
            Color::White => 1,
            Color::Black => -1,
        }
    }

    #[must_use]
    pub const fn back_rank(self) -> u8 {
        match self {
            Color::White => 0,
            Color::Black => 7,
        }
    }

    #[must_use]
    pub const fn pawn_start_rank(self) -> u8 {
        match self {
            Color::White => 1,
            Color::Black => 6,
        }
    }

    #[must_use]
    pub const fn promotion_from_rank(self) -> u8 {
        match self {
            Color::White => 6,
            Color::Black => 1,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PieceKind {
    Pawn,
    Knight,
    Bishop,
    Rook,
    Queen,
    King,
}

impl PieceKind {
    #[must_use]
    pub const fn index(self) -> usize {
        match self {
            PieceKind::Pawn => 0,
            PieceKind::Knight => 1,
            PieceKind::Bishop => 2,
            PieceKind::Rook => 3,
            PieceKind::Queen => 4,
            PieceKind::King => 5,
        }
    }

    #[must_use]
    pub const fn promotion_kinds() -> [PieceKind; 4] {
        [
            PieceKind::Queen,
            PieceKind::Rook,
            PieceKind::Bishop,
            PieceKind::Knight,
        ]
    }

    #[must_use]
    pub const fn promotion_char(self) -> Option<char> {
        match self {
            PieceKind::Queen => Some('q'),
            PieceKind::Rook => Some('r'),
            PieceKind::Bishop => Some('b'),
            PieceKind::Knight => Some('n'),
            PieceKind::Pawn | PieceKind::King => None,
        }
    }

    pub fn from_promotion_char(value: char) -> Result<Self> {
        match value.to_ascii_lowercase() {
            'q' => Ok(PieceKind::Queen),
            'r' => Ok(PieceKind::Rook),
            'b' => Ok(PieceKind::Bishop),
            'n' => Ok(PieceKind::Knight),
            other => Err(ChessError::InvalidMove(format!(
                "unsupported promotion piece '{other}'"
            ))),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Piece {
    pub color: Color,
    pub kind: PieceKind,
}

impl Piece {
    #[must_use]
    pub const fn new(color: Color, kind: PieceKind) -> Self {
        Self { color, kind }
    }

    #[must_use]
    pub const fn bitboard_index(self) -> usize {
        self.color.index() * 6 + self.kind.index()
    }

    pub fn from_fen_char(value: char) -> Result<Self> {
        let color = if value.is_ascii_uppercase() {
            Color::White
        } else {
            Color::Black
        };

        let kind = match value.to_ascii_lowercase() {
            'p' => PieceKind::Pawn,
            'n' => PieceKind::Knight,
            'b' => PieceKind::Bishop,
            'r' => PieceKind::Rook,
            'q' => PieceKind::Queen,
            'k' => PieceKind::King,
            other => {
                return Err(ChessError::InvalidFen(format!(
                    "unsupported board character '{other}'"
                )))
            }
        };

        Ok(Piece { color, kind })
    }

    #[must_use]
    pub const fn to_fen_char(self) -> char {
        match (self.color, self.kind) {
            (Color::White, PieceKind::Pawn) => 'P',
            (Color::White, PieceKind::Knight) => 'N',
            (Color::White, PieceKind::Bishop) => 'B',
            (Color::White, PieceKind::Rook) => 'R',
            (Color::White, PieceKind::Queen) => 'Q',
            (Color::White, PieceKind::King) => 'K',
            (Color::Black, PieceKind::Pawn) => 'p',
            (Color::Black, PieceKind::Knight) => 'n',
            (Color::Black, PieceKind::Bishop) => 'b',
            (Color::Black, PieceKind::Rook) => 'r',
            (Color::Black, PieceKind::Queen) => 'q',
            (Color::Black, PieceKind::King) => 'k',
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct Square(u8);

impl Square {
    pub fn new(index: u8) -> Result<Self> {
        if index < 64 {
            Ok(Self(index))
        } else {
            Err(ChessError::InvalidSquare(format!(
                "square index {index} is outside 0..63"
            )))
        }
    }

    #[must_use]
    pub const fn new_unchecked(index: u8) -> Self {
        Self(index)
    }

    pub fn from_coords(file: u8, rank: u8) -> Result<Self> {
        if file < 8 && rank < 8 {
            Ok(Self(rank * 8 + file))
        } else {
            Err(ChessError::InvalidSquare(format!(
                "file {file} rank {rank} is outside the board"
            )))
        }
    }

    pub fn from_name(name: &str) -> Result<Self> {
        let bytes = name.as_bytes();
        if bytes.len() != 2 {
            return Err(ChessError::InvalidSquare(name.to_owned()));
        }

        let file = bytes[0];
        let rank = bytes[1];
        if !(b'a'..=b'h').contains(&file) || !(b'1'..=b'8').contains(&rank) {
            return Err(ChessError::InvalidSquare(name.to_owned()));
        }

        Self::from_coords(file - b'a', rank - b'1')
    }

    #[must_use]
    pub const fn index(self) -> usize {
        self.0 as usize
    }

    #[must_use]
    pub const fn bit(self) -> Bitboard {
        1u64 << self.0
    }

    #[must_use]
    pub const fn file(self) -> u8 {
        self.0 % 8
    }

    #[must_use]
    pub const fn rank(self) -> u8 {
        self.0 / 8
    }

    #[must_use]
    pub fn name(self) -> String {
        let file = (b'a' + self.file()) as char;
        let rank = (b'1' + self.rank()) as char;
        format!("{file}{rank}")
    }
}

impl fmt::Display for Square {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.name())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct CastlingRights {
    bits: u8,
}

impl CastlingRights {
    pub const WHITE_KINGSIDE: u8 = 0b0001;
    pub const WHITE_QUEENSIDE: u8 = 0b0010;
    pub const BLACK_KINGSIDE: u8 = 0b0100;
    pub const BLACK_QUEENSIDE: u8 = 0b1000;

    #[must_use]
    pub const fn empty() -> Self {
        Self { bits: 0 }
    }

    #[must_use]
    pub const fn all() -> Self {
        Self {
            bits: Self::WHITE_KINGSIDE
                | Self::WHITE_QUEENSIDE
                | Self::BLACK_KINGSIDE
                | Self::BLACK_QUEENSIDE,
        }
    }

    #[must_use]
    pub const fn bits(self) -> u8 {
        self.bits
    }

    #[must_use]
    pub const fn contains(self, bit: u8) -> bool {
        self.bits & bit != 0
    }

    pub fn insert(&mut self, bit: u8) {
        self.bits |= bit;
    }

    pub fn remove(&mut self, bit: u8) {
        self.bits &= !bit;
    }

    pub fn remove_for_color(&mut self, color: Color) {
        match color {
            Color::White => self.remove(Self::WHITE_KINGSIDE | Self::WHITE_QUEENSIDE),
            Color::Black => self.remove(Self::BLACK_KINGSIDE | Self::BLACK_QUEENSIDE),
        }
    }

    #[must_use]
    pub const fn white_kingside(self) -> bool {
        self.contains(Self::WHITE_KINGSIDE)
    }

    #[must_use]
    pub const fn white_queenside(self) -> bool {
        self.contains(Self::WHITE_QUEENSIDE)
    }

    #[must_use]
    pub const fn black_kingside(self) -> bool {
        self.contains(Self::BLACK_KINGSIDE)
    }

    #[must_use]
    pub const fn black_queenside(self) -> bool {
        self.contains(Self::BLACK_QUEENSIDE)
    }

    #[must_use]
    pub fn to_fen(self) -> String {
        if self.bits == 0 {
            return "-".to_owned();
        }

        let mut value = String::new();
        if self.white_kingside() {
            value.push('K');
        }
        if self.white_queenside() {
            value.push('Q');
        }
        if self.black_kingside() {
            value.push('k');
        }
        if self.black_queenside() {
            value.push('q');
        }
        value
    }
}

impl Default for CastlingRights {
    fn default() -> Self {
        Self::empty()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MoveFlag {
    Normal,
    DoublePawnPush,
    EnPassant,
    CastleKingside,
    CastleQueenside,
    Promotion,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Move {
    pub from: Square,
    pub to: Square,
    pub promotion: Option<PieceKind>,
    pub flag: MoveFlag,
}

impl Move {
    #[must_use]
    pub const fn new(from: Square, to: Square, flag: MoveFlag) -> Self {
        Self {
            from,
            to,
            promotion: None,
            flag,
        }
    }

    #[must_use]
    pub const fn promotion(from: Square, to: Square, promotion: PieceKind) -> Self {
        Self {
            from,
            to,
            promotion: Some(promotion),
            flag: MoveFlag::Promotion,
        }
    }

    pub fn from_uci(value: &str) -> Result<Self> {
        let value = value.trim();
        if value.len() != 4 && value.len() != 5 {
            return Err(ChessError::InvalidMove(format!(
                "UCI move '{value}' must have length 4 or 5"
            )));
        }

        let from = Square::from_name(&value[0..2])?;
        let to = Square::from_name(&value[2..4])?;
        let promotion = if value.len() == 5 {
            let promotion_char = value.chars().nth(4).expect("length checked");
            Some(PieceKind::from_promotion_char(promotion_char)?)
        } else {
            None
        };

        Ok(Self {
            from,
            to,
            promotion,
            flag: if promotion.is_some() {
                MoveFlag::Promotion
            } else {
                MoveFlag::Normal
            },
        })
    }

    #[must_use]
    pub fn uci(self) -> String {
        let mut value = format!("{}{}", self.from, self.to);
        if let Some(promotion) = self.promotion.and_then(PieceKind::promotion_char) {
            value.push(promotion);
        }
        value
    }

    #[must_use]
    pub fn same_uci_intent(self, other: Self) -> bool {
        self.from.0 == other.from.0 && self.to.0 == other.to.0 && self.promotion == other.promotion
    }
}

impl fmt::Display for Move {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.uci())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GameStatus {
    Ongoing,
    Checkmate { winner: Color },
    Stalemate,
    DrawFiftyMove,
    DrawInsufficientMaterial,
    DrawThreefoldRepetition,
}
