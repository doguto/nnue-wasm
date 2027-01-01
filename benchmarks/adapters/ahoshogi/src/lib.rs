// Exports the evaluation of ahoshogi to run.js.
#![allow(dead_code, unexpected_cfgs)]
use rsshogi::board::{self, Position};
use rsshogi::types::Move32;

// build.sh links this directory to the checkout.
#[path = "../upstream/engine/mini/ka2.rs"]
mod ka2;

struct Game {
    positions: Vec<Position>,
    moves: Vec<Move32>,
}

struct Bench {
    network: ka2::AOnlyNetwork,
    games: Vec<Game>,
    stack: ka2::AccumulatorStack,
}

impl Bench {
    fn new(nn: &[u8], progress: &[u8], games: &str) -> Self {
        let games = games
            .lines()
            .map(|line| {
                let mut positions = vec![board::hirate_position()];
                let mut moves = Vec::new();
                for text in line.split_whitespace() {
                    let mut position = positions.last().unwrap().clone();
                    let mv = board::move_from_usi_expect(&position, text);
                    position.try_apply_move32(mv).unwrap();
                    positions.push(position);
                    moves.push(mv);
                }
                Game { positions, moves }
            })
            .collect();
        let network = ka2::AOnlyNetwork::load_bytes(&[nn, progress].concat()).unwrap();
        Self { network, games, stack: ka2::AccumulatorStack::default() }
    }

    fn lengths(&self) -> Vec<i32> {
        self.games.iter().map(|g| g.moves.len() as i32).collect()
    }

    fn reset(&mut self, game: usize) {
        self.stack.reset(&self.network, &self.games[game].positions[0]);
    }

    fn run(&mut self, game: usize, scores: &mut [i32]) {
        let game = &self.games[game];
        for (i, &mv) in game.moves.iter().enumerate() {
            let position = &game.positions[i + 1];
            self.stack.push(position, mv);
            scores[i] = self.stack.evaluate(&self.network, position);
        }
    }
}

include!("../../exports.rs");
