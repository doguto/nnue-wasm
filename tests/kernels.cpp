// Compares the generated SIMD kernels with the generated scalar kernels, bit by bit.
#include <chrono>
#include <cstdio>
#include <cstdlib>
#include <fstream>
#include <iterator>
#include <random>

#include SCALAR_HEADER
#include SIMD_HEADER

using Scalar = scalar::Net;
using Simd = simd::Net;

static nnue_wasm::RawNetwork random_network(std::mt19937& rng, int range) {
    nnue_wasm::RawNetwork net;
    net.shape = Simd::shape();
    auto uniform = [&](int lo, int hi) { return std::uniform_int_distribution<int>(lo, hi)(rng); };
    net.ft_biases.resize(Simd::kWidth);
    for (auto& b : net.ft_biases) b = int16_t(uniform(-200, 200));
    net.stacks.resize(Simd::kStacks);
    for (auto& stack : net.stacks)
        for (const auto& s : net.shape.affines) {
            nnue_wasm::RawAffine a{s.inputs, s.outputs, {}, {}};
            for (int o = 0; o < s.outputs; ++o) a.biases.push_back(uniform(-20000, 20000));
            for (int i = 0; i < s.outputs * s.inputs; ++i)
                a.weights.push_back(int8_t(rng() % 4 ? uniform(-12, 12) : uniform(-range, range - 1)));
            stack.push_back(a);
        }
    return net;
}

static void expect(bool ok, const char* what) {
    if (ok) return;
    std::printf("FAILED: %s\n", what);
    std::exit(1);
}

int main(int argc, char** argv) {
    std::mt19937 rng(20260101);
    auto a = std::make_unique<Scalar::Weights>();
    auto b = std::make_unique<Simd::Weights>();
    if (argc > 1) {
        std::ifstream in(argv[1], std::ios::binary);
        const std::vector<uint8_t> data((std::istreambuf_iterator<char>(in)), {});
        expect(!nnue_wasm::load_network<Simd>(data.data(), data.size() - 1, *b).empty(), "truncated file");
        for (const auto& error : {nnue_wasm::load_network<Scalar>(data.data(), data.size(), *a),
                                  nnue_wasm::load_network<Simd>(data.data(), data.size(), *b)})
            expect(error.empty(), error.c_str());
    } else {
        std::vector<int16_t> row(Simd::kWidth);
        for (int feature = 0; feature < Simd::kFeatures; ++feature) {
            for (auto& w : row) w = int16_t(rng() % 500 ? int(rng() % 81) - 40 : int(rng() % 1401) - 700);
            Scalar::pack_feature(*a, feature, row.data());
            Simd::pack_feature(*b, feature, row.data());
        }
    }

    constexpr int W = Simd::kWidth;
    struct Pair { alignas(64) int16_t s[W]; alignas(64) int16_t v[W]; };
    auto x = std::make_unique<Pair[]>(8);
    auto same = [&](int i) { 
        for (int u = 0; u < W; ++u)
            if (x[i].v[u] != x[i].s[Simd::unit(u)]) return false;
        return true;
    };
    auto feature = [&] { return uint32_t(rng() % Simd::kFeatures); };

    for (int round = 0; round < 3000; ++round) {
        const int from = int(rng() % 8), to = int((from + 1 + rng() % 7) % 8);
        // The largest weights decide how many products the kernels add as words.
        if (round % 1000 == 0) {
            if (argc == 1) {
                const auto raw = random_network(rng, 128 >> round / 1000);
                Scalar::pack(raw, *a);
                Simd::pack(raw, *b);
            }
            for (int i = 0; i < 8; ++i) {
                uint32_t active[40];
                for (auto& f : active) f = feature();
                Scalar::refresh(*a, x[i].s, active, 40);
                Simd::refresh(*b, x[i].v, active, 40);
                expect(same(i), "refresh");
            }
        }
        uint32_t removed[4], added[4];
        for (auto& f : removed) f = feature();
        for (auto& f : added) f = feature();
        const int kind = int(rng() % 4), nr = kind == 3 ? int(rng() % 5) : kind, na = kind == 3 ? int(rng() % 5) : kind;
        Scalar::update(*a, x[from].s, x[to].s, removed, nr, added, na);
        Simd::update(*b, x[from].v, x[to].v, removed, nr, added, na);
        expect(same(to), "update");
        const int stack = int(rng() % Simd::kStacks);
        expect(Scalar::propagate(*a, x[to].s, x[from].s, stack) == Simd::propagate(*b, x[to].v, x[from].v, stack), "propagate");
        if (round % 50 == 0) {
            const int range = round % 100 ? 32767 : 200;
            for (auto& value : x[from].s) value = int16_t(int(rng() % (2 * range + 1)) - range);
            for (int u = 0; u < W; ++u) x[from].v[u] = x[from].s[Simd::unit(u)];
        }
    }

    for (int i = 0; i < 8; ++i) {
        uint32_t active[40];
        for (auto& f : active) f = feature();
        Simd::refresh(*b, x[i].v, active, 40);
    }
    const uint32_t removed[2] = {feature(), feature()}, added[2] = {feature(), feature()};
    volatile int64_t sink = 0;
    // V8 does not replace a running function with its optimized code, so the loop has to be called many times.
    auto measure = [&](auto body) {
        auto batch = [&]() __attribute__((noinline)) {
            for (int i = 0; i < 100; ++i) body(i);
        };
        double best = 1e30;
        for (int repeat = 0; repeat < 12; ++repeat) {
            const auto start = std::chrono::steady_clock::now();
            for (int i = 0; i < 200; ++i) batch();
            best = std::min(best, std::chrono::duration<double, std::nano>(std::chrono::steady_clock::now() - start).count() / 20000);
        }
        return best;
    };
    const double update = measure([&](int i) { Simd::update(*b, x[i % 2].v, x[2 + i % 2].v, removed, 1, added, 1); });
    const double capture = measure([&](int i) { Simd::update(*b, x[i % 2].v, x[2 + i % 2].v, removed, 2, added, 2); });
    const double propagate = measure([&](int i) { sink = sink + Simd::propagate(*b, x[4 + i % 4].v, x[4 + (i + 1) % 4].v, 0); });
    std::printf("ok  update %.0f ns  capture %.0f ns  propagate %.0f ns\n", update, capture, propagate);
}
