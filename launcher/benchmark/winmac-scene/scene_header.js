// scene_header.js <scene.json> <out.hpp>: a WinMac benchmark scene (their docs/scenes.md, format 1) as numbers for
// scripts/rush.cpp. The file may be the server's answer ({id, version, scene, signature}) or the scene alone.
const fs = require("fs");
const [from, to] = process.argv.slice(2);
const read = JSON.parse(fs.readFileSync(from, "utf8"));
const s = read.scene ? (typeof read.scene === "string" ? JSON.parse(read.scene) : read.scene) : read;
if (s.format !== 1) throw new Error("not a scene of format 1");
const f = (n) => (Number.isInteger(n) ? n + ".0f" : n + "f");
const rows = (list) => (list || []).map((row) => "    {" + row.map(f).join(", ") + "},").join("\n");
const list = (type, name, values) => `inline const std::vector<${type}> ${name} = {\n${rows(values)}\n};`;
const [hour, minute] = s.clock.split(":").map(Number);
const jump = s.on_foot.jump;
fs.writeFileSync(to, `// Made by scene_header.js from ${s.id} version ${s.version} ("${s.name}"): not written by hand.
#pragma once
#include <cstdint>
#include <vector>
namespace scene {
struct Step { float t, x, y, z; };
struct Look { float t, heading, pitch; };
struct Span { float from, to; };
struct Point { float t, x, y, z, vx, vy; };
struct Signal { float t, x, y, from_x, from_y; };
inline constexpr char kId[] = "${s.id}";
inline constexpr int kVersion = ${s.version};
inline constexpr float kSeconds = ${f(s.seconds)};
inline constexpr int kHour = ${hour}, kMinute = ${minute};
inline constexpr char kWeather[] = "${s.weather}";
inline constexpr float kPeople = ${f(s.density.people)}, kVehicles = ${f(s.density.vehicles)};
inline constexpr float kStart[3] = {${s.start.at.map(f).join(", ")}};
inline constexpr float kStartHeading = ${f(s.start.heading)};
inline constexpr std::uint64_t kModel = ${s.vehicle.model}ULL;
inline constexpr float kVehicle[3] = {${s.vehicle.at.map(f).join(", ")}};
inline constexpr float kVehicleHeading = ${f(s.vehicle.heading)};
inline constexpr float kDoor[3] = {${s.vehicle.door.map(f).join(", ")}};
inline constexpr bool kJumps = ${jump ? "true" : "false"};
inline constexpr float kJumpAt[2] = {${(jump ? jump.at.slice(0, 2) : [0, 0]).map(f).join(", ")}};
inline constexpr float kJumpDirection[2] = {${(jump ? jump.direction : [0, 0]).map(f).join(", ")}};
inline constexpr float kBoardFrom = ${f(s.board.from)}, kBoardUntil = ${f(s.board.until)}, kDriveFrom = ${f(s.board.drive)};
${list("Step", "kWalk", s.on_foot.path)}
${list("Look", "kLook", s.on_foot.look)}
${list("Span", "kRun", s.on_foot.run)}
${list("Point", "kDrive", s.drive)}
${list("Signal", "kSignals", s.signals)}
${list("Step", "kLeave", s.leave)}
}
`);
console.log(`${to}: ${s.id} v${s.version}, ${s.seconds} s, ${s.drive.length} points of the drive`);
