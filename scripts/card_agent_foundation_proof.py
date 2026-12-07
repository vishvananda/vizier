"""Execute foundation requirements for one admission operation on committed source.

Proof runs stay in memory. There is no loader for saved passing reports. The
ordinary compliance runner owns parsing, expectations, checkpoint and replay.
Per-card evidence and publication remain separate requirements.

A composed class card also needs pair runs (`card_class_mutation.pair_cases`):
cases synthesized from committed foundation templates, never committed
themselves. They are written into the same prepared corpus and run in the same
runner invocation as the committed foundations; a passing run must pass and a
composed mutant must fail in play.
"""

from dataclasses import dataclass, field
import hashlib
import json
import re
from pathlib import Path
import subprocess
import sys
import tempfile

import release_binding as binding
import card_agent_private_proof as private_proof

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "compliance/runner"))
from mtg_compliance.corpus import Corpus, CorpusError
from mtg_compliance.oracle_materialize import OracleMaterializationError, OracleNameIndex, _require_oracle_ids

ADAPTER = "vizier-compliance-adapter"


def _adapter_hash(path: Path) -> str:
    regular = binding.regular(path.parent, path.name)
    with regular.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def _build_adapter(root: Path) -> Path:
    result = subprocess.run(
        ["cargo", "build", "--locked", "--profile", "fast", "-p", "vizier-compliance",
         "--bin", ADAPTER, "--message-format=json"],
        cwd=root, check=True, stdout=subprocess.PIPE, text=True,
    )
    messages = [json.loads(line) for line in result.stdout.splitlines() if line.strip()]
    artifacts = [message["executable"] for message in messages
                 if message.get("reason") == "compiler-artifact"
                 and message.get("target", {}).get("name") == ADAPTER
                 and "bin" in message.get("target", {}).get("kind", []) and message.get("executable")]
    if (len(artifacts) != 1 or not messages or messages[-1].get("reason") != "build-finished"
            or messages[-1].get("success") is not True):
        raise ValueError("foundation build did not identify one successful adapter executable")
    path = Path(artifacts[0])
    if not path.is_absolute():
        path = root / path
    return path


def _prepare_corpus(root: Path, output: Path) -> Path:
    subprocess.run(
        [sys.executable, str(root / "scripts/prepare-compliance-corpus.py"),
         "--source-root", str(root), "--output-root", str(output)],
        cwd=root, check=True, stdout=sys.stderr,
    )
    return (output / "compliance").resolve()


def _execute_cases(root: Path, adapter: Path, selected: frozenset[str], corpus: Path,
                   results: dict | None = None, *, suite: str = "foundation", oracle_ids: bool = False) -> frozenset[str]:
    """The passing IDs among `selected`; `results`, when given, receives every case's report row."""
    # Start the runner from the admitted checkout, not from a Python module that
    # another worktree may already have imported. This file belongs to this one
    # child execution; callers cannot supply a path to a saved report.
    with tempfile.TemporaryDirectory(prefix="vizier-foundation-proof-") as directory:
        report = Path(directory) / "result.json"
        command = [sys.executable, str(root / "compliance/run.py"), "--root", str(corpus), "test", suite,
                   "--adapter", str(adapter), "--jobs", "2", "--json-report", str(report)]
        if oracle_ids:
            command.append("--oracle-ids")
        for case in sorted(selected):
            command.extend(("--case", case))
        result = subprocess.run(command, cwd=root, check=False, stdout=sys.stderr)
        if result.returncode not in (0, 1):
            raise ValueError(f"foundation runner failed with status {result.returncode}")
        rows = json.loads(report.read_text(encoding="utf-8")).get("cases")
        if (not isinstance(rows, list) or len(rows) != len(selected)
                or any(not isinstance(row, dict) for row in rows)
                or {row.get("id") for row in rows} != selected
                or any(type(row.get("passed")) is not bool or type(row.get("result_code")) is not int
                       or not isinstance(row.get("failures"), list)
                       or row["passed"] != (not row["failures"]) for row in rows)):
            raise ValueError("foundation runner returned incomplete or invalid case results")
        if result.returncode != int(any(not row["passed"] for row in rows)):
            raise ValueError("foundation runner status disagrees with case results")
        if results is not None:
            results.update((row["id"], row) for row in rows)
        return frozenset(row["id"] for row in rows if row["passed"] and row["result_code"] in (0, 1))


def _available(root: Path, corpus: Corpus, corpus_root: Path) -> frozenset[str]:
    tracked = set(subprocess.check_output(
        ["git", "ls-tree", "-r", "--name-only", "-z", "HEAD", "--", "compliance/cases/foundation"],
        cwd=root, text=True,
    ).split("\0"))
    available = set()
    for identity in corpus.suite("foundation").case_ids:
        case = corpus.cases[identity]
        paths = (case.input_path, case.expected_path)
        if not all(path.is_relative_to(corpus_root / "cases/foundation") for path in paths):
            continue
        names = ["compliance/" + path.relative_to(corpus_root).as_posix() for path in paths]
        if not set(names) <= tracked:
            continue
        if any(path.read_bytes() != binding.regular(root, name).read_bytes() for path, name in zip(paths, names)):
            raise ValueError("prepared foundation case differs from committed source: " + identity)
        available.add(identity)
    return frozenset(available)


def _available_set(root: Path, corpus: Corpus, corpus_root: Path, requested: frozenset[str]) -> dict[str, frozenset[str]]:
    """Find committed, authored, Oracle-identifiable set proofs in their own suite.

    A prepared generated instance, invented fixture, or public alias cannot
    acquire proof status merely by appearing in a set suite.
    """
    candidates: dict[str, list[tuple[str, object]]] = {}
    for identity in requested:
        parts = identity.split(".", 2)
        if len(parts) != 3 or parts[0] != "set" or re.fullmatch(r"[A-Z0-9]{3}", parts[1]) is None:
            continue
        code = parts[1]
        try:
            suite = corpus.suite(code)
        except CorpusError:
            continue
        if suite.kind != "set" or identity not in suite.case_ids:
            continue
        case = corpus.cases[identity]
        if ({"class:generated", "class:instance"} & set(case.tags)
                or f"set:{code}" not in case.tags):
            continue
        parent = corpus_root / "cases/sets" / code
        if (case.input_path.parent != parent or case.input_path.suffix != ".mtg"
                or case.input_path.stem != parts[2]
                or case.expected_path != case.input_path.with_suffix(".check")):
            continue
        candidates.setdefault(code, []).append((identity, case))
    if not candidates:
        return {}
    tracked = set(subprocess.check_output(
        ["git", "ls-tree", "-r", "--name-only", "-z", "HEAD", "--", "compliance/cases/sets"],
        cwd=root, text=True,
    ).split("\0"))
    index = OracleNameIndex.from_catalog(corpus_root)
    available: dict[str, frozenset[str]] = {}
    for code, cases in candidates.items():
        accepted = set()
        for identity, case in cases:
            paths = (case.input_path, case.expected_path)
            names = ["compliance/" + path.relative_to(corpus_root).as_posix() for path in paths]
            if not set(names) <= tracked:
                continue
            if any(path.read_bytes() != binding.regular(root, name).read_bytes() for path, name in zip(paths, names)):
                raise ValueError("prepared set case differs from committed source: " + identity)
            try:
                _require_oracle_ids(case, index, corpus.limits)
            except OracleMaterializationError:
                continue
            accepted.add(identity)
        if accepted:
            available[code] = frozenset(accepted)
    return available


@dataclass(frozen=True)
class ProofRun:
    """An owned run; admission rechecks its source and executable before use."""

    _root: Path
    _source: dict
    _adapter: Path | None
    _adapter_hash: str | None
    passed: frozenset[str]
    failed: frozenset[str]
    missing: frozenset[str]
    # Each pair run that did not hold, with why.
    problems: dict[str, str] = field(default_factory=dict)
    _private_binary: Path | None = None
    _private_binary_hash: str | None = None

    def admit(self, requirements: dict[str, tuple[str, ...]]) -> dict[str, bool]:
        """Decide a whole batch once; empty, missing, failed or stale proof denies."""
        try:
            current = binding.source(self._root) == self._source
            if self._adapter is not None:
                current = current and _adapter_hash(self._adapter) == self._adapter_hash
            if self._private_binary is not None:
                current = current and _adapter_hash(self._private_binary) == self._private_binary_hash
        except (OSError, ValueError):
            current = False
        return {key: current and bool(cases) and set(cases) <= self.passed
                for key, cases in requirements.items()}


def execute(root: Path, case_ids, pairs: dict | None = None) -> ProofRun:
    """Build and run requested foundation cases against a clean committed base.

    Unknown IDs cannot pass through an empty selection. Valid requested cases
    still run when another requirement is missing. A source or adapter change
    during execution refuses the entire run, rather than retaining partial proof.
    `pairs` maps synthesized pair run IDs to their `card_class_mutation.PairCase`;
    a run that holds counts as passed.
    """
    from card_class_mutation import pair_verdict

    root = root.resolve()
    requested = frozenset(case_ids)
    pairs = pairs or {}
    if any(not isinstance(case, str) or not case for case in requested):
        raise ValueError("foundation requirements must be nonempty case IDs")
    if requested & set(pairs):
        raise ValueError("a pair run cannot also be a committed foundation requirement")
    source = binding.source(root)
    with tempfile.TemporaryDirectory(prefix="vizier-foundation-corpus-") as directory:
        corpus_root = _prepare_corpus(root, Path(directory))
        for case in pairs.values():
            (corpus_root / case.directory).mkdir(parents=True, exist_ok=True)
            (corpus_root / case.directory / f"{case.stem}.mtg").write_text(case.mtg, encoding="utf-8")
            (corpus_root / case.directory / f"{case.stem}.check").write_text(case.check, encoding="utf-8")
        corpus = Corpus.load(corpus_root)
        available = _available(root, corpus, corpus_root)
        selected = requested & available
        set_cases = _available_set(root, corpus, corpus_root, requested - available)
        set_selected = frozenset(case for cases in set_cases.values() for case in cases)
        private_cases = private_proof.reviewed(root, requested - available - set_selected)
        missing = requested - available - set_selected - private_cases.keys()
        adapter, adapter_hash = None, None
        test_binary, test_binary_hash = None, None
        passed, failed, problems = set(), set(), {}
        if selected or set_selected or pairs:
            adapter = _build_adapter(root)
            adapter_hash = _adapter_hash(adapter)
            rows = {}
            options = {"results": rows} if pairs else {}
            if selected or pairs:
                passed = set(_execute_cases(root, adapter, selected | frozenset(pairs), corpus_root, **options))
            for code, identities in sorted(set_cases.items()):
                passed.update(_execute_cases(root, adapter, identities, corpus_root, suite=code, oracle_ids=True))
            problems = {case: problem for case, run in pairs.items()
                        if (problem := pair_verdict(run, rows[case])) is not None}
            passed = (passed - set(pairs)) | (set(pairs) - set(problems))
            failed = (selected | set_selected | set(pairs)) - passed
            if _adapter_hash(adapter) != adapter_hash:
                raise ValueError("foundation adapter changed during execution")
        if private_cases:
            test_binary = private_proof.build_test_binary(root)
            test_binary_hash = _adapter_hash(test_binary)
            outcomes = {selector: private_proof.run_selector(root, test_binary, selector)
                        for selector in sorted(set(private_cases.values()))}
            for identity, selector in private_cases.items():
                (passed if outcomes[selector] else failed).add(identity)
            if _adapter_hash(test_binary) != test_binary_hash:
                raise ValueError("private proof binary changed during execution")
    try:
        unchanged = binding.source(root) == source
    except (OSError, ValueError) as error:
        raise ValueError("foundation source changed during execution") from error
    if not unchanged:
        raise ValueError("foundation source changed during execution")
    return ProofRun(root, source, adapter, adapter_hash, frozenset(passed), frozenset(failed), missing, problems,
                    test_binary, test_binary_hash)


def admit(root: Path, requirements: dict[str, tuple[str, ...]], pairs: dict | None = None) -> dict[str, bool]:
    """Execute and decide requirements without accepting an external pass record."""
    if not requirements:
        return {}
    pairs = pairs or {}
    run = execute(root, (case for cases in requirements.values() for case in cases if case not in pairs), pairs)
    return run.admit(requirements)
