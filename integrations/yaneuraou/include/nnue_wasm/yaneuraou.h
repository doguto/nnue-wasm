#pragma once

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

// The pieces of a position, compared 16 squares at a time.
template<typename FeatureSet>
struct BoardSnapshot {
    static constexpr bool kAvailable = false;
};

template<typename Feature>
struct IndicesOf {
    using Type = typename Feature::IndexContext;
};

// The indices of HalfKPE9 are those of HalfKP, once for every class of attacks on the square.
struct HalfKPIndices {
    Color perspective;
    int king;
    HalfKPIndices(Square square, Color c) : perspective(c), king(int(fe_end) * int(square)) {}
    int board(Piece piece, Square square) const {
        return king + int(kpp_board_index[piece].from[perspective]) + int(perspective == BLACK ? square : Inv(square));
    }
    int hand(Color c, PieceType pt, int slot) const { return king + int(kpp_hand_index[c][pt].from[perspective]) + slot; }
};

#if defined(LONG_EFFECT_LIBRARY) && defined(USE_BOARD_EFFECT_PREV)
template<Features::Side Side>
struct IndicesOf<Features::HalfKPE9<Side>> {
    using Type = HalfKPIndices;
};
#endif

template<typename Feature>
struct BoardSnapshot<Features::FeatureSet<Feature>> {
    static constexpr bool kAvailable = true;
    static constexpr bool kKings = Feature::MaxActiveDimensions > PIECE_NUMBER_KING;
    using Indices = typename IndicesOf<Feature>::Type;

    uint8_t board[SQ_NB];
    uint8_t attacks[kUseHalfKPE9 ? SQ_NB : 1];
    Hand hands[COLOR_NB];

    void take(const Position& pos, int perspective) {
        scan(pos, Color(perspective), [](int, unsigned) {});
        for (Color c : {BLACK, WHITE}) hands[c] = pos.hand_of(c);
    }

    template<typename List>
    void difference(const Position& pos, int side, List& removed, List& added) {
        const Color perspective = Color(side);
        const BoardSnapshot old = *this;
        const Square king = pos.square<KING>(perspective);
        const Indices indices(king == SQ_NB ? SQ_ZERO : perspective == BLACK ? king : Inv(king), perspective);
        scan(pos, perspective, [&](int base, unsigned changed) {
            for (; changed; changed &= changed - 1) {
                const int square = base + __builtin_ctz(changed);
                old.push(indices, square, removed);
                push(indices, square, added);
            }
        });
        for (Color c : {BLACK, WHITE}) {
            hands[c] = pos.hand_of(c);
            if (hands[c] == old.hands[c]) continue;
            for (PieceType pt = PAWN; pt < KING; ++pt) {
                const int before = hand_count(old.hands[c], pt), after = hand_count(hands[c], pt);
                for (int i = after; i < before; ++i) removed.push(int(indices.hand(c, pt, i)));
                for (int i = before; i < after; ++i) added.push(int(indices.hand(c, pt, i)));
            }
        }
    }

   private:
    template<typename List>
    void push(const Indices& indices, int square, List& list) const {
        const Piece piece = Piece(board[square]);
        if (piece == NO_PIECE || (!kKings && type_of(piece) == KING)) return;
        int index = int(indices.board(piece, Square(square)));
        if constexpr (kUseHalfKPE9) index += int(SQ_NB) * int(fe_end) * attacks[square];
        list.push(index);
    }

    // Takes the board of the position. visit: the first of 16 squares, and a mask of those that changed.
    template<typename Visit>
    void scan(const Position& pos, Color perspective, Visit visit) {
        static_assert(sizeof(Piece) == 1 && SQ_NB == 81);
        for (int base : {0, 16, 32, 48, 64, 65}) {
            const v128_t now = wasm_v128_load(pos.piece_array().data() + base);
            v128_t changed = wasm_i8x16_ne(now, wasm_v128_load(board + base));
            wasm_v128_store(board + base, now);
#if defined(LONG_EFFECT_LIBRARY) && defined(USE_BOARD_EFFECT_PREV)
            if constexpr (kUseHalfKPE9) {
                const v128_t two = wasm_i8x16_const_splat(2);
                const v128_t own = wasm_u8x16_min(wasm_v128_load(pos.board_effect[perspective].e + base), two);
                const v128_t enemy = wasm_u8x16_min(wasm_v128_load(pos.board_effect[~perspective].e + base), two);
                const v128_t attack = wasm_i8x16_add(wasm_i8x16_add(own, wasm_i8x16_shl(own, 1)), enemy);
                const v128_t moved = wasm_i8x16_ne(attack, wasm_v128_load(attacks + base));
                wasm_v128_store(attacks + base, attack);
                const v128_t occupied = wasm_i8x16_ne(now, wasm_i8x16_const_splat(0));
                changed = wasm_v128_or(changed, wasm_v128_and(moved, occupied));
            }
#endif
            visit(base, wasm_i8x16_bitmask(changed));
        }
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

    using Snapshot = BoardSnapshot<RawFeatures>;
    static constexpr int kBuckets = Indices::kDependsOnKing && Snapshot::kAvailable ? SQ_NB_PLUS1 : 0;  // SQ_NB: no king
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
