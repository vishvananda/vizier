#!/usr/bin/env python3
"""Run isolated repository Python test modules with bounded concurrency."""

from __future__ import annotations

import argparse
from concurrent.futures import ThreadPoolExecutor, as_completed
from dataclasses import dataclass
import os
from pathlib import Path
import subprocess
import sys
import time

sys.path.insert(0, str(Path(__file__).resolve().parent))
from repository_paths import ROOT
from repository_process import without_worktree_shims


DEFAULT_TEST_ROOT = ROOT / "scripts/tests"
DEFAULT_JOBS = min(4, os.cpu_count() or 1)


@dataclass(frozen=True)
class TestModuleResult:
    path: Path
    returncode: int
    output: str
    seconds: float = 0.0


def discover(test_root: Path) -> list[Path]:
    return sorted([*test_root.glob("test_*.py"), *test_root.glob("test_*.mjs")])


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
    # Tests use their own worktrees rather than the caller's build shims.
    environment = without_worktree_shims(os.environ)
    python_path = environment.get("PYTHONPATH")
    paths = [str(ROOT), str(ROOT / "scripts"), str(path.parent)]
    if python_path:
        paths.append(python_path)
    environment["PYTHONPATH"] = os.pathsep.join(paths)
    command = module_command(path)
    started = time.monotonic()
    process = subprocess.run(
        command, cwd=ROOT, env=environment, stdout=subprocess.PIPE,
        stderr=subprocess.STDOUT, text=True, errors="replace", check=False,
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
    parser.add_argument("--list", action="store_true", help="list selected modules without executing them")
    args = parser.parse_args()
    if args.jobs < 1:
        parser.error("--jobs must be positive")

    paths = discover(args.test_root)
    if not paths:
        print(f"no Python tests found under {args.test_root}", file=sys.stderr)
        return 2
    if args.list:
        print("\n".join(str(p.relative_to(args.test_root)) for p in paths))
        return 0
    def completed(result):
        print(f"==> {result.path.relative_to(args.test_root)} ({result.seconds:.3f}s)", flush=True)
        print(result.output, end="" if result.output.endswith("\n") else "\n")
    results = execute(paths, args.jobs, completed)
    failures = [result for result in results if result.returncode != 0]
    print(
        f"{len(results) - len(failures)} test modules passed; "
        f"{len(failures)} failed; jobs={args.jobs}"
    )
    return int(bool(failures))


if __name__ == "__main__":
    raise SystemExit(main())
