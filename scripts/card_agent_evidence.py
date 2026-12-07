#!/usr/bin/env python3
"""Run declared Rust evidence and reject missing or skipped exact tests."""

from __future__ import annotations

import argparse
from contextlib import redirect_stdout
import importlib.util
import io
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import tempfile
import time

from card_agent_process import OPERATIONAL_EXIT, OperationalFailure, bounded_run
from card_agent_resources import check_environment
from card_agent_rust_test import parse

# The gate fails any Rust test that runs longer than the limit_seconds that
# run-rust-tests.py records for it (300), and verify.py enforces that on local
# validators unless --report-only is given. The owner extended the ceiling on
# 2026-09-12 to unblock integration under shared-host load. A test pins the
# editor and gate limits together; timings remain available for optimization.
RUST_TEST_LIMIT_SECONDS = 300.0
TEST_INVENTORY = "policy/required-tests.json"
MAX_REPORTED_LINES = 60
MAX_DIAGNOSTIC_LINES = 180
PROGRESS = re.compile(r"\s*(Compiling|Fresh|Finished|Blocking|Locking|Updating|Downloading|Downloaded|Executable) ")


def check_exact_rust_tests(root: Path, specifications: list[str], environment: dict) -> None:
    packages: dict[tuple[str, str | None], list[str]] = {}
    for specification in specifications:
        test = parse(specification)
        names = packages.setdefault((test.package, test.target), [])
        if test.name not in names:
            names.append(test.name)
    failures = []
    for (package, target), names in packages.items():
        command = (
            "cargo", "test", "--locked", "--manifest-path", str(root / "Cargo.toml"),
            "-p", package, *(("--test", target) if target else ("--lib",)),
            # The gate compiles every test under the workspace feature superset.
            "--all-features", "--no-run", "--message-format=json",
        )
        result = bounded_run(
            command, cwd=root, env=environment, text=True, stdout=subprocess.PIPE,
        )
        if result.returncode:
            print(result.stdout)
            failures.append(f"{package}: compilation failed ({result.returncode})")
            continue
        try:
            binary = test_binary(result.stdout, package, target)
            run_exact_tests(binary, names, root, environment)
        except (ValueError, subprocess.CalledProcessError) as error:
            failures.append(f"{package}: {error}")
    if failures:
        raise ValueError("declared Rust evidence failed:\n" + "\n".join(failures))


def test_binary(messages: str, package: str, target: str | None = None) -> Path:
    executables = set()
    kinds = {"test"} if target else {"lib", "rlib", "dylib", "cdylib", "staticlib", "proc-macro"}
    for line in messages.splitlines():
        try:
            message = json.loads(line)
        except json.JSONDecodeError:
            continue
        if not isinstance(message, dict):
            continue
        if message.get("reason") == "compiler-message":
            rendered = message.get("message", {}).get("rendered")
            if rendered:
                print(rendered, end="")
        if (
            message.get("reason") == "compiler-artifact"
            and message.get("target", {}).get("name") == (target or package.replace("-", "_"))
            and kinds.intersection(message.get("target", {}).get("kind", []))
            and message.get("profile", {}).get("test") is True
            and isinstance(message.get("executable"), str)
        ):
            executables.add(message["executable"])
    if len(executables) != 1:
        raise ValueError(f"expected one test executable for {package}@{target or 'lib'}, got {len(executables)}")
    binary = Path(executables.pop())
    if not binary.is_absolute() or not binary.is_file():
        raise ValueError(f"Cargo returned an absent test executable: {binary}")
    return binary


def run_exact_tests(binary: Path, names: list[str], root: Path, environment: dict,
                    limit: float = RUST_TEST_LIMIT_SECONDS) -> None:
    inventory = captured((str(binary), "--list", "--format=terse"), root, environment)
    available = {
        line.removesuffix(": test") for line in inventory.splitlines() if line.endswith(": test")
    }
    missing = sorted(set(names) - available)
    failures = [f"required Rust tests do not exist in {binary.name}: {', '.join(missing)}"] if missing else []
    for name in names:
        if name not in available:
            continue
        try:
            started = time.monotonic()
            output = captured((str(binary), name, "--exact", "--format=pretty"), root, environment)
            elapsed = time.monotonic() - started
            print(output, end="")
            require_test_pass(output, name)
        except (ValueError, subprocess.CalledProcessError) as error:
            failures.append(f"{name}: {error}")
            continue
        print(f"timing {name}: {elapsed:.3f}s; the gate's per-test limit is {limit:.3f}s")
        if elapsed > limit:
            failures.append(f"{name} took {elapsed:.3f}s; limit is {limit:.3f}s (the gate fails it)")
    if failures:
        raise ValueError("\n".join(failures))


def rust_test_runner(root: Path):
    """The gate's own test runner, pointed at this worktree.

    run-rust-tests.py runs each test from its module ROOT. A private module
    instance keeps the trusted executor copy while running the editor's tree.
    """
    name = f"card_agent_gate_rust_tests_{len(sys.modules)}"
    spec = importlib.util.spec_from_file_location(name, Path(__file__).with_name("run-rust-tests.py"))
    module = importlib.util.module_from_spec(spec)
    sys.modules[name] = module  # Its dataclasses resolve annotations through sys.modules.
    spec.loader.exec_module(module)
    module.ROOT = root
    module.MANIFEST = root / "Cargo.toml"
    return module


def run_package_tests(root: Path, packages: list[str], environment: dict, declared: list[str]) -> None:
    """The gate's workspace-tests stage, restricted to the packages a diff touches.

    Compiles every test target with the gate's feature superset, rejects tests
    the accepted inventory would not accept, runs each test once through the
    gate's runner, and fails any test over the limit the runner records.
    """
    if not packages:
        raise ValueError("package tests require at least one package")
    runner = rust_test_runner(root)
    command = ("cargo", "test", "--locked", "--manifest-path", str(root / "Cargo.toml"),
               *(argument for package in packages for argument in ("-p", package)),
               "--all-targets", "--all-features", "--no-run", "--message-format=json-render-diagnostics")
    result = bounded_run(command, cwd=root, env=environment, text=True,
                         stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
    binaries = {}
    diagnostics = []
    for line in result.stdout.splitlines():
        binary = runner.artifact(line)
        if binary is not None:
            binaries[binary.path] = binary
        elif not line.startswith("{") and not PROGRESS.match(line):
            diagnostics.append(line)  # Cargo renders compiler diagnostics as text.
    if diagnostics:
        print("\n".join(diagnostics[:MAX_DIAGNOSTIC_LINES]))
        if len(diagnostics) > MAX_DIAGNOSTIC_LINES:
            print(f"[compiler output bounded: {len(diagnostics) - MAX_DIAGNOSTIC_LINES} lines omitted]")
    if result.returncode:
        raise ValueError(f"package tests failed to compile ({result.returncode}): {', '.join(packages)}")
    binaries = sorted(binaries.values(), key=lambda value: str(value.path))
    cases = runner.list_cases(binaries)
    problems = inventory_problems(root, binaries, cases, declared)
    if problems:
        raise ValueError("\n".join(problems))
    # Older editor targets predate the adjacent lane. New targets use its exact
    # policy, restricted to these compiled packages; this is never a full-gate
    # receipt or evidence that unselected packages executed.
    analysis_names = (runner.lanes.policy(root) if (root / runner.lanes.POLICY).exists()
                      else frozenset())
    analysis_names = analysis_names.intersection(case.selection_name for case in cases)
    with tempfile.TemporaryDirectory(prefix="card-agent-test-timing-") as directory:
        timing = Path(directory) / "timing.jsonl"
        previous = os.environ.get("VIZIER_TIMING_FILE")
        os.environ["VIZIER_TIMING_FILE"] = str(timing)
        report = io.StringIO()
        try:
            with redirect_stdout(report):
                code = runner.run_tests(binaries, runner.ProcessRegistry(), "batched",
                                        analysis_names=analysis_names)
        finally:
            if previous is None:
                os.environ.pop("VIZIER_TIMING_FILE", None)
            else:
                os.environ["VIZIER_TIMING_FILE"] = previous
        measurements = [json.loads(line) for line in timing.read_text().splitlines()] if timing.exists() else []
    lines = report.getvalue().splitlines()
    # Every passing test prints two lines; keep only failures and the summary.
    shown = [line for line in lines if not line.startswith("VIZIER_TEST ") and not re.fullmatch(
        r"test \S+ \.\.\. (ok|ignored) \([0-9.]+s\)", line)]
    print("\n".join(shown[-MAX_REPORTED_LINES:]))
    slow = [f"{item['name']} took {float(item['elapsed_seconds']):.3f}s; limit is {float(item.get('limit_seconds', RUST_TEST_LIMIT_SECONDS)):.3f}s"
            for item in measurements if float(item["elapsed_seconds"]) > float(item.get("limit_seconds", RUST_TEST_LIMIT_SECONDS))]
    if code or slow:
        ran, canceled = reported_failures(shown)
        note = ([f"{len(canceled)} further test(s) were canceled after an earlier "
                 "failure and never ran"] if canceled else [])
        raise ValueError("package tests failed the gate's workspace-tests rules:\n"
                         + "\n".join((slow + ran + note + canceled)[:12] or shown[-5:]))


CANCELED = re.compile(r"canceled after (another test failure"
                      r"|the required analysis execution deadline)\s*$")


def reported_failures(shown: list[str]) -> tuple[list[str], list[str]]:
    """Separate tests that ran and failed from a cancelled batch's collateral.

    run-rust-tests prints each failure as its `test NAME ... FAILED (Ns)` line
    followed by that test's own output, and a test cancelled by an earlier
    failure says so there. The gate truncates this list, so collateral listed in
    file order buried the real assertion: ice-cap-2bf5f9de reported the same 12
    names at 0.000s for two whole attempts while the actual failure, a
    characterization hash shard, never appeared. Report what ran first; the
    caller still lists the rest, so nothing is hidden.
    """
    ran, canceled = [], []
    for index, line in enumerate(shown):
        if re.match(r"test \S+ \.\.\. FAILED", line) is None:
            continue
        following = shown[index + 1] if index + 1 < len(shown) else ""
        (canceled if CANCELED.match(following.strip()) else ran).append(line)
    return ran, canceled


def inventory_problems(root: Path, binaries: list, cases: list, declared: list[str]) -> list[str]:
    """The gate accepts only inventoried tests plus this job's declared ones."""
    path = root / TEST_INVENTORY
    if not path.is_file():
        return []
    selected = json.loads(path.read_text(encoding="utf-8")).get("selected_tests")
    if not isinstance(selected, list):
        return []
    accepted = set(selected)
    listed = {case.selection_name for case in cases}
    names = {re.sub(r"-[0-9a-f]{16}$", "", binary.path.name) for binary in binaries}
    allowed = accepted | {parse(test).selection_name for test in declared}
    added = sorted(listed - allowed)
    removed = sorted(name for name in accepted if name.split("::", 1)[0] in names and name not in listed)
    problems = [f"workspace-tests added unaccepted test {name}" for name in added[:8]]
    if problems:
        # "Declare it in the job" named a remedy the attempt does not have: the
        # declared list comes from the assignment's evidence, which no attempt
        # can edit, and a capability packet is admitted with none at all.
        # ice-cap-2905b3a0 wrote three tests for the support it built, hit this
        # on every gates run, and had no way to read what to do instead.
        problems.append(
            f"the gate accepts the retained inventory plus this job's {len(declared)} declared "
            "test(s), and an attempt cannot change its own job, so move the assertions into an "
            "accepted test or drop them")
    return problems + [f"workspace-tests removed accepted test {name}" for name in removed[:8]]


def require_test_pass(output: str, name: str) -> None:
    named_pass = re.search(
        rf"^test {re.escape(name)}(?: - should panic)? \.\.\. ok$", output, re.MULTILINE
    )
    summary = re.search(
        r"^test result: ok\. 1 passed; 0 failed; 0 ignored; 0 measured;", output, re.MULTILINE
    )
    if named_pass is None or summary is None:
        raise ValueError(f"required Rust test did not run and pass exactly once: {name}")


def captured(command: tuple[str, ...], root: Path, environment: dict) -> str:
    result = bounded_run(
        command, cwd=root, env=environment, text=True,
        stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
    )
    if result.returncode:
        print(result.stdout)
        raise subprocess.CalledProcessError(result.returncode, command)
    return result.stdout


def main(arguments=None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--repo", required=True, type=Path)
    parser.add_argument("tests", nargs="+", help="1–8 exact package[@target]::test specifications")
    args = parser.parse_args(arguments)
    if len(args.tests) > 8:
        parser.error("provide one to eight exact Rust tests")
    for specification in args.tests:
        parse(specification)
    root = args.repo.resolve()
    check_exact_rust_tests(root, args.tests, check_environment(root))
    return 0


if __name__ == "__main__":
    try:
        raise SystemExit(main())
    except OperationalFailure as error:
        print(f"Rust evidence check paused: {error}", file=sys.stderr)
        raise SystemExit(OPERATIONAL_EXIT) from error
    except (OSError, ValueError, subprocess.CalledProcessError) as error:
        print(f"Rust evidence check failed: {error}", file=sys.stderr)
        raise SystemExit(2) from error
