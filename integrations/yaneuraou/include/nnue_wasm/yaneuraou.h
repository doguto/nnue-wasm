#pragma once

#include <istream>
#include <memory>
#include <string>
#include <vector>

#include "nnue_wasm/accumulator_stack.h"
#include "nnue_wasm/raw_network.h"
#include "nnue_wasm_net.h"

namespace YaneuraOu::Eval::NNUE::Wasm {

using Net = nnue_wasm_net::Net;

// Concatenates the feature sets of the engine: the indices of each set follow those of the sets after it.
template<typename FeatureSet>
struct Concatenated;

template<>
struct Concatenated<Features::FeatureSet<>> {
    static constexpr int kSize = 0;
    static constexpr bool kDependsOnKing = false;
    static bool needs_refresh(const DirtyPiece&, Color) { return false; }
    template<typename List>
    static void active(const Position&, Color, List&) {}
    template<typename List>
    static void changed(const Position&, Color, List&, List&, const DirtyPiece&) {}
};

template<typename Head, typename... Rest>
struct Concatenated<Features::FeatureSet<Head, Rest...>> {
    using Tail = Concatenated<Features::FeatureSet<Rest...>>;
    static constexpr int kSize = int(Head::Dimensions) + Tail::kSize;

    static constexpr bool kDependsOnKing = Head::kRefreshTrigger != Features::TriggerEvent::kNone || Tail::kDependsOnKing;

    static bool needs_refresh(const DirtyPiece& change, Color perspective) {
        using Features::TriggerEvent;
        constexpr TriggerEvent trigger = Head::kRefreshTrigger;
        if (change.count() == 0) return false;
        // These indices depend on the attacks on every square, which the change does not describe.
        if constexpr (kUseHalfKPE9) return true;
        return trigger == TriggerEvent::kAnyPieceMoved || (trigger == TriggerEvent::kAnyKingMoved && change.king_moved())
            || (trigger == TriggerEvent::kFriendKingMoved && change.pc == make_piece(perspective, KING))
            || (trigger == TriggerEvent::kEnemyKingMoved && change.pc == make_piece(~perspective, KING))
            || Tail::needs_refresh(change, perspective);
    }

    template<typename List>
    static void active(const Position& pos, Color perspective, List& out) {
        Features::IndexList indices;
        Head::append_active_indices(pos, perspective, &indices);
        for (auto index : indices) out.push(int(index) + Tail::kSize);
        Tail::active(pos, perspective, out);
    }

    template<typename List>
    static void changed(const Position& pos, Color perspective, List& removed, List& added, const DirtyPiece& change) {
        Features::IndexList from, to;
        Head::append_changed_indices(pos, perspective, &from, &to, change);
        for (auto index : from) removed.push(int(index) + Tail::kSize);
        for (auto index : to) added.push(int(index) + Tail::kSize);
        Tail::changed(pos, perspective, removed, added, change);
    }
};

struct InputFeatures {
    using Indices = Concatenated<RawFeatures>;
    static_assert(Indices::kSize == Net::kFeatures && kTransformedFeatureDimensions == Net::kWidth
                  && kLayerStacks == Net::kStacks);

    using Position = YaneuraOu::Position;
    using Change = const DirtyPiece*;
    static constexpr int kMaxActive = RawFeatures::MaxActiveDimensions;
    static constexpr int kMaxChanged = 4;

    static bool needs_refresh(Change change, int perspective) { return Indices::needs_refresh(*change, Color(perspective)); }

    // Most features of HalfKPE9 change along with the attacks.
    static constexpr int kBuckets = Indices::kDependsOnKing && !kUseHalfKPE9 ? SQ_NB : 0;
    static int bucket(const Position& pos, int perspective) { return pos.square<KING>(Color(perspective)); }

    template<typename List>
    static void active(const Position& pos, int perspective, List& out) {
        Indices::active(pos, Color(perspective), out);
    }

    template<typename List>
    static void changed(const Position& pos, Change change, int perspective, List& removed, List& added) {
        if (change->count() != 0) Indices::changed(pos, Color(perspective), removed, added, *change);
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
