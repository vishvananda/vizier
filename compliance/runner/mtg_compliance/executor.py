"""Bounded single and persistent-batch adapter execution."""

from __future__ import annotations

from concurrent.futures import ThreadPoolExecutor, as_completed
from dataclasses import dataclass
import json
from pathlib import Path
from queue import Empty, Full, Queue
import subprocess
import threading
import time

from .corpus import Case, Corpus, Suite, apply_execution_policy
from .cpu_time import ProcessCpuTimer, RusagePopen, WALL, budget_timing
from .expectation import MatchFailure, compare_case_result
from .protocol import ProtocolError, ResultFrame, read_ready, read_result, write_case


RESULT_DIAGNOSTIC_LIMIT = 1024


@dataclass(frozen=True)
class ExecutionConfig:
    command: tuple[str, ...]
    jobs: int
    transport: str
    timeout_seconds: float
    recycle_cases: int = 10_000


@dataclass(frozen=True)
class CaseResult:
    case_id: str
    path: Path
    result_code: int
    failures: tuple[MatchFailure, ...]
    # The seconds the two-second budget applies to: the adapter process's CPU
    # time over the case where the platform exposes it, else wall time.
    elapsed_seconds: float
    wall_seconds: float
    # `process-cpu` or `wall`: the clock `elapsed_seconds` was read from.
    clock: str
    stderr: bytes = b""
    result_diagnostic: str = ""

    @property
    def passed(self) -> bool:
        return not self.failures


class AdapterFailure(RuntimeError):
    pass


class AdapterTimeout(AdapterFailure):
    """The adapter sent no result within the case timeout."""


def _failure_diagnostic(
    result_code: int, failures: tuple[MatchFailure, ...], payload: bytes, limit: int
) -> str:
    """Keep a display-only excerpt, never successful category-0 state facts."""
    limit = max(0, min(limit, RESULT_DIAGNOSTIC_LIMIT))
    if not failures or result_code not in range(1, 5) or not payload or not limit:
        return ""
    text = payload[:limit].decode("utf-8", errors="backslashreplace")
    escaped = json.dumps(text, ensure_ascii=True)[1:-1]
    if len(payload) <= limit and len(escaped) <= limit:
        return escaped
    marker = "... [truncated]"[:limit]
    remaining = limit - len(marker)
    parts = []
    for character in text:
        part = json.dumps(character, ensure_ascii=True)[1:-1]
        if len(part) > remaining:
            break
        parts.append(part)
        remaining -= len(part)
    return "".join(parts) + marker


def stderr_excerpt(payload: bytes, limit: int = RESULT_DIAGNOSTIC_LIMIT) -> str:
    """Escape the tail of a worker's stderr, where a panic lands.

    A batch worker that dies mid-case is reported as `cannot read batch result:
    unexpected EOF while reading frame header`, which names the closed pipe and
    not the panic that closed it. The stderr is already captured on the result;
    without this the only trace of the cause is thrown away at the console.
    """
    limit = max(0, min(limit, RESULT_DIAGNOSTIC_LIMIT))
    if not payload or not limit:
        return ""
    text = payload.decode("utf-8", errors="backslashreplace")
    escaped = json.dumps(text, ensure_ascii=True)[1:-1]
    if len(escaped) <= limit:
        return escaped
    marker = "... [earlier stderr dropped] "[:limit]
    remaining = limit - len(marker)
    parts = []
    for character in reversed(text):
        part = json.dumps(character, ensure_ascii=True)[1:-1]
        if len(part) > remaining:
            break
        parts.append(part)
        remaining -= len(part)
    return marker + "".join(reversed(parts))


def adapter_capabilities(command: tuple[str, ...], timeout_seconds: float) -> dict:
    try:
        completed = subprocess.run(
            [*command, "capabilities"],
            check=False,
            capture_output=True,
            timeout=timeout_seconds,
        )
    except (OSError, subprocess.TimeoutExpired) as error:
        raise AdapterFailure(f"cannot query adapter capabilities: {error}") from error
    if completed.returncode != 0:
        raise AdapterFailure(f"adapter capabilities exited {completed.returncode}")
    try:
        value = json.loads(completed.stdout)
    except (UnicodeDecodeError, json.JSONDecodeError) as error:
        raise AdapterFailure("adapter capabilities is not a UTF-8 JSON object") from error
    if not isinstance(value, dict):
        raise AdapterFailure("adapter capabilities must be a JSON object")
    return value


def _supports_oracle_ids(metadata: dict) -> bool:
    versions = metadata.get("grammar_versions")
    capabilities = metadata.get("capabilities")
    return (isinstance(versions, list) and 5 in versions
            and isinstance(capabilities, list) and "oracle_id_v1" in capabilities)


def _requires_oracle_ids(case: Case) -> bool:
    return case.input_header.get("compliance") == 5


def _oracle_id_diagnostic(case: Case, metadata: dict) -> str | None:
    if _requires_oracle_ids(case) and not _supports_oracle_ids(metadata):
        return "adapter does not advertise language 5 and oracle_id_v1"
    if case.input_header.get("oracle_id_outside_game") and "oracle_id_outside_game_v1" not in metadata["capabilities"]:
        return "adapter does not advertise oracle_id_outside_game_v1"
    return None


def _oracle_id_refusal(case: Case, diagnostic: str) -> CaseResult:
    failures = tuple(compare_case_result(case.expected_document, 3, diagnostic.encode(), str(case.input_path)))
    return CaseResult(case.case_id, case.input_path, 3, failures, 0, 0, WALL, b"", diagnostic)


class _BoundedCapture:
    def __init__(self, stream, limit: int, process: subprocess.Popen[bytes]) -> None:
        self.stream = stream
        self.limit = limit
        self.process = process
        self.data = bytearray()
        self.overflow = False
        self.thread = threading.Thread(target=self._drain, daemon=True)

    def start(self) -> None:
        self.thread.start()

    def _drain(self) -> None:
        while True:
            chunk = self.stream.read(4096)
            if not chunk:
                return
            remaining = self.limit - len(self.data)
            if remaining > 0:
                self.data.extend(chunk[:remaining])
            if len(chunk) > remaining:
                self.overflow = True
                if self.process.poll() is None:
                    self.process.kill()

    def finish(self) -> None:
        self.thread.join()
        self.stream.close()


def _single_case(
    case: Case,
    config: ExecutionConfig,
    output_limit: int,
    diagnostic_limit: int,
) -> CaseResult:
    started = time.monotonic()
    process: RusagePopen | None = None
    stdout: _BoundedCapture | None = None
    stderr_capture: _BoundedCapture | None = None
    output = b""
    try:
        process = RusagePopen(
            [*config.command, "run"],
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
        )
        assert process.stdin is not None
        assert process.stdout is not None
        assert process.stderr is not None
        stdout = _BoundedCapture(process.stdout, output_limit, process)
        stderr_capture = _BoundedCapture(process.stderr, diagnostic_limit, process)
        stdout.start()
        stderr_capture.start()
        process.stdin.write(case.source)
        process.stdin.close()
        try:
            result_code = process.wait(timeout=config.timeout_seconds)
        except subprocess.TimeoutExpired:
            process.kill()
            process.wait()
            raise
        stdout.finish()
        stderr_capture.finish()
        output = bytes(stdout.data)
        stderr = bytes(stderr_capture.data)
        if stdout.overflow:
            failures = (MatchFailure("adapter output exceeds the byte limit"),)
        elif result_code not in range(5):
            failures = (MatchFailure(f"adapter process exited {result_code}"),)
        else:
            failures = tuple(compare_case_result(case.expected_document, result_code, output, str(case.input_path)))
    except subprocess.TimeoutExpired as error:
        result_code = 4
        stderr = error.stderr or b""
        failures = (MatchFailure("adapter timed out"),)
    except OSError as error:
        result_code = 4
        stderr = str(error).encode("utf-8", errors="replace")
        failures = (MatchFailure(f"cannot start adapter: {error}"),)
    finally:
        if process is not None:
            if process.poll() is None:
                process.kill()
                process.wait()
            if process.stdin is not None and not process.stdin.closed:
                process.stdin.close()
            if stdout is not None:
                stdout.finish()
            if stderr_capture is not None:
                stderr_capture.finish()
    wall = time.monotonic() - started
    # The child has exited and been reaped, so its rusage is the whole cost.
    elapsed, clock = budget_timing(wall, None if process is None else process.cpu_seconds())
    return CaseResult(
        case.case_id,
        case.input_path,
        result_code,
        failures,
        elapsed,
        wall,
        clock,
        stderr,
        _failure_diagnostic(result_code, failures, output, diagnostic_limit),
    )


def run_single(corpus: Corpus, suite: Suite, config: ExecutionConfig) -> list[CaseResult]:
    output_limit = int(corpus.manifest["limits"]["observation_bytes"])
    diagnostic_limit = int(corpus.manifest["limits"]["diagnostic_bytes"])
    cases = [
        apply_execution_policy(corpus.cases[case_id], suite.execution, corpus.limits)
        for case_id in suite.case_ids
    ]
    results: list[CaseResult] = []
    if any(_requires_oracle_ids(case) for case in cases):
        metadata = adapter_capabilities(config.command, config.timeout_seconds)
        supported_cases = []
        for case in cases:
            diagnostic = _oracle_id_diagnostic(case, metadata)
            if diagnostic:
                results.append(_oracle_id_refusal(case, diagnostic))
            else:
                supported_cases.append(case)
        cases = supported_cases
    with ThreadPoolExecutor(max_workers=config.jobs, thread_name_prefix="compliance-single") as pool:
        futures = [
            pool.submit(_single_case, case, config, output_limit, diagnostic_limit)
            for case in cases
        ]
        for future in as_completed(futures):
            results.append(future.result())
    return sorted(results, key=lambda result: str(result.path))


class _StderrCapture:
    def __init__(self, stream, limit: int) -> None:
        self.stream = stream
        self.limit = limit
        self.data = bytearray()
        self.thread = threading.Thread(target=self._drain, daemon=True)

    def start(self) -> None:
        self.thread.start()

    def _drain(self) -> None:
        while True:
            chunk = self.stream.read(4096)
            if not chunk:
                return
            remaining = self.limit - len(self.data)
            if remaining > 0:
                self.data.extend(chunk[:remaining])

    def finish(self) -> None:
        self.thread.join()
        self.stream.close()


class _BatchProcess:
    def __init__(self, corpus: Corpus, config: ExecutionConfig) -> None:
        self.corpus = corpus
        self.config = config
        self.process: subprocess.Popen[bytes] | None = None
        self.stderr: _StderrCapture | None = None
        self.frames: Queue[ResultFrame | Exception] = Queue(maxsize=1)
        self.reader_stopped = threading.Event()
        self.reader: threading.Thread | None = None
        self.handshake_reader: threading.Thread | None = None
        self.metadata = {}

    def start(self) -> None:
        self.process = subprocess.Popen(
            [*self.config.command, "batch"],
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
        )
        assert self.process.stdin is not None
        assert self.process.stdout is not None
        assert self.process.stderr is not None
        self.stderr = _StderrCapture(
            self.process.stderr,
            int(self.corpus.manifest["limits"]["diagnostic_bytes"]),
        )
        self.stderr.start()
        protocol = int(self.corpus.manifest["adapter_protocol"])
        self.process.stdin.write(f"MTCB {protocol}\n".encode("ascii"))
        self.process.stdin.flush()
        ready_queue: Queue[object] = Queue(maxsize=1)

        def read_handshake() -> None:
            try:
                ready_queue.put(
                    read_ready(
                        self.process.stdout,  # type: ignore[union-attr]
                        int(self.corpus.manifest["limits"]["header_bytes"]),
                        int(self.corpus.manifest["limits"]["metadata_bytes"]),
                    )
                )
            except Exception as error:  # The controller reports typed adapter failure.
                ready_queue.put(error)

        self.handshake_reader = threading.Thread(target=read_handshake, daemon=True)
        self.handshake_reader.start()
        try:
            ready = ready_queue.get(timeout=self.config.timeout_seconds)
        except Empty as error:
            self.abort()
            raise AdapterFailure("adapter timed out during batch handshake") from error
        if isinstance(ready, Exception):
            self.abort()
            raise AdapterFailure(f"invalid batch handshake: {ready}") from ready
        if ready.version != int(self.corpus.manifest["adapter_protocol"]):
            self.abort()
            raise AdapterFailure("adapter returned an incompatible batch version")
        if ready.metadata.get("rules_release") != self.corpus.manifest["rules_release"]:
            self.abort()
            raise AdapterFailure("adapter returned an incompatible rules release")
        if ready.metadata.get("oracle_release") != self.corpus.manifest["oracle_release"]:
            self.abort()
            raise AdapterFailure("adapter returned an incompatible Oracle release")
        if ("--paired-boundaries" in self.config.command
                and "paired_boundaries_v1" not in ready.metadata.get("capabilities", [])):
            self.abort()
            raise AdapterFailure("adapter did not negotiate paired boundary selectors")
        self.metadata = ready.metadata
        self.reader = threading.Thread(target=self._read_frames, daemon=True)
        self.reader.start()

    def _read_frames(self) -> None:
        assert self.process is not None
        assert self.process.stdout is not None
        try:
            while not self.reader_stopped.is_set():
                frame = read_result(
                    self.process.stdout,
                    int(self.corpus.manifest["limits"]["header_bytes"]),
                    int(self.corpus.manifest["limits"]["observation_bytes"]),
                )
                self._queue_frame(frame)
        except Exception as error:  # The controller maps stream failure to a case.
            self._queue_frame(error)

    def _queue_frame(self, frame: ResultFrame | Exception) -> None:
        # A result can reach the mailbox after the controller has timed out.
        # If EOF follows, the reader must not keep waiting for that result to be
        # consumed while the controller is joining it during shutdown.
        while not self.reader_stopped.is_set():
            try:
                self.frames.put(frame, timeout=0.05)
                return
            except Full:
                continue

    def execute(self, request_id: int, case: Case, *, boundary: str | None = None) -> CaseResult:
        if self.process is None or self.process.stdin is None or self.process.stdout is None:
            raise AdapterFailure("batch process is not running")
        if diagnostic := _oracle_id_diagnostic(case, self.metadata):
            return _oracle_id_refusal(case, diagnostic)
        started = time.monotonic()
        # The worker serves one request at a time, so its CPU across this
        # request is the case's cost.
        cpu = ProcessCpuTimer(self.process.pid)
        source = case.source if boundary is None else boundary.encode("ascii") + b"\n" + case.source
        write_case(self.process.stdin, request_id, source)
        try:
            frame = self.frames.get(timeout=self.config.timeout_seconds)
        except Empty as error:
            self.abort()
            raise AdapterTimeout("adapter timed out during batch execution") from error
        if isinstance(frame, Exception):
            raise AdapterFailure(f"cannot read batch result: {frame}") from frame
        if frame.request_id != request_id:
            raise ProtocolError("adapter returned the wrong request ID")
        wall = time.monotonic() - started
        elapsed, clock = budget_timing(wall, cpu.elapsed())
        failures = tuple(
            compare_case_result(case.expected_document, frame.result_code, frame.payload, str(case.input_path))
        )
        return CaseResult(
            case.case_id,
            case.input_path,
            frame.result_code,
            failures,
            elapsed,
            wall,
            clock,
            b"" if self.stderr is None else bytes(self.stderr.data),
            _failure_diagnostic(
                frame.result_code,
                failures,
                frame.payload,
                int(self.corpus.manifest["limits"]["diagnostic_bytes"]),
            ),
        )

    def close(self) -> None:
        if self.process is None:
            return
        if self.process.stdin is not None:
            self.process.stdin.close()
        try:
            self.process.wait(timeout=2)
        except subprocess.TimeoutExpired:
            self.process.kill()
            self.process.wait()
        self._finish_streams()

    def abort(self) -> None:
        if self.process is None:
            return
        if self.process.poll() is None:
            self.process.kill()
            self.process.wait()
        self._finish_streams()

    def _finish_streams(self) -> None:
        self.reader_stopped.set()
        if self.process is not None and self.process.stdin is not None:
            if not self.process.stdin.closed:
                self.process.stdin.close()
        if self.handshake_reader is not None:
            self.handshake_reader.join()
            self.handshake_reader = None
        if self.reader is not None:
            self.reader.join()
            self.reader = None
        if self.process is not None and self.process.stdout is not None:
            if not self.process.stdout.closed:
                self.process.stdout.close()
        if self.stderr is not None:
            self.stderr.finish()
            self.stderr = None


def _batch_worker(
    corpus: Corpus,
    config: ExecutionConfig,
    work: Queue[tuple[int, Case]],
) -> list[CaseResult]:
    results: list[CaseResult] = []
    worker: _BatchProcess | None = None
    completed = 0
    while True:
        try:
            request_id, case = work.get_nowait()
        except Empty:
            break
        started = time.monotonic()
        try:
            for attempt in (1, 2):
                try:
                    if worker is None or completed >= config.recycle_cases:
                        if worker is not None:
                            worker.close()
                        worker = _BatchProcess(corpus, config)
                        worker.start()
                        completed = 0
                    results.append(worker.execute(request_id, case))
                    completed += 1
                    break
                except AdapterTimeout:
                    # One timed-out case runs once more on a fresh worker: an overloaded host (load 89 on
                    # 2026-10-17) timed out deterministic cases that pass alone, and failed three conversions.
                    # A case that hangs times out twice and fails as before.
                    if attempt == 2:
                        raise
                    if worker is not None:
                        worker.abort()
                    worker = None
                    started = time.monotonic()
        except (AdapterFailure, OSError, ProtocolError, BrokenPipeError) as error:
            stderr = b"" if worker is None or worker.stderr is None else bytes(worker.stderr.data)
            if worker is not None:
                worker.abort()
            worker = None
            wall = time.monotonic() - started
            results.append(
                CaseResult(
                    case.case_id,
                    case.input_path,
                    4,
                    (MatchFailure(f"batch worker failure: {error}"),),
                    wall,
                    wall,
                    WALL,
                    stderr,
                )
            )
        finally:
            work.task_done()
    if worker is not None:
        worker.close()
    return results


def run_batch(corpus: Corpus, suite: Suite, config: ExecutionConfig) -> list[CaseResult]:
    work: Queue[tuple[int, Case]] = Queue()
    for request_id, case_id in enumerate(suite.case_ids, start=1):
        work.put(
            (
                request_id,
                apply_execution_policy(corpus.cases[case_id], suite.execution, corpus.limits),
            )
        )
    results: list[CaseResult] = []
    with ThreadPoolExecutor(max_workers=config.jobs, thread_name_prefix="compliance-batch") as pool:
        futures = [pool.submit(_batch_worker, corpus, config, work) for _ in range(config.jobs)]
        for future in as_completed(futures):
            results.extend(future.result())
    return sorted(results, key=lambda result: str(result.path))


def run_suite(corpus: Corpus, suite: Suite, config: ExecutionConfig) -> list[CaseResult]:
    if config.jobs < 1:
        raise ValueError("jobs must be at least one")
    transport = config.transport
    if transport == "auto":
        capabilities = adapter_capabilities(config.command, config.timeout_seconds)
        transport = "batch" if capabilities.get("batch") is True else "single"
    if transport == "single":
        return run_single(corpus, suite, config)
    if transport == "batch":
        return run_batch(corpus, suite, config)
    raise ValueError(f"unknown transport {transport!r}")
