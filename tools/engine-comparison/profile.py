#!/usr/bin/env python3
"""Sample the common game with macOS sample; rustfilt makes stacks readable."""
import argparse
from collections import Counter
from datetime import datetime, timezone
import gzip
import hashlib
import json
from pathlib import Path
import re
import subprocess

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent.parent


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def summarize(report):
    graph = report.split("Call graph:\n", 1)[1].split("Total number in stack", 1)[0]
    nodes, stack = [], []
    for line in graph.splitlines():
        match = re.match(r"^([ +!:|]*)(\d+) (.*)$", line)
        if not match:
            continue
        prefix, count, frame = match.groups()
        node = {"depth": len(prefix), "count": int(count), "frame": frame, "children": 0}
        while stack and stack[-1]["depth"] >= node["depth"]:
            stack.pop()
        if stack:
            stack[-1]["children"] += node["count"]
        node["path"] = [n["frame"] for n in stack] + [frame]
        nodes.append(node)
        stack.append(node)
    root_depth = min(n["depth"] for n in nodes)
    total = sum(n["count"] for n in nodes if n["depth"] == root_depth)
    counts, inclusive, self_counts = Counter(), Counter(), Counter()
    for node in nodes:
        own = node["count"] - node["children"]
        assert own >= 0, node
        names = {f.split("  (in", 1)[0] for f in node["path"]}
        path = " ".join(names)
        self_counts[node["frame"].split("  (in", 1)[0]] += own
        for name in names:
            inclusive[name] += own
        flags = {
            "full_state_hash": "IncrementalStateHash>::from_state" in path or "IncrementalStateHash::from_state" in path,
            "sha256": "sha2::sha256" in path,
            "allocator": any("(in libsystem_malloc.dylib)" in f for f in node["path"]),
            "state_based_transaction": "::run_state_based_transaction" in path,
            "characteristic_derivation": "::derive_in_query_shared" in path,
            "characteristic_memo": "::characteristics::memo::" in path,
            "static_source_index_build": "StaticContributionSourceIndex>::build_base_candidates" in path,
            "effect_evaluation": "::evaluation::EvaluationContinuation>::resume" in path or "::evaluation::EvaluationContinuation>::new" in path,
            "suspend_scan": "::suspend_control::snapshot" in path,
            "bestow_scan": "::bestow::end_mutations" in path,
            "engine_clone": any("MagicEngine as core::clone::Clone>::clone" in name for name in names),
            "engine_submission": any(name.endswith("::submit") and "MagicEngine" in name or name.endswith("::answer") and "cantrip_rules" in name for name in names),
        }
        for name, present in flags.items():
            if present:
                counts[name] += own
    assert sum(self_counts.values()) == total
    return {
        "total_samples": total,
        "note": "Inclusive categories overlap; do not add percentages. Sampling is attribution, not a hash-off ablation.",
        "inclusive_categories": {k: {"samples": v, "percent": 100 * v / total} for k, v in counts.items()},
        "top_self": self_counts.most_common(25),
        "top_inclusive": inclusive.most_common(40),
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--deck-size", type=int, default=60)
    parser.add_argument("--seconds", type=int, default=10)
    parser.add_argument("--output", type=Path, default=ROOT / "target/engine-comparison/profiles")
    args = parser.parse_args()
    destination = args.output.resolve()
    destination.mkdir(parents=True, exist_ok=True)
    target = ROOT / "target/engine-comparison"
    subprocess.run(["cargo", "build", "--release", "--locked", "--manifest-path", str(HERE / "Cargo.toml"), "--target-dir", str(target), "--bin", "engine-profile"], check=True, cwd=ROOT)
    binary = target / "release/engine-profile"
    results = {}
    for mode in ["production", "search", "cantrip"]:
        process = subprocess.Popen([str(binary), mode, str(args.seconds + 3), str(args.deck_size)], stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True, cwd=ROOT)
        try:
            ready = process.stdout.readline().strip()
            if not ready.startswith("READY "):
                raise RuntimeError((ready, process.communicate()))
            print(ready, flush=True)
            raw = target / ("sample-" + mode + ".txt")
            subprocess.run(["sample", str(process.pid), str(args.seconds), "1", "-file", str(raw)], check=True, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
            stdout, stderr = process.communicate(timeout=20)
            if process.returncode:
                raise RuntimeError(stderr)
            report = subprocess.check_output(["rustfilt"], input=raw.read_text(), text=True)
            (destination / (mode + ".sample.txt.gz")).write_bytes(gzip.compress(report.encode(), mtime=0))
            results[mode] = summarize(report)
            results[mode]["loop_output"] = stdout.strip()
            print(mode, results[mode]["inclusive_categories"], flush=True)
        finally:
            if process.poll() is None:
                process.terminate()
                process.wait(timeout=10)
    metadata = {
        "completed_utc": datetime.now(timezone.utc).isoformat(),
        "binary_sha256": digest(binary), "deck_size": args.deck_size,
        "sample_seconds_each": args.seconds, "sample_interval_ms": 1,
        "sources": {str(p.relative_to(ROOT)): digest(p) for p in [HERE / "src/bin/engine-profile.rs", HERE / "src/scenario.rs", HERE / "src/vizier_driver.rs", HERE / "src/cantrip_driver.rs"]},
        "vizier_head": subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=ROOT, text=True).strip(),
        "cantrip_head": subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=ROOT.parent / "cantrip-rs", text=True).strip(),
    }
    (destination / "summary.json").write_text(json.dumps({"metadata": metadata, "profiles": results}, indent=2) + "\n")


if __name__ == "__main__":
    main()
