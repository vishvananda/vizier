#!/usr/bin/env python3
"""Compile and run each canonical Rust test once with measured concurrency."""

from __future__ import annotations

import argparse
import codecs
from concurrent.futures import ThreadPoolExecutor, TimeoutError as FuturesTimeoutError, as_completed
from dataclasses import dataclass, replace
import json
import os
from pathlib import Path
import queue
import re
import signal
import subprocess
import sys
import threading
import time

import rust_test_lanes as lanes
import rust_bot_test_lane as bot_lane
import rust_test_manifest as manifests
import card_agent_cache_guard as cache_guard
from validation_limits import PRIMARY_TEST_TIMEOUT_SECONDS
from card_agent_paths import ROOT


MANIFEST = ROOT / "Cargo.toml"
DEFAULT_TIMEOUT_SECONDS = PRIMARY_TEST_TIMEOUT_SECONDS
DEFAULT_BINARY_MANIFEST = ROOT / "target/verify/rust-test-binaries.json"
MAX_BATCH_TESTS = 32
CARD_TEST_BATCH_LIMIT = 8
CARD_TEST_BINARIES = {"vizier_card_authoring", "vizier_compliance"}
MAX_BATCH_NAME_BYTES = 16_384
MAX_BATCH_OUTPUT_BYTES = 4 * 1024 * 1024


@dataclass(frozen=True)
class TestBinary:
    path: Path
    package_id: str
    target_kinds: tuple[str, ...]
    source_path: Path


class CompiledBinaries(list[TestBinary]):
    def __init__(self, binaries, build_directories):
        super().__init__(binaries)
        self.build_directories = tuple(sorted(build_directories))


@dataclass(frozen=True)
class TestCase:
    binary: TestBinary
    name: str

    @property
    def selection_name(self) -> str:
        binary = re.sub(r"-[0-9a-f]{16}$", "", self.binary.path.name)
        return f"{binary}::{self.name}"


@dataclass(frozen=True)
class TestResult:
    case: TestCase
    result_code: int
    elapsed_seconds: float
    output: str
    ignored: bool = False


class HarnessOutput:
    """Validate serial libtest output and time each flushed start/result pair."""

    def __init__(self, names: list[str], started: float) -> None:
        if not names or names != sorted(set(names)):
            raise ValueError("batch test names must be nonempty, sorted and distinct")
        self.names = names
        self.results: dict[str, tuple[str, float]] = {}
        self.active_since: float | None = None
        self.last_boundary = started
        self.pending = ""
        self.header = False

    def feed(self, text: str, received: float) -> None:
        self.pending += text
        if not self.header:
            count = len(self.names)
            expected = f"\nrunning {count} test{'s' if count != 1 else ''}\n"
            if not self.pending.startswith(expected):
                if expected.startswith(self.pending):
                    return
                raise ValueError("unexpected libtest header")
            self.pending = self.pending[len(expected):]
            self.header = True
        while len(self.results) < len(self.names):
            name = self.names[len(self.results)]
            if self.active_since is None:
                markers = (f"test {name} ... ", f"test {name} - should panic ... ")
                marker = next((item for item in markers if self.pending.startswith(item)), None)
                if marker is None:
                    if any(item.startswith(self.pending) for item in markers):
                        return
                    raise ValueError(f"unexpected test marker; expected {name}")
                self.pending = self.pending[len(marker):]
                self.active_since = received
                self.last_boundary = received
            status, separator, tail = self.pending.partition("\n")
            if not separator:
                return
            if re.fullmatch(r"ok|FAILED|ignored(?:, [^\r\n]+)?", status) is None:
                raise ValueError(f"unexpected result for {name}: {status!r}")
            self.results[name] = (status.split(",", 1)[0], received - self.active_since)
            self.active_since = None
            self.last_boundary = received
            self.pending = tail

    def finish(self, returncode: int) -> None:
        if not self.header or len(self.results) != len(self.names):
            raise ValueError("missing libtest results")
        failed = [name for name, (status, _) in self.results.items() if status == "FAILED"]
        ignored = sum(status == "ignored" for status, _ in self.results.values())
        passed = len(self.names) - len(failed) - ignored
        summary = re.search(
            r"\ntest result: (ok|FAILED)\. (\d+) passed; (\d+) failed; "
            r"(\d+) ignored; 0 measured; \d+ filtered out; "
            r"finished in \d+(?:\.\d+)?s\n\n\Z",
            self.pending,
        )
        if summary is None:
            raise ValueError("missing or malformed libtest summary")
        status = "FAILED" if failed else "ok"
        if summary.groups() != (status, str(passed), str(len(failed)), str(ignored)):
            raise ValueError("libtest summary disagrees with individual results")
        diagnostics = self.pending[:summary.start()]
        if failed:
            failure_list = "\nfailures:\n" + "".join(f"    {name}\n" for name in failed)
            if not diagnostics.startswith("\nfailures:\n") or not diagnostics.endswith(failure_list):
                raise ValueError("libtest failure diagnostics disagree with failed tests")
        elif diagnostics:
            raise ValueError("unexpected output after libtest results")
        if (returncode == 0) != (not failed):
            raise ValueError("libtest process exit disagrees with individual results")


class ProcessRegistry:
    """Own running test processes so cancellation always reaps them."""

    def __init__(self) -> None:
        self._lock = threading.RLock()
        self._processes: set[subprocess.Popen[str]] = set()
        self._stopped = threading.Event()

    @property
    def stopped(self) -> bool:
        return self._stopped.is_set()

    def add(self, process: subprocess.Popen[str]) -> bool:
        with self._lock:
            if self._stopped.is_set():
                accepted = False
            else:
                self._processes.add(process)
                accepted = True
        if not accepted:
            terminate_process(process)
        return accepted

    def discard(self, process: subprocess.Popen[str]) -> None:
        with self._lock:
            self._processes.discard(process)

    def stop(self) -> None:
        self._stopped.set()
        with self._lock:
            processes = tuple(self._processes)
        for process in processes:
            signal_process(process, signal.SIGTERM)
        deadline = time.monotonic() + 1.0
        for process in processes:
            try:
                process.wait(timeout=max(0.0, deadline - time.monotonic()))
            except subprocess.TimeoutExpired:
                signal_process(process, getattr(signal, "SIGKILL", signal.SIGTERM))
        for process in processes:
            signal_process(process, getattr(signal, "SIGKILL", signal.SIGTERM))
            process.wait()


def install_termination_handler(registry: ProcessRegistry) -> None:
    def terminate_owned_children(process_signal: int, _frame: object) -> None:
        registry.stop()
        raise SystemExit(128 + process_signal)

    signal.signal(signal.SIGTERM, terminate_owned_children)


def popen_options() -> dict[str, bool | int]:
    if os.name == "posix":
        return {"start_new_session": True}
    if os.name == "nt":
        return {"creationflags": subprocess.CREATE_NEW_PROCESS_GROUP}
    return {}


def signal_process(process: subprocess.Popen[str], process_signal: int) -> None:
    # An exited group leader may leave a descendant holding the output pipe.
    if os.name != "posix" and process.poll() is not None:
        return
    try:
        if os.name == "posix":
            os.killpg(process.pid, process_signal)
        elif process_signal == signal.SIGTERM:
            process.terminate()
        else:
            process.kill()
    except ProcessLookupError:
        pass
    except PermissionError as error:
        # Darwin can return EPERM for a group containing only an orphan zombie.
        # poll() can also return None while another cleanup thread holds the
        # waitpid lock for an already-exited child. Wait for that bounded reap
        # before deciding the leader is live; do not suppress a live failure.
        try:
            process.wait(timeout=0.1)
        except subprocess.TimeoutExpired:
            raise error from None


def terminate_process(process: subprocess.Popen[str]) -> None:
    signal_process(process, signal.SIGTERM)
    try:
        process.wait(timeout=1.0)
    except subprocess.TimeoutExpired:
        signal_process(process, getattr(signal, "SIGKILL", signal.SIGTERM))
        process.wait()
    if os.name == "posix":
        signal_process(process, signal.SIGKILL)


def cargo_command() -> tuple[str, ...]:
    return (
        "cargo",
        "test",
        "--locked",
        "--manifest-path",
        str(MANIFEST),
        "--workspace",
        "--all-targets",
        "--all-features",
        "--no-run",
        "--message-format=json-render-diagnostics",
    )


def artifact(line: str) -> TestBinary | None:
    try:
        message = json.loads(line)
    except json.JSONDecodeError:
        return None
    if message.get("reason") != "compiler-artifact":
        return None
    executable = message.get("executable")
    profile = message.get("profile", {})
    target_kinds = tuple(str(kind) for kind in message.get("target", {}).get("kind", ()))
    source_path = message.get("target", {}).get("src_path")
    if not executable or not source_path or profile.get("test") is not True:
        return None
    return TestBinary(
        Path(executable),
        str(message.get("package_id", "unknown")),
        target_kinds,
        Path(source_path),
    )


def compile_tests() -> list[TestBinary]:
    process = subprocess.Popen(
        cargo_command(),
        cwd=ROOT,
        stdout=subprocess.PIPE,
        stderr=subprocess.STDOUT,
        text=True,
        errors="replace",
        **popen_options(),
    )
    assert process.stdout is not None
    binaries: dict[Path, TestBinary] = {}
    build_directories: set[Path] = set()
    try:
        for line in process.stdout:
            candidate = artifact(line)
            if candidate is not None:
                binaries[candidate.path] = candidate
                continue
            try:
                message = json.loads(line)
            except json.JSONDecodeError:
                print(line, end="")
                continue
            if message.get('reason') == 'build-script-executed':
                build_directories.add(Path(message['out_dir']))
            rendered = message.get("message", {}).get("rendered")
            if rendered:
                print(rendered, end="")
        result_code = process.wait()
    except BaseException:
        terminate_process(process)
        raise
    finally:
        process.stdout.close()
    if result_code != 0:
        raise subprocess.CalledProcessError(result_code, cargo_command())
    return CompiledBinaries(sorted(binaries.values(), key=lambda value: str(value.path)), build_directories)


def write_binary_manifest(path: Path, binaries: list[TestBinary], *, build=None) -> list[TestBinary]:
    rows = manifests.write(path, binaries, build if build is not None else manifests.capture(ROOT, cargo_command()),
                           generated_directories=getattr(binaries, 'build_directories', ()))
    return manifest_binaries(rows)


def read_binary_manifest(path: Path, *, build=None) -> list[TestBinary]:
    rows = manifests.read(path, build if build is not None else manifests.capture(ROOT, cargo_command()))
    return manifest_binaries(rows)


def manifest_binaries(rows) -> list[TestBinary]:
    return sorted((TestBinary(Path(row['path']), row['package_id'], tuple(row['target_kinds']),
                              Path(row['source_path'])) for row in rows), key=lambda value: str(value.path))


def listed_test(line: str) -> str | None:
    name, separator, kind = line.rpartition(": ")
    return name if separator and kind == "test" else None


def test_was_ignored(case: TestCase, output: str) -> bool:
    return f"test {case.name} ... ignored" in output


def list_cases(binaries: list[TestBinary]) -> list[TestCase]:
    cases = []
    for binary in binaries:
        completed = subprocess.run(
            (str(binary.path), "--list", "--format=terse"),
            cwd=ROOT,
            check=False,
            capture_output=True,
            text=True,
            errors="replace",
            timeout=DEFAULT_TIMEOUT_SECONDS,
        )
        if completed.returncode != 0:
            raise subprocess.CalledProcessError(
                completed.returncode,
                (str(binary.path), "--list", "--format=terse"),
                completed.stdout,
                completed.stderr,
            )
        cases.extend(
            TestCase(binary, name)
            for line in completed.stdout.splitlines()
            if (name := listed_test(line)) is not None
        )
    cases.sort(key=lambda value: value.selection_name)
    for first, second in zip(cases, cases[1:]):
        if first.selection_name == second.selection_name:
            raise ValueError(f"duplicate Rust test identity {first.selection_name}")
    return cases


def run_case(
    case: TestCase,
    timeout_seconds: int,
    registry: ProcessRegistry,
) -> TestResult:
    started = time.monotonic()
    if registry.stopped:
        return TestResult(case, 130, 0.0, "canceled after another test failure\n")
    try:
        process = subprocess.Popen(
            (
                str(case.binary.path),
                case.name,
                "--exact",
                "--test-threads=1",
            ),
            cwd=ROOT,
            stdout=subprocess.PIPE,
            stderr=subprocess.STDOUT,
            text=True,
            errors="replace",
            **popen_options(),
        )
    except OSError as error:
        return TestResult(case, 127, time.monotonic() - started, f"{error}\n")
    if not registry.add(process):
        return TestResult(
            case,
            130,
            time.monotonic() - started,
            "canceled after another test failure\n",
        )
    try:
        output, _ = process.communicate(timeout=timeout_seconds)
        result_code = process.returncode
    except subprocess.TimeoutExpired:
        terminate_process(process)
        output, _ = process.communicate()
        result_code = 124
        output += f"\ntest timed out after {timeout_seconds}s\n"
    finally:
        registry.discard(process)
    if result_code != 0 and registry.stopped and result_code != 124:
        output += "\ncanceled after another test failure\n"
    return TestResult(
        case,
        result_code,
        time.monotonic() - started,
        output,
        test_was_ignored(case, output),
    )


def partition_cases(cases: list[TestCase]) -> list[list[TestCase]]:
    batches: list[list[TestCase]] = []
    name_bytes = 0
    for case in sorted(cases, key=lambda item: (str(item.binary.path), item.name)):
        size = len(case.name.encode("utf-8")) + 1
        if not case.name or case.name.startswith("-") or "\n" in case.name or "\r" in case.name:
            raise ValueError(f"invalid libtest name {case.name!r}")
        if size > MAX_BATCH_NAME_BYTES:
            raise ValueError(f"libtest name exceeds argument limit: {case.name!r}")
        # These binaries group many card scenarios inside individual Rust tests.
        # Shorter batches let workers pick up the remaining groups sooner.
        crate_name = case.binary.path.name.partition("-")[0]
        batch_limit = CARD_TEST_BATCH_LIMIT if crate_name in CARD_TEST_BINARIES else MAX_BATCH_TESTS
        if (
            not batches or batches[-1][0].binary != case.binary
            or len(batches[-1]) == batch_limit
            or name_bytes + size > MAX_BATCH_NAME_BYTES
        ):
            batches.append([])
            name_bytes = 0
        batches[-1].append(case)
        name_bytes += size
    return batches


def read_chunks(
    process: subprocess.Popen[bytes],
    chunks: queue.Queue[tuple[float, bytes | Exception]],
    stopped: threading.Event,
) -> None:
    assert process.stdout is not None
    while not stopped.is_set():
        try:
            chunk: bytes | Exception = os.read(process.stdout.fileno(), 16_384)
        except OSError as error:
            chunk = error
        received = time.monotonic()
        while not stopped.is_set():
            try:
                chunks.put((received, chunk), timeout=0.1)
                break
            except queue.Full:
                continue
        if isinstance(chunk, Exception) or not chunk:
            return


def run_batch(
    cases: list[TestCase],
    timeout_seconds: float,
    registry: ProcessRegistry,
) -> list[TestResult]:
    started = time.monotonic()
    parser = HarnessOutput([case.name for case in cases], started)
    if registry.stopped:
        return [TestResult(case, 130, 0.0, "canceled after another test failure\n") for case in cases]
    try:
        process = subprocess.Popen(
            (str(cases[0].binary.path), "--exact", "--test-threads=1", "--format=pretty",
             "--color=never", *(case.name for case in cases)),
            cwd=ROOT,
            stdout=subprocess.PIPE,
            stderr=subprocess.STDOUT,
            **popen_options(),
        )
    except OSError as error:
        return [TestResult(case, 127, time.monotonic() - started, f"{error}\n") for case in cases]
    output: list[str] = []
    error_code = 0
    error_message = ""
    chunks: queue.Queue[tuple[float, bytes | Exception]] = queue.Queue(maxsize=16)
    stopped = threading.Event()
    reader = threading.Thread(target=read_chunks, args=(process, chunks, stopped), daemon=True)
    decoder = codecs.getincrementaldecoder("utf-8")(errors="replace")
    size = 0
    try:
        registry.add(process)
        reader.start()
        while True:
            if registry.stopped:
                error_code = 130
                raise ValueError("canceled after another test failure")
            remaining = timeout_seconds - (time.monotonic() - parser.last_boundary)
            if remaining <= 0:
                error_code = 124
                name = cases[min(len(parser.results), len(cases) - 1)].name
                raise ValueError(f"test/startup/exit timed out after {timeout_seconds}s: {name}")
            try:
                received, chunk = chunks.get(timeout=min(0.1, remaining))
            except queue.Empty:
                continue
            if isinstance(chunk, Exception):
                raise ValueError(f"cannot read libtest output: {chunk}")
            size += len(chunk)
            if size > MAX_BATCH_OUTPUT_BYTES:
                raise ValueError("libtest output exceeds bounded diagnostic buffer")
            text = decoder.decode(chunk, final=not chunk)
            output.append(text)
            parser.feed(text, received)
            if not chunk:
                try:
                    process.wait(timeout=max(0.0, timeout_seconds - (time.monotonic() - parser.last_boundary)))
                except subprocess.TimeoutExpired:
                    error_code = 124
                    raise ValueError("libtest process did not exit after closing its output") from None
                parser.finish(process.returncode)
                break
    except ValueError as error:
        error_code = error_code or 1
        error_message = f"\n{error}\n"
    finally:
        stopped.set()
        # Kill descendants even if the leader exited or closed stdout already.
        terminate_process(process)
        reader.join(timeout=1.0)
        if reader.is_alive():
            error_code = error_code or 1
            error_message += "\nlibtest output reader did not stop\n"
        assert process.stdout is not None
        process.stdout.close()
        registry.discard(process)
    diagnostics = "".join(output) + error_message
    elapsed = time.monotonic() - (parser.active_since or parser.last_boundary)
    failed_index = min(len(parser.results), len(cases) - 1)
    results = []
    for index, case in enumerate(cases):
        status, duration = parser.results.get(case.name, ("FAILED", elapsed if index == failed_index else 0.0))
        code = 1 if status == "FAILED" else 0
        if error_code and index >= failed_index:
            code = error_code
        results.append(TestResult(case, code, duration, diagnostics, status == "ignored" and code == 0))
    return results


def worker_count() -> int:
    configured = os.environ.get("VIZIER_RUST_TEST_JOBS")
    if configured is not None:
        return max(1, int(configured))
    cpus = os.cpu_count() or 2
    # Keep the former bound on small hosts. Larger hosts can use up to
    # half their logical CPUs, capped at twelve concurrent test processes.
    return max(1, min(cpus, max(4, cpus // 2), 12))


def record_measurements(results: list[TestResult], analysis=frozenset(), bot=frozenset()) -> None:
    path = os.environ.get("VIZIER_TIMING_FILE")
    if path is None:
        return
    with Path(path).open("a", encoding="utf-8") as output:
        for result in results:
            if result.ignored:
                continue
            output.write(
                json.dumps(
                    {
                        "name": f"rust-test:{result.case.selection_name}",
                        "kind": "rust-test",
                        # The per-test limit doubles as its kill timeout, so
                        # it stays on the wall clock and says so.
                        "clock": "wall",
                        "elapsed_seconds": result.elapsed_seconds,
                        "limit_seconds": lanes.TEST_LIMIT_SECONDS if result.case.selection_name in analysis else DEFAULT_TIMEOUT_SECONDS,
                        "lane": ("bot" if result.case.selection_name in bot else
                                 "required-analysis" if result.case.selection_name in analysis else "primary"),
                        "target_seconds": 2,
                        "package": result.case.binary.package_id,
                    },
                    sort_keys=True,
                )
                + "\n"
            )


def parse_args(arguments: list[str]) -> argparse.Namespace:
    parser = argparse.ArgumentParser(description=__doc__)
    modes = parser.add_mutually_exclusive_group()
    modes.add_argument(
        "--compile-only",
        type=Path,
        metavar="MANIFEST",
        help="compile tests and preserve a private executable generation",
    )
    modes.add_argument(
        "--run-only",
        type=Path,
        metavar="MANIFEST",
        help="run a verified executable generation; rebuild stale manifests in this invocation",
    )
    modes.add_argument(
        "--list-selection",
        type=Path,
        metavar="MANIFEST",
        help="print the tests each required lane selects, from a verified generation, and run none of them",
    )
    parser.add_argument(
        "--process-mode", choices=("isolated", "batched"), default="batched",
        help="isolated process per test or bounded serial groups per binary",
    )
    parser.add_argument('--lane', choices=('backend', 'all', 'primary', 'analysis', 'bot'), default='backend',
                        help=f'primary ({DEFAULT_TIMEOUT_SECONDS:g}s/test), required analysis ({lanes.TEST_LIMIT_SECONDS:g}s/test, '
                             f'{lanes.LIMIT_SECONDS:g}s total), backend (both), bot, or all three selections')
    parser.add_argument('--report', type=Path, help='retain an analysis or bot lane report')
    parser.add_argument('--report-only', action='store_true', help='diagnostic lane budgets without acceptance credit')
    parser.add_argument('--keep-going', action='store_true',
                        help='run every selected test and report every failure instead of stopping at the first')
    return parser.parse_args(arguments)


def run_tests(
    binaries: list[TestBinary], registry: ProcessRegistry, process_mode: str = "batched",
    *, lane: str = 'backend', report_path: Path | None = None, report_only: bool = False,
    analysis_names: frozenset[str] | None = None, bot_names: frozenset[str] | None = None,
    keep_going: bool = False,
) -> int:
    started = time.monotonic()
    cases = list_cases(binaries)
    if not cases:
        print("Cargo selected no Rust tests", file=sys.stderr)
        return 1
    # Package diagnostics explicitly supply their selected intersection. The
    # workspace CLI always requires the complete committed lane inventory.
    analysis = lanes.policy(ROOT) if analysis_names is None else analysis_names
    bot = bot_lane.policy(ROOT) if bot_names is None else bot_names
    if analysis_names is not None and bot_names is None:
        # The explicit analysis intersection identifies a package diagnostic.
        bot = bot.intersection(case.selection_name for case in cases)
    primary, adjacent, bots = bot_lane.partition(cases, analysis, bot)
    groups = {'primary': [primary], 'analysis': [adjacent], 'backend': [primary, adjacent],
              'bot': [bots], 'all': [primary, adjacent, bots]}[lane]
    if lane == 'bot' and not bots:
        raise ValueError('the explicit bot lane selected no tests')
    cases = [case for group in groups for case in group]
    jobs = worker_count()
    results: list[TestResult] = []
    cancellation = 'canceled after another test failure\n'
    pool = ThreadPoolExecutor(max_workers=jobs, thread_name_prefix="rust-test")
    try:
        if process_mode == "batched":
            futures = {
                pool.submit(run_batch, batch, lanes.TEST_LIMIT_SECONDS
                            if batch[0].selection_name in analysis else DEFAULT_TIMEOUT_SECONDS, registry): batch
                for group in groups for batch in partition_cases(group)
            }
        else:
            futures = {
                pool.submit(run_case, case, lanes.TEST_LIMIT_SECONDS
                            if case.selection_name in analysis else DEFAULT_TIMEOUT_SECONDS, registry): [case]
                for case in cases
            }
        timed_lane = bot_lane if lane == 'bot' else lanes
        remaining = max(0.1, timed_lane.LIMIT_SECONDS - (time.monotonic() - started)) if lane in ('analysis', 'bot') and not report_only else None
        for future in as_completed(futures, timeout=remaining):
            result = future.result()
            batch_results = result if isinstance(result, list) else [result]
            results.extend(batch_results)
            failure = next((item for item in batch_results if item.result_code != 0), None)
            if failure is not None:
                print(f"FAILED {failure.case.selection_name}", file=sys.stderr)
                if keep_going:
                    continue
                registry.stop()
                for pending in futures:
                    pending.cancel()
                break
    except FuturesTimeoutError:
        cancellation = f'canceled after the {lane} execution deadline\n'
        print(f'{lane} execution exceeded {timed_lane.LIMIT_SECONDS:.2f}s; stopping owned tests', file=sys.stderr)
        registry.stop()
        for pending in futures:
            pending.cancel()
    except KeyboardInterrupt:
        print("Rust tests interrupted; terminating children", file=sys.stderr)
        registry.stop()
        raise
    finally:
        registry.stop()
        pool.shutdown(wait=True, cancel_futures=True)
    completed = {result.case.selection_name for result in results}
    for case in cases:
        if case.selection_name not in completed:
            results.append(
                TestResult(case, 130, 0.0, cancellation)
            )
    results.sort(key=lambda result: result.case.selection_name)
    results = [replace(result, result_code=1, ignored=False,
                       output='declared analysis or bot test was ignored; it must execute in its lane\n')
               if result.ignored and result.case.selection_name in analysis | bot else result for result in results]
    for result in results:
        if result.ignored:
            status = "ignored"
        elif result.result_code == 0:
            status = "ok"
        else:
            status = "FAILED"
        print(f"VIZIER_TEST {result.case.selection_name}")
        print(f"test {result.case.selection_name} ... {status} ({result.elapsed_seconds:.3f}s)")
        if result.result_code != 0:
            print(result.output, end="" if result.output.endswith("\n") else "\n")
    record_measurements(results, analysis, bot)
    failed = [result for result in results if result.result_code != 0]
    ignored = sum(result.ignored for result in results)
    passed = len(results) - len(failed) - ignored
    print(f"{passed} Rust tests passed; {ignored} ignored; {len(failed)} failed; jobs={jobs}; mode={process_mode}")
    if lane in ('analysis', 'bot'):
        report_lane = bot_lane if lane == 'bot' else lanes
        value = report_lane.report(ROOT, results, time.monotonic() - started, enforce_budgets=not report_only)
        path = report_path or ROOT / f'target/verify/{lane}-report.json'
        path.parent.mkdir(parents=True, exist_ok=True)
        temporary = path.with_suffix('.tmp')
        temporary.write_text(json.dumps(value, indent=2) + '\n')
        temporary.replace(path)
        for error in value['failures']:
            print(error, file=sys.stderr)
        return 0 if value['passed'] else 1
    return 1 if failed else 0


def main(arguments: list[str] | None = None) -> int:
    options = parse_args(sys.argv[1:] if arguments is None else arguments)
    registry = ProcessRegistry()
    install_termination_handler(registry)
    try:
        if (options.report is not None or options.report_only) and options.lane not in ('analysis', 'bot'):
            raise ValueError('lane report options require --lane analysis or --lane bot')
        manifests.rust_build_inputs.target_directory(ROOT)
        with cache_guard.use(ROOT), manifests.native_environment(ROOT):
            return execute_tests(options, registry)

    except (
        OSError,
        ValueError,
        json.JSONDecodeError,
        subprocess.CalledProcessError,
        subprocess.TimeoutExpired,
    ) as error:
        print(f"cannot prepare Rust tests: {error}", file=sys.stderr)
        return 1


def execute_tests(options, registry):
    build = manifests.capture(ROOT, cargo_command())
    manifest_path = (options.run_only or options.compile_only or options.list_selection
                     or ROOT / 'target/verify/rust-test-binaries.json')
    previous, recorded_ns = manifests.previous_build(manifest_path)
    binaries = None
    damaged = False
    try:
        binaries = read_binary_manifest(manifest_path, build=build)
    except manifests.StaleManifest as error:
        if previous is not None:
            try:
                # Input changes must not hide simultaneous artifact damage.
                # Check the old generation's bytes without granting it a run.
                manifests.read(manifest_path, previous, check_generated=False)
            except manifests.StaleManifest:
                damaged = True
        print(f'Rust executable cache miss: {error}; rebuilding in this invocation', flush=True)
    if (options.run_only is None and options.list_selection is None) or binaries is None:
        if previous == build and (not manifests.build_outputs_match(manifest_path)
                                  or not manifests.generated_outputs_match(manifest_path)):
            damaged = True
        prepared = manifests.prepare_build(ROOT, previous, build, damaged=damaged, recorded_ns=recorded_ns)
        print('Rust build freshness: ' + json.dumps(prepared), flush=True)
        binaries = compile_tests()
        manifests.unchanged(build, manifests.capture(ROOT, cargo_command()))
        binaries = write_binary_manifest(manifest_path, binaries, build=build)
    if options.list_selection is not None:
        # Enumerating a compiled binary's cases costs no test run, so a cheap check can ask what the gate would
        # select and compare it with the accepted inventory instead of learning it twenty minutes later.
        cases = list_cases(binaries)
        primary, adjacent, bots = bot_lane.partition(cases, lanes.policy(ROOT), bot_lane.policy(ROOT))
        print(json.dumps({'primary': sorted(case.selection_name for case in primary),
                          'analysis': sorted(case.selection_name for case in adjacent),
                          'bot': sorted(case.selection_name for case in bots)}))
        return 0
    if options.compile_only is not None:
        if not binaries:
            raise ValueError("Cargo selected no Rust test binaries")
        print(
            f"compiled {len(binaries)} Rust test binaries; "
            f"manifest={options.compile_only}"
        )
        return 0
    identities = {str(binary.path): manifests.executable_identity(binary.path) for binary in binaries}
    result = run_tests(binaries, registry, options.process_mode, lane=options.lane,
                       report_path=options.report, report_only=options.report_only,
                       keep_going=options.keep_going)
    manifests.unchanged(build, manifests.capture(ROOT, cargo_command()))
    manifests.unchanged(identities, {str(binary.path): manifests.executable_identity(binary.path) for binary in binaries})
    if not manifests.generated_outputs_match(manifest_path):
        raise manifests.StaleManifest('Rust generated inputs changed during test execution')
    return result


if __name__ == "__main__":
    raise SystemExit(main())
