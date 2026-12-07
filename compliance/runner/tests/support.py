"""Shared setup for running the runner tests with unindexed card-lane cases."""

from __future__ import annotations

import json
import os
from pathlib import Path

from mtg_compliance.corpus import Corpus as _Corpus
from mtg_compliance.selfcheck import check_corpus as _check_corpus


_PENDING_ENVIRONMENT = "MTG_COMPLIANCE_SELF_TEST_PENDING_SET_CASES"


def pending_set_cases() -> frozenset[str]:
    encoded = os.environ.get(_PENDING_ENVIRONMENT)
    if encoded is None:
        return frozenset()
    values = json.loads(encoded)
    if not isinstance(values, list) or not all(isinstance(value, str) for value in values):
        raise ValueError(f"{_PENDING_ENVIRONMENT} must encode a string list")
    return frozenset(values)


class Corpus:
    """Test-only facade that carries the framework command's pending cases."""

    @staticmethod
    def load(
        root: Path,
        pending_set_cases: frozenset[str] = frozenset(),
    ) -> _Corpus:
        return _Corpus.load(
            root,
            pending_set_cases=pending_set_cases | globals()["pending_set_cases"](),
        )


def check_corpus(root: Path):
    return _check_corpus(root, pending_set_cases())
