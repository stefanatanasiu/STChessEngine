use crate::attacks::{
    attackers_to_with_occupancy, bishop_attacks, is_square_attacked,
    is_square_attacked_with_occupancy, king_attacks, knight_attacks, pawn_attacks, queen_attacks,
    rook_attacks, sliding_attacks, BISHOP_DIRECTIONS, QUEEN_DIRECTIONS, ROOK_DIRECTIONS,
};
use crate::{Bitboard, Color, Move, MoveFlag, Piece, PieceKind, Position, Square};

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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MoveStage {
    Tactical,
    Quiet,
}

struct LegalContext<'a> {
    position: &'a Position,
    side: Color,
    opponent: Color,
    king: Square,
    own: Bitboard,
    enemy: Bitboard,
    occupied: Bitboard,
    checkers: Bitboard,
    check_mask: Bitboard,
    pin_rays: [Bitboard; 64],
}

impl<'a> LegalContext<'a> {
    fn new(position: &'a Position) -> Option<Self> {
        let side = position.side_to_move;
        let opponent = side.opposite();
        let king = position.king_square(side)?;
        let own = position.color_occupied(side);
        let enemy = position.color_occupied(opponent);
        let occupied = position.occupied();
        let checkers = attackers_to_with_occupancy(position, king, opponent, occupied);
        let check_mask = match checkers.count_ones() {
            0 => u64::MAX,
            1 => capture_or_block_mask(position, king, pop_lsb_value(checkers)),
            _ => 0,
        };
        let pin_rays = compute_pin_rays(position, side, king, own, enemy);

        Some(Self {
            position,
            side,
            opponent,
            king,
            own,
            enemy,
            occupied,
            checkers,
            check_mask,
            pin_rays,
        })
    }

    fn is_double_check(&self) -> bool {
        self.checkers.count_ones() > 1
    }

    fn is_in_check(&self) -> bool {
        self.checkers != 0
    }

    fn pin_mask(&self, square: Square) -> Bitboard {
        self.pin_rays[square.index()]
    }
}

#[must_use]
pub fn legal_moves(position: &Position) -> Vec<Move> {
    let Some(context) = LegalContext::new(position) else {
        return Vec::new();
    };

    let mut moves = Vec::with_capacity(96);
    add_legal_king_moves(&context, &mut moves);

    if context.is_double_check() {
        return moves;
    }

    for stage in [MoveStage::Tactical, MoveStage::Quiet] {
        add_legal_pawn_moves(&context, stage, &mut moves);
        add_legal_knight_moves(&context, stage, &mut moves);
        add_legal_slider_moves(&context, PieceKind::Bishop, stage, &mut moves);
        add_legal_slider_moves(&context, PieceKind::Rook, stage, &mut moves);
        add_legal_slider_moves(&context, PieceKind::Queen, stage, &mut moves);
    }

    if !context.is_in_check() {
        add_castling_moves(position, context.side, &mut moves);
    }

    moves
}

#[must_use]
pub fn pseudo_legal_moves(position: &Position) -> Vec<Move> {
    let mut moves = Vec::with_capacity(96);
    let side = position.side_to_move;

    for index in 0..64 {
        let from = Square::new_unchecked(index as u8);
        let Some(piece) = position.piece_at(from) else {
            continue;
        };
        if piece.color != side {
            continue;
        }

        match piece.kind {
            PieceKind::Pawn => add_pseudo_pawn_moves(position, from, side, &mut moves),
            PieceKind::Knight => add_jump_moves(position, from, piece, &KNIGHT_OFFSETS, &mut moves),
            PieceKind::Bishop => {
                add_pseudo_slider_moves(position, from, piece, &BISHOP_DIRECTIONS, &mut moves)
            }
            PieceKind::Rook => {
                add_pseudo_slider_moves(position, from, piece, &ROOK_DIRECTIONS, &mut moves)
            }
            PieceKind::Queen => {
                add_pseudo_slider_moves(position, from, piece, &QUEEN_DIRECTIONS, &mut moves);
            }
            PieceKind::King => {
                add_jump_moves(position, from, piece, &KING_OFFSETS, &mut moves);
                add_castling_moves(position, side, &mut moves);
            }
        }
    }

    moves
}

fn add_legal_king_moves(context: &LegalContext<'_>, moves: &mut Vec<Move>) {
    let mut targets = king_attacks(context.king) & !context.own;
    let occupied_without_king = context.occupied & !context.king.bit();

    while targets != 0 {
        let to = pop_lsb(&mut targets);
        if !is_square_attacked_with_occupancy(
            context.position,
            to,
            context.opponent,
            occupied_without_king,
        ) {
            moves.push(Move::new(context.king, to, MoveFlag::Normal));
        }
    }
}

fn add_legal_pawn_moves(context: &LegalContext<'_>, stage: MoveStage, moves: &mut Vec<Move>) {
    let mut pawns = context
        .position
        .piece_bitboard(context.side, PieceKind::Pawn);
    while pawns != 0 {
        let from = pop_lsb(&mut pawns);
        let pin_mask = context.pin_mask(from);
        let direction = context.side.pawn_direction();
        let one_rank = from.rank() as i8 + direction;
        if !(0..=7).contains(&one_rank) {
            continue;
        }

        let forward = Square::from_coords(from.file(), one_rank as u8).expect("forward is valid");
        if context.position.piece_at(forward).is_none() {
            add_legal_pawn_push(context, from, forward, pin_mask, stage, moves);

            if from.rank() == context.side.pawn_start_rank() {
                let two_rank = from.rank() as i8 + direction * 2;
                let double =
                    Square::from_coords(from.file(), two_rank as u8).expect("double push is valid");
                if context.position.piece_at(double).is_none()
                    && legal_target(context, double, pin_mask)
                    && stage == MoveStage::Quiet
                {
                    moves.push(Move::new(from, double, MoveFlag::DoublePawnPush));
                }
            }
        }

        let mut captures = pawn_attacks(from, context.side) & context.enemy;
        while captures != 0 {
            let to = pop_lsb(&mut captures);
            add_legal_pawn_capture(context, from, to, pin_mask, stage, moves);
        }

        if stage == MoveStage::Tactical {
            add_legal_en_passant(context, from, moves);
        }
    }
}

fn add_legal_knight_moves(context: &LegalContext<'_>, stage: MoveStage, moves: &mut Vec<Move>) {
    let mut knights = context
        .position
        .piece_bitboard(context.side, PieceKind::Knight);
    while knights != 0 {
        let from = pop_lsb(&mut knights);
        if context.pin_mask(from) != 0 {
            continue;
        }
        let mut targets = knight_attacks(from) & !context.own & context.check_mask;
        add_targets(context, from, &mut targets, stage, moves);
    }
}

fn add_legal_slider_moves(
    context: &LegalContext<'_>,
    kind: PieceKind,
    stage: MoveStage,
    moves: &mut Vec<Move>,
) {
    let mut pieces = context.position.piece_bitboard(context.side, kind);
    while pieces != 0 {
        let from = pop_lsb(&mut pieces);
        let mut targets = match kind {
            PieceKind::Bishop => bishop_attacks(from, context.occupied),
            PieceKind::Rook => rook_attacks(from, context.occupied),
            PieceKind::Queen => queen_attacks(from, context.occupied),
            PieceKind::Pawn | PieceKind::Knight | PieceKind::King => unreachable!(),
        } & !context.own
            & context.check_mask;

        let pin_mask = context.pin_mask(from);
        if pin_mask != 0 {
            targets &= pin_mask;
        }

        add_targets(context, from, &mut targets, stage, moves);
    }
}

fn add_targets(
    context: &LegalContext<'_>,
    from: Square,
    targets: &mut Bitboard,
    stage: MoveStage,
    moves: &mut Vec<Move>,
) {
    while *targets != 0 {
        let to = pop_lsb(targets);
        if move_stage(context, to, false) == stage {
            moves.push(Move::new(from, to, MoveFlag::Normal));
        }
    }
}

fn add_legal_pawn_push(
    context: &LegalContext<'_>,
    from: Square,
    to: Square,
    pin_mask: Bitboard,
    stage: MoveStage,
    moves: &mut Vec<Move>,
) {
    if !legal_target(context, to, pin_mask) {
        return;
    }
    if from.rank() == context.side.promotion_from_rank() {
        if stage == MoveStage::Tactical {
            for promotion in PieceKind::promotion_kinds() {
                moves.push(Move::promotion(from, to, promotion));
            }
        }
    } else if stage == MoveStage::Quiet {
        moves.push(Move::new(from, to, MoveFlag::Normal));
    }
}

fn add_legal_pawn_capture(
    context: &LegalContext<'_>,
    from: Square,
    to: Square,
    pin_mask: Bitboard,
    stage: MoveStage,
    moves: &mut Vec<Move>,
) {
    if !legal_target(context, to, pin_mask) || stage != MoveStage::Tactical {
        return;
    }
    if from.rank() == context.side.promotion_from_rank() {
        for promotion in PieceKind::promotion_kinds() {
            moves.push(Move::promotion(from, to, promotion));
        }
    } else {
        moves.push(Move::new(from, to, MoveFlag::Normal));
    }
}

fn add_legal_en_passant(context: &LegalContext<'_>, from: Square, moves: &mut Vec<Move>) {
    let Some(to) = context.position.en_passant else {
        return;
    };
    if pawn_attacks(from, context.side) & to.bit() == 0 {
        return;
    }

    let candidate = Move::new(from, to, MoveFlag::EnPassant);
    if context
        .position
        .after_move_unchecked(candidate)
        .is_ok_and(|next| !next.is_in_check(context.side))
    {
        moves.push(candidate);
    }
}

fn legal_target(context: &LegalContext<'_>, to: Square, pin_mask: Bitboard) -> bool {
    let target = to.bit();
    target & context.check_mask != 0 && (pin_mask == 0 || target & pin_mask != 0)
}

fn move_stage(context: &LegalContext<'_>, to: Square, promotion: bool) -> MoveStage {
    if promotion || context.enemy & to.bit() != 0 {
        MoveStage::Tactical
    } else {
        MoveStage::Quiet
    }
}

fn add_pseudo_pawn_moves(position: &Position, from: Square, color: Color, moves: &mut Vec<Move>) {
    let direction = color.pawn_direction();
    let from_rank = from.rank() as i8;
    let one_rank = from_rank + direction;
    if !(0..=7).contains(&one_rank) {
        return;
    }

    let forward = Square::from_coords(from.file(), one_rank as u8).expect("forward is on board");
    if position.piece_at(forward).is_none() {
        add_pseudo_pawn_push_or_promotion(from, forward, color, moves);

        if from.rank() == color.pawn_start_rank() {
            let two_rank = from_rank + direction * 2;
            let double =
                Square::from_coords(from.file(), two_rank as u8).expect("double push is on board");
            if position.piece_at(double).is_none() {
                moves.push(Move::new(from, double, MoveFlag::DoublePawnPush));
            }
        }
    }

    let mut attacks = pawn_attacks(from, color);
    while attacks != 0 {
        let target = pop_lsb(&mut attacks);
        if position
            .piece_at(target)
            .is_some_and(|piece| piece.color != color)
        {
            add_pseudo_pawn_push_or_promotion(from, target, color, moves);
        } else if position.en_passant == Some(target) {
            moves.push(Move::new(from, target, MoveFlag::EnPassant));
        }
    }
}

fn add_pseudo_pawn_push_or_promotion(
    from: Square,
    to: Square,
    color: Color,
    moves: &mut Vec<Move>,
) {
    if from.rank() == color.promotion_from_rank() {
        for promotion in PieceKind::promotion_kinds() {
            moves.push(Move::promotion(from, to, promotion));
        }
    } else {
        moves.push(Move::new(from, to, MoveFlag::Normal));
    }
}

fn add_jump_moves(
    position: &Position,
    from: Square,
    piece: Piece,
    offsets: &[(i8, i8)],
    moves: &mut Vec<Move>,
) {
    for (file_delta, rank_delta) in offsets {
        let file = from.file() as i8 + file_delta;
        let rank = from.rank() as i8 + rank_delta;
        if !(0..=7).contains(&file) || !(0..=7).contains(&rank) {
            continue;
        }
        let target = Square::from_coords(file as u8, rank as u8).expect("jump target is on board");
        if position
            .piece_at(target)
            .is_some_and(|target_piece| target_piece.color == piece.color)
        {
            continue;
        }
        moves.push(Move::new(from, target, MoveFlag::Normal));
    }
}

fn add_pseudo_slider_moves(
    position: &Position,
    from: Square,
    piece: Piece,
    directions: &[(i8, i8)],
    moves: &mut Vec<Move>,
) {
    let mut targets = sliding_attacks(from, position.occupied(), directions)
        & !position.color_occupied(piece.color);
    while targets != 0 {
        moves.push(Move::new(from, pop_lsb(&mut targets), MoveFlag::Normal));
    }
}

fn add_castling_moves(position: &Position, color: Color, moves: &mut Vec<Move>) {
    if position.is_in_check(color) {
        return;
    }

    let rank = color.back_rank();
    let king_from = Square::from_coords(4, rank).expect("king start square is valid");
    if position.piece_at(king_from) != Some(Piece::new(color, PieceKind::King)) {
        return;
    }

    let opponent = color.opposite();
    let rights = position.castling_rights;

    let can_kingside = match color {
        Color::White => rights.white_kingside(),
        Color::Black => rights.black_kingside(),
    };
    if can_kingside {
        let rook = Square::from_coords(7, rank).expect("rook square is valid");
        let f = Square::from_coords(5, rank).expect("f-file is valid");
        let g = Square::from_coords(6, rank).expect("g-file is valid");
        if position.piece_at(rook) == Some(Piece::new(color, PieceKind::Rook))
            && position.piece_at(f).is_none()
            && position.piece_at(g).is_none()
            && !is_square_attacked(position, f, opponent)
            && !is_square_attacked(position, g, opponent)
        {
            moves.push(Move::new(king_from, g, MoveFlag::CastleKingside));
        }
    }

    let can_queenside = match color {
        Color::White => rights.white_queenside(),
        Color::Black => rights.black_queenside(),
    };
    if can_queenside {
        let rook = Square::from_coords(0, rank).expect("rook square is valid");
        let b = Square::from_coords(1, rank).expect("b-file is valid");
        let c = Square::from_coords(2, rank).expect("c-file is valid");
        let d = Square::from_coords(3, rank).expect("d-file is valid");
        if position.piece_at(rook) == Some(Piece::new(color, PieceKind::Rook))
            && position.piece_at(b).is_none()
            && position.piece_at(c).is_none()
            && position.piece_at(d).is_none()
            && !is_square_attacked(position, d, opponent)
            && !is_square_attacked(position, c, opponent)
        {
            moves.push(Move::new(king_from, c, MoveFlag::CastleQueenside));
        }
    }
}

fn compute_pin_rays(
    position: &Position,
    side: Color,
    king: Square,
    own: Bitboard,
    enemy: Bitboard,
) -> [Bitboard; 64] {
    let mut pin_rays = [0; 64];
    for (file_step, rank_step) in QUEEN_DIRECTIONS {
        let mut file = king.file() as i8 + file_step;
        let mut rank = king.rank() as i8 + rank_step;
        let mut blocker = None;
        let mut ray = 0;

        while (0..=7).contains(&file) && (0..=7).contains(&rank) {
            let square = Square::from_coords(file as u8, rank as u8).expect("ray stays on board");
            let bit = square.bit();
            ray |= bit;

            if own & bit != 0 {
                if blocker.is_some() {
                    break;
                }
                blocker = Some(square);
            } else if enemy & bit != 0 {
                if let Some(blocker) = blocker {
                    if let Some(piece) = position.piece_at(square) {
                        if slider_matches_direction(piece.kind, file_step, rank_step) {
                            pin_rays[blocker.index()] = ray;
                        }
                    }
                }
                break;
            }

            file += file_step;
            rank += rank_step;
        }
    }
    debug_assert!(side == position.side_to_move);
    pin_rays
}

fn capture_or_block_mask(position: &Position, king: Square, checker: Square) -> Bitboard {
    let Some(piece) = position.piece_at(checker) else {
        return checker.bit();
    };
    if !matches!(
        piece.kind,
        PieceKind::Bishop | PieceKind::Rook | PieceKind::Queen
    ) {
        return checker.bit();
    }

    let file_delta = checker.file() as i8 - king.file() as i8;
    let rank_delta = checker.rank() as i8 - king.rank() as i8;
    let aligned = file_delta == 0
        || rank_delta == 0
        || file_delta.unsigned_abs() == rank_delta.unsigned_abs();
    if !aligned {
        return checker.bit();
    }

    let file_step = file_delta.signum();
    let rank_step = rank_delta.signum();
    let mut file = king.file() as i8 + file_step;
    let mut rank = king.rank() as i8 + rank_step;
    let mut mask = 0;

    while (0..=7).contains(&file) && (0..=7).contains(&rank) {
        let square = Square::from_coords(file as u8, rank as u8).expect("line stays on board");
        mask |= square.bit();
        if square == checker {
            break;
        }
        file += file_step;
        rank += rank_step;
    }

    mask
}

fn slider_matches_direction(kind: PieceKind, file_step: i8, rank_step: i8) -> bool {
    let diagonal = file_step != 0 && rank_step != 0;
    let orthogonal = file_step == 0 || rank_step == 0;
    match kind {
        PieceKind::Bishop => diagonal,
        PieceKind::Rook => orthogonal,
        PieceKind::Queen => diagonal || orthogonal,
        PieceKind::Pawn | PieceKind::Knight | PieceKind::King => false,
    }
}

fn pop_lsb(board: &mut Bitboard) -> Square {
    let index = board.trailing_zeros() as u8;
    *board &= *board - 1;
    Square::new_unchecked(index)
}

fn pop_lsb_value(board: Bitboard) -> Square {
    Square::new_unchecked(board.trailing_zeros() as u8)
}
