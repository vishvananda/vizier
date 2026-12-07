#!/usr/bin/env python3
"""Summarize cycle-weighted stacks exported by macOS xctrace CPU Profiler."""
import argparse
from collections import Counter
import gzip
import json
from pathlib import Path
import subprocess
import xml.etree.ElementTree as ET


def matches(name, selector):
    return name == selector[1:] if selector.startswith("=") else selector in name


def summarize_branches(children, total):
    subtotal = sum(children.values())
    return {
        "frame_observed": bool(children),
        "sampled_cycles": subtotal,
        "children": [
            {"frame": name, "cycles": value,
             "percent_of_total": 100 * value / total,
             "percent_of_caller": 100 * value / subtotal}
            for name, value in children.most_common()
        ] if subtotal else [],
    }


def summarize(path, callers=(), roots=()):
    data = path.read_bytes()
    if path.suffix == ".gz":
        data = gzip.decompress(data)
    root = ET.fromstring(data)
    ids = {node.attrib["id"]: node for node in root.iter() if "id" in node.attrib}

    def resolve(node):
        return ids[node.attrib["ref"]] if "ref" in node.attrib else node

    names = sorted({node.attrib["name"] for node in root.iter("frame") if "name" in node.attrib})
    assert names, "No symbolized frames; allow more profiler startup time under load"
    decoded = subprocess.check_output(["rustfilt"], input="\n".join(names) + "\n", text=True).splitlines()
    assert len(names) == len(decoded)
    symbols = dict(zip(names, decoded))
    inclusive, own, nearest_owned, categories = (Counter() for _ in range(4))
    mechanisms, copy_callers = Counter(), Counter()
    branches = {caller: Counter() for caller in callers}
    total = samples = 0
    excluded_cycles = excluded_samples = 0
    timestamps = []
    for row in root.iter("row"):
        weight = int(resolve(row.find("cycle-weight")).text)
        stack = resolve(row.find("backtrace"))
        frames = [resolve(frame) for frame in stack]
        names = [symbols[frame.attrib["name"]] for frame in frames]
        if not names:
            continue
        if roots and not any(matches(name, root) for root in roots for name in names):
            excluded_cycles += weight
            excluded_samples += 1
            continue
        samples += 1
        total += weight
        timestamps.append(int(resolve(row.find("sample-time")).text))
        own[names[0]] += weight
        for name in set(names):
            inclusive[name] += weight
        for name in names:
            if name.startswith(("vizier_", "<vizier_", "cantrip_", "<cantrip_")):
                nearest_owned[name] += weight
                break
        for caller, children in branches.items():
            matching = [index for index, name in enumerate(names) if matches(name, caller)]
            if matching:
                # Frames are leaf first. Use the outermost matching frame so
                # recursive/inlined occurrences do not count a sample twice.
                index = matching[-1]
                child = names[index - 1] if index else "[caller self]"
                children[child] += weight
        path = " ".join(names)
        binaries = [resolve(frame.find("binary")).attrib["name"] for frame in frames if frame.find("binary") is not None]
        flags = {
            "engine_submission": "MagicEngine>::submit" in path,
            "allocator": "libsystem_malloc.dylib" in binaries,
            "state_based_transaction": "::run_state_based_transaction" in path,
            # The transaction includes initial command events and finalization;
            # it is broader than the state-based rules it invokes.
            "initial_event_staging": "::stage_initial_mutations" in path,
            "boundary_event_staging": "::stage_boundary_events" in path,
            "boundary_rule_driver": "::rules::advance_boundary_slice" in path,
            "state_based_derivation": any(
                "::boundary_work::rules::Work<" in name
                and name.endswith(" as vizier_engine::boundary::Rules>::derive")
                for name in names
            ),
            "characteristic_memo": "::characteristics::memo::" in path,
            "characteristic_derivation": "::derive_in_query_shared" in path,
            "characteristic_queries_and_memo": "::characteristics::memo::" in path or "::derive_in_query_shared" in path,
            "static_source_index_build": "StaticContributionSourceIndex>::build_base_candidates" in path,
            "effect_evaluation": "::evaluation::EvaluationContinuation>::resume" in path or "::evaluation::EvaluationContinuation>::new" in path,
            "sha256": "sha2::sha256" in path,
            "memory_copy": any("memmove" in name or "memcpy" in name for name in names),
            "cantrip_answer": "cantrip_rules::Game>::answer" in path,
            "cantrip_priority_options": "cantrip_rules::actions::priority_options" in path,
            "cantrip_trigger_collection": "cantrip_rules::settle::collect_batch" in path,
            "cantrip_state_based_check": "cantrip_rules::settle::check_once" in path,
            "cantrip_characteristics": "cantrip_rules::layers::chars_before" in path,
            "cantrip_revert": "cantrip_state::state::GameState>::revert" in path,
        }
        for name, present in flags.items():
            if present:
                categories[name] += weight
        # First match gives a disjoint partition. This is an explicit labeling
        # policy, not a claim that allocation and rule work are independent.
        mechanism = next((name for name in (
            "allocator", "memory_copy", "sha256", "characteristic_queries_and_memo",
            "cantrip_characteristics", "effect_evaluation",
        ) if flags[name]), "other_execution")
        mechanisms[mechanism] += weight
        if flags["memory_copy"]:
            caller = next((name for name in names if name.startswith(
                ("vizier_", "<vizier_", "cantrip_", "<cantrip_")
            )), "[no engine frame]")
            copy_callers[caller] += weight
    assert samples and total, "No cycle-weighted samples in this export"
    result = {
        "note": "Hardware cycle-weighted stack attribution; inclusive categories overlap. This is not an isolated throughput or exact instruction-count measurement.",
        "samples": samples, "sampled_cycles": total,
        "root_filters": list(roots), "excluded_samples": excluded_samples,
        "excluded_cycles": excluded_cycles,
        "first_sample_ns": min(timestamps), "last_sample_ns": max(timestamps),
        "inclusive_categories": {name: {"cycles": value, "percent": 100 * value / total} for name, value in categories.items()},
        "top_self": own.most_common(35),
        "nearest_owned": nearest_owned.most_common(50),
        "top_inclusive": inclusive.most_common(50),
        "exclusive_mechanisms": {name: {"cycles": value, "percent": 100 * value / total}
                                 for name, value in mechanisms.items()},
        "exclusive_mechanisms_note": "First matching category: allocator, copy, SHA, Vizier memo/characteristics, Cantrip characteristics, IR evaluation, other. These sum to the selected scope; inclusive categories above overlap.",
        "copy_callers": copy_callers.most_common(30),
    }
    if callers:
        result["callee_branches_note"] = (
            "Disjoint sampled branches immediately beneath the outermost frame matching "
            "each caller substring. Caller groups can overlap. Inlined/elided frames affect "
            "labels, as can deduplicated generic symbols. An unobserved frame is not proof "
            "of zero cost. These weights are not invocation counts or standalone function costs."
        )
        result["callee_branches"] = {
            caller: summarize_branches(children, total)
            for caller, children in branches.items()
        }
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("input", type=Path)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--under", action="append", default=[],
                        help="Break down branches under a caller substring; prefix = for exact name. Repeatable.")
    parser.add_argument("--root", action="append", default=[],
                        help="Include stacks matching a root substring; prefix = for exact name. Repeatable.")
    args = parser.parse_args()
    result = summarize(args.input, args.under, args.root)
    args.output.write_text(json.dumps(result, indent=2) + "\n")
    print(json.dumps(result["inclusive_categories"], indent=2))


if __name__ == "__main__":
    main()
