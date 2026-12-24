#!/usr/bin/env python3
"""Alternate preserved release binaries to compare two revisions in one session."""
import argparse
from datetime import datetime, timezone
import json
import os
from pathlib import Path
import platform
import statistics
import subprocess

from run import ROOT, OTHER, check_environment, digest, output, record_conditions, repository, summarize


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for revision in ["before", "after"]:
        parser.add_argument(f"--{revision}-revision", required=True)
        for mode in ["timing", "allocations"]:
            parser.add_argument(f"--{revision}-{mode}", type=Path, required=True)
    parser.add_argument("--deck-size", type=int, default=60)
    parser.add_argument("--games", type=int, default=20)
    parser.add_argument("--pairs", type=int, default=7)
    parser.add_argument("--branches", type=int, default=10)
    parser.add_argument("--output", type=Path, required=True)
    args = parser.parse_args()
    check_environment()
    assert min(args.games, args.pairs, args.branches) > 0
    destination = args.output.resolve()
    destination.mkdir(parents=True, exist_ok=True)
    binaries = {revision: {mode: getattr(args, f"{revision}_{mode}").resolve()
                           for mode in ["timing", "allocations"]}
                for revision in ["before", "after"]}
    metadata = {
        "started_utc": datetime.now(timezone.utc).isoformat(),
        "vizier": repository(ROOT), "cantrip": repository(OTHER),
        "revisions": {revision: output("git", "rev-parse", getattr(args, f"{revision}_revision"))
                      for revision in binaries},
        "binaries": {revision: {mode: digest(path) for mode, path in modes.items()}
                     for revision, modes in binaries.items()},
        "rustc": output("rustc", "-Vv"), "platform": platform.platform(),
        "cpu": output("sysctl", "-n", "machdep.cpu.brand_string"),
        "load_average_at_start": os.getloadavg(),
        "parameters": {key: getattr(args, key) for key in ["deck_size", "games", "pairs", "branches"]},
        "method": "Alternate before/after processes; each process warms up, verifies the complete game and traversal, then measures one round. Allocator builds run separately and are not timing evidence.",
    }
    (destination / "metadata.json").write_text(json.dumps(metadata, indent=2) + "\n")
    env = os.environ.copy()
    env.pop("CANTRIP_VERIFY", None)
    timings = {}
    runs = {revision: [] for revision in binaries}
    for pair in range(args.pairs):
        order = ["before", "after"] if pair % 2 == 0 else ["after", "before"]
        for revision in order:
            path = destination / f"{revision}-timing-{pair}.json"
            command = [str(binaries[revision]["timing"]), "--games", str(args.games),
                       "--rounds", "1", "--branches", str(args.branches),
                       "--deck-size", str(args.deck_size)]
            with (
                record_conditions(destination / f"{revision}-timing-{pair}-conditions.json"),
                path.open("w") as stdout,
                (destination / f"{revision}-timing-{pair}.log").open("w") as stderr,
            ):
                subprocess.run(command, stdout=stdout, stderr=stderr, cwd=ROOT, env=env, check=True)
            result = json.loads(path.read_text())
            assert not result["allocation_build"]
            runs[revision].append(result)
            print(f"Pair {pair + 1}/{args.pairs}: {revision} complete", flush=True)
    for revision in binaries:
        timing = dict(runs[revision][0])
        timing["samples"] = [sample for run in runs[revision] for sample in run["samples"]]
        path = destination / f"{revision}-allocations.json"
        command = [str(binaries[revision]["allocations"]), "--games", "2", "--rounds", "1",
                   "--branches", "2", "--deck-size", str(args.deck_size)]
        with path.open("w") as stdout, (destination / f"{revision}-allocations.log").open("w") as stderr:
            subprocess.run(command, stdout=stdout, stderr=stderr, cwd=ROOT, env=env, check=True)
        allocations = json.loads(path.read_text())
        assert allocations["allocation_build"]
        timings[revision] = summarize(timing, allocations)
    ratios = {}
    for key in timings["before"]:
        samples = []
        cpu_samples = []
        instruction_reductions = []
        for before, after in zip(runs["before"], runs["after"]):
            def value(run, clock):
                row = next(s for s in run["samples"] if s["engine"] + "/" + s["operation"] == key)
                return row[clock] / row["units"] if row.get(clock) is not None else None
            samples.append(value(before, "nanoseconds") / value(after, "nanoseconds"))
            cpu_before, cpu_after = value(before, "cpu_nanoseconds"), value(after, "cpu_nanoseconds")
            if cpu_before is not None and cpu_after is not None and cpu_after > 0:
                cpu_samples.append(cpu_before / cpu_after)
            instructions_before = value(before, "process_instructions")
            instructions_after = value(after, "process_instructions")
            if instructions_before and instructions_after is not None:
                instruction_reductions.append(1 - instructions_after / instructions_before)
        ratios[key] = {"median_paired_speedup": statistics.median(samples), "paired_speedups": samples}
        if len(cpu_samples) == len(samples):
            ratios[key].update({"median_paired_cpu_speedup": statistics.median(cpu_samples), "paired_cpu_speedups": cpu_samples})
        if len(instruction_reductions) == len(samples):
            ratios[key].update({
                "median_paired_instruction_reduction_fraction": statistics.median(instruction_reductions),
                "paired_instruction_reduction_fractions": instruction_reductions,
            })
    (destination / "summary.json").write_text(json.dumps({**timings, "ratios": ratios}, indent=2) + "\n")
    for key, row in timings["after"].items():
        if "/raw_game" in key:
            print(f"{key}: {timings['before'][key]['median_ns_per_unit']/1e6:.3f} -> {row['median_ns_per_unit']/1e6:.3f} ms; {ratios[key]['median_paired_speedup']:.3f}x paired")
            if "median_paired_cpu_speedup" in ratios[key]:
                print(f"  thread CPU: {timings['before'][key]['median_cpu_ns_per_unit']/1e6:.3f} -> {row['median_cpu_ns_per_unit']/1e6:.3f} ms; {ratios[key]['median_paired_cpu_speedup']:.3f}x paired")


if __name__ == "__main__":
    main()
