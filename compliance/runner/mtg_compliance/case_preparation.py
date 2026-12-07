"""Run-local validated inputs without transferring or retaining full syntax trees."""
from concurrent.futures import ProcessPoolExecutor
from dataclasses import dataclass, replace
import multiprocessing
from pathlib import Path

from .messages import ComplianceExpectation
from .syntax import Limits


@dataclass(frozen=True)
class PreparationFailure:
    message: str


@dataclass(frozen=True)
class PolicyFailure:
    error: Exception


@dataclass(frozen=True)
class PreparedCaseRecord:
    root: Path
    limits: Limits
    case_id: str
    input_path: Path
    expected_path: Path
    source: bytes
    expected_source: bytes
    expected_document: ComplianceExpectation
    input_header: dict
    tags: tuple[str, ...]
    covers: tuple[str, ...]
    original_source: bytes
    policy_sources: tuple[bytes | PolicyFailure, ...]
    applied_policy: int = 0
    # A compliance = 4 template's own text and check; `source` holds its version 3 expansion (see corpus.Case).
    template: tuple[str, str] | None = None


def _read_case(arguments):
    # Import inside the worker to keep the record type independent of the loader.
    from .corpus import (CorpusError, ExecutionPolicy, _expected_path, _parse_case,
                         _read_bounded, apply_execution_policy)
    root, path, limits = arguments
    try:
        expected = _expected_path(path)
        source = _read_bounded(path, limits.input_bytes)
        expected_source = _read_bounded(expected, limits.input_bytes)
        # Each worker consumes a case once. Do not retain its syntax tree in the
        # mutation-test parse cache after emitting the checked compact record.
        case = _parse_case.__wrapped__(root, path, expected, source, expected_source, limits)
    except CorpusError as error:
        return PreparationFailure(str(error))
    # A template's case carries its expansion, which is what policies rewrite and adapters receive.
    source, expected_source = case.source, case.expected_source
    policies = [source]
    for mask in (1, 2, 3):
        policy = ExecutionPolicy(checkpoint="final" if mask & 1 else "none",
                                 replay="final" if mask & 2 else "none")
        try:
            policies.append(apply_execution_policy(case, policy, limits).source)
        except (CorpusError, UnicodeError) as error:
            # Policy bounds apply when a suite requests that policy, not while
            # validating a corpus or generating coverage with no policy applied.
            # Keep the exception type and arguments without retaining worker
            # tracebacks (and their syntax trees) until garbage collection.
            policies.append(PolicyFailure(type(error)(*error.args)))
    return PreparedCaseRecord(root, limits, case.case_id, path, expected, source,
                              expected_source, case.expected_document, case.input_header,
                              case.tags, case.covers, source, tuple(policies), template=case.template)


def prepare_cases(root: Path, paths: list[Path], limits: Limits, workers: int):
    """Keep path order and ordinary parse failures; own and join every child."""
    with ProcessPoolExecutor(max_workers=workers,
                             mp_context=multiprocessing.get_context("spawn")) as pool:
        # Failure records are consumed in path order by the loader, including
        # duplicate IDs preceding a later file or syntax failure.
        return list(pool.map(_read_case, ((root, path, limits) for path in paths), chunksize=32))


def apply_prepared_policy(case: PreparedCaseRecord, policy, limits: Limits):
    from .corpus import ExecutionPolicy, _parse_case, apply_execution_policy
    if case.limits != limits or case.source != case.original_source:
        # Reconstruct the checked rewrite from the original authored input.
        # Parsing rewritten input as authored would incorrectly require a
        # persistence-family tag for the runner's added checkpoint. Reapplying
        # the policy also preserves original spans for limit diagnostics.
        parsed = _parse_case(case.root, case.input_path, case.expected_path,
                             case.original_source, case.expected_source, case.limits)
        if case.applied_policy:
            previous = ExecutionPolicy(checkpoint="final" if case.applied_policy & 1 else "none",
                                       replay="final" if case.applied_policy & 2 else "none")
            parsed = apply_execution_policy(parsed, previous, case.limits)
        return apply_execution_policy(parsed, policy, limits)
    mask = (1 if policy.checkpoint == "final" else 0) | (2 if policy.replay == "final" else 0)
    source = case.policy_sources[mask]
    if isinstance(source, PolicyFailure):
        raise source.error
    return replace(case, source=source, applied_policy=mask)
