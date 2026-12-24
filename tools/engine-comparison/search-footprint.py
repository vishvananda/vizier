#!/usr/bin/env python3
"""Compare code locations at equal sample counts in independent perf captures."""

import argparse
from collections import Counter, defaultdict
import json
from pathlib import Path
import random
import statistics
import subprocess


def covering_90_percent(locations):
    counts = Counter(locations)
    remaining = 9 * counts.total()
    for rank, count in enumerate(sorted(counts.values(), reverse=True), 1):
        remaining -= count * 10
        if remaining <= 0:
            return rank
    raise ValueError("No samples")


def footprint(rows, count):
    if len(rows) < count:
        raise ValueError(f"Only {len(rows)} samples. Record longer or lower --samples for all files")
    rng = random.Random(150)
    measurements = defaultdict(list)
    for _ in range(15):
        sample = rng.sample(rows, count)
        for size in (64, 256, 4096):
            regions = (address // size for address, _ in sample)
            measurements[f"regions_{size}"].append(covering_90_percent(regions))
        measurements["symbols"].append(covering_90_percent(name for _, name in sample))
    return {key: statistics.median(values) for key, values in measurements.items()}


def capture(path, count):
    # ASLR makes address bins local to each recorded process. Keep the DSO
    # in the symbol name so equal names from different libraries stay apart.
    output = subprocess.check_output(
        ["perf", "script", "--no-inline", "-F", "event,ip,sym,dso", "-i", path],
        text=True,
    )
    samples = defaultdict(list)
    for line in output.splitlines():
        if not line.strip():
            continue
        event, ip, name = line.split(maxsplit=2)
        samples[event.removesuffix(":")].append((int(ip, 16), name))
    if not samples:
        raise ValueError(f"Empty capture at {path}")
    return {
        event: {"available": len(rows), "coverage_90": footprint(rows, count)}
        for event, rows in samples.items()
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("files", type=Path, nargs="+", help="perf data files without call graphs")
    parser.add_argument("--samples", type=int, default=10_000, help="Rows per draw per event")
    args = parser.parse_args()
    if args.samples < 1:
        parser.error("--samples must be positive")
    results = {str(path): capture(path, args.samples) for path in args.files}
    print(json.dumps({"samples": args.samples, "captures": results}, indent=2))


if __name__ == "__main__":
    main()
