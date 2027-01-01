"""Corpus manifest loading and consistency validation."""

from __future__ import annotations

from dataclasses import dataclass, field, replace
from functools import lru_cache, partial
import hashlib
from pathlib import Path
import pickle
import re
import tomllib

from .case_preparation import PreparedCaseRecord, PreparationFailure, apply_prepared_policy
from .document_preparation import PreparedDocument
from .check_format import deserialize_check
from .messages import ComplianceExpectation
from .syntax import (
    Document,
    Limits,
    Span,
    Statement,
    SyntaxFailure,
    Token,
    parse_document,
    print_document,
    validate_document_limits,
    validate_source,
)
from . import template


_DISPOSITIONS = {"tested", "cross_reference", "non_executable", "out_of_scope", "pending"}
_SET_DISPOSITIONS = {"suite", "equivalent_to", "pending"}
_IMPORT_STATUSES = {"compiled", "unsupported", "pending"}
_VERIFICATION_STATUSES = {"verified", "partial", "pending"}
_SET_CODE = re.compile(r"[A-Z0-9]{3,5}")


INSTANCE_TAG = "class:instance"


class CorpusError(ValueError):
    pass


@dataclass(frozen=True)
class Case:
    case_id: str
    input_path: Path
    expected_path: Path
    source: bytes
    expected_source: bytes
    input_document: Document
    expected_document: ComplianceExpectation
    tags: tuple[str, ...]
    covers: tuple[str, ...]
    # A compliance = 4 template's own text and check, from which instances expand (template.py); `source` and
    # `expected_source` hold its standalone version 3 expansion, which is what an adapter receives.
    template: tuple[str, str] | None = None

    @property
    def input_header(self) -> dict:
        return self.input_document.header


CaseRecord = Case | PreparedCaseRecord


@dataclass(frozen=True)
class PreparedCases:
    """Run-local generation inputs; consumers still verify paths, bytes and limits."""
    root: Path
    limits: Limits
    by_path: dict[Path, CaseRecord]
    documents: dict[Path, PreparedDocument] = field(default_factory=dict)


@dataclass(frozen=True)
class ExecutionPolicy:
    checkpoint: str = "none"
    replay: str = "none"


@dataclass(frozen=True)
class Suite:
    name: str
    kind: str
    path: Path
    case_ids: tuple[str, ...]
    execution: ExecutionPolicy = ExecutionPolicy()


@dataclass(frozen=True)
class Corpus:
    root: Path
    manifest: dict
    limits: Limits
    cases: dict[str, CaseRecord]
    suites: dict[str, Suite]

    @classmethod
    def load(
        cls,
        root: Path | str,
        *,
        pending_set_cases: frozenset[str] = frozenset(),
        prepared_cases: PreparedCases | None = None,
    ) -> Corpus:
        resolved = Path(root).resolve()
        documents = (prepared_cases.documents if prepared_cases is not None
                     and prepared_cases.root == resolved else {})
        load_toml = partial(_load_toml, prepared=documents)
        manifest = load_toml(_inside(resolved, "corpus.conf"))
        limits = _limits(manifest)
        cases = _load_cases(resolved, limits, prepared_cases)
        _validate_case_releases(manifest, cases)
        suites = _load_suites(resolved, manifest, cases, load_toml=load_toml)
        _validate_coverage(resolved, manifest, cases, suites, pending_set_cases, load_toml=load_toml)
        selected = {case_id for suite in suites.values() for case_id in suite.case_ids}
        unselected = sorted(set(cases) - selected)
        if unselected:
            raise CorpusError(f"cases are not selected by a suite: {', '.join(unselected)}")
        return cls(resolved, manifest, limits, cases, suites)

    def suite(self, name: str) -> Suite:
        if name == "all":
            execution = self.suites["comprehensive"].execution
            return Suite(
                "all",
                "deduplicated",
                self.root / "corpus.conf",
                tuple(
                    sorted(
                        self.cases,
                        key=lambda case_id: str(self.cases[case_id].input_path),
                    )
                ),
                execution,
            )
        normalized = name[4:] if name.startswith("set:") else name
        try:
            return self.suites[normalized]
        except KeyError as error:
            raise CorpusError(f"unknown suite {name!r}") from error


def _inside(root: Path, relative: str) -> Path:
    path = (root / relative).resolve()
    if path != root and root not in path.parents:
        raise CorpusError(f"path escapes corpus root: {relative}")
    return path


def _load_toml(path: Path, prepared: dict[Path, PreparedDocument] | None = None) -> dict:
    try:
        source = path.read_text(encoding="utf-8")
    except OSError as error:
        raise CorpusError(f"cannot read {path}: {error}") from error
    checked = prepared.get(path) if prepared is not None else None
    if checked is not None and checked.source == source:
        if checked.error is not None:
            raise CorpusError(f"invalid TOML in {path}: {checked.error}")
        assert checked.payload is not None
        return pickle.loads(checked.payload)
    try:
        return pickle.loads(_parse_toml(source))
    except tomllib.TOMLDecodeError as error:
        raise CorpusError(f"invalid TOML in {path}: {error}") from error


# Runner self-tests reload the whole corpus once per negative mutation. Keep
# the current 637 generated indexes plus mutation fixtures resident. Key by
# exact text so edits reparse, and return an unpickled private copy so callers
# cannot alter values returned by a later load. The cache remains bounded.
@lru_cache(maxsize=1_024)
def _parse_toml(source: str) -> bytes:
    return pickle.dumps(tomllib.loads(source), protocol=pickle.HIGHEST_PROTOCOL)


def _limits(manifest: dict) -> Limits:
    values = manifest.get("limits", {})
    try:
        return Limits(
            input_bytes=int(values["input_bytes"]),
            statements=int(values["statements"]),
            nested_blocks=int(values["nested_blocks"]),
            list_items=int(values["list_items"]),
        )
    except (KeyError, TypeError, ValueError) as error:
        raise CorpusError("corpus.conf has invalid syntax limits") from error


def _read_bounded(path: Path, limit: int) -> bytes:
    try:
        size = path.stat().st_size
        if size > limit:
            raise CorpusError(f"{path} exceeds its byte limit")
        return path.read_bytes()
    except OSError as error:
        raise CorpusError(f"cannot read {path}: {error}") from error


def _decode(source: bytes, path: Path) -> str:
    try:
        return source.decode("utf-8")
    except UnicodeDecodeError as error:
        raise CorpusError(f"{path} is not UTF-8") from error


def _load_cases(
    root: Path, limits: Limits, prepared: PreparedCases | None = None, *, compact_workers: int = 0,
    instances: dict[str, list] | None = None,
) -> dict[str, CaseRecord]:
    """Every case file under `root/cases`, then the template instances: `instances` ({set code: manifest
    entries}) when the caller derived them, else the manifests under `root/instances/sets`."""
    retained = (prepared.by_path if prepared is not None
                and prepared.root == root and prepared.limits == limits else {})
    legacy = sorted((root / "cases").rglob("*.out"))
    if legacy:
        raise CorpusError(f"legacy .out fixture is not supported: {legacy[0]}")
    paths = sorted((root / "cases").rglob("*.mtg"))
    if compact_workers > 1 and len(paths) >= 256 and not retained:
        from .case_preparation import prepare_cases
        loaded = prepare_cases(root, paths, limits, compact_workers)
    else:
        loaded = (_load_case(root, path, limits, retained) for path in paths)
    cases: dict[str, CaseRecord] = {}
    for case in loaded:
        if isinstance(case, PreparationFailure):
            raise CorpusError(case.message)
        case_id = case.case_id
        if case_id in cases:
            raise CorpusError(f"duplicate case id {case_id!r}")
        cases[case_id] = case
    _validate_persistence_families(cases)
    expected_files = list((root / "cases").rglob("*.check"))
    paired_inputs = {path.with_suffix(".mtg") for path in expected_files}
    missing_inputs = sorted(path for path in paired_inputs if not path.is_file())
    if missing_inputs:
        raise CorpusError(f"expected fixture has no input: {missing_inputs[0]}")
    if not cases:
        raise CorpusError("corpus has no cases")
    _load_instances(root, limits, cases, instances)
    return cases


def _load_case(root: Path, input_path: Path, limits: Limits, retained: dict) -> CaseRecord:
    expected_path = _expected_path(input_path)
    source = _read_bounded(input_path, limits.input_bytes)
    expected_source = _read_bounded(expected_path, limits.input_bytes)
    case = retained.get(input_path)
    if (case is None or case.input_path != input_path or case.expected_path != expected_path
            or case.source != source or case.expected_source != expected_source):
        return _parse_case(root, input_path, expected_path, source, expected_source, limits)
    return case


def _load_instances(root: Path, limits: Limits, cases: dict[str, Case],
                    manifests: dict[str, list] | None = None) -> None:
    """Add each set's template instances (`instances/sets/<SET>.toml`) as cases expanded from their templates.

    An instance is `id`, `card`, `template` and optional `bindings`, each an integer or a value's spelling as
    `template.py` reads it (`"white"`, `'["Legendary"]'`, `"{ red: 1 }"`, `"none"`); its case sits at the path a set case
    of that id would, so set-case rules, suite selection and ordering apply to it as to a file. The manifests are
    derived from the cards' support records at preparation (scripts/card_template_instances.py); `manifests`
    supplies them before they are written."""
    directory = root / "instances" / "sets"
    if manifests is None:
        paths = sorted(directory.glob("*.toml")) if directory.is_dir() else []
        manifests = {path.stem: _load_toml(path).get("instance", []) for path in paths}
    for set_code, entries in sorted(manifests.items()):
        manifest_path = directory / f"{set_code}.toml"
        if not isinstance(entries, list):
            raise CorpusError(f"{manifest_path}: instance must be an array of tables")
        for entry in entries:
            case_id, card, template_id = entry.get("id"), entry.get("card"), entry.get("template")
            bindings = entry.get("bindings", {})
            if (not all(isinstance(value, str) and value for value in (case_id, card, template_id))
                    or set(entry) - {"id", "card", "template", "bindings"}
                    or not isinstance(bindings, dict)
                    or not all((isinstance(value, int) and not isinstance(value, bool))
                               or (isinstance(value, str) and value) for value in bindings.values())):
                raise CorpusError(f"{manifest_path}: malformed instance {entry!r}")
            prefix = f"set.{set_code}."
            if not case_id.startswith(prefix):
                raise CorpusError(f"{manifest_path}: instance id {case_id!r} must start with {prefix!r}")
            owner = cases.get(template_id)
            if owner is None or owner.template is None:
                raise CorpusError(f"{manifest_path}: {case_id!r} names no compliance = 4 template {template_id!r}")
            if case_id in cases:
                raise CorpusError(f"duplicate case id {case_id!r}")
            instance = template.Instance(case_id, card, (f"set:{set_code}", INSTANCE_TAG), dict(bindings))
            raw_input, raw_check = owner.template
            try:
                source = template.expand_input(raw_input, instance).encode("utf-8")
                expected = template.expand_check(raw_check, raw_input, instance).encode("utf-8")
            except template.TemplateError as error:
                raise CorpusError(f"{manifest_path}: {case_id}: {error}") from error
            input_path = root / "cases" / "sets" / set_code / f"{case_id[len(prefix):]}.mtg"
            cases[case_id] = _parse_case(root, input_path, input_path.with_suffix(".check"), source, expected, limits)


# Mutation tests and repeated suite selection reuse the exact immutable source pair.
# Including bytes, paths, root, and limits in the bounded key prevents stale parses.
# Runner self-tests retain the repository and one isolated corpus copy at once.
# The current corpus needs over 107,000 entries across both roots. Retain
# bounded headroom for growth and mutation fixtures. The reload regression
# checks both actual roots when the corpus grows.
@lru_cache(maxsize=262_144)
def _parse_case(
    root: Path,
    input_path: Path,
    expected_path: Path,
    source: bytes,
    expected_source: bytes,
    limits: Limits,
) -> Case:
    raw = None
    text = _decode(source, input_path)
    if template.is_template(text):
        check = _decode(expected_source, expected_path)
        try:
            source = template.expand_input(text).encode("utf-8")
            expected_source = template.expand_check(check, text).encode("utf-8")
        except template.TemplateError as error:
            raise CorpusError(f"{input_path}: {error}") from error
        raw = (text, check)
    try:
        input_document = parse_document(
            _decode(source, input_path),
            "input",
            str(input_path),
            limits,
        )
        expected_document = deserialize_check(
            expected_source,
            str(expected_path),
            limits,
            _input_aliases(input_document),
        )
    except SyntaxFailure as error:
        raise CorpusError(str(error)) from error
    case_id = str(input_document.header["id"])
    tags = tuple(str(item) for item in input_document.header.get("tags", ()))
    _validate_runner_directives(root, input_path, case_id, input_document, tags)
    return Case(
        case_id,
        input_path,
        expected_path,
        source,
        expected_source,
        input_document,
        expected_document,
        tags,
        tuple(str(item) for item in input_document.header.get("covers", ())),
        raw,
    )


def _expected_path(input_path: Path) -> Path:
    expected = input_path.with_suffix(".check")
    if not expected.is_file():
        raise CorpusError(f"missing expected fixture for {input_path}")
    return expected


def _input_aliases(document: Document) -> frozenset[str]:
    aliases: set[str] = set()

    def collect(statements: tuple[Statement, ...]) -> None:
        for statement in statements:
            for index, token in enumerate(statement.head):
                if (
                    token.kind != "alias"
                    or index == 0
                    or statement.head[index - 1].value not in {"as", "creating"}
                ):
                    continue
                alias = str(token.value)[1:]
                if alias in aliases:
                    raise SyntaxFailure(token.span, f"duplicate object alias ${alias}")
                aliases.add(alias)
            if statement.children is not None:
                collect(statement.children)

    collect(document.statements)
    return frozenset(aliases)


class _CaseSelection:
    """One load's immutable case membership, shared by its suite selectors."""

    def __init__(self, cases: dict[str, CaseRecord]) -> None:
        self.order = {case_id: index for index, case_id in enumerate(cases)}
        self.tags: dict[str, set[str]] = {}
        for case_id, case in cases.items():
            for tag in case.tags:
                self.tags.setdefault(tag, set()).add(case_id)
        self.prefixes: dict[str, tuple[str, ...]] = {}

    def select(self, prefixes: list[str], tags: list[str]) -> tuple[str, ...]:
        selected: set[str] = set()
        for prefix in prefixes:
            if prefix not in self.prefixes:
                self.prefixes[prefix] = tuple(
                    case_id for case_id in self.order if case_id.startswith(prefix)
                )
            selected.update(self.prefixes[prefix])
        for tag in tags:
            selected.update(self.tags.get(tag, ()))
        return tuple(sorted(selected, key=self.order.__getitem__))


def _load_suites(root: Path, manifest: dict, cases: dict[str, CaseRecord], *, load_toml=None) -> dict[str, Suite]:
    load_toml = load_toml or _load_toml
    suite_paths = manifest.get("suites")
    if not isinstance(suite_paths, list) or not suite_paths:
        raise CorpusError("corpus.conf must list suites")
    suites: dict[str, Suite] = {}
    # Every set suite also selects the foundation cases, so across hundreds of
    # sets one path-order ranking replaces a Path-to-text sort per suite.
    rank = {
        case_id: index
        for index, case_id in enumerate(
            sorted(cases, key=lambda case_id: str(cases[case_id].input_path))
        )
    }
    selection = _CaseSelection(cases)
    for relative in suite_paths:
        if not isinstance(relative, str):
            raise CorpusError("suite path must be a string")
        path = _inside(root, relative)
        values = load_toml(path)
        name = values.get("name")
        kind = values.get("kind")
        if not isinstance(name, str) or not isinstance(kind, str):
            raise CorpusError(f"invalid suite manifest {path}")
        if name in suites:
            raise CorpusError(f"duplicate suite name {name!r}")
        case_ids = _suite_case_ids(path, name, values, cases, selection)
        if len(set(case_ids)) != len(case_ids):
            raise CorpusError(f"suite {name!r} selects a case more than once")
        unknown = [case_id for case_id in case_ids if case_id not in cases]
        if unknown:
            raise CorpusError(f"suite {name!r} selects unknown case {unknown[0]!r}")
        case_ids = tuple(sorted(case_ids, key=rank.__getitem__))
        suites[name] = Suite(
            name, kind, path, case_ids, _execution_policy(path, name, values)
        )
    return suites


def _execution_policy(path: Path, name: str, values: dict) -> ExecutionPolicy:
    execution = values.get("execution", {})
    if not isinstance(execution, dict):
        raise CorpusError(f"suite {name!r} has an invalid execution policy in {path}")
    unknown = set(execution) - {"checkpoint", "replay"}
    if unknown:
        raise CorpusError(
            f"suite {name!r} has unknown execution policy {sorted(unknown)[0]!r}"
        )
    modes: dict[str, str] = {}
    for field in ("checkpoint", "replay"):
        mode = execution.get(field, "none")
        if not isinstance(mode, str) or mode not in {"none", "final"}:
            raise CorpusError(
                f"suite {name!r} has invalid {field} execution mode {mode!r}"
            )
        modes[field] = mode
    return ExecutionPolicy(**modes)


def apply_execution_policy(
    case: CaseRecord, policy: ExecutionPolicy, limits: Limits
) -> CaseRecord:
    directives = tuple(
        name
        for name, mode in (
            ("checkpoint", policy.checkpoint),
            ("assert_replay", policy.replay),
        )
        if mode == "final"
    )
    if not directives:
        return case
    if isinstance(case, PreparedCaseRecord):
        return apply_prepared_policy(case, policy, limits)
    actions = case.input_document.statements[-1]
    if actions.children is None or [token.value for token in actions.head] != ["actions"]:
        raise CorpusError(f"case {case.case_id!r} has no final actions block")
    children = list(actions.children)
    while children and _runner_directive(children[-1]) in directives:
        children.pop()
    span = actions.span if children else Span(str(case.input_path), 1, 1, 0)
    children.extend(
        Statement((Token("word", directive, span),), None, span) for directive in directives
    )
    document = replace(
        case.input_document,
        statements=(
            *case.input_document.statements[:-1],
            replace(actions, children=tuple(children)),
        ),
    )
    text = print_document(document)
    source = text.encode("utf-8")
    if len(source) > limits.input_bytes:
        raise CorpusError(
            f"case {case.case_id!r} exceeds its byte limit after execution policy"
        )
    try:
        validate_source(text, str(case.input_path), limits)
        validate_document_limits(document, limits)
    except SyntaxFailure as error:
        raise CorpusError(str(error)) from error
    return replace(case, source=source, input_document=document)


def _runner_directive(statement: Statement) -> str | None:
    if statement.children is not None:
        return None
    values = [token.value for token in statement.head]
    index = 2 if len(values) > 2 and values[1] == ":" else 0
    if index >= len(values):
        return None
    value = values[index]
    directives = {"checkpoint", "assert_replay"}
    return str(value) if value in directives else None


def _removed_runner_directive(statement: Statement) -> str | None:
    if statement.children is not None:
        return None
    values = [token.value for token in statement.head]
    index = 2 if len(values) > 2 and values[1] == ":" else 0
    if index >= len(values):
        return None
    value = values[index]
    return str(value) if value in {"disconnect", "resend"} else None


def _validate_runner_directives(
    root: Path,
    input_path: Path,
    case_id: str,
    document: Document,
    tags: tuple[str, ...],
) -> None:
    actions = document.statements[-1].children or ()
    persistence_tags = tuple(tag for tag in tags if tag.startswith("persistence:"))
    if "persistence" in tags:
        raise CorpusError(
            f"case {case_id!r} uses generic persistence tag; name its "
            "persistence:<family> boundary"
        )
    removed = next(
        (
            name
            for statement in actions
            if (name := _removed_runner_directive(statement)) is not None
        ),
        None,
    )
    if removed is not None:
        raise CorpusError(
            f"case {case_id!r} uses removed runner directive {removed!r}"
        )
    directives = tuple(
        name
        for statement in actions
        if (name := _runner_directive(statement)) is not None
    )
    if "assert_replay" in directives:
        raise CorpusError(
            f"case {case_id!r} contains assert_replay, which is owned by "
            "suite execution policy"
        )
    if not directives:
        if persistence_tags:
            raise CorpusError(
                f"case {case_id!r} has a persistence family without a checkpoint"
            )
        return
    if input_path.is_relative_to(root / "cases" / "sets"):
        raise CorpusError(
            f"set case {case_id!r} contains runner directive {directives[0]!r}"
        )
    if not input_path.is_relative_to(root / "cases" / "foundation"):
        return
    if len(persistence_tags) != 1:
        raise CorpusError(
            f"foundation case {case_id!r} with a checkpoint requires exactly one "
            "persistence:<family> tag"
        )
    if _runner_directive(actions[-1]) is not None:
        raise CorpusError(
            f"foundation case {case_id!r} ends in a runner directive owned by "
            "suite execution policy"
        )


def _validate_persistence_families(cases: dict[str, CaseRecord]) -> None:
    owners: dict[str, str] = {}
    for case_id, case in cases.items():
        for family in (tag for tag in case.tags if tag.startswith("persistence:")):
            if previous := owners.get(family):
                raise CorpusError(
                    f"persistence family {family!r} is owned by both "
                    f"{previous!r} and {case_id!r}"
                )
            owners[family] = case_id


def _suite_case_ids(
    path: Path,
    name: str,
    values: dict,
    cases: dict[str, CaseRecord],
    selection: _CaseSelection,
) -> tuple[str, ...]:
    explicit = values.get("cases")
    selector = values.get("select")
    if (explicit is None) == (selector is None):
        raise CorpusError(f"suite {name!r} must define exactly one of cases or select")
    if explicit is not None:
        if not isinstance(explicit, list) or not all(
            isinstance(case_id, str) for case_id in explicit
        ):
            raise CorpusError(f"suite {name!r} has an invalid cases list")
        return tuple(explicit)
    if not isinstance(selector, dict):
        raise CorpusError(f"suite {name!r} has an invalid select table")

    unknown = set(selector) - {"all", "id_prefixes", "tags"}
    if unknown:
        raise CorpusError(
            f"suite {name!r} has unknown selector {sorted(unknown)[0]!r}"
        )
    select_all = selector.get("all", False)
    prefixes = selector.get("id_prefixes", [])
    tags = selector.get("tags", [])
    if not isinstance(select_all, bool):
        raise CorpusError(f"suite {name!r} has an invalid all selector")
    for field, entries in (("id_prefixes", prefixes), ("tags", tags)):
        if not isinstance(entries, list) or not all(
            isinstance(entry, str) and entry for entry in entries
        ):
            raise CorpusError(f"suite {name!r} has an invalid {field} selector")
        if len(set(entries)) != len(entries):
            raise CorpusError(f"suite {name!r} repeats a {field} selector")
    if select_all and (prefixes or tags):
        raise CorpusError(f"suite {name!r} combines all with another selector")
    if not select_all and not prefixes and not tags:
        raise CorpusError(f"suite {name!r} has no selection criteria")

    if select_all:
        selected = tuple(cases)
    else:
        selected = selection.select(prefixes, tags)
    if not selected:
        raise CorpusError(f"suite {name!r} selector matches no cases in {path}")
    return selected


def _validate_case_releases(manifest: dict, cases: dict[str, CaseRecord]) -> None:
    versions = (manifest.get("grammar_version"), *manifest.get("additional_grammar_versions", ()))
    expected = {
        "rules": manifest.get("rules_release"),
        "oracle": manifest.get("oracle_release"),
        "defaults": manifest.get("default_profile"),
    }
    for case in cases.values():
        version = case.input_header.get("compliance")
        if version not in versions:
            raise CorpusError(f"case {case.case_id!r} has compliance={version!r}; expected one of {versions}")
        for field, value in expected.items():
            if case.input_header.get(field) != value:
                raise CorpusError(
                    f"case {case.case_id!r} has {field}={case.input_header.get(field)!r}; "
                    f"expected {value!r}"
                )


def _validate_coverage(
    root: Path,
    manifest: dict,
    cases: dict[str, CaseRecord],
    suites: dict[str, Suite],
    pending_set_cases: frozenset[str],
    *, load_toml=None,
) -> None:
    load_toml = load_toml or _load_toml
    paths = manifest.get("paths", {})
    rules = load_toml(_inside(root, str(paths.get("comprehensive_coverage", ""))))
    if rules.get("rules_release") != manifest.get("rules_release"):
        raise CorpusError("rule coverage pins a different rules release")
    if rules.get("rules_sha256") != manifest.get("rules_sha256"):
        raise CorpusError("rule coverage pins a different rules source hash")
    seen_rules: set[str] = set()
    rules_by_number: dict[str, dict] = {}
    rule_numbers: list[str] = []
    comprehensive_cases = set(suites.get("comprehensive", Suite("", "", root, ())).case_ids)
    for entry in rules.get("rules", []):
        number = entry.get("number")
        disposition = entry.get("disposition")
        if not isinstance(number, str) or number in seen_rules:
            raise CorpusError("rule coverage has a missing or duplicate rule number")
        if disposition not in _DISPOSITIONS:
            raise CorpusError(f"rule {number} has invalid disposition {disposition!r}")
        rule_cases = entry.get("cases", [])
        for case_id in rule_cases:
            if case_id not in cases:
                raise CorpusError(f"rule {number} references unknown case {case_id!r}")
            if case_id not in comprehensive_cases:
                raise CorpusError(f"rule {number} case {case_id!r} is outside the comprehensive suite")
        if disposition == "tested" and not rule_cases:
            raise CorpusError(f"tested rule {number} has no cases")
        if disposition in {"non_executable", "out_of_scope"} and not entry.get("reason"):
            raise CorpusError(f"rule {number} disposition lacks a reason")
        seen_rules.add(number)
        rules_by_number[number] = entry
        rule_numbers.append(number)

    index = "\n".join(rule_numbers) + "\n"
    index_hash = hashlib.sha256(index.encode()).hexdigest()
    expected_count = manifest.get("rule_count")
    expected_hash = manifest.get("rule_index_sha256")
    if len(seen_rules) != expected_count or rules.get("rule_count") != expected_count:
        raise CorpusError("rule coverage count does not match corpus.conf")
    if index_hash != expected_hash or rules.get("rule_index_sha256") != expected_hash:
        raise CorpusError("rule coverage index hash does not match corpus.conf")
    for case in cases.values():
        for number in case.covers:
            if number not in seen_rules:
                raise CorpusError(f"case {case.case_id!r} covers unknown rule {number}")

    sets = load_toml(_inside(root, str(paths.get("set_coverage", ""))))
    entries = sets.get("sets", [])
    set_codes = {entry.get("code") for entry in entries if isinstance(entry.get("code"), str)}
    if len(set_codes) != len(entries):
        raise CorpusError("set coverage has a missing or duplicate code")
    consumed_pending: set[str] = set()
    # These depend only on the loaded suites. Rebuilding them for every set
    # scanned every suite's cases once per set, quadratic in the set count.
    foundation_cases = set(suites["foundation"].case_ids) if "foundation" in suites else None
    shared_set_cases = {
        case_id
        for suite in suites.values()
        for case_id in suite.case_ids
        if case_id.startswith("set.")
    }
    for entry in entries:
        code = entry["code"]
        if _SET_CODE.fullmatch(code) is None:
            raise CorpusError(f"set code {code!r} is not three uppercase characters")
        disposition = entry.get("disposition")
        if disposition not in _SET_DISPOSITIONS:
            raise CorpusError(f"set {code} has invalid disposition {disposition!r}")
        if disposition == "suite" and code not in suites:
            raise CorpusError(f"set {code} has no loaded suite")
        if disposition == "equivalent_to" and entry.get("equivalent_to") not in set_codes:
            raise CorpusError(f"set {code} has an unknown equivalent suite")
        if disposition == "equivalent_to" and not entry.get("rationale"):
            raise CorpusError(f"set {code} equivalence lacks a rationale")
        if disposition == "suite":
            consumed_pending.update(
                _validate_set_cards(
                    root,
                    manifest,
                    cases,
                    suites,
                    entry,
                    rules_by_number,
                    pending_set_cases,
                    foundation_cases=foundation_cases,
                    shared_set_cases=shared_set_cases,
                    load_toml=load_toml,
                )
            )
    unknown_pending = sorted(pending_set_cases - consumed_pending)
    if unknown_pending:
        raise CorpusError(f"pending set case is not an unindexed owned case: {unknown_pending[0]}")


def _validate_set_cards(
    root: Path,
    manifest: dict,
    cases: dict[str, CaseRecord],
    suites: dict[str, Suite],
    set_entry: dict,
    rules_by_number: dict[str, dict],
    pending_set_cases: frozenset[str],
    *,
    foundation_cases: set[str] | None = None,
    shared_set_cases: set[str] | None = None,
    load_toml=None,
) -> set[str]:
    load_toml = load_toml or _load_toml
    code = set_entry["code"]
    relative = set_entry.get("card_coverage")
    if not isinstance(relative, str):
        raise CorpusError(f"set {code} has no card coverage tracker")
    coverage = load_toml(_inside(root, relative))
    expected_header = {
        "set_code": code,
        "rules_release": manifest.get("rules_release"),
        "oracle_release": manifest.get("oracle_release"),
        "oracle_sha256": manifest.get("oracle_sha256"),
    }
    for field, expected in expected_header.items():
        if coverage.get(field) != expected:
            raise CorpusError(f"set {code} card coverage has invalid {field}")
    cards = coverage.get("cards")
    if not isinstance(cards, list):
        raise CorpusError(f"set {code} card coverage has no cards")
    _validate_set_card_identities(code, cards, coverage, set_entry)
    if foundation_cases is None:
        foundation_cases = set(suites["foundation"].case_ids)
    set_cases = set(suites[code].case_ids)
    if shared_set_cases is None:
        shared_set_cases = {
            case_id
            for suite in suites.values()
            for case_id in suite.case_ids
            if case_id.startswith("set.")
        }
    referenced_set_cases: set[str] = set()
    for card in cards:
        _validate_set_card_evidence(
            code,
            card,
            cases,
            foundation_cases,
            shared_set_cases,
            rules_by_number,
        )
        referenced_set_cases.update(
            case_id for case_id in card.get("set_cases", [])
            if case_id.startswith(f"set.{code}.")
        )
    owned_set_cases = {case_id for case_id in set_cases if case_id.startswith(f"set.{code}.")}
    return _validate_set_case_ownership(
        code,
        referenced_set_cases,
        owned_set_cases,
        pending_set_cases,
    )


def _validate_set_case_ownership(
    code: str,
    referenced_set_cases: set[str],
    owned_set_cases: set[str],
    pending_set_cases: frozenset[str],
) -> set[str]:
    pending = {
        case_id for case_id in pending_set_cases if case_id.startswith(f"set.{code}.")
    }
    if referenced_set_cases - owned_set_cases or owned_set_cases - referenced_set_cases != pending:
        raise CorpusError(f"set {code} card tracker and owned cases differ")
    return pending


def _validate_set_card_identities(
    code: str,
    cards: list[dict],
    coverage: dict,
    set_entry: dict,
) -> None:
    oracle_ids: set[str] = set()
    names: set[str] = set()
    printings: list[tuple[int | str, str, str]] = []
    source_schema = coverage.get("source_inventory_schema_version", 1)
    for card in cards:
        name = card.get("name")
        oracle_id = card.get("oracle_id")
        collectors = card.get("collector_numbers")
        if not isinstance(name, str) or not isinstance(oracle_id, str):
            raise CorpusError(f"set {code} card has an invalid identity")
        if oracle_id in oracle_ids or name in names:
            raise CorpusError(f"set {code} repeats card {name!r}")
        if not isinstance(collectors, list) or not collectors:
            raise CorpusError(f"set {code} card {name!r} has no collector numbers")
        oracle_ids.add(oracle_id)
        names.add(name)
        printings.extend((number, name, oracle_id) for number in collectors)
    printing_numbers = [number for number, _, _ in printings]
    if any(
        not _valid_collector_number(source_schema, number)
        for number in printing_numbers
    ):
        raise CorpusError(f"set {code} has an invalid collector number")
    collector_text = [str(number) for number in printing_numbers]
    if len(set(collector_text)) != len(collector_text):
        raise CorpusError(f"set {code} repeats a collector number")
    _validate_set_card_counts(code, cards, printings, coverage, set_entry)


def _validate_set_card_counts(
    code: str,
    cards: list[dict],
    printings: list[tuple[int | str, str, str]],
    coverage: dict,
    set_entry: dict,
) -> None:
    printing_count = coverage.get("printing_count")
    oracle_count = coverage.get("oracle_card_count")
    if len(printings) != printing_count or printing_count != set_entry.get("printing_count"):
        raise CorpusError(f"set {code} printing count does not match its tracker")
    if len(cards) != oracle_count or oracle_count != set_entry.get("oracle_card_count"):
        raise CorpusError(f"set {code} Oracle card count does not match its tracker")
    identity_lines = "".join(
        f"{number}|{name}|{oracle_id}\n"
        for number, name, oracle_id in sorted(
            printings,
            key=lambda row: (_collector_sort_key(row[0]), row[1], row[2]),
        )
    )
    membership_hash = hashlib.sha256(identity_lines.encode()).hexdigest()
    if membership_hash != coverage.get("membership_sha256"):
        raise CorpusError(f"set {code} membership hash does not match its cards")
    if membership_hash != set_entry.get("membership_sha256"):
        raise CorpusError(f"set {code} membership hash does not match sets.conf")


def _valid_collector_number(schema: int, value: object) -> bool:
    """Accept a printing identifier as Scryfall prints it.

    Real printings carry letter prefixes (Eighth Edition's `S7`, The List's
    `XLN-217`) and some have no digits (Secret Lair's `VS`); the importer's
    `card_support.valid_collector_number` accepts the same identifiers.
    """
    if schema in (1, 3) and type(value) is int:
        return type(value) is int and value > 0
    return (
        schema in (2, 3)
        and isinstance(value, str)
        and bool(value)
        and value == value.strip()
        and "|" not in value
        and value.isprintable()
    )


def _collector_sort_key(value: int | str) -> tuple:
    """Order printings as the importer's membership hash does.

    Identifiers that start with a digit keep their established order; a
    prefixed one sorts by prefix, then its first number, then the raw text.
    Mirrors `card_support.collector_sort_key`.
    """
    text = str(value)
    match = re.fullmatch(r"([^0-9]*)([0-9]*)(.*)", text, re.DOTALL)
    if match is None or not text:
        raise CorpusError(f"invalid collector number {text!r}")
    prefix, digits, suffix = match.groups()
    return (
        prefix.casefold(), prefix, int(digits) if digits else -1,
        bool(suffix), suffix.casefold(), suffix, text,
    )


def _validate_set_card_evidence(
    code: str,
    card: dict,
    cases: dict[str, CaseRecord],
    foundation_suite: set[str],
    set_suite: set[str],
    rules_by_number: dict[str, dict],
) -> None:
    name = card["name"]
    import_status = card.get("import_status")
    verification = card.get("verification_status")
    if import_status not in _IMPORT_STATUSES:
        raise CorpusError(f"set {code} card {name!r} has invalid import status")
    if verification not in _VERIFICATION_STATUSES:
        raise CorpusError(f"set {code} card {name!r} has invalid verification status")
    foundation = _case_references(card, "foundation_cases", cases, name)
    set_cases = _case_references(card, "set_cases", cases, name)
    rules = card.get("rules")
    if not isinstance(rules, list) or not all(isinstance(rule, str) for rule in rules):
        raise CorpusError(f"set {code} card {name!r} has invalid rule references")
    if not set(foundation).issubset(foundation_suite):
        raise CorpusError(f"set {code} card {name!r} references a non-foundation case")
    if not set(set_cases).issubset(set_suite):
        raise CorpusError(f"set {code} card {name!r} references a case outside its suite")
    evidence_cases = set(foundation) | set(set_cases)
    for rule in rules:
        entry = rules_by_number.get(rule)
        if entry is None or evidence_cases.isdisjoint(entry.get("cases", [])):
            raise CorpusError(f"set {code} card {name!r} lacks evidence for rule {rule}")
    if verification == "verified" and (
        import_status != "compiled" or not foundation or not rules or not set_cases
    ):
        raise CorpusError(f"set {code} card {name!r} does not meet the verified gate")
    if verification == "partial" and (import_status != "compiled" or not evidence_cases):
        raise CorpusError(f"set {code} card {name!r} has no partial evidence")


def _case_references(
    card: dict,
    field: str,
    cases: dict[str, CaseRecord],
    name: str,
) -> list[str]:
    references = card.get(field)
    if not isinstance(references, list) or not all(isinstance(case, str) for case in references):
        raise CorpusError(f"card {name!r} has invalid {field}")
    unknown = [case_id for case_id in references if case_id not in cases]
    if unknown:
        raise CorpusError(f"card {name!r} references unknown case {unknown[0]!r}")
    if len(set(references)) != len(references):
        raise CorpusError(f"card {name!r} repeats a {field} entry")
    return references
