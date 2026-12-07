"""Portable Magic compliance corpus runner."""

from .check_format import deserialize_check, deserialize_observation, serialize_check
from .corpus import Corpus, CorpusError
from .expectation import MatchFailure, compare_case_result
from .messages import ComplianceExpectation, ComplianceObservation
from .syntax import Document, SyntaxFailure, parse_document

__all__ = [
    "Corpus",
    "CorpusError",
    "ComplianceExpectation",
    "ComplianceObservation",
    "Document",
    "MatchFailure",
    "SyntaxFailure",
    "compare_case_result",
    "deserialize_check",
    "deserialize_observation",
    "parse_document",
    "serialize_check",
]
