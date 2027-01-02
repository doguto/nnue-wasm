// Scores and sorts the quiet moves of MovePicker. Gives the same order as YaneuraOu's own code.
// Include it after history.h, movegen.h, position.h and evaluate.h.
#pragma once

#include <algorithm>
#include <cstdint>
#include <limits>

#include <wasm_simd128.h>

namespace nnue_wasm::yaneuraou {

using namespace YaneuraOu;

constexpr int kSquares = int(SQ_NB);

struct QuietHistories {
    const int16_t* main;             // [move]
    const int16_t* pawn;             // [piece][square]
    const int16_t* continuation[5];  // [piece][square]
    const int16_t* low_ply;          // [move], or null
    int ply;

    // The entries of every destination of a piece are next to each other.
    struct Rows {
        const int16_t *main, *pawn, *continuation[5];
    };
    Rows rows(Move move, Piece piece) const {
        const int offset = int(piece) * kSquares;
        return {main + (move.raw() & ~0x7f),
                pawn + offset,
                {continuation[0] + offset, continuation[1] + offset, continuation[2] + offset,
                 continuation[3] + offset, continuation[4] + offset}};
    }
};

inline int quiet_history(const QuietHistories::Rows& r, int to) {
    return 2 * (r.main[to] + r.pawn[to]) + r.continuation[0][to] + r.continuation[1][to] + r.continuation[2][to]
         + r.continuation[3][to] + r.continuation[4][to];
}

// quiet_history() of every square.
inline void quiet_history_row(const QuietHistories::Rows& r, int32_t* row) {
    const v128_t weights = wasm_i16x8_const(2, 1, 2, 1, 2, 1, 2, 1), ones = wasm_i16x8_const_splat(1);
    for (int i = 0;; i += 8) {
        const int sq = std::min(i, kSquares - 8);
        const auto load = [&](const int16_t* p) { return wasm_v128_load(p + sq); };
        const v128_t a = load(r.main), b = load(r.pawn), c = load(r.continuation[0]), d = load(r.continuation[1]),
                     e = load(r.continuation[2]), f = load(r.continuation[3]), g = load(r.continuation[4]);
        const auto sum = [&](v128_t ac, v128_t bd, v128_t ef, v128_t g) {
            return wasm_i32x4_add(wasm_i32x4_add(wasm_i32x4_dot_i16x8(ac, weights), wasm_i32x4_dot_i16x8(bd, weights)),
                                  wasm_i32x4_add(wasm_i32x4_dot_i16x8(ef, ones), g));
        };
        const auto low = [](v128_t x, v128_t y) { return wasm_i16x8_shuffle(x, y, 0, 8, 1, 9, 2, 10, 3, 11); };
        const auto high = [](v128_t x, v128_t y) { return wasm_i16x8_shuffle(x, y, 4, 12, 5, 13, 6, 14, 7, 15); };
        wasm_v128_store(row + sq, sum(low(a, c), low(b, d), low(e, f), wasm_i32x4_extend_low_i16x8(g)));
        wasm_v128_store(row + sq + 4, sum(high(a, c), high(b, d), high(e, f), wasm_i32x4_extend_high_i16x8(g)));
        if (sq == kSquares - 8) break;
    }
}

constexpr int kCheckBonus = 16384;

// threats: the squares attacked by a piece of less value, for every piece type.
inline ExtMove* score_quiets(const Position& pos, const Move* begin, const Move* end, ExtMove* out,
                             const QuietHistories& histories, const Bitboard* threats) {
    const auto penalty = [](PieceType pt) { return Eval::PieceValue[pt] * 20; };
    const auto store = [&](Move move, int value) {
        if (histories.low_ply) value += 8 * histories.low_ply[move.raw()] / (1 + histories.ply);
        *out = move;
        out->value = value;
        ++out;
    };

    int32_t drops[PIECE_TYPE_NB][kSquares];
    uint32_t scored = 0;  // the piece types in `drops`

    for (const Move* m = begin; m != end;) {
        if (m->is_drop()) {
            const PieceType pt = m->move_dropped_piece();
            int32_t* row = drops[pt];
            if (!(scored >> pt & 1)) {
                scored |= 1u << pt;
                const Move base(m->to_u32() & ~0x7fu);
                quiet_history_row(histories.rows(*m, m->moved_after_piece()), row);
                Bitboard attacked = threats[pt] & ~pos.pieces();
                attacked.foreach([&](Square to) { row[to] -= penalty(pt); });
                Bitboard checks = pos.check_squares(pt) & ~pos.pieces();
                checks.foreach([&](Square to) {
                    if (pos.see_ge(Move(base.to_u32() + to), -75)) row[to] += kCheckBonus;
                });
            }
            store(*m, row[m->to_sq()]);
            ++m;
            continue;
        }

        // The moves of a piece come one after another.
        const uint32_t key = m->to_u32() >> 7;
        const Square from = m->from_sq();
        const Piece piece = m->moved_after_piece();
        const PieceType pt = type_of(piece);
        const auto rows = histories.rows(*m, piece);
        const int escape = threats[type_of(pos.piece_on(from))] & from ? penalty(pt) : 0;
        const Bitboard attacked = threats[pt], checks = pos.check_squares(pt);
        do {
            const Square to = m->to_sq();
            int value = quiet_history(rows, to) + escape;
            if (attacked & to) value -= penalty(pt);
            if ((checks & to) && pos.see_ge(*m, -75)) value += kCheckBonus;
            store(*m, value);
        } while (++m != end && m->to_u32() >> 7 == key);
    }
    return out;
}

// Sorts vectors of 32-bit keys in descending order.
inline void sort_keys(v128_t* keys, int vectors) {
    const auto order = [](v128_t& a, v128_t& b) {
        const v128_t x = a, y = b;
        a = wasm_i32x4_max(x, y);
        b = wasm_i32x4_min(x, y);
    };
    const auto reverse = [](v128_t x) { return wasm_i32x4_shuffle(x, x, 3, 2, 1, 0); };
    // The lower 64 bits of both, and the upper ones.
    const auto merge_lanes = [&](v128_t& a, v128_t& b) {
        v128_t x = wasm_i64x2_shuffle(a, b, 0, 2), y = wasm_i64x2_shuffle(a, b, 1, 3);
        order(x, y);
        v128_t even = wasm_i32x4_shuffle(x, y, 0, 4, 2, 6), odd = wasm_i32x4_shuffle(x, y, 1, 5, 3, 7);
        order(even, odd);
        x = wasm_i32x4_shuffle(even, odd, 0, 4, 1, 5);
        y = wasm_i32x4_shuffle(even, odd, 2, 6, 3, 7);
        a = x, b = y;
    };

    for (int i = 0; i < vectors; i += 4) {
        v128_t* k = keys + i;
        order(k[0], k[1]), order(k[2], k[3]);
        order(k[0], k[2]), order(k[1], k[3]);
        order(k[1], k[2]);
        const v128_t a = wasm_i32x4_shuffle(k[0], k[1], 0, 4, 1, 5), b = wasm_i32x4_shuffle(k[2], k[3], 0, 4, 1, 5);
        const v128_t c = wasm_i32x4_shuffle(k[0], k[1], 2, 6, 3, 7), d = wasm_i32x4_shuffle(k[2], k[3], 2, 6, 3, 7);
        k[0] = wasm_i64x2_shuffle(a, b, 0, 2), k[1] = wasm_i64x2_shuffle(a, b, 1, 3);
        k[2] = wasm_i64x2_shuffle(c, d, 0, 2), k[3] = wasm_i64x2_shuffle(c, d, 1, 3);
    }
    for (int half = 1; half < vectors; half *= 2) {
        for (int i = 0; i < vectors; i += 2 * half)
            for (int j = 0; j < half; ++j) {
                v128_t &a = keys[i + j], &b = keys[i + 2 * half - 1 - j];
                const v128_t x = a, y = reverse(b);
                a = wasm_i32x4_max(x, y);
                b = reverse(wasm_i32x4_min(x, y));
            }
        for (int stride = half / 2; stride; stride /= 2)
            for (int i = 0; i < vectors; i += 2 * stride)
                for (int j = i; j < i + stride; ++j) order(keys[j], keys[j + stride]);
        for (int i = 0; i < vectors; i += 2) merge_lanes(keys[i], keys[i + 1]);
    }
}

// Same as partial_insertion_sort() of YaneuraOu, for the scores of quiet moves.
// Returns false when there are too many moves.
inline bool sort_quiets(ExtMove* begin, ExtMove* end, int limit) {
    // A key is the score and, so that equal moves keep their order, the reversed index.
    constexpr int kMax = 512;
    if (end - begin > kMax) return false;

    alignas(16) int32_t keys[kMax];
    ExtMove passed[kMax];
    int count = 0;
    // Leaves the moves under the limit in the same places as the insertion sort.
    for (ExtMove* m = begin; m != end; ++m) {
        if (m->value < limit) continue;
        ASSERT_LV3(std::abs(m->value) < std::numeric_limits<int32_t>::max() / kMax);
        passed[count] = *m;
        keys[count] = m->value * kMax + (kMax - 1 - count);
        *m = begin[count++];
    }
    int width = 16;
    while (width < count) width *= 2;
    std::fill(keys + count, keys + width, std::numeric_limits<int32_t>::min());
    sort_keys(reinterpret_cast<v128_t*>(keys), width / 4);
    for (int i = 0; i < count; ++i) begin[i] = passed[kMax - 1 - (keys[i] & (kMax - 1))];
    return true;
}

}  // namespace nnue_wasm::yaneuraou
