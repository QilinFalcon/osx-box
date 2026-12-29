// What a program of the game is handed, as the translator's own programs read it: the words of
// the draw with the places of its two tables, and the heap of views those places count into.
#include <metal_stdlib>
using namespace metal;

// A view of the heap is three words of eight bytes. Which of them count depends on what it is.
struct Bytes { const device float* at; ulong view; uint length; uint unused; };
struct Flat { ulong at; texture2d<float> view; float least_level; uint unused; };
struct Layers { ulong at; texture2d_array<float> view; float least_level; uint unused; };
struct Volume { ulong at; texture3d<float> view; float least_level; uint unused; };
struct Row { ulong at; texture_buffer<float> view; ulong unused; };
struct RowOfWholes { ulong at; texture_buffer<int> view; ulong unused; };
struct FixedSampler { sampler state; ulong unused; float bias; uint unused_too; };
struct Draw { uint words[12]; const device uint* kinds_of_rows; constant FixedSampler* samplers; };

struct Heap {
    constant Bytes* views;

    static uint slot(uint table, uint place) { return min((table + place) >> 5, 2097151u); }

    // The buffer, or nothing where it ends before `furthest`, the last place read in it.
    const device float* bytes(uint table, uint place, uint furthest) const {
        Bytes found = views[slot(table, place)];
        return found.length > furthest ? found.at : (const device float*)nullptr;
    }
    Flat flat(uint table, uint place) const { return ((constant Flat*)views)[slot(table, place)]; }
    Layers layers(uint table, uint place) const { return ((constant Layers*)views)[slot(table, place)]; }
    Volume volume(uint table, uint place) const { return ((constant Volume*)views)[slot(table, place)]; }

    // A row of four numbers each; a row of whole numbers gives its bits.
    float4 row(const device uint* kinds, uint table, uint place, uint which) const {
        uint at = slot(table, place);
        if (kinds[at] >> 31) return as_type<float4>(((constant RowOfWholes*)views)[at].view.read(which));
        return ((constant Row*)views)[at].view.read(which);
    }
};

static inline float one(const device float* bytes, uint place) { return bytes[place / 4]; }
static inline uint word(const device float* bytes, uint place) { return as_type<uint>(bytes[place / 4]); }
static inline float2 two(const device float* bytes, uint place) { return *(const device packed_float2*)(bytes + place / 4); }
static inline float4 four(const device float* bytes, uint place) { return *(const device packed_float4*)(bytes + place / 4); }

// As the game's samplers are asked: with the sampler's bias and the view's least level, or at one level.
template <typename View, typename Place>
static inline float4 sampled(View view, FixedSampler with, Place place) {
    return view.view.sample(with.state, place, bias(with.bias), min_lod_clamp(max(view.least_level, 0.0f)));
}
template <typename View, typename Place>
static inline float4 at_its_first_level(View view, FixedSampler with, Place place) {
    return view.view.sample(with.state, place, level(max(view.least_level, 0.0f)));
}
