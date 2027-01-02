#!/usr/bin/env python3
"""Run and measure the complete repository correctness suite."""

from __future__ import annotations

import argparse
from dataclasses import asdict, dataclass, field
from datetime import datetime, timezone
import hashlib
import json
import os
from pathlib import Path
import platform
import re
import resource
import signal
import subprocess
import sys
import time
from typing import Any, Mapping, Sequence

import rust_test_lanes as analysis_lane
import rust_bot_test_lane as bot_lane
import validation_timing as timing
import validation_plan
import build_cache_guard as cache_guard
import hosted_parts
import supported_pack
import rust_test_manifest as native_inputs
from repository_paths import ROOT


MANIFEST = ROOT / "Cargo.toml"
DEFAULT_REPORT = ROOT / "target/verify/report.json"
DEFAULT_MEASUREMENTS = ROOT / "target/verify/test-measurements.jsonl"
TEST_SELECTION_RELATIVE = Path("policy/required-tests.json")
TEST_SELECTION = ROOT / TEST_SELECTION_RELATIVE
RUST_TEST_BINARIES = ROOT / "target/verify/rust-test-binaries.json"
ANALYSIS_REPORT = ROOT / 'target/verify/analysis-report.json'
# Every test slower than its target is an advisory, and on 2026-09-22 a batch's gate log was 204 such lines out
# of 333: the one conformance failure that mattered sat 245 lines above the end. The report keeps them all.
ADVISORY_LINES = 10
GROUP_BUDGETS = {
    "repository": 8.0,
    "rust-checks": 28.0,
    "rust-tests": 20.0,
    "compliance": 5.0,
    "wasm": 15.0,
}
WARM_LIMIT_SECONDS = 60.0
REFERENCE_LIMIT_SECONDS = 120.0
# Local test execution shares the host with concurrent work; reference budgets stay fixed.
COLD_LIMIT_SECONDS = 3600.0


@dataclass(frozen=True)
class Stage:
    name: str
    group: str
    command: tuple[str, ...]
    owner: str
    configuration: dict[str, str] = field(default_factory=dict)
    environment: dict[str, str] = field(default_factory=dict)
    test_execution: bool = False


@dataclass(frozen=True)
class StageResult:
    name: str
    group: str
    command: tuple[str, ...]
    owner: str
    configuration: dict[str, str]
    environment: dict[str, str]
    selected_tests: tuple[str, ...]
    started_at: str
    wall_seconds: float
    user_cpu_seconds: float
    system_cpu_seconds: float
    result_code: int
    test_execution: bool = False


def cargo(*arguments: str) -> tuple[str, ...]:
    subcommand, *rest = arguments
    return (
        "cargo",
        subcommand,
        "--locked",
        "--manifest-path",
        str(MANIFEST),
        *rest,
    )


def stages(
    reference_budgets: bool = False,
    fast: bool = False,
    pending_set_cases: Sequence[str] = (),
    report_only: bool = False,
) -> tuple[Stage, ...]:
    if reference_budgets and fast:
        raise ValueError("fast verification cannot enforce reference budgets")
    optimized_adapter = fast
    oracle_archive = os.environ.get("VIZIER_ORACLE_FACES") or str(ROOT / "research/snapshots/oracle-faces.jsonl.gz")
    checks_target = str(ROOT / "target/verify-checks")
    minimal_target = str(ROOT / "target/verify-minimal")
    pending_arguments = tuple(
        argument
        for case_id in pending_set_cases
        for argument in ("--pending-set-case", case_id)
    )
    selected = (
        Stage(
            "toolchain",
            "repository",
            (str(ROOT / "scripts/check-tools.sh"), "verify"),
            "Pinned Rust, Python, and Node tools",
        ),
        Stage(
            "build-cache",
            "repository",
            ("python3", str(ROOT / "scripts/check-build-cache.py")),
            "Bounded disposable Cargo artifacts and viable filesystem space",
        ),
        Stage(
            "verify-runner-self-test",
            "repository",
            ("python3", str(ROOT / "scripts/run-python-tests.py")),
            "Repository Python and JavaScript tests",
            test_execution=True,
        ),
        Stage(
            "dependency-policy",
            "repository",
            ("python3", str(ROOT / "scripts/check-dependencies.py")),
            "Locked dependency sources and licenses",
        ),
        Stage(
            "card-scale-architecture",
            "repository",
            (
                "python3",
                str(ROOT / "scripts/check-card-scale-architecture.py"),
                "check",
            ),
            "No new card-shaped runtime, native, compiler, or version debt",
        ),
        Stage(
            "research-provenance",
            "repository",
            ("python3", str(ROOT / "scripts/sync_research.py"), "verify-tracked"),
            "Pinned external research provenance",
        ),
        Stage(
            "unlimited-tracker",
            "rust-checks",
            (
                str(ROOT / "scripts/update-unlimited-increment.sh"),
                "--check",
                *pending_arguments,
            ),
            "Unlimited audit, coverage ledger, generated indexes, and artifacts",
        ),
        Stage(
            "card-sets",
            "rust-checks",
            (str(ROOT / "scripts/check-card-sets.sh"), *pending_arguments),
            "Set-neutral audits, trackers, cardpacks, and supported catalog",
        ),
        Stage(
            "cardpack",
            "repository",
            cargo(
                "run",
                "-q",
                "-p",
                "vizier-content-magic-compiler",
                "--features",
                "oracle-grammar",
                "--bin",
                "cardpack",
                "--",
                "verify",
                "--oracle-grammar",
                str(ROOT / "fixtures/cards/vertical-slice.jsonl"),
                str(ROOT / "fixtures/cardpacks/vertical-slice.evidence"),
                str(ROOT / "fixtures/cardpacks/vertical-slice.vzc"),
            ),
            "Production content compiler and immutable cardpack evidence",
            {"profile": "dev", "package": "vizier-content-magic-compiler", "features": "oracle-grammar"},
        ),
        Stage(
            "unlimited-playtest-cardpack",
            "repository",
            cargo(
                "run",
                "-q",
                "-p",
                "vizier-content-magic-compiler",
                "--features",
                "oracle-grammar",
                "--bin",
                "cardpack",
                "--",
                "verify",
                "--oracle-grammar",
                "--published-faces",
                oracle_archive,
                str(ROOT / "fixtures/cards/unlimited-playtest.jsonl"),
                str(ROOT / "fixtures/cardpacks/unlimited-playtest.evidence"),
                str(ROOT / "fixtures/cardpacks/unlimited-playtest.vzc"),
            ),
            "Verified Unlimited browser playtest content and immutable evidence",
            {"profile": "dev", "package": "vizier-content-magic-compiler", "features": "oracle-grammar"},
        ),
        Stage(
            "supported-playtest-cardpack",
            "repository",
            cargo(
                "run",
                "-q",
                "-p",
                "vizier-content-magic-compiler",
                "--features",
                "oracle-grammar",
                "--bin",
                "cardpack",
                "--",
                "verify",
                "--oracle-grammar",
                "--published-faces",
                oracle_archive,
                str(ROOT / "fixtures/cards/supported-playtest.jsonl"),
                str(ROOT / supported_pack.evidence_path(ROOT)),
                str(ROOT / supported_pack.pack_path(ROOT)),
            ),
            "Verified multi-set playtest content and immutable evidence",
            {"profile": "dev", "package": "vizier-content-magic-compiler", "features": "oracle-grammar"},
        ),
        Stage(
            "format",
            "repository",
            ("python3", str(ROOT / "scripts/check-rust-format.py")),
            "Rust source formatting",
        ),
        Stage(
            "structure",
            "repository",
            cargo("check", "-p", "vizier-structure"),
            "Repository Rust size, error, status, and design-link policy",
            {"profile": "dev", "target": "native"},
        ),
        Stage(
            "clippy-all-features",
            "rust-checks",
            cargo(
                "clippy",
                "--workspace",
                "--all-targets",
                "--all-features",
                "--",
                "-D",
                "warnings",
            ),
            "All Rust targets and feature-gated source under repository lints",
            {
                "profile": "dev",
                "target": "native",
                "features": "all",
                "target_dir": "target/verify-checks",
            },
            {"CARGO_TARGET_DIR": checks_target},
        ),
        Stage(
            "workspace-test-build",
            "rust-tests",
            (
                "python3",
                str(ROOT / "scripts/run-rust-tests.py"),
                "--compile-only",
                str(RUST_TEST_BINARIES),
            ),
            "Compile the canonical Rust test topology once",
            {"profile": "test", "target": "native", "features": "all"},
        ),
        Stage(
            "workspace-tests",
            "rust-tests",
            (
                "python3",
                str(ROOT / "scripts/run-rust-tests.py"),
                "--run-only",
                str(RUST_TEST_BINARIES),
                '--lane', 'primary',
            ),
            "Execute primary required Rust behavior under the feature superset",
            {"profile": "test", "target": "native", "features": "all"},
            test_execution=True,
        ),
        Stage(
            'required-analysis-tests',
            analysis_lane.GROUP,
            ('python3', str(ROOT / 'scripts/run-rust-tests.py'), '--run-only', str(RUST_TEST_BINARIES),
             '--lane', 'analysis', '--process-mode', 'isolated', '--report', str(ANALYSIS_REPORT),
             *(('--report-only',) if report_only else ())),
            f'Required analysis: {analysis_lane.TEST_LIMIT_SECONDS:g}s/test, {analysis_lane.LIMIT_SECONDS:g}s execution',
            {'profile': 'test', 'target': 'native', 'features': 'all', 'lane': 'required-analysis',
             'test_limit_seconds': f'{analysis_lane.TEST_LIMIT_SECONDS:g}',
             'execution_limit_seconds': f'{analysis_lane.LIMIT_SECONDS:g}'},
            test_execution=True,
        ),
        Stage(
            "compliance-fast-adapter",
            "rust-checks",
            cargo(
                "build",
                "--profile",
                "fast",
                "-p",
                "vizier-compliance",
                "--features",
                "oracle-grammar",
                "--bin",
                "vizier-compliance-adapter",
            ),
            "Compile the optimized development adapter used by the fast lane",
            {"profile": "fast", "target": "native", "features": "oracle-grammar"},
        ),
        Stage(
            "compliance-release-adapter",
            "compliance",
            cargo(
                "build",
                "--release",
                "-p",
                "vizier-compliance",
                "--features",
                "oracle-grammar",
                "--bin",
                "vizier-compliance-adapter",
            ),
            "Compile the production adapter used by the conformance tests",
            {"profile": "release", "target": "native", "features": "oracle-grammar"},
        ),
        Stage(
            "protocol-minimal-check",
            "rust-checks",
            cargo(
                "check",
                "-p",
                "vizier-protocol",
                "--lib",
                "--no-default-features",
            ),
            "Minimal protocol feature compilation",
            {
                "profile": "dev",
                "target": "native",
                "features": "none",
                "target_dir": "target/verify-minimal",
            },
            {"CARGO_TARGET_DIR": minimal_target},
        ),
        Stage(
            "client-transcript-build",
            "rust-tests",
            cargo(
                "build",
                "--profile", "test",
                "--workspace",
                "--all-features",
                "--example",
                "generate_client_transcript",
            ),
            "Compile the native transcript with the canonical workspace feature graph",
            {"profile": "test", "target": "native", "features": "all"},
        ),
        Stage(
            "client-transcript",
            "rust-tests",
            (str(ROOT / "scripts/check-client-transcript.sh"), "--skip-build"),
            "Execute the generated native client transcript contract",
            {"profile": "test", "target": "native", "features": "all"},
            test_execution=True,
        ),
        Stage(
            "conformance",
            "compliance",
            (
                str(ROOT / "scripts/run-conformance.sh"),
                "fast-optimized-prebuilt" if optimized_adapter else "fast-prebuilt",
                "--player-view",
                "--oracle-pack",
                str(ROOT / supported_pack.pack_path(ROOT)),
                *pending_arguments,
            ),
            (
                "Native and PlayerView corpus through the optimized development adapter"
                if optimized_adapter
                else "Native and PlayerView corpus through the production adapter"
            ),
            {"profile": "fast" if optimized_adapter else "release", "target": "native", "features": "oracle-grammar"},
            test_execution=True,
        ),
        Stage(
            "client-wasm-build",
            "wasm",
            (str(ROOT / "scripts/build-client-wasm.sh"),),
            "Release client-core module and web bindings for the ABI test",
            {"profile": "release", "target": "wasm32-unknown-unknown", "features": "wasm"},
        ),
        Stage(
            "wasm-abi",
            "wasm",
            ("node", str(ROOT / "scripts/test-client-wasm.mjs")),
            "Release WASM exports, serialization, and retained transcript",
            {"profile": "release", "target": "wasm32-unknown-unknown", "features": "wasm"},
            test_execution=True,
        ),
    )
    if optimized_adapter:
        selected = tuple(
            stage for stage in selected if stage.name != "compliance-release-adapter"
        )
    else:
        selected = tuple(
            stage for stage in selected if stage.name != "compliance-fast-adapter"
        )
    if not reference_budgets:
        return validation_plan.ordered(selected)
    return validation_plan.ordered((
        *selected,
        Stage(
            "reference-transition-profile-build",
            "reference-performance",
            cargo(
                "build",
                "--release",
                "-p",
                "vizier-magic",
                "--features",
                "performance-harness",
                "--bin",
                "runtime_perf",
            ),
            "Compile the pinned-runner reducer, query, and replay budget probe",
            {
                "profile": "release",
                "target": "native",
                "features": "performance-harness",
            },
        ),
        Stage(
            "reference-transition-profile",
            "reference-performance",
            (
                sys.executable,
                str(ROOT / "scripts/runtime_performance.py"),
                "--binary",
                str(ROOT / "target/release/runtime_perf"),
                "--quick",
                "--enforce-budgets",
                "--workload",
                "o2",
                "--output",
                str(ROOT / "target/verify/reference-performance.json"),
            ),
            "Enforce spec section 12 latency and replay targets on the pinned runner",
            {
                "profile": "release",
                "target": "native",
                "features": "performance-harness",
            },
            test_execution=True,
        ),
    ))


def utc_now() -> str:
    return datetime.now(timezone.utc).isoformat()


def child_usage() -> tuple[float, float]:
    usage = resource.getrusage(resource.RUSAGE_CHILDREN)
    return usage.ru_utime, usage.ru_stime


def process_options() -> dict[str, bool | int]:
    if os.name == "posix":
        return {"start_new_session": True}
    if os.name == "nt":
        return {"creationflags": subprocess.CREATE_NEW_PROCESS_GROUP}
    return {}


def terminate_child(process: subprocess.Popen[str]) -> None:
    if process.poll() is not None:
        return
    try:
        if os.name == "posix":
            os.killpg(process.pid, signal.SIGTERM)
        else:
            process.terminate()
    except ProcessLookupError:
        return
    try:
        # Nested runners use this interval to reap only the child handles they
        # created before the stage process is forcibly stopped.
        process.wait(timeout=3)
    except subprocess.TimeoutExpired:
        try:
            if os.name == "posix":
                os.killpg(process.pid, signal.SIGKILL)
            else:
                process.kill()
        except ProcessLookupError:
            pass
        process.wait()


def run_stage(
    stage: Stage,
    environment: dict[str, str],
    timeout_seconds: float | None = None,
) -> StageResult:
    started_at = utc_now()
    started = time.monotonic()
    user_before, system_before = child_usage()
    tests: tuple[str, ...] = ()
    process: subprocess.Popen[str] | None = None
    print(f"\n==> {stage.name}", flush=True)
    try:
        stage_environment = {**environment, **stage.environment}
        if stage.configuration.get('target') == 'native':
            target = Path(stage_environment.get('CARGO_TARGET_DIR', ROOT / 'target'))
            target = target if target.is_absolute() else ROOT / target
            native_inputs.replace_environment(stage_environment,
                native_inputs.native_environment_values(ROOT, target))
        process = subprocess.Popen(
            stage.command,
            cwd=ROOT,
            env=stage_environment,
            stdout=subprocess.PIPE,
            stderr=subprocess.STDOUT,
            text=True,
            errors="replace",
            **process_options(),
        )
        output, _ = process.communicate(timeout=timeout_seconds)
        result_code = process.returncode
        tests = selected_tests(output)
        if result_code != 0:
            print(output, end="" if output.endswith("\n") else "\n", flush=True)
    except subprocess.TimeoutExpired:
        assert process is not None
        terminate_child(process)
        output, _ = process.communicate()
        print(output, end="" if output.endswith("\n") else "\n", flush=True)
        print(
            f"{stage.name} exceeded the remaining test-execution time",
            file=sys.stderr,
        )
        result_code = 124
    except OSError as error:
        print(f"cannot start {stage.name}: {error}", file=sys.stderr, flush=True)
        result_code = 127
    except BaseException:
        if process is not None:
            terminate_child(process)
        raise
    finally:
        if process is not None and process.stdout is not None:
            process.stdout.close()
    user_after, system_after = child_usage()
    return StageResult(
        stage.name,
        stage.group,
        stage.command,
        stage.owner,
        stage.configuration,
        stage.environment,
        tests,
        started_at,
        time.monotonic() - started,
        user_after - user_before,
        system_after - system_before,
        result_code,
        stage.test_execution,
    )


def selected_tests(output: str) -> tuple[str, ...]:
    """Read explicit runner test names or libtest result lines by binary."""
    explicit_tests: list[str] = []
    discovered_tests: list[str] = []
    current_binary = "unknown"
    for line in output.splitlines(keepends=True):
        explicit_test = explicit_test_name(line)
        if explicit_test is not None:
            explicit_tests.append(explicit_test)
            continue
        binary = test_binary(line)
        if binary is not None:
            current_binary = binary
        test = test_name(line)
        if test is not None:
            discovered_tests.append(f"{current_binary}::{test}")
    return tuple(explicit_tests or discovered_tests)


def test_binary(line: str) -> str | None:
    match = re.match(r"^\s+Running .+ \(([^)]+)\)\s*$", line)
    if match is None:
        return None
    name = Path(match.group(1)).name
    return re.sub(r"-[0-9a-f]{16}$", "", name)


def explicit_test_name(line: str) -> str | None:
    if line.startswith("VIZIER_TEST "):
        return line.removeprefix("VIZIER_TEST ").strip()
    return None


def test_name(line: str) -> str | None:
    match = re.match(r"^test (.+) \.\.\. (?:ok|ignored|FAILED)\s*$", line)
    return None if match is None else match.group(1)


def command_output(command: Sequence[str]) -> str | None:
    try:
        completed = subprocess.run(
            command,
            cwd=ROOT,
            check=False,
            capture_output=True,
            text=True,
            timeout=5,
        )
    except (OSError, subprocess.TimeoutExpired):
        return None
    if completed.returncode != 0:
        return None
    return completed.stdout.strip()


def worktree_status() -> str:
    completed = subprocess.run(
        ("git", "status", "--porcelain=v1", "--untracked-files=all"),
        cwd=ROOT,
        check=True,
        capture_output=True,
        text=True,
        timeout=30,
    )
    return completed.stdout


def environment_metadata() -> dict[str, Any]:
    return {
        "platform": platform.platform(),
        "machine": platform.machine(),
        "processor": platform.processor(),
        "cpu_count": os.cpu_count(),
        "python": platform.python_version(),
        "rustc": command_output(("rustc", "--version")),
        "cargo": command_output(("cargo", "--version")),
        "node": command_output(("node", "--version")),
        "wasm_bindgen": command_output(("wasm-bindgen", "--version")),
        "target_cache_present": (ROOT / "target").is_dir(),
        "restored_cache": os.environ.get("VIZIER_CACHE_STATE"),
    }


def git_metadata() -> dict[str, str | None]:
    return {
        "commit": command_output(("git", "rev-parse", "HEAD")),
        "branch": command_output(("git", "branch", "--show-current")),
    }


def load_measurements(path: Path) -> tuple[list[dict[str, Any]], list[str]]:
    measurements: list[dict[str, Any]] = []
    failures: list[str] = []
    if not path.exists():
        return measurements, failures
    for line_number, line in enumerate(path.read_text(encoding="utf-8").splitlines(), 1):
        try:
            value = json.loads(line)
        except json.JSONDecodeError as error:
            failures.append(f"measurement line {line_number}: {error}")
            continue
        elapsed = value.get("elapsed_seconds") if isinstance(value, dict) else None
        if not isinstance(elapsed, (int, float)):
            failures.append(f"measurement line {line_number}: invalid measurement")
            continue
        measurements.append(value)
    return measurements, failures


def budget_failures(
    results: Sequence[StageResult],
    measurements: Sequence[dict[str, Any]],
    test_execution_seconds: float,
    limit_seconds: float,
) -> list[str]:
    failures = []
    if test_execution_seconds > limit_seconds:
        failures.append(
            f"test execution took {test_execution_seconds:.2f}s; "
            f"limit is {limit_seconds:.2f}s"
        )
    for group, budget in GROUP_BUDGETS.items():
        actual = sum(result.wall_seconds for result in results if result.group == group)
        if actual > budget:
            failures.append(f"{group} took {actual:.2f}s; budget is {budget:.2f}s")
    for measurement in measurements:
        elapsed = float(measurement["elapsed_seconds"])
        limit = float(measurement.get("limit_seconds", 300.0))
        if elapsed > limit:
            failures.append(
                f"{measurement.get('name', 'unnamed test')} took {elapsed:.3f}s "
                f"{measurement_clock_label(measurement)}; limit is {limit:.3f}s"
                + remeasure_detail(measurement)
            )
    return failures


def remeasured(measurement: Mapping[str, Any]) -> list[dict[str, Any]]:
    """Every measurement of a compliance case its conformance stage re-measured, first one first.

    On 2026-10-18 other jobs on alpha held the load average above 85 and every
    case's process CPU rose about threefold; batch 16c32c0137 was refused for
    `set.PLC.heroes-remembered` at 8.295 s against its 6 s limit, a case that
    measures 2.1 to 2.3 s. A case over its limit now runs again at one job, at
    most twice (`compliance_budget_remeasure`), and its record keeps the lowest
    measurement with all of them under `remeasure`, so a case is refused only
    when every measurement is over. Limits are unchanged.
    """
    detail = measurement.get("remeasure")
    rows = detail.get("measurements") if isinstance(detail, dict) else None
    return [row for row in rows if isinstance(row, dict) and isinstance(row.get("elapsed_seconds"), (int, float))
            and not isinstance(row.get("elapsed_seconds"), bool)] if isinstance(rows, list) else []


def remeasured_text(rows: Sequence[Mapping[str, Any]]) -> str:
    return ", ".join(
        f"{float(row['elapsed_seconds']):.3f}s"
        + (f" at load {float(row['load_average']):.1f}" if isinstance(row.get("load_average"), (int, float)) else "")
        for row in rows
    )


def remeasure_detail(measurement: Mapping[str, Any]) -> str:
    """What a refusal adds about the re-measure: every measurement, or why there was none."""
    detail = measurement.get("remeasure")
    if not isinstance(detail, dict):
        return ""
    if isinstance(detail.get("skipped"), str):
        return "; not re-measured: " + detail["skipped"]
    rows = remeasured(measurement)
    note = f"; {detail['note']}" if isinstance(detail.get("note"), str) else ""
    return f"; over it in each of {len(rows)} measurement(s) ({remeasured_text(rows)}){note}" if rows else note


def measurement_clock_label(measurement: Mapping[str, Any]) -> str:
    """Name the clock a measurement's `elapsed_seconds` was read from.

    Budgets are measured in CPU time on shared hosts (2026-09-12), and a
    measurement says so in its `clock` (`thread-cpu`, `process-cpu`); one
    without the field, or with `wall`, was read from the wall clock.
    """
    return "CPU" if str(measurement.get("clock", "wall")).endswith("cpu") else "wall"


def test_budget_advisories(measurements: Sequence[dict[str, Any]]) -> list[str]:
    """Slow tests worth revisiting, worst overrun first. Nothing here fails a run.

    A case that passed its limit only on re-measure ranks by its slowest
    measurement and says so, whatever its lowest measurement was.
    """
    def slowest(item: Mapping[str, Any]) -> float:
        return max([float(item["elapsed_seconds"]), *(float(row["elapsed_seconds"]) for row in remeasured(item))])

    over = [
        item for item in measurements
        if "target_seconds" in item and slowest(item) > float(item["target_seconds"])
    ]
    over.sort(key=lambda item: slowest(item) - float(item["target_seconds"]), reverse=True)

    def advisory(item: Mapping[str, Any]) -> str:
        name, target = item.get("name", "unnamed test"), float(item["target_seconds"])
        limit = float(item.get("limit_seconds", 300.0))
        if len(rows := remeasured(item)) > 1 and float(item["elapsed_seconds"]) <= limit:
            return (f"{name} passed its {limit:.3f}s limit only on re-measure ({remeasured_text(rows)}); "
                    f"optimization target is {target:.3f}s")
        return f"{name} took {float(item['elapsed_seconds']):.3f}s; optimization target is {target:.3f}s"

    return [advisory(item) for item in over]


def local_budget_failures(
    measurements: Sequence[dict[str, Any]],
    test_execution_seconds: float,
    limit_seconds: float,
) -> list[str]:
    return budget_failures((), measurements, test_execution_seconds, limit_seconds)


def test_execution_seconds(results: Sequence[StageResult], *, analysis: bool = False) -> float:
    """Keep the two required execution budgets separate; neither is preparation."""
    return sum(result.wall_seconds for result in results if result.test_execution
               and (result.group == analysis_lane.GROUP) == analysis)


def stage_timeout_seconds(stage: Stage, results: Sequence[StageResult], limit: float) -> float | None:
    if not stage.test_execution:
        return None
    adjacent = stage.group == analysis_lane.GROUP
    return max(0.1, (analysis_lane.LIMIT_SECONDS if adjacent else limit)
               - test_execution_seconds(results, analysis=adjacent))


def selection_failures(primary: Sequence[str], analysis: Sequence[str] | None, stage_name: str,
                       root: Path | None = None, bot: Sequence[str] | None = None) -> list[str]:
    """Compare a selection with the accepted inventory, from names alone.

    Compare the collected test names or enumerate the compiled binaries
    before execution to detect inventory drift with the same policy.
    """
    # The policy belongs to the tree being checked: a candidate that just accepted its own selection is
    # judged by what it accepted, not by the runtime the check happens to run from.
    # A caller that names another tree wants that tree's accepted selection; the default keeps this one's,
    # read through the module so a caller may rebind it.
    policy = TEST_SELECTION if root is None or root == ROOT else root / TEST_SELECTION_RELATIVE
    expected = json.loads(policy.read_text(encoding="utf-8"))
    separate = bot_lane.names(expected)
    expected_names = expected.get("selected_tests")
    backend_names = sorted(set(expected_names) - separate) if isinstance(expected_names, list) else None
    expected_count = expected["selected_test_count"] - len(separate)
    expected_digest = (hashlib.sha256(("\n".join(backend_names) + "\n").encode()).hexdigest()
                       if separate else expected["selected_tests_sha256"])
    selected = (*primary, *(analysis or ()))
    failures = []
    if len(selected) != len(set(selected)):
        failures.append('required Rust lanes selected a test more than once')
    if set(selected) & separate:
        failures.append('backend Rust lanes include a separate bot test')
    if bot is not None and (len(bot) != len(set(bot)) or set(bot) != separate):
        failures.append('compiled bot lane differs from its declared test inventory')
    if analysis is not None:
        expected_analysis = analysis_lane.policy(root or ROOT)
        if set(analysis) != expected_analysis:
            failures.append('required analysis lane differs from its declared test inventory')
        if set(primary).intersection(expected_analysis):
            failures.append('primary Rust lane includes a required analysis test')
    if len(selected) != expected_count:
        failures.append(f"{stage_name} selected {len(selected)} tests; expected {expected_count}")
    if hashlib.sha256(("\n".join(sorted(selected)) + "\n").encode()).hexdigest() != expected_digest:
        failures.append(f"{stage_name} test selection fingerprint changed")
    missing = sorted(set(expected["required"]) - set(selected))
    if missing:
        failures.append(f"{stage_name} omitted required test {missing[0]}")
    if backend_names is not None:
        added = sorted(set(selected) - set(backend_names))
        removed = sorted(set(backend_names) - set(selected))
        if added:
            failures.append(f"{stage_name} added unaccepted test {added[0]}")
        if removed:
            failures.append(f"{stage_name} removed accepted test {removed[0]}")
    return failures


def test_selection_failures(results: Sequence[StageResult]) -> tuple[dict[str, Any], list[str]]:
    expected = json.loads(TEST_SELECTION.read_text(encoding="utf-8"))
    stage_name = str(expected["canonical_stage"])
    stage_result = next((result for result in results if result.name == stage_name), None)
    if stage_result is None:
        return {
            "canonical_stage": stage_name,
            "selected_test_count": 0,
            "selected_tests_sha256": None,
            "stage_ran": False,
        }, []
    adjacent = next((result for result in results if result.name == analysis_lane.STAGE), None)
    selected = (*stage_result.selected_tests, *(adjacent.selected_tests if adjacent else ()))
    canonical = "\n".join(sorted(selected)) + "\n"
    digest = hashlib.sha256(canonical.encode()).hexdigest()
    actual = {
        "canonical_stage": stage_name,
        "selected_test_count": len(selected),
        "selected_tests_sha256": digest,
        "stage_ran": True,
    }
    return actual, selection_failures(
        stage_result.selected_tests, adjacent.selected_tests if adjacent else None, stage_name)


def write_report(path: Path, report: dict[str, Any]) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    temporary = path.with_suffix(f"{path.suffix}.tmp")
    temporary.write_text(json.dumps(report, indent=2, sort_keys=True) + "\n", encoding="utf-8")
    temporary.replace(path)


def stage_inventory(selected: Sequence[Stage]) -> None:
    for stage in selected:
        command = " ".join(stage.command)
        category = "test execution" if stage.test_execution else "preparation/check"
        print(
            f"{stage.name}\n  group: {stage.group}\n  category: {category}\n"
            f"  owner: {stage.owner}\n  command: {command}"
        )


def parse_args(arguments: Sequence[str]) -> argparse.Namespace:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--list", action="store_true", help="print the stage inventory")
    parser.add_argument("--plan", action="store_true", help="print the shared validation graph without running checks")
    parser.add_argument("--base", help="comparison target for the validation plan")
    parser.add_argument(
        "--hosted-ci", action="store_true",
        help="run correctness checks on a shared hosted runner with the cold execution budget",
    )
    parser.add_argument(
        "--part", choices=tuple(hosted_parts.PARTS),
        help="run one independent part of the hosted checks",
    )
    parser.add_argument(
        "--warm",
        action="store_true",
        help="enforce the 60-second warm test-execution limit",
    )
    parser.add_argument(
        "--fast",
        action="store_true",
        help="run complete correctness through the optimized development adapter",
    )
    parser.add_argument(
        "--enforce-budgets",
        action="store_true",
        help=argparse.SUPPRESS,
    )
    parser.add_argument(
        "--report-only",
        action="store_true",
        help="report budget overruns without failing (diagnostic only)",
    )
    parser.add_argument(
        "--reference-budgets",
        action="store_true",
        help="enforce stage-group budgets for the pinned reference runner",
    )
    parser.add_argument(
        "--pending-set-case",
        action="append",
        default=[],
        metavar="CASE_ID",
        help="admit an exact unindexed set case during a foundation-first boundary",
    )
    parser.add_argument("--report", type=Path, default=DEFAULT_REPORT)
    parser.add_argument("--events", type=Path, help="durable timing journal; defaults beside the report")
    parser.add_argument("--measurements", type=Path, default=DEFAULT_MEASUREMENTS)
    return parser.parse_args(arguments)


def reference_budgets_enabled(
    options: argparse.Namespace, environment: dict[str, str]
) -> bool:
    return (
        options.reference_budgets
        or options.enforce_budgets
        or (environment.get("CI") == "true" and not options.hosted_ci)
    )


def verification_limit_seconds(
    options: argparse.Namespace, reference_budgets: bool
) -> float:
    if options.warm:
        return WARM_LIMIT_SECONDS
    if reference_budgets:
        return REFERENCE_LIMIT_SECONDS
    return COLD_LIMIT_SECONDS


def main(arguments: Sequence[str] | None = None) -> int:
    options = parse_args(sys.argv[1:] if arguments is None else arguments)
    environment = os.environ.copy()
    reference_budgets = reference_budgets_enabled(options, environment)
    environment["VIZIER_REFERENCE_BUDGETS"] = "1" if reference_budgets else "0"
    if options.hosted_ci:
        environment["VIZIER_HOSTED_CI"] = "1"
    if options.part and not options.hosted_ci:
        print("--part needs --hosted-ci", file=sys.stderr)
        return 2
    if options.fast and reference_budgets:
        print(
            "fast verification is unavailable with CI or reference budgets",
            file=sys.stderr,
        )
        return 2
    invalid_pending = next(
        (
            case_id
            for case_id in options.pending_set_case
            if re.fullmatch(r"set\.[A-Z0-9]{3,5}\.[a-z0-9_]+", case_id) is None
        ),
        None,
    )
    if invalid_pending is not None:
        print(f"invalid pending set case: {invalid_pending}", file=sys.stderr)
        return 2
    try:
        selected = stages(
            reference_budgets,
            fast=options.fast,
            pending_set_cases=options.pending_set_case,
            report_only=options.report_only and not options.enforce_budgets,
        )
        selected = hosted_parts.select(selected, options.part)
    except (ValueError, OSError, subprocess.SubprocessError) as error:
        print(f'cannot select validation: {error}', file=sys.stderr)
        return 2
    if options.plan:
        value = validation_plan.describe(selected, root=ROOT, base=options.base, environment=environment)
        value['test_execution_budgets_seconds'] = {
            'primary': verification_limit_seconds(options, reference_budgets),
            'analysis_total': analysis_lane.LIMIT_SECONDS,
            'analysis_per_test': analysis_lane.TEST_LIMIT_SECONDS,
            'enforced': not options.report_only or options.enforce_budgets,
        }
        print(json.dumps(value, indent=2))
        return 0
    if options.list:
        stage_inventory(selected)
        return 0

    started = (utc_now(), time.monotonic())
    try:
        with cache_guard.use(ROOT, environment):
            # Positional: the cache entrypoint test stands a `*_` mock in for this call.
            return execute_verification(options, environment, selected, reference_budgets, started)
    except (ValueError, OSError, subprocess.SubprocessError) as error:
        print(f'cannot complete validation safely: {error}', file=sys.stderr)
        return 2


def execute_verification(options, environment, selected, reference_budgets, start):
    started_at, started = start
    environment_info = environment_metadata()
    git_info = git_metadata()
    try:
        initial_status = worktree_status()
    except (ValueError, OSError, subprocess.SubprocessError) as error:
        print(f"cannot validate source: {error}", file=sys.stderr)
        return 1
    options.measurements.parent.mkdir(parents=True, exist_ok=True)
    options.measurements.unlink(missing_ok=True)
    ANALYSIS_REPORT.unlink(missing_ok=True)
    environment["VIZIER_TIMING_FILE"] = str(options.measurements)
    results: list[StageResult] = []
    failed_stage: str | None = None
    limit_seconds = verification_limit_seconds(options, reference_budgets)
    budgets_enforced = not options.report_only or options.enforce_budgets
    journal = options.events or options.report.with_suffix('.events.jsonl')

    for stage in selected:
        timeout = None
        if stage.test_execution and budgets_enforced:
            timeout = stage_timeout_seconds(stage, results, limit_seconds)
        with timing.span(journal, stage.name,
                         binding={'git': git_info, 'command': list(stage.command),
                                  'timeout_seconds': timeout, 'report': str(options.report)}) as measured:
            result = run_stage(stage, environment, timeout)
            measured.update(status='passed' if result.result_code == 0 else 'failed',
                            result_code=result.result_code, user_cpu_seconds=result.user_cpu_seconds,
                            system_cpu_seconds=result.system_cpu_seconds)
        results.append(result)
        status = "PASS" if result.result_code == 0 else "FAIL"
        print(f"<== {stage.name}: {status} {result.wall_seconds:.2f}s", flush=True)
        if result.result_code != 0:
            failed_stage = stage.name
            break

    try:
        worktree_changed = worktree_status() != initial_status
    except (ValueError, OSError, subprocess.SubprocessError) as error:
        print(f"cannot read final worktree status: {error}", file=sys.stderr)
        worktree_changed = True
    elapsed_seconds = time.monotonic() - started
    executed_test_seconds = test_execution_seconds(results)
    analysis_seconds = test_execution_seconds(results, analysis=True)
    measurements, measurement_failures = load_measurements(options.measurements)
    test_selection, selection_errors = test_selection_failures(results)
    failures = [*measurement_failures, *selection_errors]
    analysis_report = None
    if any(result.name == analysis_lane.STAGE for result in results):
        try:
            analysis_report, analysis_errors = analysis_lane.read_report(
                ANALYSIS_REPORT, ROOT, enforce_budgets=budgets_enforced)
            failures.extend(analysis_errors)
        except (ValueError, OSError, KeyError, TypeError) as error:
            failures.append('required analysis report: ' + str(error))
    elif failed_stage is None and any(stage.name == analysis_lane.STAGE for stage in selected):
        failures.append('required analysis stage did not run')
    if budgets_enforced and analysis_seconds > analysis_lane.LIMIT_SECONDS:
        failures.append(f'analysis stage took {analysis_seconds:.2f}s; limit is {analysis_lane.LIMIT_SECONDS:.2f}s')
    if worktree_changed:
        failures.append("verification changed the worktree")
    budget_errors = budget_failures(
        results,
        measurements,
        executed_test_seconds,
        limit_seconds,
    )
    if budgets_enforced:
        failures.extend(
            budget_errors
            if reference_budgets
            else local_budget_failures(
                measurements,
                executed_test_seconds,
                limit_seconds,
            )
        )

    report = {
        "schema_version": 1,
        "lane": "required",
        "verification_lane": "fast-correctness" if options.fast else "production-integration",
        "budget_profile": (
            "warm"
            if options.warm
            else "reference"
            if reference_budgets
            else "cold-source-edit"
        ),
        "budgets_enforced": budgets_enforced,
        "reference_budgets_enforced": budgets_enforced and reference_budgets,
        "started_at": started_at,
        "elapsed_seconds": elapsed_seconds,
        "test_execution_elapsed_seconds": executed_test_seconds,
        "test_execution_limit_seconds": limit_seconds,
        'analysis_test_execution_elapsed_seconds': analysis_seconds,
        'analysis_test_execution_limit_seconds': analysis_lane.LIMIT_SECONDS,
        'total_test_execution_elapsed_seconds': executed_test_seconds + analysis_seconds,
        'analysis_report': analysis_report,
        "failed_stage": failed_stage,
        "hosted_part": options.part,
        "timing_journal": str(journal),
        "stage_outcomes": {stage.name: next((
            'passed' if result.result_code == 0 else 'failed'
            for result in results if result.name == stage.name), 'unexecuted') for stage in selected},
        "worktree_changed": worktree_changed,
        "environment": environment_info,
        "git": git_info,
        "group_budgets_seconds": GROUP_BUDGETS,
        "stages": [asdict(result) for result in results],
        "selected_test_count": sum(len(result.selected_tests) for result in results),
        "test_selection": test_selection,
        "measurements": measurements,
        "slowest_stages": [
            {"name": result.name, "elapsed_seconds": result.wall_seconds}
            for result in sorted(results, key=lambda value: value.wall_seconds, reverse=True)[:10]
        ],
        "slowest_tests": sorted(
            measurements,
            key=lambda value: float(value["elapsed_seconds"]),
            reverse=True,
        )[:10],
        "budget_failures": budget_errors,
        "test_budget_advisories": test_budget_advisories(measurements),
        "failures": failures,
    }
    write_report(options.report, report)

    print("\nVerification timing:")
    for result in results:
        print(
            f"  {result.wall_seconds:7.2f}s wall  "
            f"{result.user_cpu_seconds + result.system_cpu_seconds:7.2f}s CPU  {result.name}"
        )
    print(f"  {elapsed_seconds:7.2f}s wall  total")
    print(
        f"  {executed_test_seconds:7.2f}s wall  test execution "
        f"({limit_seconds:.0f}s limit)"
    )
    print(f"Report: {options.report}")
    print(f'  {analysis_seconds:7.2f}s wall  required analysis execution ({analysis_lane.LIMIT_SECONDS:.0f}s limit)')
    print(f'  {executed_test_seconds + analysis_seconds:7.2f}s wall  all required test execution')
    # The conformance stage's own output is shown only when it fails; these are its re-measures.
    for measurement in measurements:
        if rows := remeasured(measurement):
            boundary = measurement.get("boundary")
            print(f"  Re-measured over its CPU budget: {measurement.get('name', 'unnamed test')}"
                  + (f" ({boundary})" if isinstance(boundary, str) else "")
                  + f": {remeasured_text(rows)}; limit {float(measurement.get('limit_seconds', 300.0)):.3f}s"
                  + (f"; {measurement['remeasure']['note']}" if isinstance(measurement["remeasure"].get("note"), str)
                     else ""))
    advisories = report["test_budget_advisories"]
    for advisory in advisories[:ADVISORY_LINES]:
        print(f"  Optimization follow-up: {advisory}")
    if len(advisories) > ADVISORY_LINES:
        print(f"  Optimization follow-up: and {len(advisories) - ADVISORY_LINES} slower than target, "
              f"worst first under test_budget_advisories in {options.report}")
    enforced_budget_errors = set(failures).intersection(budget_errors)
    advisory_budget_errors = [
        failure for failure in budget_errors if failure not in enforced_budget_errors
    ]
    if advisory_budget_errors:
        label = (
            "Budget overruns (reporting only):"
            if not budgets_enforced
            else "Reference-runner group budget overruns (advisory locally):"
        )
        print(label)
        for failure in advisory_budget_errors:
            print(f"  - {failure}")
    if failed_stage or failures:
        for failure in failures:
            print(f"verification failed: {failure}", file=sys.stderr)
        # Whoever reads this stream reads it alone: the integrator preflight keeps each stage's stdout in its
        # own file and the failures above go to stderr, so without this the log ends on a budget advisory and
        # the stage that actually failed is hundreds of lines up.
        print(f"\nverification result: FAILED — {failed_stage or 'checks'}"
              + (f", and {len(failures)} check failure(s) on stderr" if failures else ""))
        return 1
    print("\nverification result: passed")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
