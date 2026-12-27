// The painter in C++, in the same versions as in src/in_rust.rs. The benchmark compiles this file with the compiler and
// the settings that Juke's own C gets, and speaks to it through the few functions at the end.
#include <algorithm>
#include <cstdint>
#include <ranges>
#include <span>
#include <utility>
#include <vector>

#ifdef _WIN32
#define API extern "C" __declspec(dllexport)
#else
#define API extern "C" __attribute__((visibility("default")))
#endif

// as in src/lib.rs
struct Instance { float x, y, half_width, half_height, turn, cell_x, cell_y, tint; };
struct Draw { uint32_t layer, image, first, count; };
constexpr uint32_t IMAGES = 256, LAYERS = 4, GROUPS = LAYERS * IMAGES;
struct Sprite {
    float x, y, half_width, half_height, turn;
    uint32_t layer, image;
    float cell_x, cell_y, tint;

    float reach() const { return half_width + half_height; }
    /// Each by itself: image 256 of one layer is not image 0 of the next.
    bool has_image() const { return layer < LAYERS && image < IMAGES; }
    /// Only for a sprite with an image that is there.
    uint32_t group() const { return layer * IMAGES + image; }
    Instance instance() const { return {x, y, half_width, half_height, turn, cell_x, cell_y, tint}; }
};
struct View {
    float left, right, bottom, top;

    bool sees(const Sprite &s) const {
        return s.x + s.reach() > left && s.x - s.reach() < right && s.y + s.reach() > bottom && s.y - s.reach() < top;
    }
    /// The same for many at once, without a jump, so that the compiler can test several of them in one go.
    void look(size_t n, const float *__restrict x, const float *__restrict y, const float *__restrict reach, uint8_t *__restrict in) const {
        const View v = *this;
        for (size_t i = 0; i < n; i++)
            in[i] = (x[i] + reach[i] > v.left) & (x[i] - reach[i] < v.right) & (y[i] + reach[i] > v.bottom) & (y[i] - reach[i] < v.top);
    }
};
struct Picture {
    std::vector<Instance> instances;
    std::vector<Draw> draws;
};
struct Painter {
    Picture picture;

    virtual ~Painter() = default;
    virtual void load(std::span<const Sprite>) {}
    /// Says whether it worked. It does not if somebody who is seen has an image that is not there. That is looked for
    /// first, so the picture before is still there then, as in Juke.
    virtual bool draw(std::span<const Sprite>, const View &) = 0;
};

static void add(Picture &to, const Sprite &s) {
    if (to.draws.empty() || to.draws.back().layer != s.layer || to.draws.back().image != s.image)
        to.draws.push_back({s.layer, s.image, uint32_t(to.instances.size()), 0});
    to.draws.back().count++;
    to.instances.push_back(s.instance());
}
/// The way most people would write it: pick, sort, and write down.
struct Plain : Painter {
    bool draw(std::span<const Sprite> sprites, const View &view) override {
        std::vector<const Sprite *> seen;
        for (const Sprite &s : sprites | std::views::filter([&](const Sprite &s) { return view.sees(s); })) {
            if (!s.has_image()) return false;
            seen.push_back(&s);
        }
        std::ranges::stable_sort(seen, {}, [](const Sprite *s) { return s->group(); });
        Picture next;
        for (const Sprite *s : seen) add(next, *s);
        picture = std::move(next);
        return true;
    }
};
/// An everyday way too, and a quicker one: sort small keys, and look at the sprites again only for writing them down.
struct Keys : Painter {
    bool draw(std::span<const Sprite> sprites, const View &view) override {
        std::vector<uint64_t> keys;
        for (size_t i = 0; i < sprites.size(); i++) {
            if (!view.sees(sprites[i])) continue;
            if (!sprites[i].has_image()) return false;
            keys.push_back(uint64_t(sprites[i].group()) << 32 | i);
        }
        std::ranges::sort(keys);
        Picture next;
        for (uint64_t key : keys) add(next, sprites[uint32_t(key)]);
        picture = std::move(next);
        return true;
    }
};

/// Turns how many there are of each group into where each group begins, and says what has to be drawn.
static void orders(std::vector<uint32_t> &starts, std::vector<Draw> &draws) {
    draws.clear();
    for (uint32_t g = 0; g < GROUPS; g++) {
        const uint32_t count = starts[g + 1];
        if (count > 0) draws.push_back({g / IMAGES, g % IMAGES, starts[g], count});
        starts[g + 1] += starts[g];
    }
}
/// Written for speed, with structs: count how many there are of each group, and put everyone where it belongs. All
/// memory is kept from one picture to the next.
struct Tuned : Painter {
    std::vector<uint32_t> seen, starts;

    bool draw(std::span<const Sprite> sprites, const View &view) override {
        seen.clear();
        starts.assign(GROUPS + 1, 0);
        for (size_t i = 0; i < sprites.size(); i++) {
            if (!view.sees(sprites[i])) continue;
            if (!sprites[i].has_image()) return false;
            seen.push_back(uint32_t(i));
            starts[sprites[i].group() + 1]++;
        }
        orders(starts, picture.draws);
        picture.instances.resize(seen.size());
        for (uint32_t i : seen) picture.instances[starts[sprites[i].group()]++] = sprites[i].instance();
        return true;
    }
};
/// The same without a jump for each sprite. The four numbers of the test are taken out of the structs, 512 at a time, so
/// that several sprites are tested at once.
struct Blocks : Painter {
    static constexpr size_t BLOCK = 512;
    std::vector<uint32_t> seen, starts;

    bool draw(std::span<const Sprite> sprites, const View &view) override {
        float x[BLOCK], y[BLOCK], reach[BLOCK];
        uint8_t in[BLOCK];
        seen.resize(sprites.size() + 1);
        starts.assign(GROUPS + 1, 0);
        size_t many = 0;
        for (size_t from = 0; from < sprites.size(); from += BLOCK) {
            const std::span<const Sprite> some = sprites.subspan(from, std::min(BLOCK, sprites.size() - from));
            for (size_t i = 0; i < some.size(); i++) x[i] = some[i].x, y[i] = some[i].y, reach[i] = some[i].reach();
            view.look(some.size(), x, y, reach, in);
            const size_t before = many;
            for (size_t i = 0; i < some.size(); i++) {
                seen[many] = uint32_t(from + i);
                many += in[i];
            }
            for (size_t j = before; j < many; j++) {
                const Sprite &s = sprites[seen[j]];
                if (!s.has_image()) return false;
                starts[s.group() + 1]++;
            }
        }
        orders(starts, picture.draws);
        picture.instances.resize(many);
        for (size_t j = 0; j < many; j++) {
            const Sprite &s = sprites[seen[j]];
            picture.instances[starts[s.group()]++] = s.instance();
        }
        return true;
    }
};
/// Built around the work: what is looked at together lies together. The numbers of the test have an array each, and what
/// the graphics card reads is ready as whole rows. For that, the sprites have to be handed over.
struct Fast : Painter {
    std::vector<float> x, y, reach;
    std::vector<uint16_t> group; // GROUPS stands for an image that is not there
    std::vector<Instance> rows;
    std::vector<uint8_t> in;
    std::vector<uint32_t> seen, starts;

    void load(std::span<const Sprite> sprites) override {
        const size_t n = sprites.size();
        x.resize(n), y.resize(n), reach.resize(n), group.resize(n), rows.resize(n);
        for (size_t i = 0; i < n; i++) {
            const Sprite &s = sprites[i];
            x[i] = s.x, y[i] = s.y, reach[i] = s.reach();
            group[i] = uint16_t(s.has_image() ? s.group() : GROUPS);
            rows[i] = s.instance();
        }
    }
    bool draw(std::span<const Sprite>, const View &view) override {
        const size_t n = x.size();
        in.resize(n), seen.resize(n + 1), starts.assign(GROUPS + 1, 0);
        view.look(n, x.data(), y.data(), reach.data(), in.data());
        size_t many = 0;
        for (size_t i = 0; i < n; i++) {
            seen[many] = uint32_t(i);
            many += in[i];
        }
        for (size_t j = 0; j < many; j++) {
            const uint32_t g = group[seen[j]];
            if (g == GROUPS) return false;
            starts[g + 1]++;
        }
        orders(starts, picture.draws);
        picture.instances.resize(many);
        for (size_t j = 0; j < many; j++) picture.instances[starts[group[seen[j]]]++] = rows[seen[j]];
        return true;
    }
};

API Painter *painter_new(int which) {
    switch (which) {
    case 0: return new Plain;
    case 1: return new Keys;
    case 2: return new Tuned;
    case 3: return new Blocks;
    default: return new Fast;
    }
}
API void painter_free(Painter *p) { delete p; }
API void painter_load(Painter *p, const Sprite *all, size_t n) { p->load({all, n}); }
API int painter_draw(Painter *p, const Sprite *all, size_t n, const View *view) { return p->draw({all, n}, *view); }
API const Instance *painter_instances(const Painter *p, size_t *n) { return *n = p->picture.instances.size(), p->picture.instances.data(); }
API const Draw *painter_draws(const Painter *p, size_t *n) { return *n = p->picture.draws.size(), p->picture.draws.data(); }
