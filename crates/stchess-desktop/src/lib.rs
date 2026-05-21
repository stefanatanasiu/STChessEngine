use eframe::egui::{self, Color32, RichText, Stroke, Vec2};
use stchess_advisor::{status_label, AdviceReport, Advisor, AdvisorSettings, PerftReport};
use stchess_core::{legal_moves, Color, Move, Piece, PieceKind, Position, Square};
use std::ops::RangeInclusive;

const LIGHT_SQUARE: Color32 = Color32::from_rgb(232, 233, 218);
const DARK_SQUARE: Color32 = Color32::from_rgb(92, 138, 90);
const SELECTED_SQUARE: Color32 = Color32::from_rgb(245, 201, 92);
const TARGET_SQUARE: Color32 = Color32::from_rgb(115, 170, 185);
const BEST_MOVE_SQUARE: Color32 = Color32::from_rgb(178, 121, 205);
const LAST_MOVE_SQUARE: Color32 = Color32::from_rgb(225, 205, 122);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BoardOrientation {
    White,
    Black,
}

pub fn run() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1180.0, 760.0])
            .with_min_inner_size([900.0, 640.0]),
        ..Default::default()
    };

    eframe::run_native(
        "ST Chess",
        options,
        Box::new(|_| Ok(Box::new(StChessApp::default()))),
    )
}

pub struct StChessApp {
    advisor: Advisor,
    position: Position,
    settings: AdvisorSettings,
    advice: Option<AdviceReport>,
    perft_report: Option<PerftReport>,
    selected_square: Option<Square>,
    last_move: Option<Move>,
    orientation: BoardOrientation,
    promotion: PieceKind,
    fen_input: String,
    uci_input: String,
    move_history: Vec<String>,
    perft_depth: u8,
    message: Option<String>,
}

impl Default for StChessApp {
    fn default() -> Self {
        let position = Position::from_fen("startpos").expect("startpos is valid");
        Self {
            advisor: Advisor::new(),
            fen_input: position.to_fen(),
            position,
            settings: AdvisorSettings::default(),
            advice: None,
            perft_report: None,
            selected_square: None,
            last_move: None,
            orientation: BoardOrientation::White,
            promotion: PieceKind::Queen,
            uci_input: String::new(),
            move_history: Vec::new(),
            perft_depth: 2,
            message: None,
        }
    }
}

impl eframe::App for StChessApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        egui::Panel::top("top_bar").show_inside(ui, |ui| {
            ui.horizontal(|ui| {
                ui.heading("ST Chess");
                ui.separator();
                if ui.button("New").clicked() {
                    self.reset_game();
                }
                if ui.button("Flip").clicked() {
                    self.flip_board();
                }
                if ui.button("Analyze").clicked() {
                    self.analyze_current_position();
                }
                if ui.button("Play Best").clicked() {
                    self.play_best_move();
                }
            });
        });

        egui::Panel::right("advisor_panel")
            .resizable(true)
            .default_size(390.0)
            .size_range(320.0..=520.0)
            .show_inside(ui, |ui| self.draw_advisor_panel(ui));

        egui::CentralPanel::default_margins().show_inside(ui, |ui| {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    self.draw_position_summary(ui);
                    ui.add_space(8.0);
                    self.draw_board(ui);
                });
                ui.separator();
                self.draw_move_list(ui);
            });
        });
    }
}

impl StChessApp {
    fn reset_game(&mut self) {
        self.position = Position::from_fen("startpos").expect("startpos is valid");
        self.fen_input = self.position.to_fen();
        self.uci_input.clear();
        self.move_history.clear();
        self.selected_square = None;
        self.last_move = None;
        self.advice = None;
        self.perft_report = None;
        self.message = None;
    }

    fn flip_board(&mut self) {
        self.orientation = match self.orientation {
            BoardOrientation::White => BoardOrientation::Black,
            BoardOrientation::Black => BoardOrientation::White,
        };
    }

    fn draw_position_summary(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label(format!("Side: {:?}", self.position.side_to_move));
            ui.separator();
            ui.label(format!("Status: {}", status_label(&self.position.status())));
            ui.separator();
            ui.label(format!("Legal: {}", legal_moves(&self.position).len()));
        });
        if let Some(message) = &self.message {
            ui.colored_label(Color32::from_rgb(180, 55, 50), message);
        }
    }

    fn draw_board(&mut self, ui: &mut egui::Ui) {
        let legal_targets = self.selected_moves();
        let best_move = self.advice.as_ref().and_then(|report| {
            report
                .search
                .best_move
                .as_deref()
                .and_then(|uci| Move::from_uci(uci).ok())
        });
        let mut clicked_square = None;

        egui::Grid::new("chess_board")
            .spacing([0.0, 0.0])
            .show(ui, |ui| {
                for row in 0..8 {
                    for column in 0..8 {
                        let square = square_for_display_cell(row, column, self.orientation);
                        let piece = self.position.piece_at(square);
                        let mut fill = square_color(square);

                        if self.last_move.is_some_and(|last_move| {
                            last_move.from == square || last_move.to == square
                        }) {
                            fill = LAST_MOVE_SQUARE;
                        }
                        if best_move.is_some_and(|engine_move| {
                            engine_move.from == square || engine_move.to == square
                        }) {
                            fill = BEST_MOVE_SQUARE;
                        }
                        if legal_targets
                            .iter()
                            .any(|chess_move| chess_move.to == square)
                        {
                            fill = TARGET_SQUARE;
                        }
                        if self.selected_square == Some(square) {
                            fill = SELECTED_SQUARE;
                        }

                        let label = RichText::new(piece_glyph(piece))
                            .size(36.0)
                            .color(piece_text_color(piece));
                        let response = ui
                            .add(
                                egui::Button::new(label)
                                    .min_size(Vec2::splat(64.0))
                                    .fill(fill)
                                    .stroke(Stroke::new(1.0, Color32::from_gray(45))),
                            )
                            .on_hover_text(square.name());
                        if response.clicked() {
                            clicked_square = Some(square);
                        }
                    }
                    ui.end_row();
                }
            });

        if let Some(square) = clicked_square {
            self.handle_square_click(square);
        }
    }

    fn draw_move_list(&mut self, ui: &mut egui::Ui) {
        ui.vertical(|ui| {
            ui.heading("Moves");
            egui::ScrollArea::vertical()
                .max_height(292.0)
                .show(ui, |ui| {
                    for (index, uci) in self.move_history.iter().enumerate() {
                        ui.label(format!("{}  {}", index + 1, uci));
                    }
                });

            ui.separator();
            ui.heading("Legal");
            egui::ScrollArea::vertical()
                .max_height(292.0)
                .show(ui, |ui| {
                    let legal = legal_moves(&self.position);
                    for chunk in legal.chunks(4) {
                        ui.horizontal(|ui| {
                            for chess_move in chunk {
                                if ui.small_button(chess_move.uci()).clicked() {
                                    self.apply_move(*chess_move);
                                }
                            }
                        });
                    }
                });
        });
    }

    fn draw_advisor_panel(&mut self, ui: &mut egui::Ui) {
        ui.heading("Position");
        ui.text_edit_multiline(&mut self.fen_input);
        ui.horizontal(|ui| {
            if ui.button("Load FEN").clicked() {
                self.load_fen();
            }
            if ui.button("Current FEN").clicked() {
                self.fen_input = self.position.to_fen();
            }
        });

        ui.horizontal(|ui| {
            ui.text_edit_singleline(&mut self.uci_input);
            if ui.button("Apply UCI").clicked() {
                self.apply_uci_input();
            }
        });

        ui.separator();
        ui.heading("Search");
        optional_u8(ui, "Depth", &mut self.settings.depth, 3, 1..=64);
        optional_u16(ui, "ELO", &mut self.settings.elo, 1_600, 400..=2_800);
        optional_u64(
            ui,
            "Nodes",
            &mut self.settings.nodes,
            25_000,
            1..=50_000_000,
        );
        optional_u64(
            ui,
            "Time ms",
            &mut self.settings.time_ms,
            1_000,
            1..=600_000,
        );
        optional_u64(
            ui,
            "Soft ms",
            &mut self.settings.soft_time_ms,
            700,
            1..=600_000,
        );
        optional_u64(
            ui,
            "Hard ms",
            &mut self.settings.hard_time_ms,
            1_500,
            1..=600_000,
        );
        optional_u64(
            ui,
            "Remaining ms",
            &mut self.settings.remaining_time_ms,
            300_000,
            1..=7_200_000,
        );
        optional_u64(
            ui,
            "Increment ms",
            &mut self.settings.increment_ms,
            2_000,
            0..=120_000,
        );
        optional_u16(
            ui,
            "Moves to go",
            &mut self.settings.moves_to_go,
            30,
            1..=120,
        );
        optional_usize(ui, "Threads", &mut self.settings.threads, 1, 1..=32);
        optional_u64(
            ui,
            "RNG seed",
            &mut self.settings.rng_seed,
            42,
            0..=u64::MAX,
        );

        ui.horizontal(|ui| {
            ui.label("Promotion");
            ui.selectable_value(&mut self.promotion, PieceKind::Queen, "Queen");
            ui.selectable_value(&mut self.promotion, PieceKind::Rook, "Rook");
            ui.selectable_value(&mut self.promotion, PieceKind::Bishop, "Bishop");
            ui.selectable_value(&mut self.promotion, PieceKind::Knight, "Knight");
        });

        ui.horizontal(|ui| {
            ui.label("Orientation");
            ui.selectable_value(&mut self.orientation, BoardOrientation::White, "White");
            ui.selectable_value(&mut self.orientation, BoardOrientation::Black, "Black");
        });

        ui.separator();
        ui.horizontal(|ui| {
            if ui.button("Analyze").clicked() {
                self.analyze_current_position();
            }
            if ui.button("Play Best").clicked() {
                self.play_best_move();
            }
            ui.add(egui::DragValue::new(&mut self.perft_depth).range(1..=6));
            if ui.button("Perft").clicked() {
                self.perft_report =
                    Some(self.advisor.perft_report(&self.position, self.perft_depth));
            }
        });

        if let Some(report) = &self.perft_report {
            ui.label(format!(
                "Perft depth {}: {} nodes in {} ms",
                report.depth, report.nodes, report.elapsed_ms
            ));
        }

        ui.separator();
        self.draw_advice(ui);
    }

    fn draw_advice(&self, ui: &mut egui::Ui) {
        ui.heading("Advice");
        let Some(report) = &self.advice else {
            ui.label("No analysis yet");
            return;
        };

        ui.label(format!("Static eval: {}", format_cp(report.static_eval_cp)));
        ui.label(format!(
            "Search score: {}",
            format_cp(report.search.score_cp)
        ));
        ui.label(format!(
            "Best move: {}",
            report.search.best_move.as_deref().unwrap_or("none")
        ));
        if !report.search.pv.is_empty() {
            ui.label(format!("PV: {}", report.search.pv.join(" ")));
        }
        ui.label(format!("Depth: {}", report.search.depth));
        ui.label(format!("Nodes: {}", report.search.nodes));
        ui.label(format!("NPS: {}", report.search.nps));
        ui.label(format!("Stop: {:?}", report.search.stop_reason));
        ui.label(format!(
            "Workers: {}/{}",
            report.search.completed_workers, report.search.workers
        ));
        ui.label(format!(
            "PVS: {}  Cutoffs: {}  SEE prunes: {}",
            report.search.pvs_researches, report.search.beta_cutoffs, report.search.see_prunes
        ));
        ui.label(format!(
            "Killer hits: {}  History hits: {}",
            report.search.killer_hits, report.search.history_hits
        ));
        if let Some(strength) = &report.search.strength {
            ui.label(format!(
                "ELO {} effective {}, rank {:?}, loss {:?} cp",
                strength.requested_elo,
                strength.effective_elo,
                strength.selected_move_rank,
                strength.estimated_loss_cp
            ));
        }
    }

    fn handle_square_click(&mut self, square: Square) {
        if let Some(from) = self.selected_square {
            if from == square {
                self.selected_square = None;
                return;
            }

            let candidates = legal_moves(&self.position)
                .into_iter()
                .filter(|chess_move| chess_move.from == from && chess_move.to == square)
                .collect::<Vec<_>>();
            if let Some(chess_move) = self.choose_move(candidates) {
                self.apply_move(chess_move);
                return;
            }
        }

        self.selected_square = self.position.piece_at(square).and_then(|piece| {
            if piece.color == self.position.side_to_move {
                Some(square)
            } else {
                None
            }
        });
    }

    fn choose_move(&self, candidates: Vec<Move>) -> Option<Move> {
        candidates
            .iter()
            .copied()
            .find(|chess_move| chess_move.promotion == Some(self.promotion))
            .or_else(|| {
                candidates
                    .iter()
                    .copied()
                    .find(|chess_move| chess_move.promotion == Some(PieceKind::Queen))
            })
            .or_else(|| candidates.first().copied())
    }

    fn selected_moves(&self) -> Vec<Move> {
        let Some(selected_square) = self.selected_square else {
            return Vec::new();
        };
        legal_moves(&self.position)
            .into_iter()
            .filter(|chess_move| chess_move.from == selected_square)
            .collect()
    }

    fn apply_move(&mut self, chess_move: Move) {
        let uci = chess_move.uci();
        match self.position.after_move_unchecked(chess_move) {
            Ok(next) => {
                self.position = next;
                self.fen_input = self.position.to_fen();
                self.uci_input.clear();
                self.move_history.push(uci);
                self.last_move = Some(chess_move);
                self.selected_square = None;
                self.advice = None;
                self.perft_report = None;
                self.message = None;
            }
            Err(error) => self.message = Some(error.to_string()),
        }
    }

    fn apply_uci_input(&mut self) {
        match Move::from_uci(&self.uci_input) {
            Ok(requested) => {
                let legal = legal_moves(&self.position)
                    .into_iter()
                    .find(|candidate| candidate.same_uci_intent(requested));
                if let Some(chess_move) = legal {
                    self.apply_move(chess_move);
                } else {
                    self.message = Some(format!("move '{}' is not legal", self.uci_input));
                }
            }
            Err(error) => self.message = Some(error.to_string()),
        }
    }

    fn load_fen(&mut self) {
        match self.advisor.load_fen(&self.fen_input) {
            Ok(position) => {
                self.position = position;
                self.fen_input = self.position.to_fen();
                self.selected_square = None;
                self.last_move = None;
                self.advice = None;
                self.perft_report = None;
                self.move_history.clear();
                self.message = None;
            }
            Err(error) => self.message = Some(error.to_string()),
        }
    }

    fn analyze_current_position(&mut self) {
        self.advice = Some(self.advisor.analyze(&self.position, &self.settings));
        self.message = None;
    }

    fn play_best_move(&mut self) {
        if self.advice.is_none() {
            self.analyze_current_position();
        }
        let best_move = self
            .advice
            .as_ref()
            .and_then(|report| report.search.best_move.clone());
        match best_move {
            Some(uci) => match Move::from_uci(&uci) {
                Ok(requested) => {
                    let legal = legal_moves(&self.position)
                        .into_iter()
                        .find(|candidate| candidate.same_uci_intent(requested));
                    if let Some(chess_move) = legal {
                        self.apply_move(chess_move);
                    } else {
                        self.message = Some(format!("engine move '{uci}' is not legal"));
                    }
                }
                Err(error) => self.message = Some(error.to_string()),
            },
            None => self.message = Some("no best move available".to_owned()),
        }
    }
}

#[must_use]
pub fn square_for_display_cell(row: usize, column: usize, orientation: BoardOrientation) -> Square {
    let rank = match orientation {
        BoardOrientation::White => 7 - row as u8,
        BoardOrientation::Black => row as u8,
    };
    let file = match orientation {
        BoardOrientation::White => column as u8,
        BoardOrientation::Black => 7 - column as u8,
    };
    Square::from_coords(file, rank).expect("display cell is on the board")
}

fn square_color(square: Square) -> Color32 {
    if (square.file() + square.rank()).is_multiple_of(2) {
        DARK_SQUARE
    } else {
        LIGHT_SQUARE
    }
}

fn piece_glyph(piece: Option<Piece>) -> &'static str {
    match piece {
        Some(Piece {
            color: Color::White,
            kind: PieceKind::Pawn,
        }) => "♙",
        Some(Piece {
            color: Color::White,
            kind: PieceKind::Knight,
        }) => "♘",
        Some(Piece {
            color: Color::White,
            kind: PieceKind::Bishop,
        }) => "♗",
        Some(Piece {
            color: Color::White,
            kind: PieceKind::Rook,
        }) => "♖",
        Some(Piece {
            color: Color::White,
            kind: PieceKind::Queen,
        }) => "♕",
        Some(Piece {
            color: Color::White,
            kind: PieceKind::King,
        }) => "♔",
        Some(Piece {
            color: Color::Black,
            kind: PieceKind::Pawn,
        }) => "♟",
        Some(Piece {
            color: Color::Black,
            kind: PieceKind::Knight,
        }) => "♞",
        Some(Piece {
            color: Color::Black,
            kind: PieceKind::Bishop,
        }) => "♝",
        Some(Piece {
            color: Color::Black,
            kind: PieceKind::Rook,
        }) => "♜",
        Some(Piece {
            color: Color::Black,
            kind: PieceKind::Queen,
        }) => "♛",
        Some(Piece {
            color: Color::Black,
            kind: PieceKind::King,
        }) => "♚",
        None => " ",
    }
}

fn piece_text_color(piece: Option<Piece>) -> Color32 {
    match piece.map(|piece| piece.color) {
        Some(Color::White) => Color32::from_rgb(246, 246, 239),
        Some(Color::Black) => Color32::from_rgb(27, 29, 31),
        None => Color32::TRANSPARENT,
    }
}

fn format_cp(score_cp: i32) -> String {
    if score_cp == 0 {
        return "0.00".to_owned();
    }
    format!("{:.2}", f64::from(score_cp) / 100.0)
}

fn optional_u8(
    ui: &mut egui::Ui,
    label: &str,
    value: &mut Option<u8>,
    default: u8,
    range: RangeInclusive<u8>,
) {
    let mut enabled = value.is_some();
    ui.horizontal(|ui| {
        if ui.checkbox(&mut enabled, label).changed() {
            *value = enabled.then_some(default);
        }
        if let Some(current) = value.as_mut() {
            ui.add(egui::DragValue::new(current).range(range));
        }
    });
}

fn optional_u16(
    ui: &mut egui::Ui,
    label: &str,
    value: &mut Option<u16>,
    default: u16,
    range: RangeInclusive<u16>,
) {
    let mut enabled = value.is_some();
    ui.horizontal(|ui| {
        if ui.checkbox(&mut enabled, label).changed() {
            *value = enabled.then_some(default);
        }
        if let Some(current) = value.as_mut() {
            ui.add(egui::DragValue::new(current).range(range));
        }
    });
}

fn optional_u64(
    ui: &mut egui::Ui,
    label: &str,
    value: &mut Option<u64>,
    default: u64,
    range: RangeInclusive<u64>,
) {
    let mut enabled = value.is_some();
    ui.horizontal(|ui| {
        if ui.checkbox(&mut enabled, label).changed() {
            *value = enabled.then_some(default);
        }
        if let Some(current) = value.as_mut() {
            ui.add(egui::DragValue::new(current).range(range));
        }
    });
}

fn optional_usize(
    ui: &mut egui::Ui,
    label: &str,
    value: &mut Option<usize>,
    default: usize,
    range: RangeInclusive<usize>,
) {
    let mut enabled = value.is_some();
    ui.horizontal(|ui| {
        if ui.checkbox(&mut enabled, label).changed() {
            *value = enabled.then_some(default);
        }
        if let Some(current) = value.as_mut() {
            ui.add(egui::DragValue::new(current).range(range));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn display_mapping_matches_board_orientation() {
        assert_eq!(
            square_for_display_cell(0, 0, BoardOrientation::White).name(),
            "a8"
        );
        assert_eq!(
            square_for_display_cell(7, 7, BoardOrientation::White).name(),
            "h1"
        );
        assert_eq!(
            square_for_display_cell(0, 0, BoardOrientation::Black).name(),
            "h1"
        );
        assert_eq!(
            square_for_display_cell(7, 7, BoardOrientation::Black).name(),
            "a8"
        );
    }

    #[test]
    fn default_app_starts_from_startpos() {
        let app = StChessApp::default();

        assert_eq!(legal_moves(&app.position).len(), 20);
        assert_eq!(app.settings.depth, Some(3));
        assert_eq!(app.settings.threads, Some(1));
    }
}
