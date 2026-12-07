#!/usr/bin/env python3
"""Summarize engine-allocation-profile stacks, including overlapping callers."""
import argparse
from collections import Counter
import gzip
import hashlib
import json
from pathlib import Path
import re


def summarize(path):
    data = path.read_bytes()
    if path.suffix == ".gz":
        data = gzip.decompress(data)
    blocks = re.findall(r"ALLOCATION (\d+)\n(.*?)\nEND ALLOCATION", data.decode(), re.S)
    assert blocks, "No complete allocation records"
    assert len(blocks) == data.count(b"END ALLOCATION"), "Incomplete allocation record"
    assert len(blocks) == len(re.findall(rb"^ALLOCATION \d+\n", data, re.M)), "Unterminated allocation record"
    calls, sizes = Counter(), Counter()
    inclusive_calls, inclusive_bytes = Counter(), Counter()
    sites = {
        "characteristic_memo": "characteristics::memo::Memos",
        "memo_lookup": "characteristics::memo::Memos>::find",
        "memo_inheritance": "characteristics::memo::Memos>::inherit",
        "boundary_event_staging": "command::stage_boundary_events",
        "characteristic_derivation": "characteristics::derive_in_query_shared",
        "cantrip_priority_options": "cantrip_rules::actions::priority_options",
        "cantrip_characteristics": "cantrip_rules::layers::chars_before",
        "cantrip_trigger_collection": "cantrip_rules::settle::collect_batch",
        "cantrip_revert": "cantrip_state::state::GameState>::revert",
    }
    for size, stack in blocks:
        size = int(size)
        frames = [re.sub(r"^\s*\d+:\s*", "", line) for line in stack.splitlines()
                  if "vizier_" in line or "cantrip_" in line]
        first = frames[0] if frames else "No symbolized engine frame"
        calls[first] += 1
        sizes[first] += size
        for name, pattern in sites.items():
            if pattern in stack:
                inclusive_calls[name] += 1
                inclusive_bytes[name] += size
    return {
        "calls": len(blocks),
        "bytes": sum(int(size) for size, _ in blocks),
        "groups": [{"frame": frame, "calls": count, "bytes": sizes[frame]}
                   for frame, count in calls.most_common()],
        "inclusive_sites": {name: {"calls": inclusive_calls[name], "bytes": inclusive_bytes[name]}
                            for name in sites},
        "note": "Allocation traffic, not timing evidence. Inclusive sites overlap. Groups name the first Vizier or Cantrip frame; LLVM can merge generic symbols, so inspect the complete callers before attributing a concrete type.",
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--input", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--revision", required=True)
    parser.add_argument("--binary", type=Path, required=True)
    args = parser.parse_args()
    summary = summarize(args.input)
    summary.update({"runtime_revision": args.revision,
                    "binary_sha256": hashlib.sha256(args.binary.read_bytes()).hexdigest()})
    args.output.write_text(json.dumps(summary, indent=2) + "\n")
    print(json.dumps({key: summary[key] for key in ["calls", "bytes", "inclusive_sites"]}, indent=2))


if __name__ == "__main__":
    main()
