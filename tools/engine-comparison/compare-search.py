#!/usr/bin/env python3
"""Alternate two release executables and compare Search to the Cantrip in each."""

import argparse
from collections import Counter
import json
import os
from pathlib import Path
import platform
import subprocess

from run import ROOT, check_environment, digest, record_conditions, summarize


def measure(binaries, destination, deck_size, pairs, games, rounds, group_width=None):
    samples = {name: [] for name in binaries}
    expected = None
    for pair in range(pairs):
        for name in (reversed(binaries) if pair % 2 else binaries):
            prefix = destination / f"{deck_size}-{pair}-{name}"
            command = [
                binaries[name], "--games", str(games), "--rounds", str(rounds),
                "--deck-size", str(deck_size), "--search-only",
            ]
            if group_width is not None:
                command.extend(["--group-width", str(group_width)])
            with (
                record_conditions(prefix.with_suffix(".conditions.json")),
                prefix.with_suffix(".json").open("w") as stdout,
                prefix.with_suffix(".log").open("w") as stderr,
            ):
                subprocess.run(command, cwd=ROOT, check=True, stdout=stdout, stderr=stderr)
            report = json.loads(prefix.with_suffix(".json").read_text())
            if report.get("group_width") != group_width:
                raise ValueError(f"Unexpected search schedule at {prefix}")
            batch = report.pop("samples")
            if report["allocation_build"] or report["instruction_count_build"]:
                raise ValueError(f"Instrumented executable at {prefix}")
            if report["deck_size"] != deck_size or (expected is not None and report != expected):
                raise ValueError(f"Game or workload changed at {prefix}")
            counts = Counter((s["engine"], s["operation"], s["units"]) for s in batch)
            if counts != {("vizier", "raw_game_search", games): rounds,
                          ("cantrip", "raw_game", games): rounds}:
                raise ValueError(f"Expected equal --search-only workloads at {prefix}")
            if any(not s["cpu_nanoseconds"] for s in batch):
                raise ValueError(f"Missing thread CPU measurements at {prefix}")
            expected = report
            samples[name].extend(batch)

    results = {}
    for name, batch in samples.items():
        rows = summarize({"samples": batch}, {"samples": []})
        search = rows["vizier/raw_game_search"]["median_cpu_ns_per_unit"]
        cantrip = rows["cantrip/raw_game"]["median_cpu_ns_per_unit"]
        results[name] = {"search_over_cantrip": search / cantrip, "operations": rows}
        print(f"{deck_size} cards, {name}   Search {search / 1e6:.3f} ms   "
              f"Cantrip {cantrip / 1e6:.3f} ms   ratio {search / cantrip:.4f}", flush=True)
    return {"game": expected, "results": results}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--baseline", type=Path, required=True)
    parser.add_argument("--candidate", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--deck-sizes", nargs="+", type=int, default=[60, 240])
    parser.add_argument("--pairs", type=int, default=4)
    parser.add_argument("--group-width", type=int, help="Interleave this many independent Search games in both engines")
    parser.add_argument("--games", type=int, default=24)
    parser.add_argument("--rounds", type=int, default=3)
    args = parser.parse_args()
    if args.group_width is not None and args.group_width < 1:
        parser.error("Group width must be positive")
    if min(args.pairs, args.games, args.rounds, *args.deck_sizes) < 1:
        parser.error("All workload sizes must be positive")
    check_environment()
    os.environ.pop("CANTRIP_VERIFY", None)
    binaries = {"baseline": args.baseline.resolve(), "candidate": args.candidate.resolve()}
    args.output.mkdir(parents=True)
    summary = {
        "binary_sha256": {name: digest(binary) for name, binary in binaries.items()},
        "platform": platform.platform(),
        "libc": platform.libc_ver(),
        "affinity": sorted(os.sched_getaffinity(0)) if hasattr(os, "sched_getaffinity") else None,
        "pairs": args.pairs, "games": args.games, "rounds": args.rounds,
        "decks": {},
    }
    for size in args.deck_sizes:
        summary["decks"][size] = measure(
            binaries, args.output, size, args.pairs, args.games, args.rounds, args.group_width,
        )
        (args.output / "summary.json").write_text(json.dumps(summary, indent=2) + "\n")


if __name__ == "__main__":
    main()
