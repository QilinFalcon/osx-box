#!/usr/bin/env python3
"""report.py <benchmark run folder> [--host-run <folder>] [--commit <sha>] [--url <repository>]

A MetalWatch VI benchmark report from one measured run of local/tools/drive/rush.sh: the MW_BENCH_V22 line and the
text for each box of their issue form (.github/ISSUE_TEMPLATE/benchmark_report.yml). Written to <folder>/report.txt
and printed. Nothing is sent anywhere.

What is read: rush-*.csv (one line a frame: seconds since the scene began), settings.toml (profile, sizes, density,
frames between, rays), mac.txt (power and thermal state as the run began), book.csv if there (GPU ms by frame), and of
the host's run folder guard.txt (peak wired memory). The Mac's own line comes from sysctl, as their form asks for it.
"""
import glob
import json
import os
import re
import subprocess
import sys


def said(command):
    try:
        return subprocess.run(command, capture_output=True, text=True, timeout=20).stdout.strip()
    except (OSError, subprocess.TimeoutExpired):
        return ""


def settings_of(path):
    found = {}
    for line in open(path):
        match = re.match(r'\s*([a-z_]+)\s*=\s*"?([^"\n]*)"?\s*$', line)
        if match:
            found[match.group(1)] = match.group(2).strip()
    return found


def percentile(ordered, share):
    return ordered[min(len(ordered) - 1, int(len(ordered) * share))]


def frames_of(folder):
    files = sorted(glob.glob(os.path.join(folder, "rush-*.csv")))
    if not files:
        sys.exit(f"no rush-*.csv in {folder}")
    lines = open(files[-1]).read().splitlines()
    head = lines[0]
    rows = [line.split(",") for line in lines[2:] if line]
    seconds = [float(row[0]) for row in rows]
    numbers = [int(row[1]) for row in rows]
    return head, seconds, numbers


def gpu_ms_of(folder, numbers):
    book = os.path.join(folder, "book.csv")
    if not os.path.exists(book) or not numbers:
        return None
    first, last = numbers[0], numbers[-1]
    total, count = 0.0, 0
    for line in open(book):
        cells = line.split(",")
        if cells[0].isdigit() and first <= int(cells[0]) <= last:
            total += float(cells[3])
            count += 1
    return total / count if count else None


def peak_wired_gb(host_run):
    path = os.path.join(host_run, "guard.txt") if host_run else ""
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
    named = dict(zip(words[1::2], words[2::2]))
    host_run = named.get("--host-run")
    if not host_run:
        # rush.sh names the host's run folder after the set: <name>-<n> lies beside local/recordings/host-runs/<name>.
        name = re.sub(r"-\d+$", "", os.path.basename(folder))
        host_run = os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(folder))), "host-runs", name)

    head, seconds, numbers = frames_of(folder)
    gaps = [(b - a) * 1000 for a, b in zip(seconds, seconds[1:])]
    if len(gaps) < 100:
        sys.exit("too few frames for a report")
    duration = seconds[-1] - seconds[0]
    ordered = sorted(gaps)
    slowest = ordered[-max(1, len(ordered) // 100):]
    fps_avg = len(gaps) / duration
    fps_median = 1000 / percentile(ordered, 0.5)
    low1 = 1000 / (sum(slowest) / len(slowest))
    p10 = 1000 / percentile(ordered, 0.9)
    over_100 = sum(gap > 100 for gap in gaps)
    gpu_ms = gpu_ms_of(folder, numbers)
    disturbed = re.search(r"disturbed (\d)", head)

    settings = settings_of(os.path.join(folder, "settings.toml"))
    profile = "Xbox Series S" if settings.get("console", "x") == "s" else "Xbox Series X"
    res_in, res_out = settings.get("drawn", "?"), settings.get("shown", "?")
    upscaled = settings.get("upscaler", "true") != "false"
    if not upscaled:
        res_in = res_out
    people, cars = float(settings.get("people", 0.5)), float(settings.get("cars", 0.5))
    distance = float(settings.get("draw_distance", 1.0))
    is_full = people == 1.0 and cars == 1.0 and distance == 1.0
    density = "full" if is_full else f"people {people:.0%}, cars {cars:.0%}, draw distance {distance:.0%}"
    fg_on = settings.get("frames_between", "true") == "true"
    rays = settings.get("rays", "true") != "false"

    mac_text = open(os.path.join(folder, "mac.txt")).read() if os.path.exists(os.path.join(folder, "mac.txt")) else ""
    power = "ac" if "AC Power" in mac_text else "battery" if "Battery Power" in mac_text else "unknown"
    thermal = "no thermal warning recorded as the run began" if "No thermal warning" in mac_text else "see mac.txt"
    peak = peak_wired_gb(host_run)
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

    warnings = []
    if fg_on:
        warnings.append("frame generation was ON: the run gets no speed credit")
    if not is_full:
        warnings.append("world density is not 100 %: the speed is multiplied by 0.85")
    if power != "ac":
        warnings.append("not on AC power: the run is left out of the speed score")
    if disturbed and disturbed.group(1) != "0":
        warnings.append("the scene was disturbed: run it again")
    if duration < 140:
        warnings.append(f"measured {duration:.0f} s: their Rush Hour is about 150 s, say so in the report")

    gpu_text = f", {gpu_ms:.1f} ms GPU" if gpu_ms is not None else ""
    peak_text = f", {peak:.1f} GB peak wired memory" if peak else ""
    scaler = "MetalFX temporal upscaler" if upscaled else "no upscaler"
    boxes = [
        ("Project / Fork Name", "osx-box"),
        ("Public GitHub URL & Commit SHA", f'{named.get("--url", "https://github.com/QilinFalcon/osx-box")} (commit {named.get("--commit", "FILL IN")})'),
        ("Build Type", "Stock release / unmodified main"),
        ("Mac Hardware", hardware_line),
        ("Execution Stack", "Hybrid - Wine (Native ARM64 CrossArch) + Direct Metal"),
        ("Console Build Profile", profile),
        ("Benchmark Scene / Workload", f"Rush Hour (Standard Benchmark), measured {duration:.0f} s"),
        ("Ray Tracing / BVH Setting", "Hardware Metal RT (M3+ ray queries - Full or Indoors)" if rays else "RT / BVH Disabled"),
        ("Frame Generation During Capture", "FG ON during run" if fg_on else "Frame Generation OFF (preferred - pure native FPS)"),
        (
            "Native FPS, Frame Time & Percentiles",
            f"{fps_avg:.1f} avg / {fps_median:.1f} median native FPS ({1000 / fps_avg:.1f} ms frame{gpu_text}, "
            f"1% low {low1:.1f}, p10 {p10:.1f}, {over_100} frames >100 ms)",
        ),
        (
            "Session Duration, Peak RAM, Thermal & GPU Errors",
            f"{duration:.0f} s measured after a warm-up run of the same scene, {power.upper() if power == 'ac' else power} power, "
            f"{over_100} frames >100 ms{peak_text}, {thermal}",
        ),
        ("Resolution, Upscaler & Visual Cuts", f"{res_in}->{res_out}, {scaler}, RT {'Full' if rays else 'Off'}, World: {density}"),
        ("Technical Observations", "1% low is the mean of the slowest 1 % of frames; p10 is the 10th percentile of frame rates."),
    ]
    lines = ["MW_BENCH_V22 " + json.dumps(summary, separators=(",", ":")), ""]
    lines += [f"WARNING: {warning}" for warning in warnings]
    lines += [""] if warnings else []
    for label, value in boxes:
        lines += [f"{label}:", f"  {value}", ""]
    text = "\n".join(lines)
    open(os.path.join(folder, "report.txt"), "w").write(text)
    print(text)


if __name__ == "__main__":
    main()
