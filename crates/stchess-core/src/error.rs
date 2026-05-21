use std::fmt;

pub type Result<T> = std::result::Result<T, ChessError>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChessError {
    InvalidFen(String),
    InvalidMove(String),
    InvalidSquare(String),
    InvalidPosition(String),
}

impl fmt::Display for ChessError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ChessError::InvalidFen(message) => write!(formatter, "invalid FEN: {message}"),
            ChessError::InvalidMove(message) => write!(formatter, "invalid move: {message}"),
            ChessError::InvalidSquare(message) => write!(formatter, "invalid square: {message}"),
            ChessError::InvalidPosition(message) => {
                write!(formatter, "invalid position: {message}")
            }
        }
    }
}

impl std::error::Error for ChessError {}
