#!/usr/bin/env python3
"""Count or sample one engine's timed game loops at a time with Linux perf."""

import argparse
import json
import os
from pathlib import Path
import statistics
import subprocess
import tempfile

from run import ROOT, check_environment, digest, record_conditions


def measure(args, operation, prefix, events):
    with tempfile.TemporaryDirectory() as directory:
        control = Path(directory) / "control"
        ack = Path(directory) / "ack"
        os.mkfifo(control)
        os.mkfifo(ack)
        env = dict(os.environ, VIZIER_PERF_OPERATION=operation, VIZIER_PERF_DIR=directory)
        env.pop("CANTRIP_VERIFY", None)
        command = ["perf", "record" if args.record else "stat", "--delay=-1",
                   f"--control=fifo:{control},{ack}", "--all-user"]
        if args.record:
            command += ["-o", str(prefix.with_suffix(".data")), "-e", events]
            if args.call_graph:
                command += ["--user-callchains", "--call-graph", "lbr"]
        else:
            command += ["-x,", "-o", str(prefix.with_suffix(".csv")), "-e", "{" + events + "}:u"]
        command += ["--", "taskset", "-c", str(args.cpu), str(args.binary),
                    "--search-only", "--games", str(args.games), "--rounds", str(args.rounds),
                    "--deck-size", str(args.deck_size)]
        if args.group_width is not None:
            command.extend(["--group-width", str(args.group_width)])
        with (
            record_conditions(prefix.with_suffix(".conditions.json")),
            prefix.with_suffix(".json").open("w") as output,
            prefix.with_suffix(".log").open("w") as log,
        ):
            subprocess.run(command, cwd=ROOT, env=env, stdout=output, stderr=log, check=True)

    report = json.loads(prefix.with_suffix(".json").read_text())
    if report.get("group_width") != args.group_width:
        raise ValueError(f"Unexpected search schedule at {prefix}")
    samples = report.pop("samples")
    units = sum(row["units"] for row in samples if row["operation"] == operation)
    if (units != args.games * args.rounds or report["deck_size"] != args.deck_size
            or report["allocation_build"] or report["instruction_count_build"]):
        raise ValueError(f"Unexpected workload or instrumentation at {prefix}")
    counts = {}
    if not args.record:
        for line in prefix.with_suffix(".csv").read_text().splitlines():
            if not line or line.startswith("#"):
                continue
            value, _, event, _, percent, *_ = line.split(",")
            if not value.isdigit() or float(percent) != 100:
                raise ValueError(f"Missing or multiplexed counter at {prefix}: {line}")
            counts[event] = int(value) / units
        if len(counts) != len(events.split(",")):
            raise ValueError(f"Incomplete event group at {prefix}")
    return report, counts


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--cpu", type=int, required=True)
    parser.add_argument("--deck-size", type=int, default=60)
    parser.add_argument("--group-width", type=int, help="Interleave this many independent Search games in both engines")
    parser.add_argument("--games", type=int, default=16)
    parser.add_argument("--rounds", type=int, default=3)
    parser.add_argument("--pairs", type=int, default=1)
    modes = parser.add_mutually_exclusive_group(required=True)
    modes.add_argument("--group", action="append", help="Comma-separated perf stat events, repeatable")
    modes.add_argument("--record", help="Event expression for perf record -e")
    parser.add_argument("--call-graph", action="store_true", help="Record hardware branch call stacks")
    args = parser.parse_args()
    if args.group_width is not None and args.group_width < 1:
        parser.error("Group width must be positive")
    if min(args.pairs, args.deck_size, args.games, args.rounds) < 1:
        parser.error("All workload sizes must be positive")
    if args.call_graph and not args.record:
        parser.error("--call-graph requires --record")
    check_environment()
    args.binary = args.binary.resolve()
    args.output = args.output.resolve()
    args.output.mkdir(parents=True)
    summary = {"binary_sha256": digest(args.binary), "parameters": vars(args),
               "perf": subprocess.check_output(["perf", "--version"], text=True).strip()}
    operations = {"raw_game_search": {}, "raw_game": {}}
    for pair in range(args.pairs):
        for index, events in enumerate(args.group or [args.record]):
            for op in (reversed(operations) if (pair + index) % 2 else operations):
                prefix = args.output / f"{pair}-{index}-{op}"
                report, counts = measure(args, op, prefix, events)
                if summary.setdefault("game", report) != report:
                    raise ValueError(f"Game changed at {prefix}")
                for event, value in counts.items():
                    operations[op].setdefault(event, []).append(value)
    summary["median_per_game"] = {
        op: {key: statistics.median(values) for key, values in rows.items()}
        for op, rows in operations.items()
    }
    (args.output / "summary.json").write_text(json.dumps(summary, indent=2, default=str) + "\n")
    print(json.dumps(summary["median_per_game"], indent=2))


if __name__ == "__main__":
    main()
