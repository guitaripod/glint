#!/usr/bin/env python3
"""Benchmark glint wall time, peak RSS and GLINT_TRACE stage timestamps.

Each sample is a fresh process. Peak RSS comes from VmHWM in
/proc/<pid>/status, polled every 2 ms while the process is alive: glint runs
are too short for a single post-exit reading to be reliable. Stage values are
the millisecond timestamps glint prints with GLINT_TRACE=1, with the last
occurrence of each stage winning. Preset modes must print encoded and saved;
glint 0.2.2 prints captured only on the region path, so that stage is reported
when present and left blank otherwise.
"""

import argparse
import csv
import json
import math
import os
import re
import subprocess
import sys
import threading
import time
from dataclasses import dataclass
from datetime import datetime, timezone
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parents[1]
STAGE_PATTERN = re.compile(
    r"^glint: stage (?P<stage>[a-z][a-z-]*) at (?P<milliseconds>\d+) ms$"
)
RSS_POLL_SECONDS = 0.002
REGION_RUNS = 3
REGION_TIMEOUT_SECONDS = 5.0
TERMINATE_TIMEOUT_SECONDS = 2.0
AREA_RECT = "0,0,500,350"
REGION_RECT = "400,300,500,350"
PRESET_REQUIRED_STAGES = ("encoded", "saved")
MODE_ORDER = ("area", "screen", "full", "region")
MODE_LABELS = {
    "area": "area 500x350",
    "screen": "screen",
    "full": "full workspace",
    "region": "region (overlay)",
}
MODE_METRICS = {
    "area": ("wall_ms", "peak_rss_mb", "captured_ms", "encoded_ms"),
    "screen": ("wall_ms", "peak_rss_mb", "captured_ms", "encoded_ms"),
    "full": ("wall_ms", "peak_rss_mb", "captured_ms", "encoded_ms"),
    "region": ("wall_ms", "peak_rss_mb", "captured_ms", "presented_ms"),
}
TABLE_METRICS = (
    ("wall_ms", "Wall ms"),
    ("peak_rss_mb", "Peak RSS MB"),
    ("captured_ms", "Capture stage ms"),
    ("encoded_ms", "Encode stage ms"),
    ("presented_ms", "Presented stage ms"),
)


class BenchError(RuntimeError):
    """A benchmark precondition or a measured run failed."""


@dataclass
class Sample:
    mode: str
    kind: str
    index: int
    wall_ms: float
    peak_rss_mb: float | None
    stages: dict
    failure: str | None = None


class TraceReader(threading.Thread):
    """Drain stderr continuously so a full pipe can never stall glint."""

    def __init__(self, stream):
        super().__init__(daemon=True)
        self._stream = stream
        self._lock = threading.Lock()
        self._lines = []
        self._stages = {}
        self.presented = threading.Event()

    def run(self):
        for line in self._stream:
            text = line.rstrip("\n")
            with self._lock:
                self._lines.append(text)
            match = STAGE_PATTERN.match(text.strip())
            if not match:
                continue
            stage = match.group("stage")
            milliseconds = int(match.group("milliseconds"))
            with self._lock:
                self._stages[stage] = milliseconds
            if stage == "presented":
                self.presented.set()

    def snapshot_stages(self):
        with self._lock:
            return dict(self._stages)

    def snapshot_output(self):
        with self._lock:
            return "\n".join(self._lines)


def read_peak_rss_mb(pid):
    try:
        status = Path(f"/proc/{pid}/status").read_text()
    except OSError:
        return None
    for line in status.splitlines():
        if line.startswith("VmHWM:"):
            parts = line.split()
            if len(parts) >= 2:
                try:
                    return int(parts[1]) / 1024.0
                except ValueError:
                    return None
    return None


def stop_process(process, force=False):
    if process.poll() is not None:
        return
    if force:
        process.kill()
    else:
        process.terminate()
    try:
        process.wait(timeout=TERMINATE_TIMEOUT_SECONDS)
    except subprocess.TimeoutExpired:
        process.kill()
        process.wait(timeout=TERMINATE_TIMEOUT_SECONDS)


def stderr_tail(reader, lines=8):
    text = reader.snapshot_output().strip()
    if not text:
        return "<no stderr>"
    return "\n".join(text.splitlines()[-lines:])


def preset_command(binary, mode, out_path):
    arguments = {
        "area": ["area", AREA_RECT],
        "screen": ["screen"],
        "full": ["full"],
    }[mode]
    return [
        str(binary),
        *arguments,
        "-o",
        str(out_path),
        "--no-copy",
        "--no-notify",
    ]


def run_preset(binary, mode, kind, index, out_path, environment):
    command = preset_command(binary, mode, out_path)
    process = subprocess.Popen(
        command,
        stdout=subprocess.DEVNULL,
        stderr=subprocess.PIPE,
        text=True,
        bufsize=1,
        env=environment,
    )
    reader = TraceReader(process.stderr)
    reader.start()
    started = time.monotonic()
    peak = None
    while True:
        value = read_peak_rss_mb(process.pid)
        if value is not None and (peak is None or value > peak):
            peak = value
        returncode = process.poll()
        if returncode is not None:
            break
        time.sleep(RSS_POLL_SECONDS)
    process.wait()
    wall_ms = (time.monotonic() - started) * 1000.0
    reader.join(timeout=2.0)
    stages = reader.snapshot_stages()
    failure = None
    if returncode != 0:
        failure = f"exit {returncode}: {stderr_tail(reader)}"
    missing = [stage for stage in PRESET_REQUIRED_STAGES if stage not in stages]
    if missing:
        reason = f"missing stage line(s): {', '.join(missing)}"
        failure = f"{failure}; {reason}" if failure else reason
    sample = Sample(
        mode=mode,
        kind=kind,
        index=index,
        wall_ms=wall_ms,
        peak_rss_mb=peak,
        stages=stages,
        failure=failure,
    )
    if failure:
        raise BenchError(
            f"{mode} {kind} run {index} failed ({failure})"
        )
    return sample


def run_region(binary, kind, index, environment):
    region_environment = environment.copy()
    region_environment["GLINT_SELECT"] = REGION_RECT
    command = [
        str(binary),
        "region",
        "--no-copy",
        "--no-save",
        "--no-notify",
    ]
    process = subprocess.Popen(
        command,
        stdout=subprocess.DEVNULL,
        stderr=subprocess.PIPE,
        text=True,
        bufsize=1,
        env=region_environment,
    )
    reader = TraceReader(process.stderr)
    reader.start()
    started = time.monotonic()
    deadline = started + REGION_TIMEOUT_SECONDS
    peak = None
    failure = None
    while True:
        value = read_peak_rss_mb(process.pid)
        if value is not None and (peak is None or value > peak):
            peak = value
        if reader.presented.is_set():
            wall_ms = (time.monotonic() - started) * 1000.0
            break
        returncode = process.poll()
        if returncode is not None:
            wall_ms = (time.monotonic() - started) * 1000.0
            failure = f"exit {returncode} before presented: {stderr_tail(reader)}"
            break
        now = time.monotonic()
        if now >= deadline:
            wall_ms = (now - started) * 1000.0
            failure = f"timeout after {REGION_TIMEOUT_SECONDS:.1f} s waiting for presented"
            break
        time.sleep(RSS_POLL_SECONDS)
    stop_process(process, force=failure is not None)
    reader.join(timeout=2.0)
    stages = reader.snapshot_stages()
    if failure is None and "presented" not in stages:
        failure = "missing stage line: presented"
    return Sample(
        mode="region",
        kind=kind,
        index=index,
        wall_ms=wall_ms,
        peak_rss_mb=peak,
        stages=stages,
        failure=failure,
    )


def percentile(values, fraction):
    ordered = sorted(values)
    if not ordered:
        return None
    if len(ordered) == 1:
        return ordered[0]
    position = (len(ordered) - 1) * fraction
    lower = math.floor(position)
    upper = math.ceil(position)
    if lower == upper:
        return ordered[lower]
    weight = position - lower
    return ordered[lower] * (1.0 - weight) + ordered[upper] * weight


def summarize(values):
    numbers = [value for value in values if value is not None]
    if not numbers:
        return None
    return {
        "n": len(numbers),
        "median": round(percentile(numbers, 0.50), 3),
        "p95": round(percentile(numbers, 0.95), 3),
        "min": round(min(numbers), 3),
        "max": round(max(numbers), 3),
    }


def metric_value(sample, metric):
    if metric == "wall_ms":
        return sample.wall_ms
    if metric == "peak_rss_mb":
        return sample.peak_rss_mb
    if metric.endswith("_ms"):
        return sample.stages.get(metric[:-3])
    raise BenchError(f"unknown metric {metric}")


def measured_by_mode(samples, mode):
    return [
        sample
        for sample in samples
        if sample.mode == mode and sample.kind == "measured" and sample.failure is None
    ]


def build_summary(args, binary, version, samples):
    modes = {}
    for mode in MODE_ORDER:
        if mode == "region" and not args.region:
            continue
        selected = measured_by_mode(samples, mode)
        metrics = {}
        for metric in MODE_METRICS[mode]:
            stats = summarize([metric_value(sample, metric) for sample in selected])
            if stats is not None:
                metrics[metric] = stats
        modes[mode] = {
            "label": MODE_LABELS[mode],
            "runs": len(selected),
            "metrics": metrics,
        }
    failures = [
        {
            "mode": sample.mode,
            "kind": sample.kind,
            "index": sample.index,
            "reason": sample.failure,
        }
        for sample in samples
        if sample.failure is not None
    ]
    summary = {
        "generated_at": datetime.now(timezone.utc).isoformat(timespec="seconds"),
        "binary": {
            "path": str(binary),
            "version": version,
        },
        "config": {
            "runs": args.runs,
            "warmup": args.warmup,
            "region": args.region,
            "region_runs": REGION_RUNS if args.region else 0,
            "area_rect": AREA_RECT,
            "region_rect": REGION_RECT,
            "rss_poll_ms": RSS_POLL_SECONDS * 1000.0,
            "region_timeout_s": REGION_TIMEOUT_SECONDS,
        },
        "modes": modes,
        "failures": failures,
        "observations": build_observations(modes),
    }
    return summary


def median_of(summary, mode, metric):
    entry = summary.get(mode, {}).get("metrics", {}).get(metric)
    return entry["median"] if entry else None


def build_observations(modes):
    notes = []
    for mode in ("area", "screen", "full"):
        entry = modes.get(mode)
        if entry and entry["runs"] and "captured_ms" not in entry["metrics"]:
            notes.append(
                f"{mode} did not emit a captured stage; capture ms unavailable"
            )
    full_rss = modes.get("full", {}).get("metrics", {}).get("peak_rss_mb", {}).get("median")
    other_rss = [
        modes.get(mode, {}).get("metrics", {}).get("peak_rss_mb", {}).get("median")
        for mode in ("area", "screen")
    ]
    other_rss = [value for value in other_rss if value]
    if full_rss and other_rss:
        ratio = full_rss / max(other_rss)
        if ratio >= 2.0:
            notes.append(
                f"full peak RSS is {ratio:.1f}x the largest of area and screen"
            )
    region_presented = median_of(modes, "region", "presented_ms")
    area_wall = median_of(modes, "area", "wall_ms")
    if region_presented and area_wall:
        ratio = region_presented / area_wall
        if ratio >= 2.0:
            notes.append(
                f"region presented stage is {ratio:.1f}x the area wall time"
            )
    region_wall = median_of(modes, "region", "wall_ms")
    if region_wall and region_presented:
        overhead = region_wall - region_presented
        notes.append(
            f"region wall exceeds its presented stage by {overhead:.1f} ms "
            f"(process spawn, polling and termination)"
        )
    return notes


def format_cell(entry):
    if not entry:
        return "—"
    return (
        f"{entry['median']:.1f} / {entry['p95']:.1f} / "
        f"{entry['min']:.1f}–{entry['max']:.1f}"
    )


def format_table(summary):
    headers = ["Mode", "Runs"]
    headers.extend(
        f"{label} (median / p95 / min–max)" for _, label in TABLE_METRICS
    )
    lines = [
        "| " + " | ".join(headers) + " |",
        "| " + " | ".join(["---", "---:"] + ["---:"] * len(TABLE_METRICS)) + " |",
    ]
    for mode in MODE_ORDER:
        if mode not in summary["modes"]:
            continue
        entry = summary["modes"][mode]
        cells = [entry["label"], str(entry["runs"])]
        for metric, _ in TABLE_METRICS:
            cells.append(format_cell(entry["metrics"].get(metric)))
        lines.append("| " + " | ".join(cells) + " |")
    return "\n".join(lines)


def write_csv(path, samples):
    headers = [
        "mode",
        "kind",
        "index",
        "wall_ms",
        "peak_rss_mb",
        "captured_ms",
        "encoded_ms",
        "saved_ms",
        "presented_ms",
        "bus_connected_ms",
        "preset_enter_ms",
        "before_present_ms",
        "editing_ms",
        "failure",
        "stages_json",
    ]
    with path.open("w", newline="") as handle:
        writer = csv.writer(handle)
        writer.writerow(headers)
        for sample in samples:
            writer.writerow(
                [
                    sample.mode,
                    sample.kind,
                    sample.index,
                    f"{sample.wall_ms:.3f}",
                    "" if sample.peak_rss_mb is None else f"{sample.peak_rss_mb:.3f}",
                    stage_cell(sample, "captured"),
                    stage_cell(sample, "encoded"),
                    stage_cell(sample, "saved"),
                    stage_cell(sample, "presented"),
                    stage_cell(sample, "bus-connected"),
                    stage_cell(sample, "preset-enter"),
                    stage_cell(sample, "before-present"),
                    stage_cell(sample, "editing"),
                    sample.failure or "",
                    json.dumps(sample.stages, sort_keys=True),
                ]
            )


def stage_cell(sample, stage):
    value = sample.stages.get(stage)
    return "" if value is None else str(value)


def build_release(binary):
    print(f"bench: building {binary} with cargo", file=sys.stderr)
    try:
        result = subprocess.run(
            ["cargo", "build", "--release"],
            cwd=REPO_ROOT,
            capture_output=True,
            text=True,
        )
    except FileNotFoundError as error:
        raise BenchError(
            "cargo is not installed; use --no-build with an existing binary"
        ) from error
    if result.returncode != 0:
        tail = "\n".join((result.stderr or result.stdout).splitlines()[-15:])
        raise BenchError(f"cargo build --release failed:\n{tail}")


def binary_version(binary):
    if not binary.is_file():
        raise BenchError(f"binary not found: {binary}")
    try:
        result = subprocess.run(
            [str(binary), "--version"],
            capture_output=True,
            text=True,
            timeout=10.0,
        )
    except OSError as error:
        raise BenchError(f"cannot execute {binary}: {error}") from error
    if result.returncode != 0:
        message = (result.stderr or result.stdout).strip()
        raise BenchError(f"{binary} --version failed: {message}")
    version = result.stdout.strip()
    if not version:
        raise BenchError(f"{binary} --version printed nothing")
    return version


def execute(args):
    binary = Path(args.binary).expanduser()
    if not binary.is_absolute():
        binary = (Path.cwd() / binary).resolve()
    if not args.no_build:
        build_release(binary)
    version = binary_version(binary)
    print(f"bench: {version} at {binary}", file=sys.stderr)
    out_dir = Path(args.out).expanduser().resolve()
    out_dir.mkdir(parents=True, exist_ok=True)
    image_path = out_dir / "out.png"
    image_path.unlink(missing_ok=True)
    environment = os.environ.copy()
    environment["GLINT_TRACE"] = "1"

    samples = []
    for mode in ("area", "screen", "full"):
        print(
            f"bench: {MODE_LABELS[mode]} — {args.runs} runs, "
            f"{args.warmup} warmup",
            file=sys.stderr,
        )
        for warmup_index in range(args.warmup):
            run_preset(binary, mode, "warmup", warmup_index, image_path, environment)
        for run_index in range(1, args.runs + 1):
            samples.append(
                run_preset(binary, mode, "measured", run_index, image_path, environment)
            )

    if args.region:
        print(
            f"bench: {MODE_LABELS['region']} — {REGION_RUNS} runs, "
            f"{args.warmup} warmup, {REGION_TIMEOUT_SECONDS:.0f} s timeout",
            file=sys.stderr,
        )
        for warmup_index in range(args.warmup):
            sample = run_region(binary, "warmup", warmup_index, environment)
            samples.append(sample)
            if sample.failure:
                print(
                    f"bench: region warmup {warmup_index} failed: {sample.failure}",
                    file=sys.stderr,
                )
        for run_index in range(1, REGION_RUNS + 1):
            sample = run_region(binary, "measured", run_index, environment)
            samples.append(sample)
            if sample.failure:
                print(
                    f"bench: region run {run_index} failed: {sample.failure}",
                    file=sys.stderr,
                )

    summary = build_summary(args, binary, version, samples)
    missing_capture = [
        mode
        for mode in ("area", "screen", "full")
        if mode in summary["modes"]
        and summary["modes"][mode]["runs"]
        and "captured_ms" not in summary["modes"][mode]["metrics"]
    ]
    if missing_capture:
        print(
            "bench: warning: no captured stage from "
            f"{', '.join(missing_capture)}; capture ms left blank",
            file=sys.stderr,
        )
    csv_path = out_dir / "raw.csv"
    write_csv(csv_path, samples)
    summary_path = out_dir / "summary.json"
    if args.json:
        summary_path.write_text(json.dumps(summary, indent=2, sort_keys=True) + "\n")
    table = format_table(summary)
    print(table)
    print(f"bench: raw samples in {csv_path}", file=sys.stderr)
    if args.json:
        print(f"bench: summary in {summary_path}", file=sys.stderr)
    failures = summary["failures"]
    if failures:
        print(
            f"bench: error: {len(failures)} run(s) failed; "
            f"first: {failures[0]['reason']}",
            file=sys.stderr,
        )
        return 1
    return 0


def positive_int(value):
    number = int(value)
    if number < 1:
        raise argparse.ArgumentTypeError("must be at least 1")
    return number


def non_negative_int(value):
    number = int(value)
    if number < 0:
        raise argparse.ArgumentTypeError("must be zero or greater")
    return number


def parse_args(argv=None):
    parser = argparse.ArgumentParser(
        description="Benchmark glint wall time, peak RSS and GLINT_TRACE stages."
    )
    parser.add_argument(
        "--binary",
        default=str(REPO_ROOT / "target" / "release" / "glint"),
        help="glint binary to benchmark (default: target/release/glint)",
    )
    parser.add_argument(
        "--runs",
        type=positive_int,
        default=15,
        help="measured runs per preset mode (default: 15)",
    )
    parser.add_argument(
        "--warmup",
        type=non_negative_int,
        default=2,
        help="discarded warmup runs per mode (default: 2)",
    )
    parser.add_argument(
        "--out",
        default="/tmp/glint-bench",
        help="directory for out.png, raw.csv and summary.json (default: /tmp/glint-bench)",
    )
    parser.add_argument(
        "--no-build",
        action="store_true",
        help="use --binary as-is instead of running cargo build --release",
    )
    region = parser.add_mutually_exclusive_group()
    region.add_argument(
        "--region",
        dest="region",
        action="store_true",
        default=True,
        help="also measure the region overlay (default: on, 3 runs)",
    )
    region.add_argument(
        "--no-region",
        dest="region",
        action="store_false",
        help="skip the region overlay",
    )
    parser.add_argument(
        "--json",
        action="store_true",
        help="also write summary.json next to raw.csv",
    )
    return parser.parse_args(argv)


def main(argv=None):
    args = parse_args(argv)
    try:
        return execute(args)
    except BenchError as error:
        print(f"bench: error: {error}", file=sys.stderr)
        return 1
    except KeyboardInterrupt:
        print("bench: interrupted", file=sys.stderr)
        return 130


if __name__ == "__main__":
    sys.exit(main())
