#pragma once

#include <atomic>
#include <istream>
#include <memory>
#include <string>
#include <type_traits>
#include <vector>

#include "nnue_wasm/accumulator_stack.h"
#include "nnue_wasm/raw_network.h"
#include "nnue_wasm_net.h"

namespace YaneuraOu::Eval::NNUE::Wasm {

using Net = nnue_wasm_net::Net;

struct InputFeatures {
    using King = Features::K;
    using Pieces = Features::A2;
    static_assert(std::is_same_v<RawFeatures, Features::FeatureSet<King, Pieces>>);
    static_assert(RawFeatures::kDimensions == Net::kFeatures && kTransformedFeatureDimensions == Net::kWidth
                  && LayerStacks == Net::kStacks);

    using Position = YaneuraOu::Position;
    using Change = const DirtyPiece*;
    static constexpr int kMaxActive = RawFeatures::kMaxActiveDimensions;
    static constexpr int kMaxChanged = 4;

    static bool needs_refresh(Change, int) { return false; }

    template<typename List>
    static void active(const Position& pos, int perspective, List& out) {
        Features::IndexList kings, pieces;
        King::AppendActiveIndices(pos, Color(perspective), &kings);
        Pieces::AppendActiveIndices(pos, Color(perspective), &pieces);
        append(kings, pieces, out);
    }

    template<typename List>
    static void changed(const Position& pos, Change change, int perspective, List& removed, List& added) {
        if (change->count() == 0) return;
        Features::IndexList kings[2], pieces[2];
        King::AppendChangedIndices(pos, Color(perspective), &kings[0], &kings[1], *change);
        Pieces::AppendChangedIndices(pos, Color(perspective), &pieces[0], &pieces[1], *change);
        append(kings[0], pieces[0], removed);
        append(kings[1], pieces[1], added);
    }

   private:
    template<typename List>
    static void append(const Features::IndexList& kings, const Features::IndexList& pieces, List& out) {
        for (auto index : pieces) out.push(int(index));
        for (auto index : kings) out.push(int(index + Pieces::kDimensions));
    }
};

// Uses the accumulators of the engine as the storage.
template<typename State>
struct StateStorage {
    State* states;
    int16_t* values(int frame, int perspective) { return states[frame].accumulation[perspective][0]; }
};

template<typename State>
using AccumulatorStack = nnue_wasm::AccumulatorStack<Net, InputFeatures, MAX_PLY, StateStorage<State>>;

// Replaced only while no search is running, like the network of the engine.
inline std::unique_ptr<Net::Weights> weights;

// The active features of one evaluated position in 509, for the profile of nnue-wasm-compiler. Empty for the others.
inline std::string sample(const YaneuraOu::Position& pos) {
    static std::atomic<unsigned> count{0};
    const unsigned n = count++;
    if (n % 509 != 0) return "";
    nnue_wasm::FeatureList<InputFeatures::kMaxActive> active;
    InputFeatures::active(pos, n / 509 % 2, active);
    std::string line;
    for (int i = 0; i < active.size; ++i) line += " " + std::to_string(active.values[i]);
    return line;
}

// Leaves the stream at its beginning. Returns an empty string on success, otherwise the reason of the failure.
inline std::string load(std::istream& stream) {
    stream.seekg(0, std::ios::end);
    std::vector<uint8_t> data(size_t(stream.tellg()));
    stream.seekg(0);
    if (!stream.read(reinterpret_cast<char*>(data.data()), std::streamsize(data.size()))) return "read error";
    stream.seekg(0);
    if (!weights) weights = std::make_unique<Net::Weights>();
    return nnue_wasm::load_network<Net>(data.data(), data.size(), *weights);
}

}  // namespace YaneuraOu::Eval::NNUE::Wasm
