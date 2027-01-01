// Plays a WinMac benchmark scene (rush_scene.hpp, made from their scene file by scene_header.js): on foot to a vehicle,
// in, a drive as timed points with green lights and a cleared lane, out again. It is a port of WinMac's player
// (crates/winmac-loader/src/scene, by sahib453 and the WinMac contributors, GPL-3.0-or-later): the same script calls with
// the same numbers, so that the same scene is the same work for both ports. The controller it holds reaches the game
// through the host (xbox-host/src/input/scripted.rs). It counts the engine's own frames in the measured seconds and
// writes rush-<time>.csv beside itself.
#include "rush_scene.hpp"
#include "scarlett_runtime.hpp"
#include "script.hpp"
#include <windows.h>
#include <algorithm>
#include <array>
#include <atomic>
#include <cmath>
#include <cstdio>
#include <cstring>
#include <string>
#include <vector>
std::uintptr_t g_game_base = 0;
std::atomic<DWORD> g_menu_token_missing{0};
using namespace vise_menu;
namespace {
constexpr float kWarmup = 8, kCooldown = 2, kPi = 3.14159265358979f, kTau = 2 * kPi;
constexpr std::uintptr_t kFrameNumber = 0xA9437AC, kPlayerPed = 0xAB56E38, kFocusState = 0xAB56F20, kPin = 0x381A110;
constexpr std::uint32_t kPadA = 1 << 2, kPadY = 1 << 5, kPadLeftShoulder = 1 << 10;

namespace native {
constexpr std::uint64_t PlayerPedId = 0x6471F11FF69D8A77, GetEntityCoords = 0x6C660BB25792A0F9, RequestCollisionAtCoord = 0x9D5FCC36F5C8DF0E,
    HasCollisionLoadedAroundEntity = 0xAD4630A3414E9FF6, SetMaxWantedLevel = 0x11DC91E6D75B42D3, SetEntityInvincible = 0x3BD903475A3C78C9,
    StartPlayerTeleport = 0xA12259A42077DD3A, UpdatePlayerTeleport = 0x8D34043E3C6231B9, IsPlayerTeleportActive = 0x787C014AF7A11514,
    StopPlayerTeleport = 0xB99FE417F7A7479E, SetClockTime = 0x04D21127C5AD3A60, SetCamRelative = 0x9DE5429C2D9AB686,
    GetVehiclePedIsUsing = 0xE5D157829F6B52FE, CreateVehicle = 0xE964952958DEF7B3, SetWeatherType = 0x01F6A4A5A6E8B0E5,
    GetHeading = 0x91D0AAF83DCF226A, SetEntityVelocity = 0x91692E90E3664484, SetEntityAngularVelocity = 0x6C024422F1CAC1EA,
    IsPedJumping = 0xFF5F4068312543A6, IsScreenFadedIn = 0x0430B50DC8065BD9, GetIsLoadingScreenActive = 0x6F9A64F38E2B40A7,
    IsLoadSceneActive = 0x3888A0D530BA20AF, IsGameplayCamRendering = 0xB7CB1BED799F158E, IsCutscenePlaying = 0x5729033625EDA6F2,
    IsPlayerSwitchInProgress = 0xAD6886E212DF34E0, GetFinalRenderedCamCoord = 0x13D4BE90ACAD1FDA, GetFinalRenderedCamRot = 0x7A22D9359FD97A42,
    SetPedDensityThisFrame = 0x20E10293D13ADD21, SetScenarioPedDensityThisFrame = 0x5E3FC76785AA9EBC,
    SetVehicleDensityThisFrame = 0x03D84ECC9F9C8B14, SetRandomVehicleDensityThisFrame = 0x6F1E15F3E06E2BBB,
    SetParkedVehicleDensityThisFrame = 0xC729E2B501205689, ClearArea = 0x15882A4EC477D569, LastVehicle = 0xF4F4E615D069188D,
    PopulationType = 0x492847A4521D779D, PassengerCapacity = 0xEA19D1F9563AA0E3, SeatOccupant = 0x8F49AC9944BF22DD,
    IsPlayer = 0x73934974EDACB3CB, MinMove = 0x966C42A658E1B4E8, ResetMinMove = 0xE15FC0E50D632A34, ResetMove = 0xE0B32438927A18FF,
    Junction = 0x59B3347D71B7FBF2, Green = 0xC8F712EF944356CC, ResetJunction = 0xC49EC99CF953A24B, ClearPedTasks = 0x834CDF67555CB075,
    ReleaseEntity = 0xE9D4698BB68E2D07, Impact = 0x9DDC7D7B92A7E980, SetEntityCoordsNoOffsetDeferred = 0x8A3BB2FCB3507760,
    DriverOfVehicle = 0x9C8175D8D69C4A3E, IsVaulting = 0x0A8CF4A1EE838F2E, SetMoveBlend = 0x8E96ED3AE167D537, LockState = 0xF8A2AA2669087595,
    VehicleNeedsKeys = 0xE0EF4FFB6A7C23C7, VehicleNeverUnlocks = 0xEF7185CF3B34C7C6, GetEntityVelocity = 0x27306B56B7FA2D4E,
    NearbyVehicles = 0x05DEF27D30079634, DoesEntityExist = 0xD1F0E9882BD42914;
}

struct Two {
    std::uint64_t a = 0, b = 0;
    bool operator==(const Two&) const = default;
    bool none() const { return !a && !b; }
};
using Ped = Two;
struct Place { float x = 0, y = 0, z = 0; };
struct Pad { std::uint32_t buttons = 0; float left_trigger = 0, right_trigger = 0, left_x = 0, left_y = 0, right_x = 0, right_y = 0; };
// What the host reads (xbox-host/src/input/scripted.rs): the time of the last writing in milliseconds, 0 for nobody.
struct Held { std::uint64_t written; std::uint32_t buttons; float triggers[2], left[2], right[2]; };

natives::Invoker call;
const Script* game_now = nullptr;
std::uint64_t refused_call = 0;
Held* held = nullptr;

template <typename... A> void say(const char* form, A... a) {
    char t[300];
    std::snprintf(t, sizeof t, form, a...);
    game_now->say(t);
}
std::uint64_t f(float value) { std::uint32_t bits; std::memcpy(&bits, &value, 4); return bits; }
float as_float(std::uint64_t cell) { const std::uint32_t bits = std::uint32_t(cell); float value; std::memcpy(&value, &bits, 4); return value; }
Two vector(Place at) { return {f(at.x) | f(at.y) << 32, f(at.z)}; }
Place place(Two cells) { return {as_float(cells.a), as_float(cells.a >> 32), as_float(cells.b)}; }
float distance(Place a, Place b) { return std::hypot(std::hypot(a.x - b.x, a.y - b.y), a.z - b.z); }
float turn(float radians) { float r = std::fmod(radians + kPi, kTau); if (r < 0) r += kTau; return r - kPi; }
double seconds() {
    static LARGE_INTEGER rate{};
    if (!rate.QuadPart) QueryPerformanceFrequency(&rate);
    LARGE_INTEGER now;
    QueryPerformanceCounter(&now);
    return double(now.QuadPart) / double(rate.QuadPart);
}
bool read(std::uint64_t at, void* out, std::size_t size) {
    SIZE_T count = 0;
    return at >= 0x10000 && ReadProcessMemory(GetCurrentProcess(), reinterpret_cast<const void*>(at), out, size, &count) && count == size;
}

Two raw(std::uint64_t name, std::initializer_list<std::uint64_t> args) {
    vise::NativeCall made{};
    for (const auto cell : args) made.push_u64(cell);
    if (!call.call_raw(name, made)) {
        if (!refused_call) refused_call = name;
        return {};
    }
    return {made.ctx.returns[0], made.ctx.returns[1]};
}
bool flag(std::uint64_t name, std::initializer_list<std::uint64_t> args = {}) { return (raw(name, args).a & 255) != 0; }

void controls(const Pad* pad) {
    if (!held) {
        const HANDLE shared = CreateFileMappingA(INVALID_HANDLE_VALUE, nullptr, PAGE_READWRITE, 0, sizeof(Held), "host_scripted_controller");
        if (shared) held = static_cast<Held*>(MapViewOfFile(shared, FILE_MAP_ALL_ACCESS, 0, 0, sizeof(Held)));
        if (!held) return;
    }
    if (!pad) { held->written = 0; return; }
    held->buttons = pad->buttons;
    held->triggers[0] = pad->left_trigger; held->triggers[1] = pad->right_trigger;
    held->left[0] = pad->left_x; held->left[1] = pad->left_y;
    held->right[0] = pad->right_x; held->right[1] = pad->right_y;
    held->written = GetTickCount64();
}

// The world.
Ped player() { return raw(native::PlayerPedId, {}); }
Place coords(Ped of) { return place(raw(native::GetEntityCoords, {of.a, of.b, 1})); }
bool collision_loaded() { const Ped me = player(); return !me.none() && flag(native::HasCollisionLoadedAroundEntity, {me.a, me.b}); }
void invincible(Ped of, bool on) { raw(native::SetEntityInvincible, {of.a, of.b, std::uint64_t(on)}); }
void request_collision(Place at) { const Two v = vector(at); raw(native::RequestCollisionAtCoord, {v.a, v.b}); }
void clear_area(Place at, float radius) { const Two v = vector(at); raw(native::ClearArea, {v.a, v.b, f(radius), 0x0B5C0583}); }
float heading_of(Ped of) { return as_float(raw(native::GetHeading, {of.a, of.b}).a); }
bool visible(bool gameplay) {
    return !flag(native::GetIsLoadingScreenActive) && !flag(native::IsCutscenePlaying) && !flag(native::IsPlayerSwitchInProgress)
        && flag(native::IsScreenFadedIn) && (!gameplay || flag(native::IsGameplayCamRendering));
}
const char* scene_wait() {
    if (player().none()) return "the player";
    if (flag(native::GetIsLoadingScreenActive) || flag(native::IsLoadSceneActive)) return "the world to load";
    if (flag(native::IsPlayerSwitchInProgress) || flag(native::IsCutscenePlaying)) return "the transition to finish";
    if (!flag(native::IsScreenFadedIn)) return "the screen to fade in";
    if (!collision_loaded()) return "collision around the player";
    if (!flag(native::IsGameplayCamRendering)) return "the gameplay camera";
    return nullptr;
}
// The view's direction, or false where there is none.
bool camera(Place& at, Place& forward) {
    at = place(raw(native::GetFinalRenderedCamCoord, {}));
    const Place rot = place(raw(native::GetFinalRenderedCamRot, {2}));
    const float sp = std::sin(rot.x), cp = std::cos(rot.x), sh = std::sin(rot.z), ch = std::cos(rot.z);
    forward = {-sh * cp, ch * cp, sp};
    for (const float v : {at.x, at.y, at.z, forward.x, forward.y, forward.z}) if (!std::isfinite(v)) return false;
    return true;
}
constexpr std::uint32_t joaat(const char* name) {
    std::uint32_t h = 0;
    for (; *name; ++name) {
        const char c = *name >= 'A' && *name <= 'Z' ? char(*name + 32) : *name;
        h += std::uint8_t(c); h += h << 10; h ^= h >> 6;
    }
    h += h << 3; h ^= h >> 11;
    return h + (h << 15);
}

// The scene.
Place at_of(const scene::Step& s) { return {s.x, s.y, s.z}; }
Place step(const std::vector<scene::Step>& path, float t) {
    for (std::size_t i = 1; i < path.size(); ++i) {
        const auto &a = path[i - 1], &b = path[i];
        if (t <= b.t) {
            const float s = std::clamp((t - a.t) / (b.t - a.t), 0.f, 1.f);
            return {a.x + (b.x - a.x) * s, a.y + (b.y - a.y) * s, a.z + (b.z - a.z) * s};
        }
    }
    return path.empty() ? Place{} : at_of(path.back());
}
struct Moment { Place at; float vx, vy; };
// The drive at a time: a curve through the timed points that has their speeds.
Moment point(float t) {
    const auto& route = scene::kDrive;
    std::size_t k = std::partition_point(route.begin(), route.end(), [&](const scene::Point& p) { return p.t < t; }) - route.begin();
    k = std::clamp<std::size_t>(k, 1, route.size() - 1);
    const auto &a = route[k - 1], &b = route[k];
    const float whole = b.t - a.t, s = std::clamp((t - a.t) / whole, 0.f, 1.f);
    Moment m{{a.x, a.y, a.z}, a.vx, a.vy};
    const float from[2] = {a.x, a.y}, to[2] = {b.x, b.y}, speed_a[2] = {a.vx, a.vy}, speed_b[2] = {b.vx, b.vy};
    float at[2], speed[2];
    for (int i = 0; i < 2; ++i) {
        const float d = to[i] - from[i], u = whole * speed_a[i], v = whole * speed_b[i];
        const float c = 3 * d - 2 * u - v, e = u + v - 2 * d;
        at[i] = from[i] + s * (u + s * (c + s * e));
        speed[i] = t > b.t ? 0 : (u + s * (2 * c + s * 3 * e)) / whole;
    }
    m.at = {at[0], at[1], a.z + s * (b.z - a.z)};
    m.vx = speed[0]; m.vy = speed[1];
    return m;
}
void view(float t, float& heading, float& pitch) {
    const auto& look = scene::kLook;
    for (std::size_t i = 1; i < look.size(); ++i) {
        const auto &a = look[i - 1], &b = look[i];
        if (t <= b.t) {
            float s = std::clamp((t - a.t) / (b.t - a.t), 0.f, 1.f);
            s = s * s * (3 - 2 * s);
            heading = a.heading + (b.heading - a.heading) * s;
            pitch = a.pitch + (b.pitch - a.pitch) * s;
            return;
        }
    }
    heading = look.empty() ? 0 : look.back().heading;
    pitch = look.empty() ? 0 : look.back().pitch;
}
bool running(float t) { for (const auto& r : scene::kRun) if (t >= r.from && t < r.to) return true; return false; }
const Place kStart{scene::kStart[0], scene::kStart[1], scene::kStart[2]}, kVehicle{scene::kVehicle[0], scene::kVehicle[1], scene::kVehicle[2]},
    kDoor{scene::kDoor[0], scene::kDoor[1], scene::kDoor[2]};

void density() {
    raw(native::SetPedDensityThisFrame, {f(scene::kPeople)});
    raw(native::SetScenarioPedDensityThisFrame, {f(scene::kPeople)});
    raw(native::SetVehicleDensityThisFrame, {f(scene::kVehicles)});
    raw(native::SetRandomVehicleDensityThisFrame, {f(scene::kVehicles)});
    raw(native::SetParkedVehicleDensityThisFrame, {f(1)});
}
// Sets the speed east and north and answers the speed there was.
float velocity(Ped of, float x, float y) {
    const Two before = raw(native::GetEntityVelocity, {of.a, of.b, 0xFFFFFFFFull});
    raw(native::SetEntityVelocity, {of.a, of.b, vector({x, y, 0}).a, before.b});
    return std::hypot(as_float(before.a), as_float(before.a >> 32));
}
template <typename Visit> void nearby(Ped ped, Visit visit) {
    alignas(16) std::uint64_t result[16]{};
    raw(native::NearbyVehicles, {ped.a, ped.b, std::uint64_t(reinterpret_cast<std::uintptr_t>(result))});
    const std::uint64_t array = result[0];
    std::uint8_t header[40];
    if (!read(array, header, sizeof header)) return;
    std::uint64_t count;
    std::memcpy(&count, header + 16, 8);
    if (count < 1 || count > 512) return;
    std::uint64_t items[2 * 48];
    const std::size_t taken = std::min<std::uint64_t>(count, 48);
    if (!read(array + 40, items, taken * 16)) return;
    for (std::size_t i = 0; i < taken; ++i) {
        const Ped entity{items[2 * i], items[2 * i + 1]};
        if (entity != ped && !entity.none() && flag(native::DoesEntityExist, {entity.a, entity.b})) visit(entity);
    }
}

// The lights of the junctions on the way turn green for the vehicle.
struct Lights {
    float next = -kWarmup;
    std::vector<std::uint64_t> active;
    void advance(float t) {
        if (t < next) return;
        next = t + 0.25f;
        active.resize(scene::kSignals.size());
        for (std::size_t i = 0; i < scene::kSignals.size(); ++i) {
            const auto& signal = scene::kSignals[i];
            const float left = signal.t - t;
            if (left < -2.5f) {
                if (active[i]) { raw(native::ResetJunction, {active[i]}); active[i] = 0; }
            } else if ((left < 12 || signal.t < scene::kDriveFrom) && !active[i]) {
                const Two center = vector({signal.x, signal.y, 2});
                std::uint64_t id = 0;
                if (!flag(native::Junction, {center.a, center.b, std::uint64_t(reinterpret_cast<std::uintptr_t>(&id))}) || !id) continue;
                const Two entrance = vector({signal.from_x, signal.from_y, 2});
                if (flag(native::Green, {id, entrance.a, entrance.b, std::uint64_t((left + 3) * 1000)})) active[i] = id;
            }
        }
    }
};

// Traffic that would cross the drive is put away, so that every run meets a free road.
struct Lane {
    static constexpr float kStep = 0.08f;
    static constexpr int kSamples = 26;
    struct Pending { Ped car; float height, gap; };
    Ped original;
    float next = 0;
    std::vector<std::pair<Ped, Place>> cars;
    std::vector<Pending> pending;
    std::vector<Ped> cleared;
    static bool intercepts(const std::array<Moment, kSamples>& route, Place at, Place speed) {
        for (int i = 0; i < kSamples; ++i) {
            const Moment& p = route[i];
            const float dt = i * kStep;
            if (std::abs(at.z + dt * speed.z - p.at.z) > 3) continue;
            const float dx = at.x + dt * speed.x - p.at.x, dy = at.y + dt * speed.y - p.at.y;
            if (dx * dx + dy * dy > 100) continue;
            const float fast = std::hypot(p.vx, p.vy);
            if (fast < 1) { if (std::hypot(dx, dy) < 7) return true; continue; }
            const float along = (dx * p.vx + dy * p.vy) / fast, lateral = (dy * p.vx - dx * p.vy) / fast;
            if (along >= -5.5f && along < 9 && std::abs(lateral) < 2.95f) return true;
        }
        return false;
    }
    static bool ambient(Ped ped, Ped car) {
        const auto mission = [](Ped entity) { return std::uint32_t(raw(native::PopulationType, {entity.a, entity.b}).a) == 7; };
        if (mission(car)) return false;
        const auto seats = std::int32_t(raw(native::PassengerCapacity, {car.a, car.b}).a);
        if (seats < 0 || seats > 48) return false;
        for (std::int32_t seat = -1; seat < seats; ++seat) {
            const Ped person = raw(native::SeatOccupant, {car.a, car.b, std::uint64_t(std::int64_t(seat))});
            if (person.none() || !flag(native::DoesEntityExist, {person.a, person.b})) continue;
            if (person == ped || flag(native::IsPlayer, {person.a, person.b}) || mission(person)) return false;
        }
        return true;
    }
    void reserve(Ped ped, Ped own, float clear, float from, float to, float t) {
        for (const auto& [car, height, gap] : pending) {
            const bool removed = !flag(native::DoesEntityExist, {car.a, car.b}) || coords(car).z < height - 30;
            if (removed && std::find(cleared.begin(), cleared.end(), car) == cleared.end()) cleared.push_back(car);
        }
        pending.clear();
        if (t < next || t < clear || t >= to) return;
        next = t + kStep;
        std::array<Moment, kSamples> route;
        for (int i = 0; i < kSamples; ++i) route[i] = point(std::clamp(t + i * kStep, from, to));
        cars.clear();
        Ped scout = ped;
        for (const int ahead : {kSamples / 2, kSamples - 1, -1}) {
            nearby(scout, [&](Ped other) {
                if (other == own || other == original) return;
                for (const auto& known : cars) if (known.first == other) return;
                cars.emplace_back(other, coords(other));
            });
            if (ahead < 0) break;
            const Place goal = route[ahead].at;
            float best = distance(coords(scout), goal);
            Ped driver{};
            for (const auto& [car, pos] : cars) {
                const float d = distance(pos, goal);
                if (d >= best) continue;
                const Ped next_one = raw(native::DriverOfVehicle, {car.a, car.b});
                if (!next_one.none() && next_one != scout && flag(native::DoesEntityExist, {next_one.a, next_one.b})) { best = d; driver = next_one; }
            }
            if (driver.none()) break;
            scout = driver;
        }
        for (const auto& [other, pos] : cars) {
            if (!flag(native::DoesEntityExist, {other.a, other.b})) continue;
            const Place speed = place(raw(native::GetEntityVelocity, {other.a, other.b, 0xFFFFFFFFull}));
            if (intercepts(route, pos, speed) && ambient(ped, other)) {
                const Two below = vector({pos.x, pos.y, pos.z - 65});
                raw(native::SetEntityCoordsNoOffsetDeferred, {other.a, other.b, below.a, below.b, 1, 1, 0, f(-1)});
                pending.push_back({other, pos.z, distance(route[0].at, pos)});
            }
        }
    }
};

// Hands on the stick: the view, the jump and the button at the door.
struct Hands {
    float x = 0, y = 0, jump = -1e9f, boarding = -1e9f;
    bool jumped = false, boards = false, retrying = false;
    // Turns the view to (heading, pitch) where one is given and answers the view's heading now.
    float follow(bool has, float to_heading, float to_pitch, float dt, Place forward, Pad& pad) {
        const float yaw = std::atan2(-forward.x, forward.y), pitch = std::asin(std::clamp(forward.z, -1.f, 1.f));
        if (!has) return yaw;
        const auto axis = [](float error, float gain) {
            const float size = std::abs(error);
            return size < 0.015f ? 0.f : std::copysign(std::min(0.19f + gain * (size - 0.015f), 0.94f), error);
        };
        const float alpha = 1 - std::exp(-dt * 14);
        x += (axis(turn(yaw - to_heading), 1.4f) - x) * alpha;
        y += (axis(to_pitch - pitch, 1.9f) - y) * alpha;
        pad.right_x = x; pad.right_y = y;
        return yaw;
    }
};

// Pushes the player toward `to`, as the stick and as a speed: animations alone drift from the clock.
void go(Ped ped, Place at, Place to, bool runs, const float* ahead, float yaw, Pad& pad) {
    const float dx = to.x - at.x, dy = to.y - at.y;
    const float scale = 1 / std::max(std::hypot(dx, dy) / (runs ? 6.f : 4.5f), 0.35f);
    float vx = dx * scale, vy = dy * scale;
    if (ahead) {
        const float along = vx * ahead[0] + vy * ahead[1];
        if (along < 2) { vx += (2 - along) * ahead[0]; vy += (2 - along) * ahead[1]; }
    }
    const float s = std::sin(yaw), c = std::cos(yaw);
    pad.left_x = std::clamp((vx * c + vy * s) / 3, -1.f, 1.f);
    pad.left_y = std::clamp((-vx * s + vy * c) / 3, -1.f, 1.f);
    if (runs) {
        const float length = std::max(std::hypot(pad.left_x, pad.left_y), 0.01f);
        pad.left_x /= length; pad.left_y /= length;
        raw(native::MinMove, {ped.a, ped.b, f(2.1f)});
        raw(native::SetMoveBlend, {ped.a, ped.b, f(2.2f)});
    }
    velocity(ped, vx, vy);
}
// The direction of a path a moment ahead, or false where it stands still.
bool heading(const std::vector<scene::Step>& path, float t, float out[2]) {
    const Place a = step(path, t + 0.1f), b = step(path, t + 0.5f);
    const float x = b.x - a.x, y = b.y - a.y, length = std::hypot(x, y);
    if (length <= 0.2f) return false;
    out[0] = x / length; out[1] = y / length;
    return true;
}
void reset_movement(Ped ped) { raw(native::ResetMove, {ped.a, ped.b}); raw(native::ResetMinMove, {ped.a, ped.b}); }

struct Frame { double at; std::uint32_t number; float t; };
enum class Phase { Settle, Sent, Car, Load, Play };

Phase phase;
double began, stable, sent_at, settled, started, told, waiting;
std::uint32_t sent_frame, last_frame;
bool arrived, has_stable, has_settled, measuring, measured, disturbed;
Ped me, car;
scarlett::AsyncEntityTask task;
Lights lights;
Lane lane;
Hands hands;
float last_t, next_check, driver_speed, contact_at, contact_lost;
bool in_contact;
std::vector<Frame> frames;
double measure_from, measure_to;
std::uint32_t frame_from, frame_to;
const char* waits_for;

std::string own_folder() {
    HMODULE module = nullptr;
    char name[MAX_PATH]{};
    GetModuleHandleExA(GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT, reinterpret_cast<LPCSTR>(&own_folder), &module);
    GetModuleFileNameA(module, name, sizeof name);
    const std::string all = name;
    return all.substr(0, all.find_last_of("\\/") + 1);
}

void release() {
    controls(nullptr);
    for (const auto id : lights.active) if (id) raw(native::ResetJunction, {id});
    const bool present = flag(native::DoesEntityExist, {me.a, me.b});
    if (present) reset_movement(me);
    if (!car.none() && flag(native::DoesEntityExist, {car.a, car.b})) {
        if (present && raw(native::GetVehiclePedIsUsing, {me.a, me.b, 0}) == car) raw(native::ClearPedTasks, {me.a, me.b, 0, 0});
        invincible(car, false);
        Ped mine = car;
        raw(native::ReleaseEntity, {std::uint64_t(reinterpret_cast<std::uintptr_t>(&mine))});
    }
    if (present) invincible(me, false);
}
int fail(const char* why) {
    release();
    say("rush: FAILED, %s", why);
    return 0;
}

// The vehicle, ordered as WinMac orders it: the model at +0, no setup (-1) at +1Ch, the place at +20h, the heading at
// +30h, the flags 0x10100 at +38h, -1 at +54h; then no cancel token and the token of the type.
bool order_the_car() {
    task = {};
    const std::uint32_t token = scarlett::find_script_task_token(scarlett::kVehicleTaskTypeHash);
    if (!token) return false;
    const Two p = vector(kVehicle);
    std::uint64_t cells[14]{};
    cells[0] = scene::kModel;
    cells[3] = 0xFFFFFFFFull << 32;
    cells[4] = p.a; cells[5] = p.b;
    cells[6] = f(scene::kVehicleHeading);
    cells[7] = 0x10100;
    cells[10] = 0xBF80000000000000ull;
    cells[13] = token;
    vise::NativeCall made{};
    for (const auto cell : cells) made.push_u64(cell);
    if (!call.call_raw(native::CreateVehicle, made)) return false;
    const auto at_work = static_cast<std::uintptr_t>(made.return_u64());
    if (at_work < 0x10000) return false;
    reinterpret_cast<void (*)(std::uint64_t*, std::uintptr_t)>(g_game_base + kPin)(task.holder, at_work);
    task.strong_handle = static_cast<std::uint32_t>(task.holder[0]);
    task.tls_slot = scarlett::current_game_tls_slot();
    task.max_frames = 1800;
    task.active = task.strong_handle != 0;
    return task.active;
}

void prepare() {
    me = player();
    raw(native::SetClockTime, {std::uint64_t(scene::kHour), std::uint64_t(scene::kMinute), 0, 0});
    raw(native::SetWeatherType, {joaat(scene::kWeather), 1, 1, 0, 0, 0, 0});
    raw(native::SetMaxWantedLevel, {0});
    invincible(me, true);
    request_collision(kVehicle);
    clear_area(kVehicle, 4);
    for (int i = 1; i <= 35; ++i) clear_area(point(scene::kDriveFrom + 0.27f * i).at, 2.5f);
    const Pad still{};
    controls(&still);
    lane.original = raw(native::LastVehicle, {});
    last_t = next_check = -kWarmup;
}

// The drive: the vehicle is held on the curve, and the stick and the triggers say the same.
void steer(float t) {
    const Place at = coords(car);
    const Moment target = point(t), ahead = point(t + 0.12f);
    const float dx = (target.at.x - at.x) * 3, dy = (target.at.y - at.y) * 3;
    const float correction = 1 / std::max(std::hypot(dx, dy) / 8, 1.f);
    const float now_speed = std::hypot(target.vx, target.vy), next_speed = std::hypot(ahead.vx, ahead.vy);
    // A vehicle that stands keeps its heading.
    const float yaw = next_speed < 0.05f ? 0 : turn(std::atan2(-ahead.vx, ahead.vy) - heading_of(car));
    raw(native::SetEntityAngularVelocity, {car.a, car.b, 0, f(std::clamp(yaw * 9, -1.6f, 1.6f))});
    const float x = target.vx + dx * correction, y = target.vy + dy * correction;
    const float before = velocity(car, x, y);
    const float acceleration = (next_speed - now_speed) / 0.12f;
    const bool stands = now_speed < 0.05f && next_speed < 0.05f;
    Pad pad{};
    pad.left_trigger = stands ? 0.5f : std::clamp(-acceleration * 0.085f, 0.f, 0.9f);
    pad.right_trigger = stands ? 0 : std::clamp(0.28f + acceleration * 0.09f, 0.f, 1.f);
    pad.left_x = std::clamp(-yaw * 2, -1.f, 1.f);
    controls(&pad);
    if (t >= scene::kSeconds) return;
    const float force = as_float(raw(native::Impact, {car.a, car.b}).a), loss = driver_speed - before;
    driver_speed = std::hypot(x, y);
    if (in_contact && t - contact_at > 0.2f) in_contact = false;
    if (force > 0 && !in_contact) { in_contact = true; contact_at = t; contact_lost = 0; say("rush: contact at %.1f s, force %.1f", t, force); }
    float lost = loss;
    if (in_contact) { contact_lost += std::max(loss, 0.f); lost = contact_lost; }
    if (lost > 6 || (in_contact && lost > 4)) {
        disturbed = true;
        in_contact = false;
        say("rush: ROUTE DISTURBED at %.1f s, %.0f km/h lost", t, lost * 3.6f);
    }
}

void walk(float t, Place at, float dt, Place forward) {
    Pad pad{};
    const auto& look = scene::kLook;
    const float from = (look.size() > 1 ? look[1].t : 0) - 0.3f, to = (look.empty() ? 0 : look.back().t) + 0.5f;
    float to_heading = 0, to_pitch = 0;
    const bool looks = t >= from && t < to;
    if (looks) view(t + 0.27f, to_heading, to_pitch);
    const float yaw = hands.follow(looks, to_heading, to_pitch, dt, forward, pad);
    if (scene::kJumps && !hands.jumped
        && (at.x - scene::kJumpAt[0]) * scene::kJumpDirection[0] + (at.y - scene::kJumpAt[1]) * scene::kJumpDirection[1] >= 0) {
        hands.jumped = true;
        hands.jump = t;
        say("rush: jump at %.1f s", t);
    }
    if (hands.jumped && t - hands.jump < 0.23f) pad.buttons = kPadA;
    // One normal entry on the first turn in reach of the door.
    if (!hands.boards && t >= scene::kBoardFrom && t < scene::kBoardUntil && distance(at, kDoor) <= 1.35f) {
        hands.boards = true;
        hands.boarding = t;
        say("rush: gets in at %.1f s", t);
    }
    if (hands.boards && t - hands.boarding < 0.4f) pad.buttons |= kPadY;
    if (!hands.boards && t < scene::kBoardUntil) {
        const Place to_place = t >= scene::kBoardFrom ? kDoor : step(scene::kWalk, t + 0.35f);
        bool runs = running(t);
        const bool jumping = scene::kJumps && (!hands.jumped || t - hands.jump < 2.4f);
        float direction[2];
        const bool goes = heading(scene::kWalk, t, direction);
        // The one thing here that is ours and not WinMac's, in how the stick is held, not in the scene: a runner who
        // has reached the place the path asks for is not turned round to it. Ours reached it 0.3 s before the door
        // opens for boarding, turned, and lost a second and a half (1 January 2027); the run is let go instead until
        // the path has caught up. The path, its times, the door and the boarding window are the scene's own.
        const bool is_past = runs && goes && (to_place.x - at.x) * direction[0] + (to_place.y - at.y) * direction[1] < 0.4f;
        if (is_past) runs = false;
        go(me, at, to_place, runs, runs && jumping && goes ? direction : nullptr, yaw, pad);
        if (is_past) { pad.left_x = pad.left_y = 0; }
    }
    controls(&pad);
}

// Out of the vehicle, then along the last path.
bool out(float leave, float t, Place at, float dt) {
    Pad pad{};
    Place eye, forward;
    if (!camera(eye, forward)) return false;
    if (t < leave + 0.55f) pad.left_trigger = 0.5f;
    else if (t < leave + 1) pad.buttons = kPadY;
    else if (t > leave + 3) {
        float direction[2];
        const bool has = heading(scene::kLeave, t, direction);
        const float yaw = hands.follow(has, has ? std::atan2(-direction[0], direction[1]) : 0, -0.08f, dt, forward, pad);
        go(me, at, step(scene::kLeave, t + 0.35f), false, nullptr, yaw, pad);
    }
    controls(&pad);
    return true;
}

void write_down() {
    SYSTEMTIME day;
    GetLocalTime(&day);
    char name[64];
    std::snprintf(name, sizeof name, "rush-%02d%02d-%02d%02d%02d.csv", day.wMonth, day.wDay, day.wHour, day.wMinute, day.wSecond);
    std::FILE* file = std::fopen((own_folder() + name).c_str(), "w");
    const double lasted = measure_to - measure_from;
    const std::uint32_t count = frame_to - frame_from;
    if (file) {
        std::fprintf(file, "# %s version %d, %u frames in %.3f s, %.3f frames a second, disturbed %d\nseconds,frame,t\n", scene::kId, scene::kVersion, count, lasted,
            count / lasted, disturbed);
        for (const Frame& one : frames) std::fprintf(file, "%.6f,%u,%.3f\n", one.at, one.number, one.t);
        std::fclose(file);
    }
    say("rush: ENDED, %s v%d: %u frames in %.2f s, %.2f frames a second, disturbed %d, written %d (%s)", scene::kId, scene::kVersion, count, lasted, count / lasted,
        disturbed, file != nullptr, name);
}

// One turn of the played scene. Answers a reason to stop, or null.
const char* play(double now, std::uint32_t number) {
    density();
    const float elapsed = float(now - started), t = elapsed - kWarmup;
    const Place at = coords(me);
    const float last = last_t, dt = t - last;
    last_t = t;
    const auto uses = [] { return raw(native::GetVehiclePedIsUsing, {me.a, me.b, 0}) == car; };
    const float leave = scene::kLeave.empty() ? 1e9f : scene::kLeave.front().t;
    // The entry animation can put the player at the seat a few turns before the game says so.
    const float depart = scene::kDriveFrom - 0.2f;
    lights.advance(t);
    lane.reserve(me, car, scene::kBoardFrom - 4, depart, std::min(leave, scene::kSeconds), t);
    bool a_run_ends = last < scene::kBoardFrom && t >= scene::kBoardFrom;
    for (const auto& r : scene::kRun) a_run_ends |= last < r.to && t >= r.to;
    if (a_run_ends) reset_movement(me);
#ifdef TELLS_THE_DOOR
    static float told_door;
    if (t > 47 && t < 56 && std::abs(t - told_door) >= 0.25f) {
        told_door = t;
        const Place where = car.none() ? Place{} : coords(car), aim = point(t).at;
        const Two v = raw(native::GetEntityVelocity, {car.a, car.b, 0xFFFFFFFFull});
        say("rush: leave %.2f s: car at %.1f %.1f, %.1f m from the route, speed %.1f, uses %d, player at %.1f %.1f", t, where.x, where.y, distance(where, aim),
            std::hypot(as_float(v.a), as_float(v.a >> 32)), uses(), at.x, at.y);
    }
    if (t > 12 && t < 18.5f && std::abs(t - told_door) >= 0.25f) {
        told_door = t;
        const Two v = raw(native::GetEntityVelocity, {me.a, me.b, 0xFFFFFFFFull});
        say("rush: door %.2f s: %.2f m away, at %.1f %.1f %.1f, speed %.1f, uses %d, boards %d", t, distance(at, kDoor), at.x, at.y, at.z,
            std::hypot(as_float(v.a), as_float(v.a >> 32)), uses(), hands.boards);
    }
#endif
    Place target;
    if (t < depart) {
        Place eye, forward;
        if (!camera(eye, forward)) return "no gameplay camera";
        if (!hands.boards && t < scene::kBoardUntil && !(hands.jumped && t - hands.jump < 2.4f)
            && (flag(native::IsPedJumping, {me.a, me.b}) || flag(native::IsVaulting, {me.a, me.b})))
            return "the player jumped where the scene has no jump";
        // Sprint recoil can move the player almost 3 m back from the door after an ignored press: once more, from outside.
        if (!hands.retrying && t < scene::kBoardUntil && hands.boards && t - hands.boarding >= 0.6f && distance(at, kDoor) > 2.2f && !uses()) {
            hands.boards = false;
            hands.retrying = true;
            say("rush: back to the door at %.1f s", t);
        }
        walk(t, at, dt, forward);
        target = step(scene::kWalk, t);
    } else if (t < leave) {
        // Only a normal entry is driven: a forced one during the door's animation made the game write to a null address.
        if (last < scene::kDriveFrom && !uses()) {
            if (t >= scene::kDriveFrom) return "missed the driver's seat";
            const Pad still{};
            controls(&still);
        } else {
            steer(t);
        }
        target = point(t).at;
    } else {
        if (!out(leave, t, at, dt)) return "no gameplay camera";
        target = step(scene::kLeave, t);
    }
    if (t < scene::kSeconds && t >= next_check) {
        next_check = std::floor(t) + 1;
        Place eye, forward;
        if (!camera(eye, forward)) return "no gameplay camera";
        const bool in_car = uses(), driving = t >= scene::kDriveFrom && t < leave;
        const float off = distance(target, at), length = distance(forward, {});
        if (now - told > 5) { told = now; say("rush: %5.1f s, %.1f m from the route, in the car %d, %zu cars put away", t, off, in_car, lane.cleared.size()); }
        bool valid = length >= 0.99f && length <= 1.01f && distance(at, eye) <= 20 && visible(true) && (!driving || in_car) && (t < leave + 5 || !in_car);
        for (const float v : {at.x, at.y, at.z, eye.x, eye.y, eye.z}) valid &= std::abs(v) <= 100000;
        if (!valid) return "the scene went wrong";
        if (off > 10) { disturbed = true; say("rush: ROUTE DISTURBED at %.1f s, %.0f m from the route", t, off); }
    }
    // The measured seconds, counted in the engine's own frames (generated ones are unknown to it).
    if (t >= 0 && !measuring && !measured) { measuring = true; measure_from = now; frame_from = number; say("rush: measures"); }
    if (measuring) {
        frames.push_back({now - measure_from, number, t});
        if (now - measure_from >= scene::kSeconds) { measuring = false; measured = true; measure_to = now; frame_to = number; }
    }
    return nullptr;
}
}

extern "C" __declspec(dllexport) int script(const Script& game) {
    g_game_base = game.image;
    game_now = &game;
    call.bind(game.host);
    const double now = seconds();
    const std::uint32_t number = *reinterpret_cast<const volatile std::uint32_t*>(game.image + kFrameNumber);
    if (game.turn == 0) {
        phase = Phase::Settle;
        began = told = waiting = now;
        has_stable = has_settled = arrived = measuring = measured = disturbed = in_contact = false;
        sent_frame = 0; last_frame = number - 1;
        me = car = {};
        task = {};
        lights = {}; lane = {}; hands = {};
        driver_speed = 0;
        frames.clear();
        frames.reserve(8192);
        waits_for = nullptr;
        refused_call = 0;
        say("rush: begins, %s version %d, %.0f s", scene::kId, scene::kVersion, scene::kSeconds);
    }
    if (refused_call) { char why[80]; std::snprintf(why, sizeof why, "the game has no script call %016llx", (unsigned long long)refused_call); return fail(why); }
    const bool playing = *reinterpret_cast<const volatile std::uintptr_t*>(game.image + kPlayerPed) != 0;
    const bool first = number != last_frame;
    if (phase == Phase::Car) {
        // The order is taken by a script that has the vehicle type, and the same one hears the answer: every turn looks.
        if (!task.active) {
            if (now - waiting > 30) return fail("no script took the order for the vehicle");
            if (order_the_car()) { waiting = now; say("rush: the vehicle is ordered"); }
        } else {
            vise::NativeHandle made{};
            bool refused = false;
            const int is = scarlett::poll_async_entity_task(task, made, refused);
            if (is < 0) return fail(refused ? "the game refused the vehicle" : "the vehicle was not made");
            if (is > 0) {
                if (!made.valid()) return fail("the order gave no vehicle");
                car = {made.lo, made.hi};
                raw(native::LockState, {car.a, car.b, 1});
                raw(native::VehicleNeedsKeys, {car.a, car.b, 0});
                raw(native::VehicleNeverUnlocks, {car.a, car.b, 0});
                invincible(car, true);
                const Place at = coords(car);
                say("rush: the vehicle stands at %.1f %.1f %.1f", at.x, at.y, at.z);
                phase = Phase::Load;
                waiting = now;
                has_settled = false;
            }
        }
    }
    if (!first) return 1;
    last_frame = number;
    if (phase == Phase::Settle || phase == Phase::Sent) {
        if (!playing) { has_stable = false; return 1; }
        if (now - began > 120) { if (flag(native::IsPlayerTeleportActive)) raw(native::StopPlayerTeleport, {}); return fail("the start was not reached in 120 s"); }
        if (phase == Phase::Sent) {
            const std::uint32_t turns = number - sent_frame;
            if (turns < 3 || flag(native::IsPlayerTeleportActive) || player().none()) { has_stable = false; return 1; }
            const Place p = coords(player());
            if (std::hypot(p.x - kStart.x, p.y - kStart.y) <= 5) {
                if (!arrived) {
                    raw(native::UpdatePlayerTeleport, {0});
                    request_collision(kStart);
                    say("rush: at the start, %.1f %.1f %.1f", p.x, p.y, p.z);
                    arrived = true;
                }
                // The save's own transition holds the streaming for a while: until it lets go.
                const std::uint32_t focus = *reinterpret_cast<const volatile std::uint32_t*>(game.image + kFocusState);
                if (focus || !collision_loaded() || !visible(false) || flag(native::IsLoadSceneActive)) has_stable = false;
                else if (!has_stable) { has_stable = true; stable = now; }
                else if (now - stable >= 3) { prepare(); phase = Phase::Car; waiting = now; }
                return 1;
            }
            has_stable = false;
            if (turns < 60) return 1;
            say("rush: %u turns after the teleport the player is at %.1f %.1f %.1f", turns, p.x, p.y, p.z);
        } else {
            // The teleport needs the ground under the player, not a camera.
            if (!collision_loaded()) { has_stable = false; return 1; }
            if (!has_stable) { has_stable = true; stable = now; }
            if (now - stable < 5) return 1;
            has_stable = false;
        }
        say("rush: goes to the start");
        phase = Phase::Sent;
        sent_frame = number;
        arrived = false;
        const Two v = vector(kStart);
        raw(native::StartPlayerTeleport, {0, v.a, v.b, f(scene::kStartHeading), 0, 0, 0, 0, 0});
        return 1;
    }
    if (!playing || player() != me) return fail("the player left the game's world");
    if (phase == Phase::Car) { density(); return 1; }
    if (phase == Phase::Load) {
        density();
        const char* why = scene_wait();
        if (!why && !flag(native::HasCollisionLoadedAroundEntity, {car.a, car.b})) why = "collision around the vehicle";
        if (why) {
            if (!std::strcmp(why, "the gameplay camera") && waits_for != why) { Pad nudge{}; nudge.left_y = 0.5f; controls(&nudge); }
            has_settled = false;
            if (waits_for != why) { waits_for = why; say("rush: waits for %s", why); }
            if (now - waiting > 30) { char all[120]; std::snprintf(all, sizeof all, "30 s of waiting for %s", why); return fail(all); }
            return 1;
        }
        if (!has_settled) { has_settled = true; settled = now; const Pad still{}; controls(&still); return 1; }
        const double delay = now - settled;
        if (delay >= 1.35 && delay < 2.52) {
            // The weapon is put away.
            Pad pad{};
            pad.buttons = kPadLeftShoulder;
            pad.right_y = 1;
            controls(&pad);
        } else {
            const Pad still{};
            controls(&still);
            float to_heading, to_pitch;
            view(-kWarmup, to_heading, to_pitch);
            raw(native::SetCamRelative, {f(turn(to_heading - heading_of(player()))), f(to_pitch), f(0)});
        }
        if (delay < 4.5) return 1;
        started = now;
        phase = Phase::Play;
        say("rush: warm-up begins");
        return 1;
    }
    if (const char* why = play(now, number)) {
        char all[120];
        std::snprintf(all, sizeof all, "%s at %.1f s", why, last_t);
        return fail(all);
    }
    if (now - started < kWarmup + scene::kSeconds + kCooldown) return 1;
    release();
    write_down();
    return 0;
}
