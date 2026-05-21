use crate::error::{ChessError, Result};
use crate::{CastlingRights, Color, Piece, Position, Square};

pub const STARTPOS_FEN: &str = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1";

pub fn parse_fen(input: &str) -> Result<Position> {
    let normalized = if input.trim() == "startpos" {
        STARTPOS_FEN
    } else {
        input.trim()
    };

    let parts = normalized.split_whitespace().collect::<Vec<_>>();
    if parts.len() != 6 {
        return Err(ChessError::InvalidFen(format!(
            "expected 6 fields, got {}",
            parts.len()
        )));
    }

    let mut position = Position::empty();
    parse_board(parts[0], &mut position)?;
    position.side_to_move = parse_side_to_move(parts[1])?;
    position.castling_rights = parse_castling(parts[2])?;
    position.en_passant = parse_en_passant(parts[3])?;
    position.halfmove_clock = parts[4].parse::<u32>().map_err(|error| {
        ChessError::InvalidFen(format!("invalid halfmove clock '{}': {error}", parts[4]))
    })?;
    position.fullmove_number = parts[5].parse::<u32>().map_err(|error| {
        ChessError::InvalidFen(format!("invalid fullmove number '{}': {error}", parts[5]))
    })?;

    if position.fullmove_number == 0 {
        return Err(ChessError::InvalidFen(
            "fullmove number must be at least 1".to_owned(),
        ));
    }

    position.validate_basic()?;
    position.refresh_hash_and_history();
    Ok(position)
}

fn parse_board(board: &str, position: &mut Position) -> Result<()> {
    let mut rank: i8 = 7;
    let mut file: u8 = 0;

    for symbol in board.chars() {
        match symbol {
            '/' => {
                if file != 8 {
                    return Err(ChessError::InvalidFen(format!(
                        "rank {} has {file} files instead of 8",
                        rank + 1
                    )));
                }
                if rank == 0 {
                    return Err(ChessError::InvalidFen(
                        "too many ranks in board field".to_owned(),
                    ));
                }
                rank -= 1;
                file = 0;
            }
            '1'..='8' => {
                file += symbol.to_digit(10).expect("digit match") as u8;
                if file > 8 {
                    return Err(ChessError::InvalidFen(format!(
                        "rank {} exceeds 8 files",
                        rank + 1
                    )));
                }
            }
            piece_char => {
                if file >= 8 || rank < 0 {
                    return Err(ChessError::InvalidFen("piece outside board".to_owned()));
                }
                let square = Square::from_coords(file, rank as u8)?;
                position.set_piece_at(square, Piece::from_fen_char(piece_char)?);
                file += 1;
            }
        }
    }

    if rank != 0 || file != 8 {
        return Err(ChessError::InvalidFen(
            "board field does not contain exactly 8 ranks".to_owned(),
        ));
    }

    Ok(())
}

fn parse_side_to_move(value: &str) -> Result<Color> {
    match value {
        "w" => Ok(Color::White),
        "b" => Ok(Color::Black),
        other => Err(ChessError::InvalidFen(format!(
            "side to move must be 'w' or 'b', got '{other}'"
        ))),
    }
}

fn parse_castling(value: &str) -> Result<CastlingRights> {
    if value == "-" {
        return Ok(CastlingRights::empty());
    }

    let mut rights = CastlingRights::empty();
    for symbol in value.chars() {
        let bit = match symbol {
            'K' => CastlingRights::WHITE_KINGSIDE,
            'Q' => CastlingRights::WHITE_QUEENSIDE,
            'k' => CastlingRights::BLACK_KINGSIDE,
            'q' => CastlingRights::BLACK_QUEENSIDE,
            other => {
                return Err(ChessError::InvalidFen(format!(
                    "invalid castling right '{other}'"
                )))
            }
        };

        if rights.contains(bit) {
            return Err(ChessError::InvalidFen(format!(
                "duplicate castling right '{symbol}'"
            )));
        }
        rights.insert(bit);
    }
    Ok(rights)
}

fn parse_en_passant(value: &str) -> Result<Option<Square>> {
    if value == "-" {
        Ok(None)
    } else {
        Ok(Some(Square::from_name(value)?))
    }
}

#[must_use]
pub fn to_fen(position: &Position) -> String {
    let mut board = String::new();

    for rank in (0..8).rev() {
        let mut empty_run = 0;
        for file in 0..8 {
            let square = Square::from_coords(file, rank).expect("rank/file are valid");
            if let Some(piece) = position.piece_at(square) {
                if empty_run > 0 {
                    board.push(char::from_digit(empty_run, 10).expect("empty run is 1..8"));
                    empty_run = 0;
                }
                board.push(piece.to_fen_char());
            } else {
                empty_run += 1;
            }
        }

        if empty_run > 0 {
            board.push(char::from_digit(empty_run, 10).expect("empty run is 1..8"));
        }
        if rank > 0 {
            board.push('/');
        }
    }

    let side = match position.side_to_move {
        Color::White => "w",
        Color::Black => "b",
    };
    let en_passant = position
        .en_passant
        .map_or_else(|| "-".to_owned(), Square::name);

    format!(
        "{board} {side} {} {en_passant} {} {}",
        position.castling_rights.to_fen(),
        position.halfmove_clock,
        position.fullmove_number
    )
}
