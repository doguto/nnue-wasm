// Replaces source/main.cpp of YaneuraOu. Exports the evaluation to run.js, next to the usual USI interface.
#include <emscripten/emscripten.h>

#include <fstream>
#include <iterator>
#include <memory>
#include <sstream>
#include <string>
#include <vector>

#include "attacks.h"
#include "bitboard.h"
#include "engine.h"
#include "evaluate.h"
#include "nnue/network.h"
#include "nnue/nnue_accumulator.h"
#include "position.h"
#include "usi.h"

using namespace YaneuraOu;

namespace {

struct Game {
    std::vector<std::unique_ptr<Position>> positions;
    std::vector<Eval::DirtyPiece> changes;
    std::vector<int> scores;
};

IEngine* engine_instance;
std::vector<Game> games;
std::unique_ptr<Eval::NNUE::AccumulatorStack> stack;
Eval::NNUE::AccumulatorCaches caches;

}  // namespace

extern "C" {

EMSCRIPTEN_KEEPALIVE int bench_load() {
    stack = std::make_unique<Eval::NNUE::AccumulatorStack>();
    caches.clear(*engine_instance->get_network());
    std::ifstream in("/eval/games.txt");
    for (std::string line; std::getline(in, line);) {
        std::istringstream words(line);
        const std::vector<std::string> moves(std::istream_iterator<std::string>(words), {});
        Game& game = games.emplace_back();
        game.scores.resize(moves.size());
        for (size_t ply = 0; ply <= moves.size(); ++ply) {
            auto& position = game.positions.emplace_back(std::make_unique<Position>());
            position->set_hirate();
            Eval::NNUE::Dirties last;
            for (size_t i = 0; i < ply; ++i) {
                const Move move = USIEngine::to_move(*position, moves[i]);
                if (!position->pseudo_legal(move, true) || !position->legal(move)) return 0;
                last = {};
                position->do_move(move, position->gives_check(move), last);
            }
            game.changes.push_back(last.dirtyPiece);
        }
    }
    return int(games.size());
}

EMSCRIPTEN_KEEPALIVE int bench_length(int game) { return int(games[game].scores.size()); }
EMSCRIPTEN_KEEPALIVE int bench_score(int game, int ply) { return games[game].scores[ply]; }

EMSCRIPTEN_KEEPALIVE void bench_reset(int game) {
    stack->reset();
    Eval::evaluate(*engine_instance->get_network(), *games[game].positions[0], *stack, caches);
}

EMSCRIPTEN_KEEPALIVE void bench_run(int index) {
    const auto& network = *engine_instance->get_network();
    Game& game = games[index];
    for (size_t i = 0; i < game.scores.size(); ++i) {
        stack->push(*game.positions[i]).dirtyPiece = game.changes[i + 1];
        game.scores[i] = Eval::evaluate(network, *game.positions[i + 1], *stack, caches);
    }
}
}

int main(int argc, char* argv[]) {
    CommandLine::g.set_arg(argc, argv);
    Bitboards::init();
    Attacks::init();
    Position::init();
    auto engine = make_engine();
    engine_instance = engine.get();
    auto usi = std::make_unique<USIEngine>(*engine);
    usi->enqueue_startup_commands(CommandLine::g);
    wasm_keep_alive(std::move(engine), std::move(usi));
}
