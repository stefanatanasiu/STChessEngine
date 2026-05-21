use crate::attacks::is_square_attacked;
use crate::error::{ChessError, Result};
use crate::types::{
    Bitboard, CastlingRights, Color, GameStatus, Move, MoveFlag, Piece, PieceKind, Square,
};
use crate::zobrist;

#[derive(Debug, Clone)]
pub struct Position {
    bitboards: [Bitboard; 12],
    mailbox: [Option<Piece>; 64],
    pub side_to_move: Color,
    pub castling_rights: CastlingRights,
    pub en_passant: Option<Square>,
    pub halfmove_clock: u32,
    pub fullmove_number: u32,
    pub hash: u64,
    pub history: Vec<u64>,
}

#[derive(Debug, Clone)]
pub struct MoveUndo {
    chess_move: Move,
    moving_piece: Piece,
    captured_piece: Option<Piece>,
    captured_square: Option<Square>,
    previous_side_to_move: Color,
    previous_castling_rights: CastlingRights,
    previous_en_passant: Option<Square>,
    previous_halfmove_clock: u32,
    previous_fullmove_number: u32,
    previous_hash: u64,
    previous_history_len: usize,
}

impl Position {
    #[must_use]
    pub fn empty() -> Self {
        Self {
            bitboards: [0; 12],
            mailbox: [None; 64],
            side_to_move: Color::White,
            castling_rights: CastlingRights::empty(),
            en_passant: None,
            halfmove_clock: 0,
            fullmove_number: 1,
            hash: 0,
            history: Vec::new(),
        }
    }

    pub fn startpos() -> Result<Self> {
        Self::from_fen(crate::fen::STARTPOS_FEN)
    }

    pub fn from_fen(fen: &str) -> Result<Self> {
        crate::fen::parse_fen(fen)
    }

    #[must_use]
    pub fn to_fen(&self) -> String {
        crate::fen::to_fen(self)
    }

    #[must_use]
    pub fn bitboards(&self) -> &[Bitboard; 12] {
        &self.bitboards
    }

    #[must_use]
    pub fn mailbox(&self) -> &[Option<Piece>; 64] {
        &self.mailbox
    }

    #[must_use]
    pub fn piece_at(&self, square: Square) -> Option<Piece> {
        self.mailbox[square.index()]
    }

    #[must_use]
    pub fn occupied(&self) -> Bitboard {
        self.bitboards
            .iter()
            .fold(0, |accumulator, board| accumulator | board)
    }

    #[must_use]
    pub fn color_occupied(&self, color: Color) -> Bitboard {
        let start = color.index() * 6;
        self.bitboards[start..start + 6]
            .iter()
            .fold(0, |accumulator, board| accumulator | board)
    }

    #[must_use]
    pub fn piece_bitboard(&self, color: Color, kind: PieceKind) -> Bitboard {
        self.bitboards[Piece::new(color, kind).bitboard_index()]
    }

    pub fn set_piece_at(&mut self, square: Square, piece: Piece) {
        if let Some(existing) = self.mailbox[square.index()] {
            self.bitboards[existing.bitboard_index()] &= !square.bit();
        }

        self.mailbox[square.index()] = Some(piece);
        self.bitboards[piece.bitboard_index()] |= square.bit();
    }

    pub fn remove_piece_at(&mut self, square: Square) -> Option<Piece> {
        let piece = self.mailbox[square.index()]?;
        self.mailbox[square.index()] = None;
        self.bitboards[piece.bitboard_index()] &= !square.bit();
        Some(piece)
    }

    #[must_use]
    pub fn king_square(&self, color: Color) -> Option<Square> {
        let king_board = self.piece_bitboard(color, PieceKind::King);
        if king_board == 0 {
            None
        } else {
            Some(Square::new_unchecked(king_board.trailing_zeros() as u8))
        }
    }

    #[must_use]
    pub fn is_in_check(&self, color: Color) -> bool {
        self.king_square(color)
            .is_some_and(|king| is_square_attacked(self, king, color.opposite()))
    }

    #[must_use]
    pub fn legal_moves(&self) -> Vec<Move> {
        crate::movegen::legal_moves(self)
    }

    pub fn apply_uci_move(&self, uci: &str) -> Result<Self> {
        let requested = Move::from_uci(uci)?;
        let legal = self
            .legal_moves()
            .into_iter()
            .find(|candidate| candidate.same_uci_intent(requested));

        match legal {
            Some(chosen) => self.after_move_unchecked(chosen),
            None => Err(ChessError::InvalidMove(format!(
                "move '{uci}' is not legal in the current position"
            ))),
        }
    }

    pub fn after_move_unchecked(&self, chess_move: Move) -> Result<Self> {
        let mut next = self.clone();
        next.apply_move_unchecked_mut(chess_move)?;
        Ok(next)
    }

    pub(crate) fn apply_move_unchecked_mut(&mut self, chess_move: Move) -> Result<()> {
        self.make_move_unchecked(chess_move).map(|_| ())
    }

    pub fn make_move_unchecked(&mut self, chess_move: Move) -> Result<MoveUndo> {
        if chess_move.from == chess_move.to {
            return Err(ChessError::InvalidMove(
                "source and target are equal".to_owned(),
            ));
        }

        let moving_color = self.side_to_move;
        let moving_piece = self
            .piece_at(chess_move.from)
            .ok_or_else(|| ChessError::InvalidMove(format!("no piece on {}", chess_move.from)))?;

        if moving_piece.color != moving_color {
            return Err(ChessError::InvalidMove(format!(
                "piece on {} belongs to {:?}, but {:?} is to move",
                chess_move.from, moving_piece.color, moving_color
            )));
        }

        let target_piece = self.piece_at(chess_move.to);
        if let Some(target_piece) = target_piece {
            if target_piece.color == moving_color {
                return Err(ChessError::InvalidMove(format!(
                    "target square {} contains a friendly piece",
                    chess_move.to
                )));
            }
        }

        let captured_square = if chess_move.flag == MoveFlag::EnPassant {
            Some(Square::from_coords(
                chess_move.to.file(),
                chess_move.from.rank(),
            )?)
        } else {
            None
        };
        let captured_piece = if let Some(captured_square) = captured_square {
            let Some(captured_piece) = self.piece_at(captured_square) else {
                return Err(ChessError::InvalidMove(format!(
                    "en-passant capture has no pawn on {captured_square}"
                )));
            };
            if captured_piece != Piece::new(moving_color.opposite(), PieceKind::Pawn) {
                return Err(ChessError::InvalidMove(format!(
                    "en-passant capture expected opposing pawn on {captured_square}"
                )));
            }
            Some(captured_piece)
        } else {
            target_piece
        };

        if let Some(promotion) = chess_move.promotion {
            if moving_piece.kind != PieceKind::Pawn {
                return Err(ChessError::InvalidMove("only pawns can promote".to_owned()));
            }
            if promotion == PieceKind::Pawn || promotion == PieceKind::King {
                return Err(ChessError::InvalidMove(
                    "promotion must be to queen, rook, bishop, or knight".to_owned(),
                ));
            }
            let promotion_rank = match moving_color {
                Color::White => 7,
                Color::Black => 0,
            };
            if chess_move.to.rank() != promotion_rank {
                return Err(ChessError::InvalidMove(format!(
                    "promotion target {} is not on the back rank",
                    chess_move.to
                )));
            }
        } else if moving_piece.kind == PieceKind::Pawn
            && (chess_move.to.rank() == 0 || chess_move.to.rank() == 7)
        {
            return Err(ChessError::InvalidMove(
                "pawn move to back rank must include promotion".to_owned(),
            ));
        }

        self.validate_castling_move(chess_move, moving_piece)?;

        let undo = MoveUndo {
            chess_move,
            moving_piece,
            captured_piece,
            captured_square,
            previous_side_to_move: self.side_to_move,
            previous_castling_rights: self.castling_rights,
            previous_en_passant: self.en_passant,
            previous_halfmove_clock: self.halfmove_clock,
            previous_fullmove_number: self.fullmove_number,
            previous_hash: self.hash,
            previous_history_len: self.history.len(),
        };

        self.remove_piece_at(chess_move.from)
            .expect("moving piece was prevalidated");
        if let Some(captured_square) = captured_square {
            self.remove_piece_at(captured_square)
                .expect("en-passant capture was prevalidated");
        } else {
            self.remove_piece_at(chess_move.to);
        }

        self.revoke_castling_for_moved_piece(moving_piece, chess_move.from);
        if let Some(captured) = captured_piece {
            self.revoke_castling_for_captured_piece(
                captured,
                captured_square.unwrap_or(chess_move.to),
            );
        }

        let placed_piece = if let Some(promotion) = chess_move.promotion {
            Piece::new(moving_color, promotion)
        } else {
            moving_piece
        };

        self.set_piece_at(chess_move.to, placed_piece);

        match chess_move.flag {
            MoveFlag::CastleKingside => self.move_castling_rook(moving_color, true)?,
            MoveFlag::CastleQueenside => self.move_castling_rook(moving_color, false)?,
            MoveFlag::Normal
            | MoveFlag::DoublePawnPush
            | MoveFlag::EnPassant
            | MoveFlag::Promotion => {}
        }

        self.en_passant = None;
        if moving_piece.kind == PieceKind::Pawn {
            let rank_delta = chess_move.to.rank().abs_diff(chess_move.from.rank());
            if rank_delta == 2 {
                let ep_rank = (chess_move.from.rank() + chess_move.to.rank()) / 2;
                self.en_passant = Some(Square::from_coords(chess_move.from.file(), ep_rank)?);
            }
        }

        if moving_piece.kind == PieceKind::Pawn || captured_piece.is_some() {
            self.halfmove_clock = 0;
        } else {
            self.halfmove_clock += 1;
        }

        if moving_color == Color::Black {
            self.fullmove_number += 1;
        }

        self.side_to_move = moving_color.opposite();
        self.hash = self.compute_hash();
        self.history.push(self.hash);
        Ok(undo)
    }

    pub fn unmake_move_unchecked(&mut self, undo: MoveUndo) {
        self.remove_piece_at(undo.chess_move.to)
            .expect("moved piece must be present before unmake");

        match undo.chess_move.flag {
            MoveFlag::CastleKingside => self.unmove_castling_rook(undo.moving_piece.color, true),
            MoveFlag::CastleQueenside => self.unmove_castling_rook(undo.moving_piece.color, false),
            MoveFlag::Normal
            | MoveFlag::DoublePawnPush
            | MoveFlag::EnPassant
            | MoveFlag::Promotion => {}
        }

        self.set_piece_at(undo.chess_move.from, undo.moving_piece);
        if let Some(captured_piece) = undo.captured_piece {
            self.set_piece_at(
                undo.captured_square.unwrap_or(undo.chess_move.to),
                captured_piece,
            );
        }

        self.side_to_move = undo.previous_side_to_move;
        self.castling_rights = undo.previous_castling_rights;
        self.en_passant = undo.previous_en_passant;
        self.halfmove_clock = undo.previous_halfmove_clock;
        self.fullmove_number = undo.previous_fullmove_number;
        self.hash = undo.previous_hash;
        self.history.truncate(undo.previous_history_len);
    }

    fn validate_castling_move(&self, chess_move: Move, moving_piece: Piece) -> Result<()> {
        let kingside = match chess_move.flag {
            MoveFlag::CastleKingside => true,
            MoveFlag::CastleQueenside => false,
            MoveFlag::Normal
            | MoveFlag::DoublePawnPush
            | MoveFlag::EnPassant
            | MoveFlag::Promotion => return Ok(()),
        };

        if moving_piece.kind != PieceKind::King {
            return Err(ChessError::InvalidMove("only kings can castle".to_owned()));
        }

        let rank = moving_piece.color.back_rank();
        let expected_from = Square::from_coords(4, rank)?;
        let expected_to = Square::from_coords(if kingside { 6 } else { 2 }, rank)?;
        if chess_move.from != expected_from || chess_move.to != expected_to {
            return Err(ChessError::InvalidMove(
                "castling move has invalid king squares".to_owned(),
            ));
        }

        let rook_from = Square::from_coords(if kingside { 7 } else { 0 }, rank)?;
        if self.piece_at(rook_from) != Some(Piece::new(moving_piece.color, PieceKind::Rook)) {
            return Err(ChessError::InvalidMove(format!(
                "missing castling rook on {rook_from}"
            )));
        }

        Ok(())
    }

    fn move_castling_rook(&mut self, color: Color, kingside: bool) -> Result<()> {
        let rank = color.back_rank();
        let (rook_from_file, rook_to_file) = if kingside { (7, 5) } else { (0, 3) };
        let rook_from = Square::from_coords(rook_from_file, rank)?;
        let rook_to = Square::from_coords(rook_to_file, rank)?;
        let rook = self.remove_piece_at(rook_from).ok_or_else(|| {
            ChessError::InvalidMove(format!("missing castling rook on {rook_from}"))
        })?;

        if rook != Piece::new(color, PieceKind::Rook) {
            return Err(ChessError::InvalidMove(format!(
                "castling rook square {rook_from} contains {:?}",
                rook
            )));
        }

        self.set_piece_at(rook_to, rook);
        Ok(())
    }

    fn unmove_castling_rook(&mut self, color: Color, kingside: bool) {
        let rank = color.back_rank();
        let (rook_from_file, rook_to_file) = if kingside { (7, 5) } else { (0, 3) };
        let rook_from = Square::from_coords(rook_from_file, rank).expect("rook square is valid");
        let rook_to = Square::from_coords(rook_to_file, rank).expect("rook square is valid");
        let rook = self
            .remove_piece_at(rook_to)
            .expect("castling rook must be present before unmake");
        self.set_piece_at(rook_from, rook);
    }

    fn revoke_castling_for_moved_piece(&mut self, piece: Piece, from: Square) {
        match piece.kind {
            PieceKind::King => self.castling_rights.remove_for_color(piece.color),
            PieceKind::Rook => self.revoke_castling_rook_square(piece.color, from),
            PieceKind::Pawn | PieceKind::Knight | PieceKind::Bishop | PieceKind::Queen => {}
        }
    }

    fn revoke_castling_for_captured_piece(&mut self, piece: Piece, square: Square) {
        if piece.kind == PieceKind::Rook {
            self.revoke_castling_rook_square(piece.color, square);
        }
    }

    fn revoke_castling_rook_square(&mut self, color: Color, square: Square) {
        match (color, square.file(), square.rank()) {
            (Color::White, 7, 0) => self.castling_rights.remove(CastlingRights::WHITE_KINGSIDE),
            (Color::White, 0, 0) => self.castling_rights.remove(CastlingRights::WHITE_QUEENSIDE),
            (Color::Black, 7, 7) => self.castling_rights.remove(CastlingRights::BLACK_KINGSIDE),
            (Color::Black, 0, 7) => self.castling_rights.remove(CastlingRights::BLACK_QUEENSIDE),
            _ => {}
        }
    }

    #[must_use]
    pub fn compute_hash(&self) -> u64 {
        let mut hash = 0;
        for index in 0..64 {
            if let Some(piece) = self.mailbox[index] {
                hash ^= zobrist::piece_square(piece, Square::new_unchecked(index as u8));
            }
        }

        if self.side_to_move == Color::Black {
            hash ^= zobrist::side_to_move();
        }
        hash ^= zobrist::castling(self.castling_rights);
        if let Some(square) = self.en_passant {
            hash ^= zobrist::en_passant_file(square.file());
        }
        hash
    }

    pub fn refresh_hash_and_history(&mut self) {
        self.hash = self.compute_hash();
        self.history.clear();
        self.history.push(self.hash);
    }

    #[must_use]
    pub fn status(&self) -> GameStatus {
        if self.halfmove_clock >= 100 {
            return GameStatus::DrawFiftyMove;
        }

        if self.is_insufficient_material() {
            return GameStatus::DrawInsufficientMaterial;
        }

        if self
            .history
            .iter()
            .filter(|hash| **hash == self.hash)
            .count()
            >= 3
        {
            return GameStatus::DrawThreefoldRepetition;
        }

        let legal_moves = self.legal_moves();
        if !legal_moves.is_empty() {
            return GameStatus::Ongoing;
        }

        if self.is_in_check(self.side_to_move) {
            GameStatus::Checkmate {
                winner: self.side_to_move.opposite(),
            }
        } else {
            GameStatus::Stalemate
        }
    }

    #[must_use]
    pub fn is_insufficient_material(&self) -> bool {
        let pawns_rooks_queens = [PieceKind::Pawn, PieceKind::Rook, PieceKind::Queen]
            .into_iter()
            .flat_map(|kind| {
                [
                    self.piece_bitboard(Color::White, kind),
                    self.piece_bitboard(Color::Black, kind),
                ]
            })
            .fold(0, |accumulator, board| accumulator | board);

        if pawns_rooks_queens != 0 {
            return false;
        }

        let minor_count = [PieceKind::Knight, PieceKind::Bishop]
            .into_iter()
            .flat_map(|kind| {
                [
                    self.piece_bitboard(Color::White, kind),
                    self.piece_bitboard(Color::Black, kind),
                ]
            })
            .map(u64::count_ones)
            .sum::<u32>();

        minor_count <= 1
    }

    pub(crate) fn validate_basic(&self) -> Result<()> {
        for index in 0..64 {
            let square = Square::new_unchecked(index as u8);
            if let Some(piece) = self.mailbox[index] {
                if self.piece_bitboard(piece.color, piece.kind) & square.bit() == 0 {
                    return Err(ChessError::InvalidPosition(format!(
                        "mailbox/bitboard mismatch on {square}"
                    )));
                }
            }
        }

        for color in [Color::White, Color::Black] {
            for kind in [
                PieceKind::Pawn,
                PieceKind::Knight,
                PieceKind::Bishop,
                PieceKind::Rook,
                PieceKind::Queen,
                PieceKind::King,
            ] {
                let mut board = self.piece_bitboard(color, kind);
                while board != 0 {
                    let index = board.trailing_zeros() as u8;
                    let square = Square::new_unchecked(index);
                    if self.mailbox[index as usize] != Some(Piece::new(color, kind)) {
                        return Err(ChessError::InvalidPosition(format!(
                            "bitboard/mailbox mismatch on {square}"
                        )));
                    }
                    board &= board - 1;
                }
            }
        }

        for color in [Color::White, Color::Black] {
            let kings = self.piece_bitboard(color, PieceKind::King).count_ones();
            if kings != 1 {
                return Err(ChessError::InvalidPosition(format!(
                    "expected exactly one {:?} king, found {kings}",
                    color
                )));
            }
        }

        for color in [Color::White, Color::Black] {
            let mut pawns = self.piece_bitboard(color, PieceKind::Pawn);
            while pawns != 0 {
                let square = Square::new_unchecked(pawns.trailing_zeros() as u8);
                if square.rank() == 0 || square.rank() == 7 {
                    return Err(ChessError::InvalidPosition(format!(
                        "pawn on invalid promotion rank {square}"
                    )));
                }
                pawns &= pawns - 1;
            }
        }

        self.validate_castling_rights()?;
        self.validate_en_passant_square()?;

        if self.is_in_check(self.side_to_move.opposite()) {
            return Err(ChessError::InvalidPosition(
                "side that just moved has its king in check".to_owned(),
            ));
        }

        Ok(())
    }

    fn validate_castling_rights(&self) -> Result<()> {
        let rights = self.castling_rights;
        if rights.white_kingside() {
            self.validate_castling_anchor(Color::White, true)?;
        }
        if rights.white_queenside() {
            self.validate_castling_anchor(Color::White, false)?;
        }
        if rights.black_kingside() {
            self.validate_castling_anchor(Color::Black, true)?;
        }
        if rights.black_queenside() {
            self.validate_castling_anchor(Color::Black, false)?;
        }
        Ok(())
    }

    fn validate_castling_anchor(&self, color: Color, kingside: bool) -> Result<()> {
        let rank = color.back_rank();
        let king_square = Square::from_coords(4, rank)?;
        let rook_square = Square::from_coords(if kingside { 7 } else { 0 }, rank)?;
        if self.piece_at(king_square) != Some(Piece::new(color, PieceKind::King)) {
            return Err(ChessError::InvalidPosition(format!(
                "castling right requires {:?} king on {king_square}",
                color
            )));
        }
        if self.piece_at(rook_square) != Some(Piece::new(color, PieceKind::Rook)) {
            return Err(ChessError::InvalidPosition(format!(
                "castling right requires {:?} rook on {rook_square}",
                color
            )));
        }
        Ok(())
    }

    fn validate_en_passant_square(&self) -> Result<()> {
        let Some(square) = self.en_passant else {
            return Ok(());
        };

        let expected_rank = match self.side_to_move {
            Color::White => 5,
            Color::Black => 2,
        };
        if square.rank() != expected_rank {
            return Err(ChessError::InvalidPosition(format!(
                "en-passant square {square} is invalid for {:?} to move",
                self.side_to_move
            )));
        }

        if self.piece_at(square).is_some() {
            return Err(ChessError::InvalidPosition(format!(
                "en-passant square {square} is occupied"
            )));
        }

        let pawn_rank = match self.side_to_move {
            Color::White => 4,
            Color::Black => 3,
        };
        let pawn_square = Square::from_coords(square.file(), pawn_rank)?;
        let expected_pawn = Piece::new(self.side_to_move.opposite(), PieceKind::Pawn);
        if self.piece_at(pawn_square) != Some(expected_pawn) {
            return Err(ChessError::InvalidPosition(format!(
                "en-passant square {square} requires {:?} pawn on {pawn_square}",
                self.side_to_move.opposite()
            )));
        }

        Ok(())
    }
}

impl Default for Position {
    fn default() -> Self {
        Self::startpos().expect("embedded start position FEN is valid")
    }
}
