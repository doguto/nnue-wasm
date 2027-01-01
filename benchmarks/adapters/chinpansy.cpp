// Exports the evaluation of chinpansy to run.js.
#include <emscripten/emscripten.h>

#include <fstream>
#include <iterator>
#include <optional>
#include <span>
#include <sstream>
#include <string>
#include <vector>

#include "chinpansy/game.hpp"
#include "chinpansy/mini.hpp"
#include "chinpansy/move.hpp"
#include "chinpansy/position.hpp"

namespace {

struct Game {
    std::vector<chinpansy::Position> positions;
    std::vector<chinpansy::Move> moves;
    std::vector<int> scores;
};

std::optional<chinpansy::Mini> model;
std::optional<chinpansy::MiniEvaluator> evaluator;
std::vector<Game> games;

std::vector<char> read(const char* path) {
    std::ifstream in(path, std::ios::binary);
    return {std::istreambuf_iterator<char>(in), {}};
}

}  // namespace

extern "C" {

EMSCRIPTEN_KEEPALIVE int bench_load() {
    const auto nn = read("/eval/nn.bin"), progress = read("/eval/progress.bin");
    auto loaded = chinpansy::Mini::load(std::as_bytes(std::span(nn)), std::as_bytes(std::span(progress)));
    if (!loaded) return 0;
    model = std::move(*loaded);
    std::ifstream in("/eval/games.txt");
    for (std::string line; std::getline(in, line);) {
        std::istringstream words(line);
        chinpansy::Game play;
        Game& game = games.emplace_back();
        game.positions.push_back(play.position());
        for (std::string text; words >> text;) {
            const auto move = play.position().find_move(text);
            if (!move || !play.play(*move)) return 0;
            game.moves.push_back(*move);
            game.positions.push_back(play.position());
        }
        game.scores.resize(game.moves.size());
    }
    return int(games.size());
}

EMSCRIPTEN_KEEPALIVE int bench_length(int game) { return int(games[game].scores.size()); }
EMSCRIPTEN_KEEPALIVE int bench_score(int game, int ply) { return games[game].scores[ply]; }
EMSCRIPTEN_KEEPALIVE void bench_reset(int game) { evaluator.emplace(*model, games[game].positions[0]); }

EMSCRIPTEN_KEEPALIVE void bench_run(int index) {
    Game& game = games[index];
    for (size_t i = 0; i < game.moves.size(); ++i) {
        evaluator->update(game.positions[i], game.moves[i], false);
        game.scores[i] = evaluator->evaluate(game.positions[i + 1]);
    }
}
}
