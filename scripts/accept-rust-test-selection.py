#!/usr/bin/env python3
"""Review and accept the canonical Rust test-selection fingerprint."""

from __future__ import annotations

import hashlib
import importlib.util
import json
from pathlib import Path
import sys
from card_agent_paths import ROOT


POLICY = ROOT / "policy" / "required-tests.json"
RUNNER = ROOT / "scripts" / "run-rust-tests.py"
LAST_REPORT = ROOT / "target" / "verify" / "report.json"


def main() -> int:
    expected = json.loads(POLICY.read_text(encoding="utf-8"))
    previous = previous_selection(expected)
    current = current_selection()
    added = sorted(set(current) - set(previous))
    removed = sorted(set(previous) - set(current))

    print_changes("Added", added)
    print_changes("Removed", removed)
    missing_required = sorted(set(expected["required"]) - set(current))
    if missing_required:
        for name in missing_required:
            print(f"required test is absent: {name}", file=sys.stderr)
        return 1

    canonical = "\n".join(current) + "\n"
    expected["selected_test_count"] = len(current)
    expected["selected_tests_sha256"] = hashlib.sha256(canonical.encode()).hexdigest()
    expected["selected_tests"] = current
    temporary = POLICY.with_suffix(".json.tmp")
    temporary.write_text(json.dumps(expected, indent=2, sort_keys=True) + "\n", encoding="utf-8")
    temporary.replace(POLICY)
    print(f"Accepted {len(current)} Rust tests in {POLICY.relative_to(ROOT)}")
    return 0


def current_selection() -> list[str]:
    spec = importlib.util.spec_from_file_location("vizier_run_rust_tests", RUNNER)
    if spec is None or spec.loader is None:
        raise ValueError(f"cannot load {RUNNER}")
    module = importlib.util.module_from_spec(spec)
    sys.modules[spec.name] = module
    spec.loader.exec_module(module)
    cases = module.list_cases(module.compile_tests())
    return sorted(case.selection_name for case in cases)


def previous_selection(expected: dict) -> list[str]:
    stored = expected.get("selected_tests")
    if isinstance(stored, list) and all(isinstance(name, str) for name in stored):
        return sorted(stored)
    if LAST_REPORT.is_file():
        report = json.loads(LAST_REPORT.read_text(encoding="utf-8"))
        selection = report.get("test_selection", {})
        if selection.get("selected_tests_sha256") == expected.get("selected_tests_sha256"):
            for stage in report.get("stages", []):
                if stage.get("name") == expected.get("canonical_stage"):
                    names = stage.get("selected_tests", [])
                    if isinstance(names, list) and all(isinstance(name, str) for name in names):
                        return sorted(names)
    raise ValueError(
        "the checked fingerprint predates its name inventory and no matching verification "
        "report is available; run the prior revision's repository gate first"
    )


def print_changes(label: str, names: list[str]) -> None:
    print(f"{label} tests ({len(names)}):")
    if not names:
        print("  (none)")
        return
    for name in names:
        print(f"  {name}")


if __name__ == "__main__":
    try:
        raise SystemExit(main())
    except (OSError, ValueError, json.JSONDecodeError) as error:
        print(error, file=sys.stderr)
        raise SystemExit(2) from error
