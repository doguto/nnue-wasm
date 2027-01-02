// Random walks over a toy game: every lazy evaluation must match a refresh of the same position.
#include "nnue_wasm/accumulator_stack.h"

#include <algorithm>
#include <cstdio>
#include <cstdlib>
#include <random>
#include <vector>

struct Net {
    static constexpr int kWidth = 16;
    struct Weights { int16_t w[64][kWidth]; };
    static inline int updates = 0, refreshes = 0;

    static void update(const Weights& w, const int16_t* src, int16_t* dst, const uint32_t* removed, int nr, const uint32_t* added, int na) {
        ++updates;
        for (int i = 0; i < kWidth; ++i) {
            dst[i] = src[i];
            for (int k = 0; k < nr; ++k) dst[i] = int16_t(dst[i] - w.w[removed[k]][i]);
            for (int k = 0; k < na; ++k) dst[i] = int16_t(dst[i] + w.w[added[k]][i]);
        }
    }
    static void refresh(const Weights& w, int16_t* dst, const uint32_t* active, int size) {
        ++refreshes;
        std::fill(dst, dst + kWidth, int16_t(0));
        for (int k = 0; k < size; ++k)
            for (int i = 0; i < kWidth; ++i) dst[i] = int16_t(dst[i] + w.w[active[k]][i]);
    }
    static int32_t propagate(const Weights&, const int16_t* own, const int16_t* other, int) {
        int32_t sum = 0;
        for (int i = 0; i < kWidth; ++i) sum += (i + 1) * own[i] - 3 * other[i];
        return sum;
    }
};

struct Board { int piece[4]; int king[2]; };

struct ToyFeatures {
    using Position = Board;
    struct Change { int from = -1, to = -1; bool reset[2] = {false, false}; };
    static constexpr int kMaxActive = 4, kMaxChanged = 1;
    static int index(int square, int king) { return (square + 32 * king) % 64; }
    static bool needs_refresh(const Change& c, int perspective) { return c.reset[perspective]; }
    template<typename List> static void active(const Position& b, int perspective, List& out) {
        for (int s : b.piece) out.push(index(s, b.king[perspective]));
    }
    template<typename List> static void changed(const Board& b, const Change& c, int perspective, List& removed, List& added) {
        if (c.from < 0) return;
        removed.push(index(c.from, b.king[perspective]));
        added.push(index(c.to, b.king[perspective]));
    }
};

struct BucketedFeatures : ToyFeatures {
    static constexpr int kBuckets = 2;
    static int bucket(const Board& b, int perspective) { return b.king[perspective]; }

    struct Snapshot {
        Board board;
        void take(const Board& b, int) { board = b; }
        template<typename List> void difference(const Board& b, int perspective, List& removed, List& added) {
            for (int i = 0; i < 4; ++i)
                if (board.piece[i] != b.piece[i]) {
                    removed.push(index(board.piece[i], b.king[perspective]));
                    added.push(index(b.piece[i], b.king[perspective]));
                }
            board = b;
        }
    };
};

template<typename Features>
void test() {
    std::mt19937 rng(7);
    Net::Weights w;
    for (auto& row : w.w)
        for (auto& v : row) v = int16_t(int(rng() % 201) - 100);
    nnue_wasm::AccumulatorStack<Net, Features, 32> stack, fresh;
    std::vector<Board> boards{{{1, 5, 9, 13}, {0, 0}}};
    for (int step = 0; step < 200000; ++step) {
        const unsigned action = rng() % 5;
        if (action < 2 && boards.size() <= 32) {
            Board b = boards.back();
            auto& change = stack.push();
            if (const unsigned kind = rng() % 8; kind == 0) {
                const int side = int(rng() % 2);
                b.king[side] ^= 1;
                change.reset[side] = true;
            } else if (kind != 1) {
                int& piece = b.piece[rng() % 4];
                change.from = piece;
                piece = change.to = int(rng() % 32);
            }
            boards.push_back(b);
        } else if (action == 2 && boards.size() > 1) {
            stack.pop();
            boards.pop_back();
        } else if (action > 2) {
            const int side = int(rng() % 2);
            const int32_t lazy = stack.evaluate(w, boards.back(), side, 0);
            fresh.reset();
            if (lazy != fresh.evaluate(w, boards.back(), side, 0)) {
                std::printf("FAILED at step %d\n", step);
                std::exit(1);
            }
        }
    }
    std::printf("ok  %d updates\n", Net::updates);
}

int main() {
    test<ToyFeatures>();
    test<BucketedFeatures>();
}
