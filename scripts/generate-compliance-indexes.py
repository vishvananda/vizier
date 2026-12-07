#!/usr/bin/env python3
"""Derive compliance suite, rule-link, and set-card indexes from fixtures."""

from __future__ import annotations

import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import sys
import tomllib

SCRIPT_DIR = Path(__file__).resolve().parent
sys.path.insert(0, str(SCRIPT_DIR))
import card_support
import card_template_instances as template_instances
import card_set


ROOT = SCRIPT_DIR.parent
COMPLIANCE = ROOT / "compliance"
RUNNER = COMPLIANCE / "runner"


def case_grammar_runner(argv: list[str]) -> Path:
    """The runner whose case grammar parses the corpus: the source root's, when it ships one.

    A foundation that adds a compliance fact ships it in its own tree's runner. The helper runs that tree's
    `compliance/run.py` anyway, but this generator, run from the pinned checkout, parsed the tree's cases with the
    pinned grammar first: corpus-fnd-889e9f0d (2026-10-12) added `commander_eligible` and every case-check failed
    with "unknown object fact". The preparation cache key already covers the source tree's `compliance/`.
    """
    early = argparse.ArgumentParser(add_help=False)
    early.add_argument("--source-root", type=Path, default=ROOT)
    known, _ = early.parse_known_args(argv)
    candidate = known.source_root.resolve() / "compliance" / "runner"
    return candidate if (candidate / "mtg_compliance").is_dir() else RUNNER


sys.path.insert(0, str(case_grammar_runner(sys.argv[1:]) if __name__ == "__main__" else RUNNER))

from mtg_compliance.corpus import _limits, _load_cases  # noqa: E402


RULE = re.compile(r"^([1-9][0-9]{2}(?:\.[0-9]+[a-z]?)*)\.?\s")
RULE_COVERAGE = COMPLIANCE / "coverage" / "comprehensive.conf"
RULE_COVERAGE_SOURCE = COMPLIANCE / "coverage" / "comprehensive-source.conf"
SETS_COVERAGE = COMPLIANCE / "coverage" / "sets.conf"
SET_SUITE_INDEX = COMPLIANCE / "suites" / "sets" / "index.conf"


def main(argv: list[str] | None = None, *, case_root: Path | None = None, on_cases=None, compact_workers: int = 0) -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--check", action="store_true")
    parser.add_argument("--set-code", action="append")
    parser.add_argument("--all-sets", action="store_true")
    parser.add_argument("--pending-set-case", action="append", default=[])
    parser.add_argument("--source-root", type=Path, default=ROOT)
    parser.add_argument("--output-root", type=Path, default=ROOT)
    parser.add_argument(
        "--outputs-record", type=Path,
        help="also write every generated path and its text as JSON, for reuse",
    )
    arguments = parser.parse_args(argv)

    source = arguments.source_root.resolve()
    compliance = source / "compliance"
    rule_coverage = compliance / "coverage" / "comprehensive.conf"
    sets_coverage = compliance / "coverage" / "sets.conf"
    set_suite_index = compliance / "suites" / "sets" / "index.conf"
    manifest = tomllib.loads((compliance / "corpus.conf").read_text(encoding="utf-8"))
    # The integrated runner owns a byte-for-byte private copy of these cases.
    # Use its paths from the first parse so subsequent validation can retain
    # the same byte/limit-bound parsed inputs. Other callers use source paths.
    limits = _limits(manifest)
    if compact_workers > 1 and source != ROOT:
        raise ValueError("compact preparation requires this checkout's grammar")
    options = {"compact_workers": compact_workers} if compact_workers > 1 else {}
    with card_set.shared_support_records():
        # Every set's template instances, from its own support records: the corpus includes them whichever
        # sets this run indexes, so rule coverage does not depend on the selection.
        manifests = {}
        if (source / "fixtures" / "card-support").is_dir():
            for code in selected_set_codes(None, True, source):
                values = template_instances.entries(card_set.set_records(card_set.set_context(code, source)))
                if values:
                    manifests[code] = values
        if manifests:
            # A tree whose records carry no instances keeps the loader's original call: an older tree's own
            # grammar (case_grammar_runner) takes no `instances`.
            options["instances"] = manifests
        cases = _load_cases(case_root or compliance, limits, **options)
        if on_cases is not None:
            on_cases(cases, limits)
        cases = without_pending_set_cases(cases, arguments.pending_set_case)
        ordered = sorted(cases.values(), key=lambda case: str(case.input_path))
        by_id = {case.case_id: case for case in ordered}

        codes = selected_set_codes(arguments.set_code, arguments.all_sets, source)
        outputs = {
            rule_coverage: render_rule_coverage(
                by_id, allow_tracked_rules=True, source_root=source
            )
        }
        for code, values in manifests.items():
            outputs[source / template_instances.DIRECTORY / f"{code}.toml"] = template_instances.render(code, values)
        outputs.update(_set_outputs(arguments, source, compliance, codes, by_id, sets_coverage, set_suite_index))
    return _write_outputs(arguments, source, outputs, cases)


def _set_outputs(arguments, source, compliance, codes, by_id, sets_coverage, set_suite_index) -> dict:
    outputs = {}
    set_values = []
    for code in codes:
        context = card_set.set_context(code, source)
        collection = card_support.load_collection(context.collection, code)
        support_records = source_support_records(context, source)
        set_values.append((context, collection, support_records))
        coverage = set_coverage_values(
            collection,
            support_records,
            card_set.load_original_set_provenance(context, support_records),
            by_id,
            context.candidates,
            context.audit,
        )
        outputs[context.coverage] = render_set_coverage(coverage)
        outputs[context.tracker] = card_set.render_tracker(coverage)
    if arguments.all_sets:
        outputs[sets_coverage] = render_sets_coverage(set_values, sets_coverage)
        outputs[set_suite_index] = render_set_suite_index(codes)
        outputs[compliance / "corpus.conf"] = render_corpus_suites(
            (compliance / "corpus.conf").read_text(encoding="utf-8"), codes
        )
        for context, collection, _ in set_values:
            outputs[compliance / "suites" / "sets" / f"{context.set_code}.conf"] = (
                render_set_suite(collection)
            )
    return outputs


def _write_outputs(arguments, source, outputs, cases) -> int:
    stale = []
    for source_path, contents in outputs.items():
        path = arguments.output_root / source_path.relative_to(source)
        if path.is_file() and path.read_text(encoding="utf-8") == contents:
            continue
        stale.append(path)
        if not arguments.check:
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(contents, encoding="utf-8")
    if stale and arguments.check:
        for path in stale:
            print(f"stale generated compliance index: {path}", file=sys.stderr)
        return 1
    action = "checked" if arguments.check else "generated"
    summary = f"{action} {len(outputs)} compliance indexes from {len(cases)} cases"
    if arguments.outputs_record is not None:
        arguments.outputs_record.write_text(json.dumps({
            "summary": summary,
            "outputs": {
                str(path.relative_to(source)): contents for path, contents in outputs.items()
            },
        }), encoding="utf-8")
    print(summary)
    return 0


def source_support_records(context, source_root: Path) -> list[dict]:
    """Load support using the evidence policy tracked by the exact source root."""
    records = card_set.set_records(context)
    if (
        source_root / "compliance" / "coverage" / "comprehensive-source.conf"
    ).is_file():
        return card_set.inherit_verification(context, records)
    return records


def without_pending_set_cases(cases: dict, pending_case_ids: list[str]) -> dict:
    pending = set(pending_case_ids)
    invalid = sorted(case_id for case_id in pending if not case_id.startswith("set."))
    if invalid:
        raise ValueError(f"pending set case has invalid ID: {invalid[0]}")
    unknown = sorted(pending - cases.keys())
    if unknown:
        raise ValueError(f"pending set case is absent: {unknown[0]}")
    return {case_id: case for case_id, case in cases.items() if case_id not in pending}


def selected_set_codes(
    requested: list[str] | None, all_sets: bool, root: Path = ROOT
) -> list[str]:
    if requested and all_sets:
        raise ValueError("use --set-code or --all-sets, not both")
    if all_sets:
        support = root / "fixtures" / "card-support"
        return sorted(
            path.name
            for path in support.iterdir()
            if path.is_dir() and (path / "collection.json").is_file()
        )
    values = requested or ["2ED"]
    return sorted({card_support.canonical_set_code(code) for code in values})


def render_sets_coverage(
    set_values: list[tuple], coverage: Path = SETS_COVERAGE
) -> str:
    existing = tomllib.loads(coverage.read_text(encoding="utf-8"))
    lines = [
        f"coverage_version = {existing['coverage_version']}",
        f"oracle_release = {json.dumps(existing['oracle_release'])}",
        "",
    ]
    for context, collection, records in set_values:
        lines.extend(
            [
                "[[sets]]",
                f"code = {json.dumps(context.set_code)}",
                'disposition = "suite"',
                f'manifest = "suites/sets/{context.set_code}.conf"',
                f'card_coverage = "coverage/sets/{context.set_code}.conf"',
                f"printing_count = {sum(len(card['collector_numbers']) for card in records)}",
                f"oracle_card_count = {len(records)}",
                f"membership_sha256 = {json.dumps(card_support.membership_hash(records))}",
                "",
            ]
        )
    for value in existing["sets"]:
        if value["disposition"] == "suite":
            continue
        lines.extend(
            [
                "[[sets]]",
                f"code = {json.dumps(value['code'])}",
                f"disposition = {json.dumps(value['disposition'])}",
                f"equivalent_to = {json.dumps(value['equivalent_to'])}",
                f"oracle_sha256 = {json.dumps(value['oracle_sha256'])}",
                f"rationale = {json.dumps(value['rationale'])}",
                "",
            ]
        )
    return "\n".join(lines)


SUITE_LIST = re.compile(r'^suites = \[\n(?:  "[^"\n]+",\n)*\]\n', re.MULTILINE)


def render_corpus_suites(corpus: str, codes: list[str]) -> str:
    """List every set suite in the corpus manifest; the runner loads only these."""
    matches = list(SUITE_LIST.finditer(corpus))
    if len(matches) != 1:
        raise ValueError("corpus.conf must list its suites one per line")
    suites = [
        path
        for path in tomllib.loads(corpus)["suites"]
        if not path.startswith("suites/sets/")
    ]
    suites.extend(f"suites/sets/{code}.conf" for code in codes)
    listed = "".join(f"  {json.dumps(path)},\n" for path in suites)
    start, end = matches[0].span()
    return f"{corpus[:start]}suites = [\n{listed}]\n{corpus[end:]}"


def render_set_suite_index(codes: list[str]) -> str:
    return "\n".join(
        [
            "index_version = 1",
            'coverage = "coverage/sets.conf"',
            f"suites = {json.dumps(codes)}",
            "",
        ]
    )


def render_set_suite(collection: dict) -> str:
    code = collection["set_code"]
    return "\n".join(
        [
            f"name = {json.dumps(code)}",
            'kind = "set"',
            f"set_code = {json.dumps(code)}",
            f"rules_release = {json.dumps(collection['rules_release'])}",
            f"oracle_release = {json.dumps(collection['oracle_release'])}",
            'defaults = "isolated_action_v3"',
            'execution = { checkpoint = "final", replay = "final" }',
            (
                'select = { id_prefixes = ["foundation."], tags = '
                f'["set:{code}"] }}'
            ),
            "",
        ]
    )


def render_rule_coverage(
    by_id: dict, *, allow_tracked_rules: bool, source_root: Path = ROOT
) -> str:
    source_root = source_root.resolve()
    source = source_root / "compliance" / "coverage" / "comprehensive-source.conf"
    if not source.is_file():
        # Packet bases from before the generated/source split carry the same
        # pinned rule inventory in the tracked generated view.
        source = source_root / "compliance" / "coverage" / "comprehensive.conf"
    existing = tomllib.loads(source.read_text(encoding="utf-8"))
    overrides = {entry["number"]: entry for entry in existing["rules"]}
    links: dict[str, list[str]] = {}
    for case in by_id.values():
        for number in case.covers:
            links.setdefault(number, []).append(case.case_id)
    rules_path = Path(
        os.environ.get(
            "VIZIER_COMPREHENSIVE_RULES",
            source_root
            / "research"
            / "snapshots"
            / "magic-comprehensive-rules-2026-08-07.txt",
        )
    )
    if rules_path.is_file():
        numbers = numbered_rules(rules_path)
    elif allow_tracked_rules:
        numbers = [entry["number"] for entry in existing["rules"]]
        print("Optional Comprehensive Rules snapshot absent; using pinned rule inventory")
    else:
        raise FileNotFoundError(
            "compliance index update requires the pinned Comprehensive Rules snapshot; "
            "run scripts/sync_research.py restore"
        )
    index_hash = hashlib.sha256(("\n".join(numbers) + "\n").encode()).hexdigest()
    lines = [
        "coverage_version = 1",
        f"rules_release = {json.dumps(existing['rules_release'])}",
        f"rules_sha256 = {json.dumps(existing['rules_sha256'])}",
        f"rule_count = {len(numbers)}",
        f"rule_index_sha256 = {json.dumps(index_hash)}",
        "",
    ]
    for number in numbers:
        old = overrides[number]
        case_ids = sorted(links.get(number, []), key=lambda case_id: str(by_id[case_id].input_path))
        disposition = "tested" if case_ids else old.get("disposition", "pending")
        lines.extend(["[[rules]]", f"number = {json.dumps(number)}", f"disposition = {json.dumps(disposition)}"])
        for field in ("rule", "reason"):
            if field in old:
                lines.append(f"{field} = {json.dumps(old[field])}")
        if case_ids:
            encoded = ", ".join(json.dumps(case_id) for case_id in case_ids)
            lines.append(f"cases = [{encoded}]")
        lines.append("")
    return "\n".join(lines)


def numbered_rules(path: Path) -> list[str]:
    result = []
    seen = set()
    for line in path.read_text(encoding="utf-8").splitlines():
        match = RULE.match(line)
        if match is not None and match.group(1) not in seen:
            seen.add(match.group(1))
            result.append(match.group(1))
    return result


def set_coverage_values(
    collection: dict,
    records: list[dict],
    original_set_codes: dict[str, list[str]],
    by_id: dict,
    candidates_path: Path,
    audit_path: Path,
) -> dict:
    """Build coverage once for its TOML and tracker views."""
    if type(collection["coverage_version"]) is not int:
        raise ValueError(f"{collection['set_code']} coverage_version must be an integer")
    inventory = card_support.source_inventory_with_provenance_bytes(
        collection, records, original_set_codes
    )
    audit = json.loads(audit_path.read_text(encoding="utf-8"))
    compiler_hash = audit.get("compiler_hash")
    if not isinstance(compiler_hash, str) or len(compiler_hash) != 64:
        raise ValueError(f"{collection['set_code']} audit has no valid compiler hash")
    values = {
        "coverage_version": collection["coverage_version"],
        "source_inventory_schema_version": 3,
        **{field: collection[field] for field in (
            "set_code", "set_name", "released_at", "rules_release", "oracle_release",
            "oracle_sha256", "source", "source_retrieved_on", "set_api_uri", "membership_uri",
        )},
    }
    if collection["schema"] == 2:
        values["membership_source_sha256"] = collection["membership_source_sha256"]
    values.update({
        "membership_sha256": card_support.membership_hash(records),
        "printing_count": sum(len(card["collector_numbers"]) for card in records),
        "oracle_card_count": len(records),
        "baseline_audited_on": collection["baseline_audited_on"],
        "source_inventory_sha256": hashlib.sha256(inventory).hexdigest(),
        "candidate_source_sha256": hashlib.sha256(candidates_path.read_bytes()).hexdigest(),
        "baseline_compiler_hash": compiler_hash,
    })
    cards = []
    for card in records:
        evidence = card.get("foundation_cases", []) + card.get("set_cases", [])
        rules = sorted({number for case_id in evidence for number in by_id[case_id].covers}, key=rule_key)
        cards.append({
            **{field: card[field] for field in (
                "name", "oracle_id", "collector_numbers", "import_status", "verification_status",
            )},
            "foundation_cases": card.get("foundation_cases", []),
            "rules": rules,
            "set_cases": card.get("set_cases", []),
        })
    values["cards"] = cards
    return values


def render_set_coverage(values: dict) -> str:
    lines = [f"{key} = {json.dumps(value)}" for key, value in values.items() if key != "cards"]
    lines.append("")
    for card in values["cards"]:
        lines.append("[[cards]]")
        lines.extend(
            f"{key} = {json.dumps(value, ensure_ascii=key != 'name')}"
            for key, value in card.items()
        )
        lines.append("")
    return "\n".join(lines)


def rule_key(number: str) -> tuple:
    return tuple((int(value[:-1]), value[-1]) if value[-1:].isalpha() else (int(value), "") for value in number.split("."))


if __name__ == "__main__":
    raise SystemExit(main())
