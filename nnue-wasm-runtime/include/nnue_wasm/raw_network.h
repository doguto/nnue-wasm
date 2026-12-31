#pragma once

#include <cstddef>
#include <cstdint>
#include <cstring>
#include <string>
#include <vector>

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

struct RawNetwork {
    NetworkShape shape;
    std::string description;
    std::vector<int16_t> ft_biases;
    std::vector<int16_t> ft_weights;          // [feature][unit]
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

inline bool read_i16s(Reader& r, std::vector<int16_t>& out, size_t count) {
    static constexpr char kMagic[] = "COMPRESSED_LEB128";
    constexpr size_t kMagicSize = sizeof(kMagic) - 1;
    out.resize(count);
    if (size_t(r.end - r.p) < kMagicSize || std::memcmp(r.p, kMagic, kMagicSize) != 0)
        return r.take(out.data(), count * sizeof(int16_t));

    r.p += kMagicSize;
    uint32_t size;
    if (!r.take(&size, 4) || size_t(r.end - r.p) < size) return false;
    const uint8_t* const stop = r.p + size;
    for (auto& value : out) {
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
        value = int16_t(v);
    }
    return r.p == stop;
}

}  // namespace detail

// Returns an empty string on success, otherwise the reason of the failure.
inline std::string parse_network(const uint8_t* data, size_t size, const NetworkShape& shape, RawNetwork& net) {
    detail::Reader r{data, data + size};
    uint32_t version, hash, length;
    if (!r.take(&version, 4) || !r.take(&hash, 4) || !r.take(&length, 4) || size_t(r.end - r.p) < length)
        return "truncated header";
    net.shape = shape;
    net.description.assign(reinterpret_cast<const char*>(r.p), length);
    r.p += length;

    if (!r.take(&hash, 4) || !detail::read_i16s(r, net.ft_biases, shape.width)
        || !detail::read_i16s(r, net.ft_weights, size_t(shape.width) * shape.features))
        return "invalid feature transformer";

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

}  // namespace nnue_wasm
