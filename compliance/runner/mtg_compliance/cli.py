"""Command-line interface for the portable compliance runner."""

from __future__ import annotations

import argparse
from dataclasses import replace
import fnmatch
import json
import os
from pathlib import Path
import subprocess
import sys
import time
import unittest

from .cantrip import add_cantrip_command, run_cantrip
from .corpus import CorpusError, PreparedCases, Suite
from .cpu_time import WALL
from .executor import AdapterFailure, ExecutionConfig, run_suite, stderr_excerpt
from .oracle_materialize import (
    check_oracle_ids, check_oracle_migration_baseline, materialize_suite, oracle_id_failures,
)
from .selfcheck import check_corpus
from .paired_executor import run_paired_suite
from .messages import ExpectedResult


# Each runner self-test targets two seconds, and CI or an explicit reference
# profile (verify.py forwards VIZIER_REFERENCE_BUDGETS=1) keeps that as the
# ceiling. Local runs share the host with builders and card workers: on
# 2026-09-22 a loaded consolidation framework run failed on tests of 2.160 s
# and 2.041 s, while at load 5 the same Mac's slowest self-test took 0.9 s.
# Locally a test fails only above three times the target, the rule the owner
# set for local Rust tests on 2026-09-11, and a slower test is reported.
# The case budgets read the adapter's CPU time (see executor.py); these
# self-test budgets still read the wall clock and their measurements say so.
SELF_TEST_TARGET_SECONDS = 2.0
LOCAL_SELF_TEST_LIMIT_SECONDS = 3 * SELF_TEST_TARGET_SECONDS
# Each compliance case targets two seconds of the adapter's process CPU, the
# reference ceiling. Process CPU also inflates on a shared host (cache and SMT
# contention, frequency scaling): on 2026-09-27 at load 20 on Ralph, cases that
# take 0.9 s alone measured 2.0 s to 2.9 s and the integrator's gate refused
# batch 278260ca's tree twice on timing alone, so a local case follows the same
# rule as the self-tests: it fails only above three times the target, and the
# gate reports one over the target as an optimization follow-up.
CASE_TARGET_SECONDS = 2.0
LOCAL_CASE_LIMIT_SECONDS = 3 * CASE_TARGET_SECONDS


def _default_root() -> Path:
    return Path(__file__).resolve().parents[2]


def _parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(prog="mtg-compliance")
    parser.add_argument("--root", type=Path, default=_default_root())
    parser.add_argument("--pending-set-case", action="append", default=[])
    subparsers = parser.add_subparsers(dest="command", required=True)

    check = subparsers.add_parser("check", help="validate the corpus and grammar vectors")
    identity_check = check.add_mutually_exclusive_group()
    identity_check.add_argument("--oracle-ids", action="store_true",
                                help="require published Oracle identities in every runnable fixture")
    identity_check.add_argument("--oracle-report", type=Path,
                                help="check published identities and write all failing cases to JSON")
    identity_check.add_argument("--oracle-baseline", type=Path,
                                help="allow only the recorded legacy inputs during Oracle-ID migration")
    subparsers.add_parser("self-test", help="run runner consistency tests")
    add_cantrip_command(subparsers)

    select = subparsers.add_parser("select", help="validate and list a focused increment")
    select.add_argument("suite")
    select.add_argument("--filter", action="append", default=[])
    select.add_argument("--case", dest="case_ids", action="append", default=[])

    test = subparsers.add_parser("test", help="run a named suite")
    test.add_argument("suite")
    test.add_argument("--adapter", required=True)
    test.add_argument("--adapter-arg", action="append", default=[])
    test.add_argument("--jobs", type=int, default=max(1, min(os.cpu_count() or 1, 8)))
    test.add_argument("--transport", choices=("auto", "single", "batch"), default="auto")
    test.add_argument("--timeout", type=float, default=30.0)
    selection = test.add_mutually_exclusive_group()
    selection.add_argument("--filter")
    selection.add_argument("--case", dest="case_ids", action="append", default=[])
    test.add_argument("--tag", action="append", default=[])
    test.add_argument("--legal-only", action="store_true", help="select positive behavior fixtures; retain the native gate for negative cases")
    test.add_argument("--list", action="store_true")
    test.add_argument("--repeat", type=int, default=1)
    test.add_argument("--shard")
    identity = test.add_mutually_exclusive_group()
    identity.add_argument("--oracle-ids", action="store_true",
                          help="send selected real-card fixtures using the bundled Oracle-ID index")
    identity.add_argument("--oracle-snapshot", type=Path,
                          help="resolve selected real-card fixtures to IDs from the pinned Oracle snapshot")
    test.add_argument("--fail-fast", action="store_true")
    test.add_argument("--json-report", type=Path)
    test.add_argument("--also-player-view-report", type=Path,
                      help="run the same checked selection through --player-view and write its report")

    for command in ("expand", "abilities"):
        tool = subparsers.add_parser(command)
        tool.add_argument("value")
        tool.add_argument("--adapter", required=True)
        tool.add_argument("--adapter-arg", action="append", default=[])
        tool.add_argument("--timeout", type=float, default=30.0)
    return parser


def _select(corpus, suite: Suite, args) -> Suite:
    case_ids = list(suite.case_ids)
    if args.filter:
        case_ids = [
            case_id
            for case_id in case_ids
            if fnmatch.fnmatch(case_id, args.filter)
            or fnmatch.fnmatch(str(corpus.cases[case_id].input_path.relative_to(corpus.root)), args.filter)
        ]
    if args.case_ids:
        requested = set(args.case_ids)
        unknown = sorted(requested - set(case_ids))
        if unknown:
            raise CorpusError(f"case is not in suite: {unknown[0]}")
        case_ids = [case_id for case_id in case_ids if case_id in requested]
    for tag in args.tag:
        case_ids = [case_id for case_id in case_ids if tag in corpus.cases[case_id].tags]
    if getattr(args, "legal_only", False):
        case_ids = [case_id for case_id in case_ids
                    if corpus.cases[case_id].expected_document.result is ExpectedResult.LEGAL]
    if args.shard:
        try:
            index_text, count_text = args.shard.split("/", 1)
            index = int(index_text)
            count = int(count_text)
        except (ValueError, AttributeError) as error:
            raise CorpusError("shard must use I/N with unsigned integers") from error
        if count < 1 or index < 0 or index >= count:
            raise CorpusError("shard requires 0 <= I < N")
        case_ids = [case_id for position, case_id in enumerate(case_ids) if position % count == index]
    if args.repeat < 1:
        raise CorpusError("repeat must be at least one")
    case_ids *= args.repeat
    return replace(suite, case_ids=tuple(case_ids))


def _print_report(results) -> None:
    for result in results:
        if result.passed:
            continue
        print(f"FAIL {result.path}")
        for failure in result.failures:
            print(f"     {failure.message}")
        if result.result_diagnostic:
            print(f"     Adapter RESULT diagnostic: {result.result_diagnostic}")
        elif result.stderr:
            # A worker that died before its RESULT frame leaves no diagnostic,
            # so its stderr is the only account of why.
            print(f"     Adapter stderr: {stderr_excerpt(result.stderr)}")
    passed = sum(result.passed for result in results)
    failed = len(results) - passed
    unsupported = sum(result.result_code == 3 for result in results)
    faults = sum(result.result_code == 4 for result in results)
    print(f"{passed} passed; {failed} failed; {unsupported} unsupported; {faults} engine faults")


def _select_increment(corpus, suite: Suite, filters: list[str], exact: list[str]) -> Suite:
    if not filters and not exact:
        raise CorpusError("focused selection requires a filter or an exact case")
    selected = set()
    args = argparse.Namespace(filter=None, case_ids=exact, tag=[], shard=None, repeat=1)
    if exact:
        selected.update(_select(corpus, suite, args).case_ids)
    args.case_ids = []
    for pattern in filters:
        args.filter = pattern
        matched = _select(corpus, suite, args).case_ids
        if not matched and not any(char in pattern for char in "*?["):
            args.filter = f"*{pattern}*"
            matched = _select(corpus, suite, args).case_ids
            if matched:
                print(f"Expanded compliance filter {pattern!r} to {args.filter!r}", file=sys.stderr)
        if not matched:
            raise CorpusError(f"compliance filter selected no cases: {pattern}")
        selected.update(matched)
    return replace(suite, case_ids=tuple(case for case in suite.case_ids if case in selected))


def _write_json(path: Path, results) -> None:
    payload = {
        "cases": [
            {
                "id": result.case_id,
                "path": str(result.path),
                "result_code": result.result_code,
                "passed": result.passed,
                "elapsed_seconds": result.elapsed_seconds,
                "wall_seconds": result.wall_seconds,
                "clock": result.clock,
                "failures": [failure.message for failure in result.failures],
                **({"result_diagnostic": result.result_diagnostic}
                   if not result.passed and result.result_diagnostic else {}),
            }
            for result in results
        ]
    }
    path.write_text(json.dumps(payload, indent=2, sort_keys=True) + "\n", encoding="utf-8")


def _append_measurements(values: list[dict]) -> None:
    destination = os.environ.get("VIZIER_TIMING_FILE")
    if destination is None:
        return
    path = Path(destination)
    path.parent.mkdir(parents=True, exist_ok=True)
    with path.open("a", encoding="utf-8") as output:
        for value in values:
            output.write(json.dumps(value, sort_keys=True) + "\n")


class _TimingResult(unittest.TextTestResult):
    def __init__(self, *args, **kwargs) -> None:
        super().__init__(*args, **kwargs)
        self.started: dict[unittest.case.TestCase, float] = {}
        self.timings: list[tuple[str, float]] = []

    def startTest(self, test) -> None:  # noqa: N802 - unittest protocol name
        self.started[test] = time.monotonic()
        super().startTest(test)

    def stopTest(self, test) -> None:  # noqa: N802 - unittest protocol name
        started = self.started.pop(test)
        self.timings.append((self.getDescription(test), time.monotonic() - started))
        super().stopTest(test)


def _self_test(root: Path, pending_set_cases: list[str]) -> int:
    environment_key = "MTG_COMPLIANCE_SELF_TEST_PENDING_SET_CASES"
    previous_pending = os.environ.get(environment_key)
    os.environ[environment_key] = json.dumps(pending_set_cases)
    try:
        suite = unittest.TestLoader().discover(str(root / "runner" / "tests"))
        result = unittest.TextTestRunner(verbosity=2, resultclass=_TimingResult).run(suite)
    finally:
        if previous_pending is None:
            os.environ.pop(environment_key, None)
        else:
            os.environ[environment_key] = previous_pending
    assert isinstance(result, _TimingResult)
    limit = _self_test_limit_seconds(os.environ)
    _append_measurements(
        [
            {
                "name": f"compliance-runner-test:{name}",
                "kind": "compliance-runner-test",
                "clock": WALL,
                "elapsed_seconds": elapsed,
                "limit_seconds": limit,
                "target_seconds": SELF_TEST_TARGET_SECONDS,
            }
            for name, elapsed in result.timings
        ]
    )
    slow, advisories = _self_test_timing_findings(result.timings, limit)
    for message in advisories:
        print(message, file=sys.stderr)
    for message in slow:
        print(message, file=sys.stderr)
    return 0 if result.wasSuccessful() and not slow else 1


def _reference_profile(environment) -> bool:
    """Whether budgets are the reference runner's: CI, or verify.py's reference profile."""
    return (
        environment.get("VIZIER_REFERENCE_BUDGETS") == "1"
        or (environment.get("CI") == "true" and environment.get("VIZIER_HOSTED_CI") != "1")
    )


def _self_test_limit_seconds(environment) -> float:
    return SELF_TEST_TARGET_SECONDS if _reference_profile(environment) else LOCAL_SELF_TEST_LIMIT_SECONDS


def _case_limit_seconds(environment) -> float:
    """A case's process-CPU limit: its target on the reference runner, three times that on a shared host."""
    return CASE_TARGET_SECONDS if _reference_profile(environment) else LOCAL_CASE_LIMIT_SECONDS


def _self_test_timing_findings(
    timings: list[tuple[str, float]], limit: float
) -> tuple[list[str], list[str]]:
    """Return failing overruns and advisory target overruns, in run order."""
    slow = [
        f"runner self-test exceeded {limit:g}s: {name} took {elapsed:.3f}s"
        for name, elapsed in timings
        if elapsed > limit
    ]
    advisories = [
        f"runner self-test optimization follow-up: {name} took {elapsed:.3f}s; "
        f"target is {SELF_TEST_TARGET_SECONDS:g}s"
        for name, elapsed in timings
        if SELF_TEST_TARGET_SECONDS < elapsed <= limit
    ]
    return slow, advisories


def _adapter_tool(args) -> int:
    command = [args.adapter, *args.adapter_arg, args.command]
    if args.command == "abilities":
        command.append(args.value)
        source = None
    else:
        try:
            source = Path(args.value).read_bytes()
        except OSError as error:
            print(error, file=sys.stderr)
            return 2
    try:
        completed = subprocess.run(command, input=source, timeout=args.timeout, check=False)
    except (OSError, subprocess.TimeoutExpired) as error:
        print(error, file=sys.stderr)
        return 3
    return completed.returncode


def main(argv: list[str] | None = None, *, prepared_cases: PreparedCases | None = None) -> int:
    args = _parser().parse_args(argv)
    if args.command == "test-cantrip":
        return run_cantrip(args)
    root = args.root.resolve()
    if args.command == "self-test":
        return _self_test(root, args.pending_set_case)
    if args.command in {"expand", "abilities"}:
        return _adapter_tool(args)

    corpus, failures = check_corpus(root, frozenset(args.pending_set_case), prepared_cases)
    if failures:
        for failure in failures:
            print(failure, file=sys.stderr)
        return 2
    assert corpus is not None
    try:
        if args.command == "check":
            if args.oracle_report:
                failures = oracle_id_failures(corpus)
                payload = {
                    "cases": len(corpus.cases),
                    "oracle_ready": len(corpus.cases) - len(failures),
                    "failures": failures,
                }
                try:
                    args.oracle_report.write_text(json.dumps(payload, indent=2) + "\n", encoding="utf-8")
                except OSError as error:
                    raise CorpusError(f"cannot write Oracle report: {error}") from error
                if failures:
                    print(f"{len(failures)} cases require Oracle-ID migration. See {args.oracle_report}",
                          file=sys.stderr)
                    return 2
            elif args.oracle_ids:
                check_oracle_ids(corpus)
            elif args.oracle_baseline:
                count = check_oracle_migration_baseline(corpus, args.oracle_baseline)
                print(f"verified {count} unchanged legacy Oracle fixtures")
            print(f"validated {len(corpus.cases)} cases in {len(corpus.suites)} suites")
            return 0
        if args.command == "select":
            suite = _select_increment(corpus, corpus.suite(args.suite), args.filter, args.case_ids)
            for case_id in suite.case_ids:
                print(case_id)
            return 0
        suite = _select(corpus, corpus.suite(args.suite), args)
        if args.list:
            for case_id in suite.case_ids:
                print(case_id)
            return 0
        if args.oracle_ids or args.oracle_snapshot:
            corpus = materialize_suite(corpus, suite, args.oracle_snapshot)
        jobs = 1 if args.fail_fast else args.jobs
        config = ExecutionConfig(
            (args.adapter, *args.adapter_arg),
            jobs,
            args.transport,
            args.timeout,
        )
        boundaries = [(config, args.json_report)]
        if args.also_player_view_report:
            if "--player-view" in args.adapter_arg:
                raise ValueError("--also-player-view-report requires a native adapter command")
            if args.json_report and args.json_report.resolve() == args.also_player_view_report.resolve():
                raise ValueError("native and PlayerView reports must have distinct paths")
            boundaries.append((replace(config, command=(*config.command, "--player-view")),
                               args.also_player_view_report))
        if args.also_player_view_report and not args.fail_fast:
            native, recipient = run_paired_suite(corpus, suite, config)
            _record_results(native, args.json_report, "native")
            _record_results(recipient, args.also_player_view_report, "player-view")
            return 0 if all(result.passed for result in (*native, *recipient)) else 1
        passed = True
        for boundary, report in boundaries:
            results = _run_selected(corpus, suite, boundary, args.fail_fast)
            _record_results(results, report,
                            "player-view" if "--player-view" in boundary.command else "native")
            passed = passed and all(result.passed for result in results)
            if args.fail_fast and not passed:
                break
        return 0 if passed else 1
    except (AdapterFailure, CorpusError, ValueError, OSError) as error:
        print(error, file=sys.stderr)
        return 3 if isinstance(error, AdapterFailure) else 2


def _run_selected(corpus, suite, config, fail_fast):
    if not fail_fast:
        return run_suite(corpus, suite, config)
    results = []
    for case_id in suite.case_ids:
        results.extend(run_suite(corpus, replace(suite, case_ids=(case_id,)), config))
        if not results[-1].passed:
            break
    return results


def _record_results(results, report, boundary):
    """Print and record one boundary's results.

    Each measurement names its boundary (`native` or `player-view`) and
    whether the case passed: a case over its CPU budget is re-measured
    through the same boundary, and only a passing re-measure stands in for
    the first measurement (scripts/compliance_budget_remeasure.py).
    """
    _print_report(results)
    limit = _case_limit_seconds(os.environ)
    _append_measurements(
        [
            {
                "name": f"compliance-case:{result.case_id}",
                "kind": "compliance-case",
                "boundary": boundary,
                "passed": result.passed,
                "clock": result.clock,
                "elapsed_seconds": result.elapsed_seconds,
                "wall_seconds": result.wall_seconds,
                "limit_seconds": limit,
                "target_seconds": CASE_TARGET_SECONDS,
            }
            for result in results
        ]
    )
    if report:
        _write_json(report, results)
