#!/usr/bin/env python3
"""Run original Cantrip scenarios through a PlayerView adapter."""

from __future__ import annotations

import argparse

from collections import Counter
from concurrent.futures import ThreadPoolExecutor
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory


EXPECTED_DIFFERENCES = Path(__file__).resolve().with_name("cantrip-expected-differences.json")


def _parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("paths", nargs="*", type=Path, metavar="FILE_OR_DIRECTORY")
    parser.add_argument("--manifest", type=Path, action="append", default=[],
                        help="one .cantrip path per line, relative to the manifest")
    parser.add_argument("--adapter", required=True, help="path to vizier-cantrip-scenarios")
    parser.add_argument("--jobs", type=int, default=max(1, min(os.cpu_count() or 1, 8)))
    parser.add_argument("--timeout", type=float, default=900,
                        help="seconds allowed for preparation or each worker")
    parser.add_argument("--json-report", type=Path)
    parser.add_argument("--allow-skips", action="store_true",
                        help="allow unsupported cases alongside passing or expected results")
    parser.add_argument("--expected-differences", type=Path, default=EXPECTED_DIFFERENCES,
                        help="pinned Cantrip fixtures and their accepted mismatch diagnostics")
    return parser


def _scenarios(inputs: list[Path]) -> list[str]:
    paths = set()
    for path in inputs:
        if path.is_dir():
            paths.update(str(case.resolve()) for case in path.rglob("*.cantrip") if case.is_file())
        elif path.is_file() and path.suffix == ".cantrip":
            paths.add(str(path.resolve()))
        else:
            raise ValueError(f"expected a .cantrip file or directory: {path}")
    if not paths:
        raise ValueError("no .cantrip scenarios found")
    return sorted(paths)


def _replay(adapter: str, paths: list[str], env: dict[str, str], timeout: float) -> list[dict]:
    completed = subprocess.run(
        [adapter, "--json", *paths], env=env, timeout=timeout,
        capture_output=True, text=True, encoding="utf-8", check=False,
    )
    if completed.returncode not in (0, 1, 3):
        raise RuntimeError(f"Cantrip adapter exited {completed.returncode}: {completed.stderr.strip()}")
    cases = {}
    expected = set(paths)
    for line in completed.stdout.splitlines():
        record = json.loads(line)
        if (not isinstance(record, dict)
                or not isinstance(record.get("path"), str)
                or record["path"] not in expected
                or record["path"] in cases
                or record.get("status") not in ("PASS", "FAIL", "SKIP")
                or (record.get("diagnostic") is not None and not isinstance(record["diagnostic"], str))):
            raise RuntimeError(f"unexpected Cantrip adapter result: {line}")
        cases[record["path"]] = record
    missing = expected - cases.keys()
    if missing:
        raise RuntimeError(f"Cantrip adapter omitted {len(missing)} results, starting with {min(missing)}"
                           f": {completed.stderr.strip()}")
    return [cases[path] for path in paths]


def _expected_differences(path: Path) -> dict[str, dict[str, str]]:
    entries = json.loads(path.read_text(encoding="utf-8"))
    if not isinstance(entries, dict):
        raise ValueError(f"expected Cantrip differences must be keyed by fixture name: {path}")
    for name, entry in entries.items():
        if (Path(name).name != name or not name.endswith(".cantrip")
                or not isinstance(entry, dict) or entry.keys() != {"sha256", "diagnostic", "reason"}
                or not all(isinstance(value, str) and value.strip() for value in entry.values())
                or len(entry["sha256"]) != 64 or set(entry["sha256"]) - set("0123456789abcdef")):
            raise ValueError(f"invalid expected Cantrip difference for {name!r} in {path}")
    return entries


def _apply_expectation(record: dict, entries: dict[str, dict[str, str]]) -> dict:
    path = Path(record["path"])
    expected = entries.get(path.name)
    if expected is None:
        return record
    observed = record["status"]
    diagnostic = record.get("diagnostic")
    status = "FAIL"
    if hashlib.sha256(path.read_bytes()).hexdigest() != expected["sha256"]:
        diagnostic = "fixture changed since its expected difference was recorded"
    elif observed == "PASS":
        status = "XPASS"
        diagnostic = "fixture passed with an expected difference still recorded"
    elif observed == "FAIL" and diagnostic == expected["diagnostic"]:
        status = "XFAIL"
    return {**record, "status": status, "diagnostic": diagnostic,
            "observed_status": observed, "observed_diagnostic": record.get("diagnostic"),
            "expected_difference": expected["reason"]}


def main(argv: list[str] | None = None) -> int:
    args = _parser().parse_args(argv)
    try:
        inputs = list(args.paths)
        for manifest in args.manifest:
            inputs.extend(manifest.parent / path for path in manifest.read_text(encoding="utf-8").splitlines()
                          if path)
        paths = _scenarios(inputs)
        expected = _expected_differences(args.expected_differences)
        if args.jobs < 1 or not 0 < args.timeout < float("inf"):
            raise ValueError("jobs and timeout must be positive")
    except (OSError, ValueError) as error:
        print(error, file=sys.stderr)
        return 2

    try:
        with TemporaryDirectory(prefix="vizier-cantrip-") as directory:
            base = str(Path(directory) / "prepared.vzp")
            prepared = subprocess.run(
                [args.adapter, "--prepare-base", base], timeout=args.timeout,
                capture_output=True, text=True, encoding="utf-8", check=False,
            )
            if prepared.returncode:
                raise RuntimeError(f"Cantrip adapter preparation failed: {prepared.stderr.strip()}")
            env = dict(os.environ, VIZIER_COMPLIANCE_PREPARED_BASE=base)
            jobs = min(args.jobs, len(paths))
            with ThreadPoolExecutor(max_workers=jobs) as pool:
                workers = [pool.submit(_replay, args.adapter, paths[index::jobs], env, args.timeout)
                           for index in range(jobs)]
                results = sorted((record for worker in workers for record in worker.result()),
                                 key=lambda record: record["path"])
        results = [_apply_expectation(record, expected) for record in results]
        counts = Counter(record["status"] for record in results)
        for record in results:
            if record["status"] != "PASS":
                diagnostic = record.get("diagnostic") or ""
                if reason := record.get("expected_difference"):
                    diagnostic = f"{diagnostic} (expected difference: {reason})"
                print(f"{record['status']} {record['path']}: {diagnostic}")
        print(f"{counts['PASS']} passed, {counts['FAIL']} failed, {counts['SKIP']} skipped, "
              f"{counts['XFAIL']} expected differences, {counts['XPASS']} unexpected passes")
        if args.json_report is not None:
            report = {"format": "cantrip", "boundary": "player-view", "counts": dict(counts),
                      "results": results}
            args.json_report.write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
        return int(bool(counts["FAIL"] or counts["XPASS"] or (counts["SKIP"] and not args.allow_skips)
                        or not (counts["PASS"] or counts["XFAIL"])))
    except (OSError, ValueError, RuntimeError, subprocess.TimeoutExpired) as error:
        print(error, file=sys.stderr)
        return 3


if __name__ == "__main__":
    raise SystemExit(main())
