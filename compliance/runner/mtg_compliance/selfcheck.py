"""Engine-independent checks for grammar vectors and corpus structure."""

from __future__ import annotations

from pathlib import Path

from .check_format import deserialize_check, deserialize_observation, serialize_check
from .corpus import Corpus, CorpusError, PreparedCases
from .syntax import SyntaxFailure, parse_document, print_document


def check_vectors(root: Path) -> list[str]:
    failures: list[str] = []
    valid = root / "spec" / "vectors" / "valid"
    for path in sorted(valid.iterdir()):
        decoder = _decoder(path)
        if decoder is None:
            continue
        try:
            source = path.read_bytes()
            document = decoder(source, str(path))
            canonical = _canonical(source, path)
            reparsed = decoder(canonical, f"{path}:canonical")
            original_meaning = document.semantic() if hasattr(document, "semantic") else document
            reparsed_meaning = reparsed.semantic() if hasattr(reparsed, "semantic") else reparsed
            if original_meaning != reparsed_meaning:
                failures.append(f"{path}: canonical round trip changed meaning")
        except (OSError, SyntaxFailure) as error:
            failures.append(str(error))

    invalid = root / "spec" / "vectors" / "invalid"
    for path in sorted(invalid.iterdir()):
        decoder = _decoder(path)
        if decoder is None:
            continue
        try:
            decoder(path.read_bytes(), str(path))
        except (OSError, SyntaxFailure):
            continue
        failures.append(f"{path}: invalid vector parsed successfully")
    return failures


def check_corpus(
    root: Path, pending_set_cases: frozenset[str] = frozenset(),
    prepared_cases: PreparedCases | None = None,
) -> tuple[Corpus | None, list[str]]:
    try:
        corpus = Corpus.load(root, pending_set_cases=pending_set_cases, prepared_cases=prepared_cases)
    except CorpusError as error:
        return (None, [str(error)])
    return (corpus, check_vectors(root))


def _decoder(path: Path):
    if path.suffix == ".mtg":
        return _decode_input
    if path.suffix == ".check":
        return deserialize_check
    if path.suffix == ".mtgobs":
        return deserialize_observation
    return None


def _decode_input(source: bytes, name: str):
    return parse_document(source.decode("utf-8"), "input", name)


def _canonical(source: bytes, path: Path) -> bytes:
    if path.suffix == ".check":
        return serialize_check(deserialize_check(source, str(path)))
    if path.suffix == ".mtgobs":
        return source
    document = parse_document(source.decode("utf-8"), "input")
    return print_document(document).encode()
