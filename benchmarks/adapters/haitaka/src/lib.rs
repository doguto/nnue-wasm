// Exports the evaluation of haitaka-variants to run.js.
#![allow(dead_code, unexpected_cfgs)]
use haitaka::{Board, Move, nnue_kernels};

#[path = "../upstream/haitaka_wasm/src/sfnn.rs"]
mod sfnn;
#[path = "../upstream/haitaka_wasm/src/sfnn_kernels.rs"]
mod sfnn_kernels;

struct Game {
    boards: Vec<Board>,
    moves: Vec<Move>,
}

struct Bench {
    model: sfnn::SfnnModel,
    games: Vec<Game>,
    state: Option<sfnn::SfnnPositionState>,
}

impl Bench {
    fn new(nn: &[u8], progress: &[u8], games: &str) -> Self {
        let arch = if nn.len() < 5_000_000 { sfnn::MICRO_ARCH } else { sfnn::MINI_ARCH };
        let games = games
            .lines()
            .map(|line| {
                let moves: Vec<Move> = line.split_whitespace().map(|m| m.parse().unwrap()).collect();
                let mut boards = vec![Board::startpos()];
                for &mv in &moves {
                    let mut board = boards.last().unwrap().clone();
                    board.play(mv);
                    boards.push(board);
                }
                Game { boards, moves }
            })
            .collect();
        Self { model: sfnn::SfnnModel::from_bytes(nn, progress, arch).unwrap(), games, state: None }
    }

    fn lengths(&self) -> Vec<i32> {
        self.games.iter().map(|g| g.moves.len() as i32).collect()
    }

    fn reset(&mut self, game: usize) {
        self.state = Some(self.model.build_position_state_full(&self.games[game].boards[0]));
    }

    fn run(&mut self, game: usize, scores: &mut [i32]) {
        let game = &self.games[game];
        let mut state = self.state.take().unwrap();
        for (i, &mv) in game.moves.iter().enumerate() {
            let child = &game.boards[i + 1];
            state = self.model.apply_move(&game.boards[i], child, &state, mv);
            scores[i] = self.model.evaluate_from_state(child, &state).eval_cp;
        }
    }
}

include!("../../exports.rs");
