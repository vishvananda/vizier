#!/usr/bin/env python3
"""Materialize generated compliance coverage and tracker views outside the worktree."""

from __future__ import annotations

import argparse
from contextlib import redirect_stdout
from dataclasses import replace
import importlib.util
import io
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile

SCRIPT_DIR = Path(__file__).resolve().parent
sys.path.insert(0, str(SCRIPT_DIR))
import card_derived
import card_generation_cache as generation

ROOT = SCRIPT_DIR.parent
NAMESPACE = "compliance-corpus"
RULES = Path("research/snapshots/magic-comprehensive-rules-2026-08-07.txt")
# Everything the index generator reads from the source root: the corpus, every
# set's support records and provenance, and each set's candidates and audit.
SOURCE_INPUTS = (
    "compliance",
    "fixtures/card-support",
    "fixtures/cards/sets",
    "fixtures/cards/unlimited-candidates.jsonl",
    "fixtures/cards/unlimited-audit.json",
)


def input_key(source: Path, pending: list[str]) -> dict:
    """Name every input of one preparation; any change is a different key."""
    rules = Path(os.environ.get("VIZIER_COMPREHENSIVE_RULES", source / RULES))
    return {
        "namespace": NAMESPACE,
        # The generator and every module it imports live in this checkout.
        "tools": generation.tree_digest(ROOT, [
            *(str(path.relative_to(ROOT)) for path in sorted(SCRIPT_DIR.glob("*.py"))),
            "compliance/runner",
        ]),
        "source": generation.tree_digest(source, SOURCE_INPUTS),
        "rules_sha256": generation.file_sha256(rules) if rules.is_file() else None,
        "pending": sorted(pending),
    }


def generate(source: Path, output: Path, pending: list[str]) -> dict:
    with tempfile.TemporaryDirectory(prefix="vizier-compliance-indexes-") as directory:
        record = Path(directory) / "outputs.json"
        command = [
            "python3", str(ROOT / "scripts/generate-compliance-indexes.py"),
            "--source-root", str(source),
            "--all-sets", "--output-root", str(output),
            "--outputs-record", str(record),
        ]
        for case_id in pending:
            command.extend(("--pending-set-case", case_id))
        completed = subprocess.run(command, cwd=source, check=True, stdout=subprocess.PIPE, text=True)
        print(completed.stdout, end="")
        return {**json.loads(record.read_text(encoding="utf-8")), "stdout": completed.stdout}


def restore(output: Path, record: dict) -> None:
    """Write exactly what the generator writes: every stale generated view."""
    for relative, contents in record["outputs"].items():
        path = output / relative
        if path.is_file() and path.read_text(encoding="utf-8") == contents:
            continue
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(contents, encoding="utf-8")
    print(record["stdout"], end="")


def generate_in_process(source: Path, output: Path, pending: list[str], *, on_cases=None, compact_workers: int = 0) -> dict:
    """Share checked case trees with the runner, only for this checkout's grammar."""
    if source != ROOT:
        raise ValueError("in-process generation requires this checkout's grammar")
    spec = importlib.util.spec_from_file_location(
        "vizier_integrated_compliance_indexes", SCRIPT_DIR / "generate-compliance-indexes.py")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    with tempfile.TemporaryDirectory(prefix="vizier-compliance-indexes-") as directory:
        record = Path(directory) / "outputs.json"
        arguments = ["--source-root", str(source), "--all-sets", "--output-root", str(output),
                     "--outputs-record", str(record)]
        for case in pending:
            arguments.extend(("--pending-set-case", case))
        captured = io.StringIO()
        with redirect_stdout(captured):
            status = module.main(arguments, case_root=output / "compliance", on_cases=on_cases,
                             compact_workers=compact_workers)
        if status:
            raise RuntimeError(f"compliance index generation failed: {status}")
        text = captured.getvalue()
        print(text, end="", flush=True)
        return {**json.loads(record.read_text(encoding="utf-8")), "stdout": text}


def prepare(source: Path, output: Path, pending: list[str], *, producer=None) -> None:
    produce = producer or generate
    compliance = output / "compliance"
    if compliance.exists():
        shutil.rmtree(compliance)
    # This private corpus is consumed as data. Copy its bytes independently,
    # without repeating stat/chmod/utime/xattr work for every fixture. The
    # runner and adapters are invoked from their original executable paths.
    shutil.copytree(source / "compliance", compliance, copy_function=shutil.copyfile)
    selected = generation.mode()
    if selected == "off":
        produce(source, output, pending)
        return
    # Unlimited, card-set and conformance checks each prepared the same corpus
    # from the same 210 sets; identical inputs now restore the first result.
    cache = generation.Cache(generation.default_root(source))
    key = input_key(source, pending)
    cached = cache.get(NAMESPACE, key)
    if cached is not None and selected == "use":
        restore(output, json.loads(cached["record"]))
        return
    record = produce(source, output, pending)
    fresh = {"record": json.dumps(record, sort_keys=True).encode()}
    if cached is not None:
        generation.verified(cached, fresh, "compliance corpus preparation")
    cache.put(NAMESPACE, key, fresh)
    return


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--source-root", type=Path, default=ROOT)
    parser.add_argument("--output-root", type=Path)
    parser.add_argument("--pending-set-case", action="append", default=[])
    parser.add_argument("--print-output-root", action="store_true")
    parser.add_argument("--run", nargs=argparse.REMAINDER,
                        help="run this checkout's compliance CLI in the preparation process")
    args = parser.parse_args(argv)
    source = args.source_root.resolve()
    output = (args.output_root or card_derived.output_root(source)).resolve()
    if args.print_output_root:
        print(output)
        return 0
    if args.run is not None and (not args.run or source != ROOT):
        parser.error("--run needs a runner command and this checkout as --source-root")
    if args.run is None:
        prepare(source, output, args.pending_set_case)
        return 0
    sys.path.insert(0, str(ROOT / "compliance/runner"))
    from mtg_compliance.cli import main as run
    from mtg_compliance.corpus import PreparedCases
    prepared = None

    def retain(cases, limits):
        nonlocal prepared
        prepared = PreparedCases(output / "compliance", limits,
                                 {case.input_path: case for case in cases.values()})

    def produce(source, output, pending):
        nonlocal prepared
        workers = max(1, min(os.cpu_count() or 1, 8))
        record = generate_in_process(source, output, pending, on_cases=retain,
                                     compact_workers=workers)
        if workers > 1 and prepared is not None and len(record["outputs"]) >= 32:
            from mtg_compliance.document_preparation import prepare_documents
            prepared = replace(prepared, documents=prepare_documents(output, record["outputs"], workers))
        return record

    prepare(source, output, args.pending_set_case, producer=produce)
    pending = [value for case in args.pending_set_case for value in ("--pending-set-case", case)]
    return run(["--root", str(output / "compliance"), *pending, *args.run],
               prepared_cases=prepared)


if __name__ == "__main__":
    raise SystemExit(main())
