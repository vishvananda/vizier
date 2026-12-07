"""Paired independent fixtures sharing only a worker's immutable content cache."""
from concurrent.futures import ThreadPoolExecutor, as_completed
from dataclasses import replace
from queue import Empty, Queue
import time

from .corpus import apply_execution_policy
from .cpu_time import WALL
from .executor import (AdapterFailure, CaseResult, _BatchProcess, adapter_capabilities,
                       run_suite)
from .expectation import MatchFailure
from .protocol import ProtocolError


def _worker(corpus, config, work):
    results = ([], [])
    worker = None
    completed = 0
    try:
        while True:
            try:
                request_id, case = work.get_nowait()
            except Empty:
                break
            # Recycle only between pairs. The fixtures themselves are fresh.
            if worker is not None and completed >= config.recycle_cases:
                worker.close()
                worker = None
            for index, boundary in enumerate(("native", "player-view")):
                started = time.monotonic()
                try:
                    if worker is None:
                        worker = _BatchProcess(corpus, config)
                        worker.start()
                        completed = 0
                    result = worker.execute(2 * request_id + index, case, boundary=boundary)
                    completed += 1
                except (AdapterFailure, OSError, ProtocolError, BrokenPipeError) as error:
                    stderr = b"" if worker is None or worker.stderr is None else bytes(worker.stderr.data)
                    if worker is not None:
                        worker.abort()
                    worker = None
                    wall = time.monotonic() - started
                    result = CaseResult(case.case_id, case.input_path, 4,
                                        (MatchFailure(f"batch worker failure: {error}"),),
                                        wall, wall, WALL, stderr)
                results[index].append(result)
            work.task_done()
    finally:
        if worker is not None:
            worker.close()
    return results


def run_paired_suite(corpus, suite, config):
    if config.jobs < 1:
        raise ValueError("jobs must be at least one")
    capabilities = adapter_capabilities(config.command, config.timeout_seconds)
    if (config.transport == "single" or capabilities.get("batch") is not True
            or "paired_boundaries_v1" not in capabilities.get("capabilities", [])):
        return (run_suite(corpus, suite, config), run_suite(
            corpus, suite, replace(config, command=(*config.command, "--player-view"))))
    config = replace(config, command=(*config.command, "--paired-boundaries"))
    work = Queue()
    for request_id, case_id in enumerate(suite.case_ids):
        work.put((request_id, apply_execution_policy(corpus.cases[case_id], suite.execution, corpus.limits)))
    results = ([], [])
    with ThreadPoolExecutor(max_workers=config.jobs, thread_name_prefix="compliance-paired") as pool:
        futures = [pool.submit(_worker, corpus, config, work) for _ in range(config.jobs)]
        for future in as_completed(futures):
            native, recipient = future.result()
            results[0].extend(native)
            results[1].extend(recipient)
    return tuple(sorted(boundary, key=lambda result: str(result.path)) for boundary in results)
