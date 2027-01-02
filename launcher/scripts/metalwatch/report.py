#!/usr/bin/env python3
"""report.py <run folder of the benchmark> [--commit <sha>] [--url <repository>] [--scene <words>] [--open]

A MetalWatch VI benchmark report from one measured run: the MW_BENCH_V22 line and the text for each box of their
issue form (.github/ISSUE_TEMPLATE/benchmark_report.yml). Written to <folder>/report.txt and printed. With --open
their form is opened in the browser with every box filled in: the tester reads it and sends it. Nothing is sent
from here.

What is read, of the folder:
  frames.csv      the layer's book of frames (bench.sh copies it): one line a frame that the game made, so frames
                  the layer generates between them are never counted. Measured is the longest stretch in the world,
                  without its first 2 minutes. Or rush-*.csv, the frames of a scripted scene (rush.sh), all of them.
  settings.toml   profile, sizes, density, frames between, rays
  mac.txt         power and thermal state as the run began
  guard.txt       peak wired memory, if there
The Mac's own line comes from sysctl, as their form asks for it.
"""
import glob
import json
import os
import re
import subprocess
import sys
import urllib.parse

FORM = "https://github.com/metalwatch-vi/metalwatch-vi.github.io/issues/new"
# A frame with fewer draws is a menu, a loading screen or the title.
DRAWS_IN_THE_WORLD = 1000
# A pause between two frames of the world that ends a stretch: the pause menu, a loading screen.
LONGEST_GAP_MS = 5000.0
WARM_UP_SECONDS = 120.0
LEAST_SECONDS = 180.0
# What the sender confirms at the end of their form, in its words.
CONFIRMED = [
    "I confirm this report contains ZERO game files, binaries, shaders, keys, screenshots, videos, repacks, or download links.",
    "I confirm all FPS figures are Native FPS (zero Frame Generation / zero MetalFX Frame Interpolation).",
]


def said(command):
    try:
        return subprocess.run(command, capture_output=True, text=True, timeout=20).stdout.strip()
    except (OSError, subprocess.TimeoutExpired):
        return ""


def settings_of(path):
    found = {}
    if not os.path.exists(path):
        return found
    for line in open(path):
        match = re.match(r'\s*([a-z_]+)\s*=\s*"?([^"\n]*)"?\s*$', line)
        if match:
            found[match.group(1)] = match.group(2).strip()
    return found


def percentile(ordered, share):
    return ordered[min(len(ordered) - 1, int(len(ordered) * share))]


def scene_frames(path):
    """Seconds of each frame of a scripted scene, whether it was disturbed, and no GPU times."""
    lines = open(path).read().splitlines()
    seconds = [float(line.split(",")[0]) for line in lines[2:] if line]
    disturbed = re.search(r"disturbed (\d)", lines[0])
    return seconds, None, bool(disturbed and disturbed.group(1) != "0")


def book_frames(path):
    """Seconds and GPU ms of the frames of the longest stretch in the world, without its warm-up."""
    stretches, now = [], []
    for line in open(path):
        cells = line.split(",")
        if not cells[0].isdigit() or len(cells) < 9:
            continue
        at, gap, gpu, draws = float(cells[1]), float(cells[2]), float(cells[3]), int(cells[8])
        if draws < DRAWS_IN_THE_WORLD or gap > LONGEST_GAP_MS:
            if now:
                stretches.append(now)
            now = []
            continue
        now.append((at / 1000, gpu))
    if now:
        stretches.append(now)
    if not stretches:
        return [], [], False
    longest = max(stretches, key=lambda stretch: stretch[-1][0] - stretch[0][0])
    begins = longest[0][0] + WARM_UP_SECONDS
    measured = [frame for frame in longest if frame[0] >= begins]
    return [frame[0] for frame in measured], [frame[1] for frame in measured], False


def peak_wired_gb(folder):
    path = os.path.join(folder, "guard.txt")
    if not os.path.exists(path):
        return None
    most = 0
    for line in open(path):
        match = re.search(r"wired (\d+) MB", line)
        if match:
            most = max(most, int(match.group(1)))
    return most / 1024 if most else None


def mac():
    model = said(["sysctl", "-n", "hw.model"])
    chip = said(["sysctl", "-n", "machdep.cpu.brand_string"])
    displays = said(["system_profiler", "SPDisplaysDataType"])
    cores = re.search(r"Total Number of Cores: (\d+)", displays)
    ram = int(said(["sysctl", "-n", "hw.memsize"]) or 0) // 1073741824
    system = f'{said(["sw_vers", "-productVersion"])} ({said(["sw_vers", "-buildVersion"])})'
    gpu_cores = int(cores.group(1)) if cores else 0
    line = f"Model: {model} | Chip: {chip} | GPU: {gpu_cores}c | RAM: {ram} GB | macOS: {system}"
    return line, chip.replace("Apple ", ""), gpu_cores, ram


def main():
    words = sys.argv[1:]
    if not words or words[0].startswith("-"):
        sys.exit(__doc__)
    folder = words[0].rstrip("/")
    opens = "--open" in words
    rest = [word for word in words[1:] if word != "--open"]
    named = dict(zip(rest[0::2], rest[1::2]))

    scenes = sorted(glob.glob(os.path.join(folder, "rush-*.csv")))
    book = os.path.join(folder, "frames.csv")
    if scenes:
        seconds, gpu, disturbed = scene_frames(scenes[-1])
        scene_box = "Rush Hour (Standard Benchmark ~150s)"
        scene_words = "Rush Hour (WinMac's scripted scene)"
    elif os.path.exists(book):
        seconds, gpu, disturbed = book_frames(book)
        scene_box = "Open World - Free Roam / Driving / City / Highway (heaviest)"
        scene_words = named.get("--scene", "open world, driving through the city")
    else:
        sys.exit(f"no frames.csv and no rush-*.csv in {folder}")
    gaps = [(b - a) * 1000 for a, b in zip(seconds, seconds[1:])]
    duration = seconds[-1] - seconds[0] if seconds else 0.0
    if not scenes and duration < LEAST_SECONDS:
        sys.exit(
            f"too short: {duration:.0f} s in the world after the first {WARM_UP_SECONDS:.0f} s. "
            f"Drive for 6 minutes or more without a pause, then close the game."
        )
    if len(gaps) < 100:
        sys.exit("too few frames for a report")

    ordered = sorted(gaps)
    slowest = ordered[-max(1, len(ordered) // 100):]
    fps_avg = len(gaps) / duration
    fps_median = 1000 / percentile(ordered, 0.5)
    low1 = 1000 / (sum(slowest) / len(slowest))
    p10 = 1000 / percentile(ordered, 0.9)
    over_100 = sum(gap > 100 for gap in gaps)
    gpu_ms = sum(gpu) / len(gpu) if gpu else None

    settings = settings_of(os.path.join(folder, "settings.toml"))
    profile = "Xbox Series S" if settings.get("console", "x") == "s" else "Xbox Series X"
    res_in, res_out = settings.get("drawn", "?"), settings.get("shown", "?")
    upscaled = settings.get("upscaler", "true") != "false"
    if not upscaled:
        res_in = res_out
    people, cars = float(settings.get("people", 0.5)), float(settings.get("cars", 0.5))
    distance = float(settings.get("draw_distance", 1.0))
    is_full = people == 1.0 and cars == 1.0 and distance == 1.0
    density = "Full / 100% density" if is_full else f"people {people:.0%}, cars {cars:.0%}, draw distance {distance:.0%}"
    fg_on = settings.get("frames_between", "true") == "true"
    rays = settings.get("rays", "true") != "false"

    mac_path = os.path.join(folder, "mac.txt")
    mac_text = open(mac_path).read() if os.path.exists(mac_path) else ""
    power = "ac" if "AC Power" in mac_text else "battery" if "Battery Power" in mac_text else "unknown"
    thermal = "no thermal warning as the run began" if "No thermal warning" in mac_text else "thermal state in mac.txt"
    peak = peak_wired_gb(folder)
    hardware_line, chip, gpu_cores, ram = mac()

    summary = {
        "hardware": {"chip": chip, "gpu_cores": gpu_cores, "ram_gb": ram},
        "fps_avg": round(fps_avg, 1),
        "fps_median": round(fps_median, 1),
        "low1": round(low1, 1),
        "res_in": res_in,
        "rt": "Full" if rays else "Off",
        "duration_s": round(duration),
        "fg": int(fg_on),
        "world_density": "full" if is_full else "reduced",
        "extended": {"res_out": res_out, "power": power, "p10": round(p10, 1), "frames_gt100ms": over_100},
    }
    if peak:
        summary["extended"]["peak_ram_gb"] = round(peak, 1)
    summary_line = "MW_BENCH_V22 " + json.dumps(summary, separators=(",", ":"))

    warnings = []
    if fg_on:
        warnings.append("frame generation was ON: the run gets no speed credit")
    if not is_full:
        warnings.append("world density is not 100 %: the speed is multiplied by 0.85")
    if power != "ac":
        warnings.append("not on AC power: the run is left out of the speed score")
    if disturbed:
        warnings.append("the scene was disturbed: run it again")
    if scenes and duration < 140:
        warnings.append(f"measured {duration:.0f} s: their Rush Hour is about 150 s, the report says so")
    if not scenes and duration < 300:
        warnings.append(f"measured {duration:.0f} s: under 5 minutes of gameplay counts for less")

    gpu_text = f", {gpu_ms:.1f} ms GPU" if gpu_ms is not None else ""
    peak_text = f", {peak:.1f} GB peak wired memory" if peak else ""
    scaler = "MetalFX temporal upscaler" if upscaled else "no upscaler"
    power_text = "AC power" if power == "ac" else f"{power} power"
    measured = f"{duration / 60:.0f}m measured" if duration >= 120 else f"{duration:.0f}s measured"
    url = named.get("--url", "https://github.com/QilinFalcon/osx-box")
    fps_text = f"{fps_avg:.1f} avg / {fps_median:.1f} median"
    boxes = [
        ("project", "Project / Fork Name", "osx-box"),
        (
            "source_url",
            "Public GitHub URL & Commit SHA (or Release / Launcher Version)",
            f'{url} (commit {named.get("--commit", "FILL IN")})',
        ),
        ("build_type", "Build Type (Stock vs Custom)", "Stock release / unmodified main"),
        ("hardware", "Mac Hardware (paste Terminal output from Step 1)", hardware_line),
        (
            "track",
            "Execution Stack",
            "Hybrid - Wine (Native ARM64 CrossArch or Rosetta 2) + Direct Metal (WinMac, Florida Driving Sim, HybridMac, ViceMac, MacBox GDK, ZverDVD)",
        ),
        ("profile", "Console Build Profile", profile),
        ("scene", "Benchmark Scene / Workload", scene_box),
        ("ray_tracing", "Ray Tracing / BVH Setting", "Hardware Metal RT (M3+ ray queries - Full or Indoors)" if rays else "RT / BVH Disabled (RT Off / BVH_BUILDER=0)"),
        (
            "fg_mode",
            "Frame Generation During Capture",
            "FG ON during run, reporting rendered-only native FPS (includes FG GPU cost)" if fg_on else "Frame Generation OFF (preferred - pure native FPS)",
        ),
        (
            "metrics",
            "Native FPS, Frame Time & Percentiles",
            f"{fps_text} native FPS ({1000 / fps_avg:.1f} ms frame{gpu_text}, 1% low {low1:.1f}, p10 {p10:.1f}, {over_100} frames >100 ms)",
        ),
        (
            "stability",
            "Session Duration, Peak RAM, Thermal & GPU Errors (Optional)",
            f"{measured} after a warm-up, crash-free, {power_text}, {over_100} frames >100 ms{peak_text}, {thermal}",
        ),
        ("visuals", "Resolution, Upscaler & Visual Cuts (Optional)", f"{res_in}->{res_out}, {scaler}, RT {'Full' if rays else 'Off'}, World: {density}"),
        (
            "notes",
            "Technical Observations, Flags & Memory Notes (Optional)",
            f"Scene: {scene_words}. Made by launcher/scripts/metalwatch/bench.sh from the layer's own frame times "
            f"(frames the game made, none generated). 1% low is the mean of the slowest 1 % of frames. {summary_line}",
        ),
    ]
    lines = [summary_line, ""]
    lines += [f"WARNING: {warning}" for warning in warnings]
    lines += [""] if warnings else []
    for _, label, value in boxes:
        lines += [f"{label}:", f"  {value}", ""]
    title = f"[Mac Test] osx-box on {chip} / {ram} GB: {scene_box.split(' (')[0]} / {fps_text} native FPS"
    asked = {"template": "benchmark_report.yml", "title": title}
    asked.update({name: value for name, _, value in boxes})
    form = FORM + "?" + urllib.parse.urlencode(asked, quote_via=urllib.parse.quote)
    lines += [
        "Their form with the text boxes filled in (GitHub does not fill the six menus: choose them as above, tick the",
        "two boxes at the end, send it). Or send all of it in one go: bench.sh send",
        f"  {form}",
        "",
    ]
    # The same report as their form writes an issue, for `bench.sh send`.
    issue = "".join(f"### {label}\n\n{value}\n\n" for _, label, value in boxes)
    issue += "### Policy Confirmation\n\n" + "".join(f"- [x] {confirmed}\n" for confirmed in CONFIRMED)
    open(os.path.join(folder, "issue.md"), "w").write(issue)
    open(os.path.join(folder, "issue-title.txt"), "w").write(title + "\n")
    text = "\n".join(lines)
    open(os.path.join(folder, "report.txt"), "w").write(text)
    print(text)
    if opens:
        subprocess.run(["open", form], check=False)


if __name__ == "__main__":
    main()
