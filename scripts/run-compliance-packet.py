#!/usr/bin/env python3
"""Validate one real-card migration packet or the live fixtures in a Git delta."""

import argparse
from collections import defaultdict
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import time

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "compliance/runner"))
sys.path.insert(0, str(Path(__file__).resolve().parent))
import supported_pack
from mtg_compliance.cli import _record_results
from mtg_compliance.corpus import (
    Corpus,
    CorpusError,
    Suite,
    _execution_policy,
    _inside,
    _limits,
    _load_case,
    _load_instances,
    _load_toml,
    _validate_case_releases,
    _validate_persistence_families,
    apply_execution_policy,
)
from mtg_compliance.executor import AdapterFailure, ExecutionConfig
from mtg_compliance.oracle_materialize import materialize_suite
from mtg_compliance.paired_executor import run_paired_suite


def read_packet(path, packet_id):
    with path.open(encoding="utf-8") as source:
        matches = [row for row in map(json.loads, source) if row.get("id") == packet_id]
    if len(matches) != 1:
        raise CorpusError(f"{path}: expected one packet named {packet_id!r}")
    return matches[0]


def select_packet(packet, requested):
    authored = {case_id: path for case_id, path in packet["cases"]}
    instances = {case_id: (path, template) for case_id, path, template in packet.get("instances", ())}
    private_cases = dict(packet.get("unit_tests", ()))
    if (len(authored) != len(packet["cases"])
            or len(instances) != len(packet.get("instances", ()))
            or authored.keys() & instances.keys()):
        raise CorpusError(f"{packet['id']}: duplicate case IDs")
    if archived := sorted(set(requested) & private_cases.keys()):
        names = ", ".join(f"{case_id} ({private_cases[case_id]})" for case_id in archived)
        raise CorpusError(f"{packet['id']}: requested cases moved to Rust tests: {names}")
    authored = {case_id: path for case_id, path in authored.items() if case_id not in private_cases}
    available = authored.keys() | instances.keys()
    selected = set(requested) if requested else available
    if selected - available:
        raise CorpusError(f"{packet['id']}: empty selection or unknown IDs {sorted(selected - available)}")
    if not selected and not private_cases:
        raise CorpusError(f"{packet['id']}: empty selection")
    return authored, instances, selected


def changed_paths(root, revision):
    def git(*args):
        result = subprocess.run(("git", *args), cwd=root, capture_output=True)
        if result.returncode:
            raise CorpusError(os.fsdecode(result.stderr).strip())
        return result.stdout

    base = git("rev-parse", "--verify", "--end-of-options", f"{revision}^{{commit}}").decode().strip()
    paths = ("compliance/cases", "fixtures/card-support")
    tracked = git("diff", "--name-only", "--no-renames", "-z", base, "--", *paths)
    untracked = git("ls-files", "--others", "--exclude-standard", "-z", "--", *paths)
    return base, {os.fsdecode(path) for path in (tracked + untracked).split(b"\0") if path}


def archived_support_candidates(root, archived):
    """Find possible links globally, including untracked and ignored shards.

    Ripgrep only narrows the files read by the existing exact JSON checks; its
    absence or any search error falls back to the portable full shard scan.
    """
    support = root / "fixtures/card-support"
    patterns = "".join(json.dumps(case_id) + "\n" for case_id in sorted(archived))
    try:
        search = subprocess.run(
            ("rg", "--no-config", "--no-ignore", "--hidden", "--text", "--follow",
             "--max-depth", "4", "--files-with-matches", "--null", "--fixed-strings", "-f", "-",
             "-g", "*.json", "."),
            cwd=support, input=patterns.encode("utf-8"), capture_output=True,
        )
    except OSError:
        search = None
    if search is None or search.returncode not in (0, 1):
        return sorted(support.glob("*/cards/*/*.json"))

    candidates = []
    for raw in search.stdout.split(b"\0"):
        if not raw:
            continue
        relative = Path(os.fsdecode(raw))
        parts = relative.parts
        if len(parts) == 4 and parts[1] == "cards" and relative.suffix == ".json":
            candidates.append(support / relative)
    return sorted(candidates)


def validate_archived_support_links(root, archived):
    """Catch stale public proof links without regenerating every set index."""
    if not archived:
        return
    possible_link = re.compile("|".join(re.escape(json.dumps(case_id)) for case_id in sorted(archived)))
    errors = []
    for path in archived_support_candidates(root, archived):
        text = path.read_text(encoding="utf-8")
        if not possible_link.search(text):
            continue
        record = json.loads(text)
        linked = set(record.get("foundation_cases", ())) | set(record.get("set_cases", ()))
        linked.update(instance["template"] for instance in record.get("instances", ()))
        if stale := sorted(archived & linked):
            errors.append(f"{path.relative_to(root)} cites archived fixtures: {', '.join(stale)}")
    if errors:
        raise CorpusError("\n".join(errors))


def select_changed(root, manifest, changes, requested):
    authored, instances, archived = {}, {}, set()
    with manifest.open(encoding="utf-8") as source:
        for row in map(json.loads, source):
            if row.get("kind") != "packet":
                continue
            authored.update(row.get("cases", ()))
            instances.update({case_id: (path, template) for case_id, path, template in row.get("instances", ())})
            archived.update(case_id for case_id, _ in row.get("unit_tests", ()))
    authored_by_path = {Path(path): case_id for case_id, path in authored.items()}
    selected = set()
    corpus_root = root / "compliance"
    limits = _limits(_load_toml(corpus_root / "corpus.conf"))
    removed_public_fixture = False
    for relative in sorted({Path(path).with_suffix(".mtg") for path in changes
                            if path.startswith("compliance/cases/") and Path(path).suffix in {".mtg", ".check"}}):
        path = _inside(root, str(relative))
        if not path.is_file():
            if path.with_suffix(".check").is_file():
                raise CorpusError(f"{path}: changed expectation has no input fixture")
            removed_public_fixture = True
            continue
        case_id = authored_by_path.get(relative)
        if case_id is None:
            case_id = _load_case(corpus_root, path, limits, {}).case_id
            if case_id in authored and (root / authored[case_id]).is_file():
                raise CorpusError(f"{path}: duplicate case ID {case_id}")
            authored[case_id] = str(relative)
        selected.add(case_id)
    if removed_public_fixture:
        validate_archived_support_links(root, archived)

    # A changed support record owns the live instances it now declares. A
    # changed template also selects all its instances in untouched records.
    support_changes = {path for path in changes if path.startswith("fixtures/card-support/")
                       and "/cards/" in path and path.endswith(".json")}
    generated = {case_id for case_id, (path, owner) in instances.items()
                 if owner in selected and path not in support_changes}
    updated_instances = set()
    for relative in sorted(support_changes):
        path = _inside(root, relative)
        if path.is_file():
            record = json.loads(path.read_text(encoding="utf-8"))
            for row in record.get("instances", ()):
                case_id = row["case_id"]
                previous = instances.get(case_id)
                if (case_id in updated_instances or case_id in selected
                        or (previous is not None and previous[0] not in support_changes)):
                    raise CorpusError(f"{path}: duplicate case ID {case_id}")
                instances[case_id] = (relative, row["template"])
                updated_instances.add(case_id)
                generated.add(case_id)
    selected.update(generated)
    if requested:
        unavailable = set(requested) - selected
        if unavailable:
            raise CorpusError(f"IDs are not in the runnable delta: {sorted(unavailable)}")
        selected.intersection_update(requested)
    return authored, instances, selected


def load_packet(root, packet_id, authored, instances, selected):
    corpus_root = root / "compliance"
    manifest = _load_toml(corpus_root / "corpus.conf")
    limits = _limits(manifest)
    suite_path = corpus_root / "suites/comprehensive.conf"
    policy = _execution_policy(suite_path, "comprehensive", _load_toml(suite_path))
    selected_instances = selected & instances.keys()
    templates = {instances[case_id][1] for case_id in selected_instances}
    if templates - authored.keys():
        raise CorpusError(f"{packet_id}: instance template is outside the packet")
    cases = {}
    for case_id in sorted((selected & authored.keys()) | templates):
        path = _inside(root, authored[case_id])
        if path.suffix != ".mtg" or not path.is_relative_to(corpus_root / "cases"):
            raise CorpusError(f"{path}: expected a compliance case path")
        case = _load_case(corpus_root, path, limits, {})
        if case.case_id != case_id:
            raise CorpusError(f"{path}: expected case ID {case_id}, found {case.case_id}")
        cases[case_id] = case

    manifests = defaultdict(list)
    support_records = {}
    for case_id in sorted(selected_instances):
        relative, template = instances[case_id]
        path = _inside(root, relative)
        if path.suffix != ".json" or not path.is_relative_to(root / "fixtures/card-support"):
            raise CorpusError(f"{path}: expected a card support record")
        if path not in support_records:
            support_records[path] = json.loads(path.read_text(encoding="utf-8"))
        record = support_records[path]
        matches = [row for row in record.get("instances", ()) if row["case_id"] == case_id]
        if len(matches) != 1 or matches[0]["template"] != template:
            raise CorpusError(f"{path}: missing or moved instance {case_id}")
        prefix, set_code, _ = case_id.split(".", 2)
        if prefix != "set":
            raise CorpusError(f"{path}: expected a set case ID, found {case_id}")
        manifests[set_code].append({"id": case_id, "card": record["name"], "template": template,
                                   "bindings": matches[0].get("bindings", {})})
    _load_instances(corpus_root, limits, cases, manifests)
    _validate_case_releases(manifest, cases)
    _validate_persistence_families(cases)
    case_ids = tuple(sorted(selected, key=lambda case_id: cases[case_id].input_path))
    suite = Suite(packet_id, "focused", suite_path, case_ids, policy)
    return Corpus(corpus_root, manifest, limits, cases, {suite.name: suite}), suite


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("packet", nargs="?")
    parser.add_argument("--changed-since", metavar="REVISION",
                        help="run changed authored cases and affected template instances together")
    parser.add_argument("--root", type=Path, default=ROOT)
    parser.add_argument("--manifest", type=Path)
    parser.add_argument("--adapter", type=Path)
    parser.add_argument("--oracle-pack", type=Path)
    parser.add_argument("--match-pack", action="store_true",
                        help="give each case the pack of its own cards, as a real match does")
    identity = parser.add_mutually_exclusive_group()
    identity.add_argument("--oracle-ids", action="store_true",
                          help="materialize selected real-card fixtures using the bundled Oracle-ID index")
    identity.add_argument("--oracle-snapshot", type=Path,
                          help="materialize selected real-card fixtures using the pinned Oracle snapshot")
    parser.add_argument("--case", action="append", default=[])
    parser.add_argument("--jobs", type=int, default=1)
    parser.add_argument("--timeout", type=float, default=30)
    parser.add_argument("--reports", type=Path)
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--list", action="store_true")
    mode.add_argument("--parse-only", action="store_true")
    args = parser.parse_args()
    if (args.packet is None) == (args.changed_since is None):
        parser.error("provide either a packet ID or --changed-since REVISION")
    root = args.root.resolve()
    manifest = args.manifest or root / "design/real-card-compliance-packets.jsonl"
    try:
        started = time.monotonic()
        if args.changed_since is None:
            name = args.packet
            packet = read_packet(manifest, name)
            authored, instances, selected = select_packet(packet, args.case)
            if not selected:
                print(f"{name} has no runnable public fixtures; see its Rust tests")
                return 0
        else:
            base, changes = changed_paths(root, args.changed_since)
            name = f"delta-{base[:12]}"
            packet = {}
            authored, instances, selected = select_changed(root, manifest, changes, args.case)
            if not selected:
                print(f"No runnable fixture changes since {base[:12]}")
                return 0
        if args.list:
            for case_id in sorted(selected):
                path = authored[case_id] if case_id in authored else instances[case_id][0]
                print(f"{case_id}\t{path}")
                for alias, (name, oracle_id) in packet.get("replacements", {}).get(case_id, {}).items():
                    print(f"  {alias} -> {name} ({oracle_id})")
            return 0
        corpus, suite = load_packet(root, name, authored, instances, selected)
        if args.oracle_ids or args.oracle_snapshot:
            corpus = materialize_suite(corpus, suite, args.oracle_snapshot)
        if args.parse_only:
            for case_id in suite.case_ids:
                apply_execution_policy(corpus.cases[case_id], suite.execution, corpus.limits)
            print(f"Parsed {len(suite.case_ids)} cases in {time.monotonic() - started:.2f} s")
            return 0
        adapter = (args.adapter or root / "target/fast/vizier-compliance-adapter").resolve()
        pack = (args.oracle_pack or root / supported_pack.pack_path(root)).resolve()
        if not adapter.is_file():
            raise CorpusError(f"prebuilt adapter is missing: {adapter}")
        if not pack.exists():
            raise CorpusError(f"Oracle pack is missing: {pack}")
        command = (str(adapter), "--oracle-pack", str(pack), *(("--match-pack",) if args.match_pack else ()))
        config = ExecutionConfig(command, args.jobs, "batch", args.timeout)
        native, recipient = run_paired_suite(corpus, suite, config)
        if args.reports:
            args.reports.mkdir(parents=True, exist_ok=True)
        for boundary, results in (("native", native), ("player-view", recipient)):
            if len(results) != len(selected) or {result.case_id for result in results} != selected:
                raise CorpusError(f"{boundary}: incomplete results for {name}")
            print(boundary)
            _record_results(results, args.reports / f"{boundary}.json" if args.reports else None, boundary)
        print(f"Ran {len(suite.case_ids)} cases on each boundary in {time.monotonic() - started:.2f} s")
        return int(not all(result.passed for result in (*native, *recipient)))
    except (AdapterFailure, CorpusError, OSError, ValueError, KeyError, TypeError) as error:
        print(error, file=sys.stderr)
        return 2


if __name__ == "__main__":
    sys.exit(main())
