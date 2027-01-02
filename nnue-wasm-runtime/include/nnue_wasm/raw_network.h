#pragma once

#include <algorithm>
#include <cstddef>
#include <cstdint>
#include <cstring>
#include <string>
#include <vector>

#ifdef __wasm_relaxed_simd__
#include <wasm_simd128.h>
#endif

namespace nnue_wasm {

struct AffineShape {
    int inputs;
    int outputs;
};

struct NetworkShape {
    int features;
    int width;
    int stacks;
    std::vector<AffineShape> affines;
};

struct RawAffine {
    int inputs = 0;
    int outputs = 0;
    std::vector<int32_t> biases;
    std::vector<int8_t> weights;  // [output][input]

    int8_t weight(int output, int input) const { return weights[size_t(output) * inputs + input]; }
};

// The weights of the feature transformer are left out: they are most of the file, and are read feature by feature.
struct RawNetwork {
    NetworkShape shape;
    std::string description;
    std::vector<int16_t> ft_biases;
    std::vector<std::vector<RawAffine>> stacks;  // [stack][affine]
};

namespace detail {

struct Reader {
    const uint8_t* p;
    const uint8_t* end;

    bool take(void* out, size_t n) {
        if (size_t(end - p) < n) return false;
        std::memcpy(out, p, n);
        p += n;
        return true;
    }
};

// Reads an array of int16_t, stored as it is or compressed.
struct I16Array {
    Reader& r;
    const uint8_t* stop = nullptr;  // null when not compressed

    bool begin() {
        static constexpr char kMagic[] = "COMPRESSED_LEB128";
        constexpr size_t kMagicSize = sizeof(kMagic) - 1;
        if (size_t(r.end - r.p) < kMagicSize || std::memcmp(r.p, kMagic, kMagicSize) != 0) return true;
        r.p += kMagicSize;
        uint32_t size;
        if (!r.take(&size, 4) || size_t(r.end - r.p) < size) return false;
        stop = r.p + size;
        return true;
    }

    bool read(int16_t* out, size_t count) {
        if (!stop) return r.take(out, count * sizeof(int16_t));
        for (size_t i = 0; i < count; ++i) {
            int32_t v = 0;
            int shift = 0;
            uint8_t byte;
            do {
                if (r.p == stop || shift > 14) return false;
                byte = *r.p++;
                v |= int32_t(byte & 0x7f) << shift;
                shift += 7;
            } while (byte & 0x80);
            if (byte & 0x40) v |= -(int32_t(1) << shift);
            if (v < INT16_MIN || v > INT16_MAX) return false;
            out[i] = int16_t(v);
        }
        return true;
    }

    bool end() const { return !stop || r.p == stop; }
};

}  // namespace detail

// Calls on_feature(int feature, const int16_t* weights) for every feature in order.
// Returns an empty string on success, otherwise the reason of the failure.
template<typename OnFeature>
std::string parse_network(const uint8_t* data, size_t size, const NetworkShape& shape, RawNetwork& net,
                          OnFeature&& on_feature) {
    detail::Reader r{data, data + size};
    uint32_t version, hash, length;
    if (!r.take(&version, 4) || !r.take(&hash, 4) || !r.take(&length, 4) || size_t(r.end - r.p) < length)
        return "truncated header";
    net.shape = shape;
    net.description.assign(reinterpret_cast<const char*>(r.p), length);
    r.p += length;

    net.ft_biases.resize(shape.width);
    detail::I16Array biases{r}, weights{r};
    if (!r.take(&hash, 4) || !biases.begin() || !biases.read(net.ft_biases.data(), shape.width) || !biases.end()
        || !weights.begin())
        return "invalid feature transformer";
    std::vector<int16_t> row(shape.width);
    for (int feature = 0; feature < shape.features; ++feature) {
        if (!weights.read(row.data(), row.size())) return "invalid feature transformer";
        on_feature(feature, row.data());
    }
    if (!weights.end()) return "invalid feature transformer";

    net.stacks.assign(shape.stacks, {});
    for (auto& stack : net.stacks) {
        if (!r.take(&hash, 4)) return "truncated layer stack";
        for (const auto& s : shape.affines) {
            RawAffine a;
            a.inputs = s.inputs;
            a.outputs = s.outputs;
            a.biases.resize(s.outputs);
            a.weights.resize(size_t(s.outputs) * s.inputs);
            if (!r.take(a.biases.data(), a.biases.size() * 4)) return "truncated layer stack";
            const size_t padding = size_t((s.inputs + 31) / 32 * 32 - s.inputs);
            for (int o = 0; o < s.outputs; ++o) {
                if (!r.take(&a.weights[size_t(o) * s.inputs], s.inputs) || size_t(r.end - r.p) < padding)
                    return "truncated layer stack";
                r.p += padding;
            }
            stack.push_back(std::move(a));
        }
    }
    return r.p == r.end ? "" : "trailing data: the shape does not match the file";
}

// The NaN that a division creates is negative on x64 and positive on arm64. Only the speed depends on the answer.
inline bool is_x64() {
    volatile float input = 0;
    const float zero = input;
    return __builtin_signbit(zero / zero);
}
inline const bool kX64 = is_x64();

#ifdef __wasm_relaxed_simd__
// x64 CPUs without AVX-VNNI need three instructions for a relaxed dot product, and saturate the sums of two products.
inline bool slow_relaxed_dot() {
    volatile int weights = 0x80808080, input = -1;  // -128 and 255
    const v128_t sum = wasm_i32x4_relaxed_dot_i8x16_i7x16_add(
        wasm_i32x4_splat(weights), wasm_i32x4_splat(input), wasm_i32x4_const_splat(0));
    return wasm_i32x4_extract_lane(sum, 0) == 2 * INT16_MIN;
}

// How many blocks of four inputs to add as 16-bit words before widening them. No inputs in [0, 127] may overflow.
// weights: [block][output][4]
inline int blocks_per_dot(const int8_t* weights, int outputs, int blocks) {
    static const bool slow = slow_relaxed_dot();
    if (!slow) return 1;
    int sums[2] = {0, 0};  // of the largest 2 and 4 blocks
    for (int o = 0; o < outputs; ++o)
        for (int pair = 0; pair < 2; ++pair)
            for (int sign : {1, -1}) {
                int largest[5] = {0, 0, 0, 0, 0};
                for (int b = 0; b < blocks; ++b) {
                    const int8_t* w = weights + (size_t(b) * outputs + o) * 4 + 2 * pair;
                    largest[4] = std::max(sign * w[0], 0) + std::max(sign * w[1], 0);
                    for (int k = 4; k > 0 && largest[k] > largest[k - 1]; --k) std::swap(largest[k], largest[k - 1]);
                }
                sums[0] = std::max(sums[0], largest[0] + largest[1]);
                sums[1] = std::max(sums[1], largest[0] + largest[1] + largest[2] + largest[3]);
            }
    constexpr int kMax = INT16_MAX / 127;
    return sums[1] <= kMax ? 4 : sums[0] <= kMax ? 2 : 1;
}
#endif

// Net: a header generated by nnue-wasm-compiler. The weights are unspecified after a failure.
template<typename Net>
std::string load_network(const uint8_t* data, size_t size, typename Net::Weights& weights) {
    RawNetwork raw;
    const std::string error = parse_network(data, size, Net::shape(), raw, [&](int feature, const int16_t* row) {
        Net::pack_feature(weights, feature, row);
    });
    if (error.empty()) Net::pack(raw, weights);
    return error;
}

}  // namespace nnue_wasm
