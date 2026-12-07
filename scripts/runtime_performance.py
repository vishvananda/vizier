#!/usr/bin/env python3
"""Run the immutable harness with platform-specific process measurements."""

from __future__ import annotations

import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import tempfile
from typing import Sequence
from card_agent_paths import ROOT


DEFAULT_BINARY = ROOT / "target/release/runtime_perf"
DEFAULT_OUTPUT = ROOT / "target/performance/runtime-performance.json"
TIME = Path("/usr/bin/time")

COUNTER_NAMES = {
    "maximum resident set size": "maximum_resident_set_size_bytes",
    "page reclaims": "page_reclaims",
    "page faults": "page_faults",
    "swaps": "swaps",
    "block input operations": "block_input_operations",
    "block output operations": "block_output_operations",
    "voluntary context switches": "voluntary_context_switches",
    "involuntary context switches": "involuntary_context_switches",
    "instructions retired": "instructions_retired",
    "cycles elapsed": "cycles_elapsed",
    "peak memory footprint": "peak_memory_footprint_bytes",
}

def time_command(counters: Path, arguments: Sequence[str], system: str | None = None) -> tuple[str, ...]:
    system = sys.platform if system is None else system
    if system == "darwin":
        flags = ("-l", "-p")
    elif system.startswith("linux"):
        flags = ("-f", "real %e\nuser %U\nsys %S\n%M maximum resident set size KiB\n"
                 "%F page faults\n%R page reclaims\n%w voluntary context switches\n%c involuntary context switches")
    else:
        raise ValueError(f"unsupported performance measurement platform: {system}")
    return (str(TIME), *flags, "-o", str(counters), *arguments)


def parse_time_counters(output: str, system: str = "darwin") -> dict[str, object]:
    darwin = system == "darwin"
    if not darwin and not system.startswith("linux"):
        raise ValueError(f"unsupported performance measurement platform: {system}")
    counters: dict[str, object] = {
        "schema": 1,
        "tool": "/usr/bin/time -lp" if darwin else "GNU /usr/bin/time -f",
    }
    for line in output.splitlines():
        duration = re.fullmatch(r"(real|user|sys)\s+([0-9.]+)", line.strip())
        if duration:
            key = "system_seconds" if duration.group(1) == "sys" else f"{duration.group(1)}_seconds"
            counters[key] = float(duration.group(2))
            continue
        value = re.fullmatch(r"\s*([0-9]+)\s+(.+?)\s*", line)
        if value and value.group(2) in COUNTER_NAMES:
            counters[COUNTER_NAMES[value.group(2)]] = int(value.group(1))
        elif value and not darwin and value.group(2) == "maximum resident set size KiB":
            counters["maximum_resident_set_size_bytes"] = int(value.group(1)) * 1024
    required = {
        "real_seconds",
        "user_seconds",
        "system_seconds",
        "maximum_resident_set_size_bytes",
    }
    hardware = {"instructions_retired", "cycles_elapsed", "peak_memory_footprint_bytes"}
    if darwin:
        required |= hardware
    else:
        counters["unavailable_measurements"] = sorted(hardware | {"instructions_per_cycle"})
    missing = sorted(required - counters.keys())
    if missing:
        raise ValueError(f"/usr/bin/time omitted counters: {', '.join(missing)}")
    if darwin:
        instructions = int(counters["instructions_retired"])
        cycles = int(counters["cycles_elapsed"])
        counters["instructions_per_cycle"] = instructions / cycles if cycles else 0.0
    return counters


def command_output(command: Sequence[str], root: Path = ROOT) -> str:
    result = subprocess.run(command, cwd=root, check=True, capture_output=True, text=True)
    return result.stdout.strip()


def sha256_file(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as source:
        for block in iter(lambda: source.read(1024 * 1024), b""):
            digest.update(block)
    return digest.hexdigest()


def enrich_report(report: dict[str, object], binary: Path, counters: str, root: Path = ROOT) -> None:
    report["measurement_driver_sha256"] = sha256_file(Path(__file__).resolve())
    status = command_output(("git", "status", "--porcelain"), root)
    report["source"] = {
        "revision": command_output(("git", "rev-parse", "HEAD"), root),
        "dirty": bool(status),
    }
    artifact = report["artifact"]
    assert isinstance(artifact, dict)
    artifact["executable"] = str(binary)
    artifact["executable_sha256"] = sha256_file(binary)
    report["machine"] = {
        "rustc": command_output(("rustc", "--version", "--verbose"), root),
        "operating_system": command_output(("uname", "-a"), root),
        "load": command_output(("uptime",), root),
    }
    report["process_counters"] = parse_time_counters(counters, sys.platform)


def run_profile(options: argparse.Namespace) -> None:
    binary = options.binary.resolve()
    if not binary.is_file():
        raise FileNotFoundError(f"build the immutable runtime harness first: {binary}")
    arguments = [str(binary), "--measurement-only"]
    if options.quick:
        arguments.append("--quick")
    if options.enforce_budgets:
        arguments.append("--enforce-budgets")
    if options.allocation_only:
        arguments.append("--allocation-only")
    if options.replay_samples is not None:
        arguments.extend(("--replay-samples", str(options.replay_samples)))
    if options.query_samples is not None:
        arguments.extend(("--query-samples", str(options.query_samples)))
    arguments.extend(("--workload", options.workload))
    if options.payment_cardpack is not None:
        arguments.extend(("--payment-cardpack", str(options.payment_cardpack.resolve())))

    with tempfile.TemporaryDirectory(prefix="vizier-runtime-performance-") as temporary:
        temporary_path = Path(temporary)
        report_path = temporary_path / "runtime.json"
        counters_path = temporary_path / "time.txt"
        arguments.extend(("--output", str(report_path)))
        subprocess.run(
            time_command(counters_path, arguments),
            check=True,
            cwd=options.source_root,
            env={**os.environ, "LC_ALL": "C"},
        )
        report = json.loads(report_path.read_text())
        enrich_report(report, binary, counters_path.read_text(), options.source_root)

    output = options.output.resolve()
    output.parent.mkdir(parents=True, exist_ok=True)
    output.write_text(json.dumps(report, indent=2) + "\n")


def parse_args(arguments: Sequence[str] | None = None) -> argparse.Namespace:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--source-root", type=Path, default=ROOT,
                        help="pinned candidate checkout used by the immutable harness")
    parser.add_argument("--binary", type=Path, default=DEFAULT_BINARY)
    parser.add_argument("--output", type=Path, default=DEFAULT_OUTPUT)
    parser.add_argument("--quick", action="store_true")
    parser.add_argument("--enforce-budgets", action="store_true")
    parser.add_argument("--allocation-only", action="store_true")
    parser.add_argument("--replay-samples", type=int)
    parser.add_argument("--query-samples", type=int)
    parser.add_argument("--payment-cardpack", type=Path)
    parser.add_argument(
        "--workload",
        choices=("all", "o2", "u100", "l200", "l200-conditions", "t500", "p32", "ptap", "c4", "x"),
        default="all",
    )
    options = parser.parse_args(arguments)
    if options.payment_cardpack is not None and options.workload not in ("all", "p32"):
        parser.error("--payment-cardpack requires native workload p32 or all")
    for name in ("replay_samples", "query_samples"):
        if getattr(options, name) is not None and getattr(options, name) <= 0:
            parser.error(f"--{name.replace('_', '-')} must be positive")
    return options


def main(arguments: Sequence[str] | None = None) -> int:
    run_profile(parse_args(arguments))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
