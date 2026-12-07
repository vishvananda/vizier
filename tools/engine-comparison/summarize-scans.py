#!/usr/bin/env python3
"""Check scan-report aggregation and compare visits as deck size changes."""
import argparse
import gzip
import hashlib
import json
from pathlib import Path
import re

METRICS = ("invocations", "rows_visited", "end_observed")
ROOT = Path(__file__).resolve().parents[2]


def per_game(counts, games):
    return {key: counts[key] // games if counts[key] % games == 0
            else counts[key] / games for key in METRICS}


def site_key(site, root):
    site = dict(site)
    if site["file"].startswith(str(root) + "/"):
        site["file"] = site["file"][len(str(root)) + 1:]
    return json.dumps(site, sort_keys=True)


def read_report(path):
    raw = path.read_bytes()
    data = json.loads(gzip.decompress(raw) if path.suffix == ".gz" else raw)
    assert data["games"] > 0
    sites = data["scan_sites"]
    ids = {str(row["id"]) for row in sites}
    assert len(ids) == len(sites), "duplicate site IDs"
    commands = [row["scans_total"] for row in data["commands"]]
    groups = list(data["command_groups_scan_total"].values())
    for counts in commands + groups:
        assert set(counts) <= ids, "unknown site ID"
    for row in sites:
        ident = str(row["id"])
        for metric in METRICS:
            command_sum = sum(item.get(ident, {}).get(metric, 0) for item in commands)
            group_sum = sum(item.get(ident, {}).get(metric, 0) for item in groups)
            assert row["counts_total"][metric] == command_sum == group_sum
        assert row["counts_total"]["end_observed"] <= row["counts_total"]["invocations"]
    return data, hashlib.sha256(raw).hexdigest()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("reports", type=Path, nargs="+")
    parser.add_argument("--source-root", type=Path, default=ROOT)
    parser.add_argument("--output", type=Path)
    args = parser.parse_args()
    root = args.source_root.resolve()
    reports, by_size, raw_data = {}, {}, {}
    for path in args.reports:
        data, digest = read_report(path)
        size, games = data["deck_size"], data["games"]
        assert size not in reports, "duplicate deck size"
        raw_data[size] = data
        by_size[size] = {site_key(row["site"], root): per_game(row["counts_total"], games)
                         for row in data["scan_sites"]}
        assert len(by_size[size]) == len(data["scan_sites"]), "duplicate source/scope sites"
        totals = {key: sum(row["counts_total"][key] for row in data["scan_sites"])
                  for key in METRICS}
        reports[size] = {"games": games, "commands_per_game": data["submissions_per_game"],
                         "observed_site_scope_pairs": len(data["scan_sites"]),
                         "totals_per_game": per_game(totals, games), "input_sha256": digest}
    assert len(reports) >= 2, "provide at least two deck sizes"
    assert len({data["scenario"] for data in raw_data.values()}) == 1
    assert len({data["submissions_per_game"] for data in raw_data.values()}) == 1
    sizes = sorted(reports)
    rows = []
    for key in sorted(set().union(*(set(value) for value in by_size.values()))):
        site = json.loads(key)
        path = root / site["file"]
        source = path.read_text().splitlines() if path.is_file() else []
        function = None
        for line in source[:site["line"]]:
            match = re.search(r"\bfn\s+(\w+)", line)
            if match:
                function = match.group(1)
        counts = {size: by_size[size].get(key, dict.fromkeys(METRICS, 0)) for size in sizes}
        rows.append({"site": site, "enclosing_function_heuristic": function,
                     "source_line": source[site["line"] - 1].strip()
                     if 0 < site["line"] <= len(source) else None,
                     "per_game": counts,
                     "visited_growth_smallest_to_largest":
                     counts[sizes[-1]]["rows_visited"] - counts[sizes[0]]["rows_visited"]})
    rows.sort(key=lambda row: row["per_game"][sizes[-1]]["rows_visited"], reverse=True)
    rule_keys = set().union(*(data["counts_total"] for data in raw_data.values()))
    rules = {key: {size: data["counts_total"].get(key, 0) / data["games"]
                   for size, data in raw_data.items()} for key in sorted(rule_keys)}
    assessment = {
        "scope": "Shared-adapter visits during Search submission and history trimming, "
        "averaged over measured games after warmup. Setup, initial clones and final assertions "
        "are excluded. These are not CPU or allocation measurements. Directory rows exclude "
        "vacant slots; slot rows include them. Preserve site scopes and row kinds. Direct "
        "collection traversal, copies, predicate matches and unexercised mechanics remain "
        "outside this instrumentation. Function names are source heuristics; use the matching "
        "source revision when resolving locations.",
        "summarizer_sha256": hashlib.sha256(Path(__file__).read_bytes()).hexdigest(),
        "sizes": reports, "sites": rows,
        "growing_sites": [row for row in rows if row["visited_growth_smallest_to_largest"] > 0],
        "existing_rule_counters_that_vary": {key: values for key, values in rules.items()
                                             if len(set(values.values())) > 1},
        "observed_sites_with_zero_rows_at_all_sizes": sum(
            all(value["rows_visited"] == 0 for value in row["per_game"].values()) for row in rows),
    }
    output = json.dumps(assessment, indent=2) + "\n"
    if args.output:
        args.output.write_text(output)
    else:
        print(output, end="")


if __name__ == "__main__":
    main()
