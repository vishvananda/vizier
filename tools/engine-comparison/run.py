#!/usr/bin/env python3
"""Build once per instrumentation mode, then benchmark both local engines."""
import argparse
from contextlib import contextmanager
from datetime import datetime, timezone
import hashlib
import json
import os
import platform
from pathlib import Path
import statistics
import subprocess
import tomllib

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent.parent
OTHER = ROOT.parent / "cantrip-rs"


def check_environment():
    overrides = sorted(key for key, value in os.environ.items() if value and (
        key in {"RUSTFLAGS", "CARGO_ENCODED_RUSTFLAGS", "CARGO_BUILD_RUSTFLAGS",
                "LD_PRELOAD", "DYLD_INSERT_LIBRARIES", "GLIBC_TUNABLES"}
        or key.startswith(("CARGO_PROFILE_RELEASE_", "MALLOC_"))
        or (key.startswith("CARGO_TARGET_") and key.endswith(("_RUSTFLAGS", "_LINKER")))
    ))
    if overrides:
        raise ValueError(f"Unset build and allocator overrides for comparison: {overrides}")


def release_profile():
    comparison = tomllib.loads((HERE / "Cargo.toml").read_text())["profile"]["release"]
    cantrip = tomllib.loads((OTHER / "Cargo.toml").read_text())["profile"]["release"]
    if comparison != cantrip:
        raise ValueError(f"Release profiles differ: harness {comparison}, Cantrip {cantrip}")
    return comparison


def output(*args, cwd=ROOT):
    return subprocess.check_output(args, cwd=cwd, text=True).strip()


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def repository(path):
    return {
        "head": output("git", "rev-parse", "HEAD", cwd=path),
        "status": output("git", "status", "--short", cwd=path),
        "tracked_diff_sha256": hashlib.sha256(
            output("git", "diff", "HEAD", cwd=path).encode()
        ).hexdigest(),
    }


def system_conditions():
    result = {
        "observed_utc": datetime.now(timezone.utc).isoformat(),
        "load_average": os.getloadavg(),
    }
    if platform.system() == "Darwin":
        try:
            result["macos_power_status"] = subprocess.check_output(
                ["pmset", "-g", "therm"], text=True, stderr=subprocess.STDOUT, timeout=5
            ).strip()
        except (OSError, subprocess.SubprocessError) as error:
            result["macos_power_status_error"] = str(error)
    return result


@contextmanager
def record_conditions(path):
    before = system_conditions()
    try:
        yield
    finally:
        path.write_text(json.dumps({"before": before, "after": system_conditions()}, indent=2) + "\n")


def summarize(timing, allocations):
    groups = {}
    cpu_groups = {}
    for sample in timing["samples"]:
        key = sample["engine"] + "/" + sample["operation"]
        groups.setdefault(key, []).append(sample["nanoseconds"] / sample["units"])
        if sample.get("cpu_nanoseconds") is not None:
            cpu_groups.setdefault(key, []).append(sample["cpu_nanoseconds"] / sample["units"])
    rows = {}
    for key, values in groups.items():
        rows[key] = {
            "median_ns_per_unit": statistics.median(values),
            "min_ns_per_unit": min(values),
            "max_ns_per_unit": max(values),
        }
        if key in cpu_groups:
            values = cpu_groups[key]
            rows[key].update({
                "median_cpu_ns_per_unit": statistics.median(values),
                "min_cpu_ns_per_unit": min(values),
                "max_cpu_ns_per_unit": max(values),
            })
    for sample in allocations["samples"]:
        key = sample["engine"] + "/" + sample["operation"]
        rows[key].update({
            "allocation_calls_per_unit": sample["allocations"] / sample["units"],
            "allocated_bytes_per_unit": sample["allocated_bytes"] / sample["units"],
            "peak_extra_live_bytes_for_batch": sample["peak_extra_live_bytes"],
        })
    for field in ["process_instructions", "process_cycles"]:
        for key in rows:
            matching = [s for s in timing["samples"]
                        if s["engine"] + "/" + s["operation"] == key]
            if matching and all(s.get(field) is not None for s in matching):
                values = [s[field] / s["units"] for s in matching]
                rows[key].update({
                    f"median_{field}_per_unit": statistics.median(values),
                    f"min_{field}_per_unit": min(values),
                    f"max_{field}_per_unit": max(values),
                })
    return rows


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--games", type=int, default=30)
    parser.add_argument("--rounds", type=int, default=9)
    parser.add_argument("--branches", type=int, default=30)
    parser.add_argument("--deck-size", type=int, default=60)
    parser.add_argument("--instruction-counts", action="store_true",
                        help="Also measure macOS process instructions/cycles; require supported counters")
    parser.add_argument("--output", type=Path, default=ROOT / "target/engine-comparison/results")
    args = parser.parse_args()
    check_environment()
    profile = release_profile()
    destination = args.output.resolve()
    destination.mkdir(parents=True, exist_ok=True)
    target = ROOT / "target/engine-comparison"
    metadata = {
        "started_utc": datetime.now(timezone.utc).isoformat(),
        "vizier": repository(ROOT), "cantrip": repository(OTHER),
        "rustc": output("rustc", "-Vv"), "platform": platform.platform(),
        "cpu": output("sysctl", "-n", "machdep.cpu.brand_string") if platform.system() == "Darwin" else platform.processor(),
        "logical_cpus": os.cpu_count(),
        "load_average_at_start": os.getloadavg(),
        "profile": {"release": profile},
        "scenario_sha256": digest(HERE / "scenario.json"),
        "cargo_lock_sha256": digest(HERE / "Cargo.lock"),
        "harness_sources": {str(p.relative_to(HERE)): digest(p) for p in sorted((HERE / "src").glob("*.rs"))},
        "experiment_sources": {str(p.relative_to(ROOT)): digest(p) for p in [
            ROOT / "crates/vizier-core/src/transaction.rs",
            ROOT / "crates/vizier-magic/src/state/event_journal.rs",
            ROOT / "crates/vizier-magic/src/state/event_journal_experiment.rs",
            ROOT / "crates/vizier-magic/src/game/search_journal_experiment.rs",
        ]},
        "parameters": {"games": args.games, "rounds": args.rounds, "branches": args.branches, "deck_size": args.deck_size,
                       "instruction_counts": args.instruction_counts},
    }
    env = os.environ.copy()
    env.pop("CANTRIP_VERIFY", None)
    results = {}
    for mode in ["timing", "allocations"]:
        build = ["cargo", "build", "--release", "--locked", "--manifest-path", str(HERE / "Cargo.toml"), "--target-dir", str(target), "--bin", "engine-comparison"]
        if mode == "allocations":
            build += ["--features", "allocations"]
        elif args.instruction_counts:
            build += ["--features", "instruction-counts"]
        subprocess.run(build, cwd=ROOT, check=True, env=env)
        binary = target / "release/engine-comparison"
        metadata[mode + "_binary_sha256"] = digest(binary)
        # Allocator instrumentation is never used as timing evidence.
        command = [str(binary), "--games", str(args.games if mode == "timing" else 2), "--rounds", str(args.rounds if mode == "timing" else 1), "--branches", str(args.branches if mode == "timing" else 2)]
        command += ["--deck-size", str(args.deck_size)]
        with (
            record_conditions(destination / (mode + "-conditions.json")),
            (destination / (mode + ".json")).open("w") as stdout,
        ):
            subprocess.run(command, cwd=ROOT, stdout=stdout, env=env, check=True)
        results[mode] = json.loads((destination / (mode + ".json")).read_text())
        if mode == "timing" and args.instruction_counts:
            assert all(s.get("process_instructions") is not None
                       for s in results[mode]["samples"]), "Process instruction counters unavailable"
    metadata["scenario"] = results["timing"]["scenario"]
    metadata["vizier_submissions"] = results["timing"]["vizier_submissions"]
    metadata["cantrip_answers"] = results["timing"]["cantrip_answers"]
    (destination / "metadata.json").write_text(json.dumps(metadata, indent=2) + "\n")
    summary = summarize(results["timing"], results["allocations"])
    (destination / "summary.json").write_text(json.dumps(summary, indent=2) + "\n")
    print("engine/operation | median us/unit | range us/unit | KiB allocated/unit")
    for key, row in summary.items():
        print(f"{key} | {row['median_ns_per_unit']/1000:.3f} | {row['min_ns_per_unit']/1000:.3f}–{row['max_ns_per_unit']/1000:.3f} | {row['allocated_bytes_per_unit']/1024:.2f}")
    print(f"Evidence: {destination}")


if __name__ == "__main__":
    main()
