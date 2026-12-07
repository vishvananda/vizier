"""Materialize already-real concrete fixtures with pinned Oracle identities.

This is an opt-in execution copy. It never changes authored fixtures or checks.
"""
from __future__ import annotations

from dataclasses import replace
import gzip
import hashlib
import json
from pathlib import Path
import tomllib
import unicodedata

from .case_preparation import PreparedCaseRecord
from .corpus import INSTANCE_TAG, Case, CaseRecord, Corpus, Suite
from .syntax import Document, Limits, Statement, Token, parse_document, print_document


class OracleMaterializationError(ValueError):
    """The snapshot or a fixture cannot be mapped without guessing."""


def _name_key(name: str) -> str:
    return " ".join(unicodedata.normalize("NFC", name).casefold().split())


def _index_lines(
    path: Path, release: str, digest: str, *, index_digest: str | None = None,
) -> list[str]:
    content = path.read_bytes()
    if index_digest is not None and hashlib.sha256(content).hexdigest() != index_digest:
        raise OracleMaterializationError(f"{path.name}: Oracle index does not match pinned index checksum")
    lines = content.decode("utf-8").splitlines()
    if lines[:2] != [f"# oracle_release = {release}", f"# oracle_sha256 = {digest}"]:
        raise OracleMaterializationError(f"{path.name}: Oracle index does not match pinned release and checksum")
    return lines[2:]


def _supplemental_ids(catalog: Path, manifest: dict, primary: set[str]) -> set[str]:
    pin = manifest.get("oracle_identity_supplement")
    if pin is None:
        return set()
    lines = _index_lines(
        catalog / "oracle-ids-supplement.txt", pin["release"], pin["sha256"],
        index_digest=pin["index_sha256"],
    )
    added = set(lines)
    if lines != sorted(added) or not all(lines) or primary.intersection(added):
        raise OracleMaterializationError("supplemental Oracle index must contain ordered additional IDs")
    return added


def published_oracle_ids(corpus_root: Path) -> frozenset[str]:
    """Load explicit Oracle identities from the primary and supplemental pins."""
    manifest = tomllib.loads((corpus_root / "corpus.conf").read_text(encoding="utf-8"))
    catalog = corpus_root / "catalog"
    primary = set(_index_lines(
        catalog / "oracle-ids.txt", manifest["oracle_release"], manifest["oracle_sha256"],
    ))
    return frozenset(primary | _supplemental_ids(catalog, manifest, primary))


class OracleNameIndex:
    def __init__(
        self, release: str, names: dict[str, set[str]], supplemental_ids: set[str] | None = None,
    ) -> None:
        self.release = release
        self._names = names
        self._ids = {identity for matches in names.values() for identity in matches}
        if supplemental_ids is not None:
            self._ids.update(supplemental_ids)

    @classmethod
    def from_catalog(cls, corpus_root: Path) -> OracleNameIndex:
        manifest = tomllib.loads((corpus_root / "corpus.conf").read_text(encoding="utf-8"))
        release, digest = manifest["oracle_release"], manifest["oracle_sha256"]
        catalog = corpus_root / "catalog"
        ids = set(_index_lines(catalog / "oracle-ids.txt", release, digest))
        names: dict[str, set[str]] = {}
        covered: set[str] = set()
        for line in _index_lines(catalog / "oracle-names.tsv", release, digest):
            name, _, identity = line.partition("\t")
            key = _name_key(name)
            if identity not in ids or not key:
                raise OracleMaterializationError(f"invalid Oracle name entry: {line!r}")
            names.setdefault(key, set()).add(identity)
            covered.add(identity)
        if covered != ids:
            raise OracleMaterializationError("Oracle name index does not cover the published card IDs")
        return cls(release, names, _supplemental_ids(catalog, manifest, ids))

    @classmethod
    def from_snapshot(cls, snapshot: Path, corpus_root: Path) -> OracleNameIndex:
        manifest = tomllib.loads((corpus_root / "corpus.conf").read_text(encoding="utf-8"))
        release, expected = manifest["oracle_release"], manifest["oracle_sha256"]
        digest = hashlib.sha256()
        with snapshot.open("rb") as source:
            for chunk in iter(lambda: source.read(1024 * 1024), b""):
                digest.update(chunk)
        if digest.hexdigest() != expected:
            raise OracleMaterializationError("Oracle snapshot checksum does not match corpus.conf")
        catalog = corpus_root / "catalog"
        ids = set(_index_lines(catalog / "oracle-ids.txt", release, expected))
        names: dict[str, set[str]] = {}
        with gzip.open(snapshot, "rt", encoding="utf-8") as source:
            for line in source:
                card = json.loads(line)
                # Excluded layouts can share an ID with a playable card. They must
                # not contribute their names even when that ID is admitted.
                if card.get("layout") in {"art_series", "token", "double_faced_token", "emblem", "front_card"}:
                    continue
                identity, name = card.get("oracle_id"), card.get("name")
                if identity in ids and isinstance(name, str):
                    names.setdefault(_name_key(name), set()).add(identity)
        return cls(release, names, _supplemental_ids(catalog, manifest, ids))

    def resolve(self, name: str, location: str) -> str:
        matches = self._names.get(_name_key(name), set())
        if not matches:
            raise OracleMaterializationError(f"{location}: unknown or synthetic card name {name!r}")
        if len(matches) != 1:
            raise OracleMaterializationError(f"{location}: ambiguous card name {name!r}: {', '.join(sorted(matches))}")
        return next(iter(matches))

    def validate_explicit_ids(self, statements: tuple[Statement, ...]) -> None:
        for statement in statements:
            for marker, value in zip(statement.head, statement.head[1:]):
                if ((marker.kind, marker.value, value.kind) == ("word", "oracle", "string")
                        and value.value not in self._ids):
                    raise OracleMaterializationError(f"{value.span.render()}: unknown Oracle ID {value.value!r}")
            if statement.children:
                self.validate_explicit_ids(statement.children)


def materialize_document(document: Document, index: OracleNameIndex, limits: Limits) -> tuple[Document, bytes]:
    """Return a checked v5 document and source from an already expanded v3 input."""
    if document.kind != "input" or document.header.get("compliance") != 3:
        raise OracleMaterializationError("Oracle materialization requires a concrete version 3 input")
    if document.header.get("oracle") != index.release:
        raise OracleMaterializationError("fixture Oracle release does not match pinned identity index")

    def reference(statement: Statement, position: int) -> Statement:
        head = statement.head
        if len(head) <= position or head[position].kind != "string":
            raise OracleMaterializationError(f"{statement.span.render()}: expected an official card name, not a local definition")
        token = head[position]
        identity = index.resolve(str(token.value), token.span.render())
        return replace(statement, head=(*head[:position], Token("word", "oracle", token.span),
                                       Token("string", identity, token.span), *head[position + 1:]))

    def state_statement(statement: Statement) -> Statement:
        head = statement.head
        if not head:
            return statement
        if head[0].value == "card":
            return reference(statement, 1)
        if head[0].value == "object":
            raise OracleMaterializationError(f"{statement.span.render()}: generic object declarations cannot be assumed to be cards")
        if head[0].value == "zone":
            return replace(statement, children=tuple(state_statement(child) for child in statement.children or ()))
        if head[0].value == "player":
            fields = []
            for field in statement.children or ():
                if field.head and field.head[0].value == "companion":
                    field = reference(field, 2)
                elif field.head and field.head[0].value == "outside_game":
                    for position in range(len(field.head) - 2, 2, -1):
                        if field.head[position].kind == "string":
                            field = reference(field, position)
                fields.append(field)
            return replace(statement, children=tuple(fields))
        return statement

    def action_statement(statement: Statement) -> Statement:
        head = statement.head
        start = 2 if len(head) > 1 and head[1].value == ":" else 0
        if len(head) <= start + 1 or head[start + 1].value != "cast":
            return statement
        position = start + 2
        if len(head) <= position:
            raise OracleMaterializationError(f"{statement.span.render()}: cast has no source")
        source = head[position]
        if source.kind == "alias":
            return statement
        if source.value == "prepared" and len(head) > position + 1 and head[position + 1].kind == "alias":
            return statement
        return reference(statement, position)

    statements = list(document.statements)
    for i, statement in enumerate(statements):
        if not statement.head:
            continue
        word = statement.head[0].value
        if word == "compliance":
            statements[i] = replace(statement, head=(*statement.head[:2],
                Token("integer", 5, statement.head[2].span), *statement.head[3:]))
        elif word == "definitions" and statement.children:
            raise OracleMaterializationError(f"{statement.span.render()}: local card definitions cannot be materialized")
        elif word == "state":
            statements[i] = replace(statement, children=tuple(state_statement(child) for child in statement.children or ()))
        elif word == "actions":
            statements[i] = replace(statement, children=tuple(action_statement(child) for child in statement.children or ()))
    text = print_document(replace(document, statements=tuple(statements)))
    checked = parse_document(text, "input", document.statements[0].span.source, limits)
    return checked, text.encode("utf-8")


def materialize_case(case: CaseRecord, index: OracleNameIndex, limits: Limits) -> Case:
    """Return a case whose source and typed document are the v5 execution copy."""
    if isinstance(case, PreparedCaseRecord):
        document = parse_document(case.source.decode("utf-8"), "input", str(case.input_path), limits)
        case = Case(case.case_id, case.input_path, case.expected_path, case.source,
                    case.expected_source, document, case.expected_document, case.tags, case.covers,
                    case.template)
    document, source = materialize_document(case.input_document, index, limits)
    return replace(case, input_document=document, source=source)


def _load_index(corpus: Corpus, snapshot: Path | None) -> OracleNameIndex:
    try:
        if snapshot is not None:
            return OracleNameIndex.from_snapshot(snapshot, corpus.root)
        return OracleNameIndex.from_catalog(corpus.root)
    except OSError as error:
        raise OracleMaterializationError(f"cannot load Oracle index: {error}") from error


def _require_oracle_ids(case: CaseRecord, index: OracleNameIndex, limits: Limits) -> CaseRecord:
    if case.input_header["compliance"] == 3:
        return materialize_case(case, index, limits)
    document = (case.input_document if isinstance(case, Case)
                else parse_document(case.source.decode("utf-8"), "input", str(case.input_path), limits))
    index.validate_explicit_ids(document.statements)
    return case


def check_oracle_ids(corpus: Corpus) -> None:
    """Require published identities in every authored and expanded case."""
    index = _load_index(corpus, None)
    for case in corpus.cases.values():
        _require_oracle_ids(case, index, corpus.limits)


def oracle_id_failures(corpus: Corpus) -> list[dict[str, str]]:
    """Report every case that cannot be executed using published identities."""
    index = _load_index(corpus, None)
    failures = []
    for case in corpus.cases.values():
        try:
            _require_oracle_ids(case, index, corpus.limits)
        except OracleMaterializationError as error:
            failures.append({
                "id": case.case_id,
                "path": str(case.input_path.relative_to(corpus.root)),
                "kind": "generated" if INSTANCE_TAG in case.tags else "authored",
                "error": str(error),
            })
    return failures


def check_oracle_migration_baseline(corpus: Corpus, baseline_path: Path) -> int:
    """Allow exactly the recorded legacy fixtures until the migration is complete."""
    baseline = json.loads(baseline_path.read_text(encoding="utf-8"))
    if (not isinstance(baseline, dict)
            or set(baseline) != {"oracle_release", "oracle_sha256", "cases"}
            or baseline["oracle_release"] != corpus.manifest["oracle_release"]
            or baseline["oracle_sha256"] != corpus.manifest["oracle_sha256"]
            or not isinstance(baseline["cases"], list)):
        raise OracleMaterializationError(f"{baseline_path}: invalid or unpinned Oracle migration baseline")
    expected: dict[str, tuple[str, str]] = {}
    for row in baseline["cases"]:
        if (not isinstance(row, dict)
                or set(row) != {"id", "path", "source_sha256"}
                or any(not isinstance(value, str) or not value for value in row.values())
                or len(row["source_sha256"]) != 64
                or any(c not in "0123456789abcdef" for c in row["source_sha256"])
                or row["id"] in expected):
            raise OracleMaterializationError(f"{baseline_path}: invalid or duplicate Oracle baseline entry")
        expected[row["id"]] = (row["path"], row["source_sha256"])

    actual = {}
    errors = []
    for failure in oracle_id_failures(corpus):
        case_id = failure["id"]
        actual[case_id] = (
            failure["path"],
            hashlib.sha256(corpus.cases[case_id].source).hexdigest(),
        )
        if case_id not in expected:
            errors.append(f"new nonportable fixture {case_id}: {failure['error']}")
        elif expected[case_id] != actual[case_id]:
            errors.append(f"changed legacy fixture {case_id}: {failure['error']}")
    for case_id in sorted(expected.keys() - actual.keys()):
        errors.append(f"remove retired legacy fixture {case_id} from the Oracle migration baseline")
    if errors:
        raise OracleMaterializationError("\n".join(errors))
    return len(actual)


def materialize_suite(corpus: Corpus, suite: Suite, snapshot: Path | None = None) -> Corpus:
    """Prepare the selected cases with the pinned card index, once per case ID."""
    index = _load_index(corpus, snapshot)
    cases = corpus.cases.copy()
    for case_id in dict.fromkeys(suite.case_ids):
        cases[case_id] = _require_oracle_ids(cases[case_id], index, corpus.limits)
    return replace(corpus, cases=cases)
