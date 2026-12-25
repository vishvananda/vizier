#!/usr/bin/env python3
"""Audit a combined Oracle lowering batch and replay its affected cases on both boundaries."""

import argparse
from collections import defaultdict
import csv
import gzip
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[1]
CASES = Path("compliance/cases")
VERIFIED = Path("fixtures/cards/supported-playtest.jsonl")
FACES = Path("research/snapshots/oracle-faces.jsonl.gz")
PRINTINGS = ROOT / "research/snapshots/default-cards.jsonl.gz"
CASE_ID = re.compile(r'^\s*id\s*=\s*"([^"]+)"\s*;', re.MULTILINE)
REFERENCE = re.compile(r'"((?:[^"\\\n]|\\.)*)"')
UUID = re.compile(r'[0-9a-f]{8}-(?:[0-9a-f]{4}-){3}[0-9a-f]{12}')
# The adapter materializes sources for mana declared in a fixture. Match
# FIXTURE_BASIC_LANDS in vizier-compliance/src/content/pack.rs.
FIXTURE_BASIC_LANDS = {"Plains", "Island", "Swamp", "Mountain", "Forest"}


def edited_cases(base):
    paths = set()
    for args in (["diff", "--name-only", "-z", base], ["ls-files", "-z", "--others", "--exclude-standard"]):
        names = subprocess.check_output(["git", *args, "--", CASES], cwd=ROOT)
        for raw in names.split(b"\0"):
            path = Path(os.fsdecode(raw))
            if path.suffix in (".mtg", ".check"):
                paths.add(path.with_suffix(".mtg"))
    return paths


def card_aliases(cards):
    aliases = defaultdict(set)
    for oid, name in cards.items():
        for alias in [name, *name.split(" // ")]:
            aliases[alias].add(oid)
    return aliases


def references(source, cards, aliases):
    hits = set(UUID.findall(source)).intersection(cards)
    for quoted in REFERENCE.findall(source):
        if '\\' in quoted:
            quoted = quoted.replace(r'\"', '"').replace('\\\\', '\\')
        hits.update(aliases.get(quoted, ()))
    return hits


def witnesses(root, cases, authored, review):
    """Include earlier unverified admissions used by this batch's fixtures."""
    with review.open() as stream:
        cards = {r["oracle_id"]: r["name"] for r in csv.DictReader(stream, delimiter="\t")}
    aliases = card_aliases(cards)
    selected = set()
    for case in cases.intersection(authored):
        selected.update(references((root / authored[case]).read_text(), cards, aliases))
    return selected


def select(root, changes, edited, include, *, authored=None):
    """Return case IDs, including generated instances, and the cards they exercise."""
    aliases = card_aliases(changes)
    selected = set()
    covered = set()
    for path in (root / CASES).rglob("*.mtg"):
        source = path.read_text()
        hits = references(source, changes, aliases)
        relative = path.relative_to(root)
        match = CASE_ID.search(source)
        if authored is not None and match:
            case_id = match[1]
            if case_id in authored:
                raise ValueError(f"duplicate case ID {case_id} in {relative} and {authored[case_id]}")
            authored[case_id] = relative
        if hits or relative in edited or any(term in str(relative) for term in include):
            if not match:
                raise ValueError(f"missing case ID in {relative}")
            selected.add(match[1])
            covered.update(hits)
    # Template instances have no individual .mtg file. Multiple sets can
    # provide evidence for the same identity, so include every printing.
    for path in (root / "fixtures/card-support").glob("*/cards/*/*.json"):
        if path.stem not in changes:
            continue
        record = json.loads(path.read_text())
        evidence = set(record["foundation_cases"]) | set(record["set_cases"])
        evidence.update(row["case_id"] for row in record.get("instances", []))
        if evidence:
            selected.update(evidence)
            covered.add(path.stem)
    return selected, covered


def build(jobs):
    # Optimize shared dependencies once. Keep rebuilds of the changing
    # engine and lowering code cheap for this correctness check only.
    command = ["cargo", "--config", "profile.fast.package.vizier-content-magic-compiler.incremental=true",
               "--config", "profile.fast.package.vizier-magic.incremental=true",
               "--config", "profile.fast.package.vizier-content-magic-compiler.opt-level=0",
               "--config", "profile.fast.package.vizier-magic.opt-level=0",
               "build", "--locked", "--profile", "fast", "-j", str(jobs),
               "--message-format=json-render-diagnostics", "-p", "vizier-magic",
               "--example", "oracle_runtime_audit", "-p", "vizier-compliance",
               "--features", "oracle-grammar", "--bin", "vizier-compliance-adapter",
               "-p", "vizier-content-magic-compiler", "--bin", "cardpack"]
    result = subprocess.run(command, cwd=ROOT, stdout=subprocess.PIPE, check=True)
    return {row["target"]["name"]: Path(row["executable"])
            for row in map(json.loads, result.stdout.splitlines()) if row.get("executable")}


def specialize_families(sources, selected):
    """The five versions of each selected card that can specialize.

    The catalog refuses a card that can specialize without all its versions.
    A version on its own needs neither the base card nor the other versions.
    """
    families, found = [], {}
    with sources.open() as corpus:
        for line in corpus:
            # The cards of a family name each other as combo pieces.
            if "combo_piece" not in line:
                continue
            row = json.loads(line)
            found[row["name"]] = row["oracle_id"]
            if row["oracle_id"] in selected and "Specialize" in (row.get("keywords") or ()):
                families.append({part["name"] for part in row.get("all_parts") or ()
                                 if part["component"] == "combo_piece"})
    return {found[name] for names in families for name in names if name in found}


def with_light_sets(lines, printings=PRINTINGS):
    """Add the sets of lit numbers that the printings of each Attraction show."""
    lines = list(lines)
    attractions = {index: json.loads(line) for index, line in enumerate(lines)
                   if "Attraction" in line and "Attraction" in json.loads(line).get("type_line", "")}
    if not attractions:
        return lines
    wanted = {row["oracle_id"] for row in attractions.values()}
    found = defaultdict(set)
    with gzip.open(printings, "rt") as rows:
        for line in rows:
            if '"attraction_lights"' not in line:
                continue
            row = json.loads(line)
            if row["oracle_id"] in wanted and row.get("attraction_lights"):
                found[row["oracle_id"]].add(tuple(sorted(row["attraction_lights"])))
    for index, row in attractions.items():
        row["attraction_light_sets"] = sorted(map(list, found[row["oracle_id"]]))
        lines[index] = json.dumps(row, ensure_ascii=False)
    return lines


def batch_source(verified, sources, additions, output, *, direct_cases=None):
    """Make newly admitted witnesses available before regenerating set candidates."""
    base = verified.read_text().splitlines()
    if direct_cases is not None:
        rows = list(map(json.loads, base))
        cards = {row["oracle_id"]: row["name"] for row in rows}
        aliases = card_aliases(cards)
        needed = additions | {oid for oid, name in cards.items() if name in FIXTURE_BASIC_LANDS}
        for path in direct_cases:
            needed.update(references(path.read_text(), cards, aliases))
        # Meld looks up its other front and result in the catalog. A fixture
        # can name just the physical fronts and still need the result.
        for row in rows:
            if row["oracle_id"] in needed and row.get("layout") == "meld":
                for part in row.get("all_parts") or ():
                    if part["component"] in {"meld_part", "meld_result"}:
                        needed.update(aliases.get(part["name"], ()))
        base = [line for line, row in zip(base, rows) if row["oracle_id"] in needed]
        additions = additions | specialize_families(sources, additions)
    pending = additions - {json.loads(line)["oracle_id"] for line in base}
    with sources.open() as corpus:
        for line in corpus:
            if not pending:
                break
            oid = json.loads(line)["oracle_id"]
            if oid in pending:
                base.append(line.rstrip("\n"))
                pending.remove(oid)
    if pending:
        raise ValueError(f"missing witnesses in source corpus: {sorted(pending)}")
    output.write_text("".join(f"{line}\n" for line in with_light_sets(base)))


def run(args):
    out = args.output.resolve()
    out.mkdir(parents=True, exist_ok=True)
    sources = args.sources.resolve()
    previous = args.previous.resolve()
    audit = args.plan_from or out / "audit.jsonl"
    if not args.plan_from:
        if audit.resolve() == previous:
            raise ValueError("choose a separate directory for the new audit")
        # Check changed fixtures before paying for a build, audit and pack.
        subprocess.run([sys.executable, ROOT / "scripts/run-compliance-packet.py",
                        "--changed-since", args.base, "--parse-only"], cwd=ROOT, check=True)
        tools = build(args.jobs)
        temporary = out / "audit.partial"
        with temporary.open("w") as stream:
            subprocess.run([tools["oracle_runtime_audit"], sources, "--published-faces", ROOT / FACES,
                            "--jobs", str(args.jobs)], stdout=stream, cwd=ROOT, check=True)
        temporary.replace(audit)
    subprocess.run([sys.executable, ROOT / "scripts/oracle_reset_report.py", audit.resolve(), sources,
                    out, "--previous", previous, "--require-runtime", "--verified-sources", ROOT / VERIFIED],
                   cwd=ROOT, check=True)
    with (out / "changes.tsv").open() as stream:
        changes = {r["oracle_id"]: r["name"] for r in csv.DictReader(stream, delimiter="\t")
                   if r["baseline"] == "previous" and r["after_hash"]}
    authored = {}
    cases, covered = select(ROOT, changes, edited_cases(args.base), args.include, authored=authored)
    cases.update(args.case)
    (out / "case-ids.txt").write_text("".join(f"{case}\n" for case in sorted(cases)))
    (out / "without-case.tsv").write_text("".join(
        f"{oid}\t{changes[oid]}\n" for oid in sorted(changes.keys() - covered)))
    print(f"{len(cases)} paired cases, {len(changes) - len(covered)} changed cards without a direct case",
          flush=True)
    if args.plan_from:
        return
    if not cases:
        raise ValueError("no affected cases found, add a foundation case or specify --case or --include")
    source, pack = out / "batch.jsonl", out / "batch.vzc"
    additions = covered | witnesses(ROOT, cases, authored, out / "card-review.tsv")
    direct_cases = None
    if args.witness_pack and foundation_packet(cases, authored):
        direct_cases = [ROOT / authored[case] for case in sorted(cases)]
    batch_source(ROOT / VERIFIED, sources, additions, source, direct_cases=direct_cases)
    subprocess.run([tools["cardpack"], "build-packs", "--oracle-grammar", "--published-faces", ROOT / FACES,
                    "--jobs", str(args.jobs), source, out / "batch.evidence", pack], cwd=ROOT, check=True)
    adapter = tools["vizier-compliance-adapter"]
    subprocess.run([adapter, "--oracle-pack", pack, "check-published-pack"], cwd=ROOT, check=True)
    run_cases(adapter, pack, cases, out, args.jobs, authored=authored)


def foundation_packet(cases, authored):
    """Use the focused runner only when every selected case is a direct foundation fixture."""
    if not cases or not authored or not all(
            case.startswith("foundation.") and case in authored
            and authored[case].is_relative_to(CASES / "foundation") for case in cases):
        return None
    return {"id": "lowering", "cases": [[case, str(authored[case])] for case in sorted(cases)]}


def run_cases(adapter, pack, cases, out, jobs, *, authored=None):
    packet = foundation_packet(cases, authored)
    if packet:
        # The packet runner uses the same comprehensive checkpoint and replay
        # policy, and verifies the complete ID set on each boundary.
        manifest = out / "foundation.jsonl"
        manifest.write_text(json.dumps(packet) + "\n")
        with tempfile.TemporaryDirectory(prefix="oracle-reports-", dir=out) as reports:
            result = subprocess.run([sys.executable, ROOT / "scripts/run-compliance-packet.py",
                                     packet["id"], "--manifest", manifest, "--adapter", adapter,
                                     "--oracle-pack", pack, "--jobs", str(jobs), "--reports", reports],
                                    cwd=ROOT)
            for name, target in (("native", "native"), ("player-view", "player")):
                report = Path(reports) / f"{name}.json"
                if report.exists() or result.returncode == 0:
                    report.replace(out / f"{target}.json")
            result.check_returncode()
        return
    # Corpus preparation replaces its output tree. Publication can be reading
    # the worktree's shared indexes while this batch runs.
    with tempfile.TemporaryDirectory(prefix="oracle-cases-", dir=out) as corpus:
        subprocess.run([sys.executable, ROOT / "scripts/prepare-compliance-corpus.py",
                        "--output-root", corpus, "--run", "test", "all", "--adapter", adapter,
                        "--adapter-arg=--oracle-pack", f"--adapter-arg={pack}", "--transport", "batch",
                        "--jobs", str(jobs), "--json-report", out / "native.json",
                        "--also-player-view-report", out / "player.json",
                        *[arg for case in sorted(cases) for arg in ("--case", case)]], cwd=ROOT, check=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("sources", type=Path, help="ordinary source JSONL for the entire card pool")
    parser.add_argument("previous", type=Path, help="last accepted runtime audit JSONL")
    parser.add_argument("output", type=Path, help="scratch directory for this batch")
    parser.add_argument("--base", default="HEAD", help="Git baseline for edited cases, including checks")
    parser.add_argument("--include", action="append", default=[], help="also select this case path substring")
    parser.add_argument("--case", action="append", default=[], help="also select this case ID")
    parser.add_argument("--jobs", type=int, default=2)
    parser.add_argument("--witness-pack", action="store_true",
                        help="for direct foundation cases, pack only referenced cards and fixture lands")
    parser.add_argument("--plan-from", type=Path, help="only generate a case plan from an existing runtime audit")
    args = parser.parse_args()
    if args.jobs < 1:
        parser.error("--jobs must be positive")
    try:
        run(args)
    except (ValueError, OSError, subprocess.CalledProcessError) as error:
        parser.exit(1, f"{error}\n")


if __name__ == "__main__":
    main()
