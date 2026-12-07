#!/usr/bin/env python3
"""Run isolated repository Python test modules with bounded concurrency."""

from __future__ import annotations

import argparse
from concurrent.futures import ThreadPoolExecutor, as_completed
from dataclasses import dataclass
import os
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import time

sys.path.insert(0, str(Path(__file__).resolve().parent))
import workflow_test_lane as lanes
from card_agent_paths import ROOT
from card_agent_process import without_worktree_shims


DEFAULT_TEST_ROOT = ROOT / "scripts/tests"
DEFAULT_JOBS = min(4, os.cpu_count() or 1)


@dataclass(frozen=True)
class TestModuleResult:
    path: Path
    returncode: int
    output: str
    seconds: float = 0.0


def discover(test_root: Path, lane="all") -> list[Path]:
    paths = sorted([*test_root.glob("test_*.py"), *test_root.glob("test_*.mjs")])
    if test_root.resolve() == DEFAULT_TEST_ROOT.resolve():
        return lanes.select(paths, lane, lanes.policy())
    if lane != "all":
        raise ValueError("test lanes require the repository test root")
    return paths


def module_command(path: Path) -> tuple[str, ...]:
    if path.suffix == ".mjs":
        return ("node", "--test", str(path))
    source = path.read_text(encoding="utf-8", errors="replace")
    if "__main__" not in source and "unittest" in source:
        # A module that defines cases but no entry point runs nothing as a
        # script and still exits zero, so its failures never reach a receipt.
        return (sys.executable, "-m", "unittest", path.stem)
    return (sys.executable, str(path))


def run_module(path: Path) -> TestModuleResult:
    # A test's throwaway worktree is not a snapshot of the pipeline's warmed base.
    environment = without_worktree_shims(os.environ)
    python_path = environment.get("PYTHONPATH")
    paths = [str(ROOT), str(ROOT / "scripts"), str(path.parent)]
    if python_path:
        paths.append(python_path)
    environment["PYTHONPATH"] = os.pathsep.join(paths)
    command = module_command(path)
    started = time.monotonic()
    # A live capacity hold is host service state, not a workflow input. Give
    # every test module a private marker for every credential channel so
    # production capacity cannot change fixture outcomes or make an otherwise
    # identical receipt fail depending on when it runs. The Codex channel was
    # added without one: ralph's first real hold (2026-09-20 02:04 UTC) then
    # failed three modules whose fake clocks made the expired file look live.
    with tempfile.TemporaryDirectory(prefix="vizier-python-test-") as directory:
        environment["VIZIER_CLAUDE_CAPACITY_HOLD"] = str(
            Path(directory) / "claude-capacity-hold.json"
        )
        for channel in ("OPENAI", "OPENROUTER"):
            environment[f"VIZIER_{channel}_CAPACITY_HOLD"] = str(
                Path(directory) / f"{channel.lower()}-capacity-hold.json"
            )
        process = subprocess.run(
            command,
            cwd=ROOT,
            env=environment,
            stdout=subprocess.PIPE,
            stderr=subprocess.STDOUT,
            text=True,
            errors="replace",
            check=False,
        )
    return TestModuleResult(path, process.returncode, process.stdout, time.monotonic() - started)


def execute(paths: list[Path], jobs: int, completed=None) -> list[TestModuleResult]:
    results: dict[Path, TestModuleResult] = {}
    with ThreadPoolExecutor(max_workers=jobs) as executor:
        futures = {executor.submit(run_module, path): path for path in paths}
        for future in as_completed(futures):
            result = future.result()
            results[result.path] = result
            if completed:
                completed(result)
    return [results[path] for path in sorted(paths)]


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--jobs", type=int, default=DEFAULT_JOBS)
    parser.add_argument("--test-root", type=Path, default=DEFAULT_TEST_ROOT)
    parser.add_argument("--lane", choices=("all", *lanes.LANES), default="all")
    parser.add_argument("--report", type=Path)
    parser.add_argument("--list", action="store_true", help="list selected modules without executing them")
    args = parser.parse_args()
    if args.jobs < 1:
        parser.error("--jobs must be positive")

    paths = discover(args.test_root, args.lane)
    if not paths:
        print(f"no Python tests found under {args.test_root}", file=sys.stderr)
        return 2
    if args.list:
        print("\n".join(str(p.relative_to(args.test_root)) for p in paths))
        return 0
    started = time.monotonic()
    source = lanes.binding() if args.report else None
    def completed(result):
        print(f"==> {result.path.relative_to(args.test_root)} ({result.seconds:.3f}s)", flush=True)
        print(result.output, end="" if result.output.endswith("\n") else "\n")
    results = execute(paths, args.jobs, completed)
    failures = [result for result in results if result.returncode != 0]
    if args.report:
        unchanged = source == lanes.binding()
        value = {
            "contract": lanes.CONTRACT, "lane": args.lane, "source": source,
            "complete": unchanged and args.test_root.resolve() == DEFAULT_TEST_ROOT.resolve(),
            "passed": not failures and unchanged, "seconds": time.monotonic() - started,
            "jobs": args.jobs, "modules": [
                {"path": str(r.path.relative_to(ROOT)), "returncode": r.returncode,
                 "seconds": r.seconds} for r in results],
        }
        args.report.parent.mkdir(parents=True, exist_ok=True)
        args.report.write_text(json.dumps(value, indent=2) + "\n")
        if not unchanged:
            print("workflow inputs changed during the test run", file=sys.stderr)
            return 1
    print(
        f"{len(results) - len(failures)} {args.lane} test modules passed; "
        f"{len(failures)} failed; jobs={args.jobs}"
    )
    return int(bool(failures))


if __name__ == "__main__":
    raise SystemExit(main())
