"""Typed partial comparison for adapter observation fact streams."""

from __future__ import annotations

from dataclasses import dataclass

from .check_format import deserialize_observation
from .messages import (
    CompareOperator,
    ComparePredicate,
    ComplianceExpectation,
    ContainsPredicate,
    CountPredicate,
    ExpectedResult,
    Presence,
    PresencePredicate,
    TypedValue,
)
from .syntax import SyntaxFailure


@dataclass(frozen=True)
class MatchFailure:
    message: str


def _compare_values(
    operator: CompareOperator,
    expected: object,
    observed: object,
) -> bool:
    equal = _values_equal(expected, observed)
    return equal if operator is CompareOperator.EQUAL else not equal


def _values_equal(expected: object, observed: object) -> bool:
    if not isinstance(expected, TypedValue) or not isinstance(observed, TypedValue):
        return observed == expected
    if expected.kind != observed.kind:
        return False
    if expected.kind != "list":
        return expected.value == observed.value
    expected_items = _items(expected)
    observed_items = _items(observed)
    if expected_items is None or observed_items is None:
        return False
    expected_ordered = expected.value[1]
    if expected_ordered:
        return expected_items == observed_items
    remaining = list(observed_items)
    for item in expected_items:
        try:
            remaining.remove(item)
        except ValueError:
            return False
    return not remaining


def _items(value: TypedValue | None) -> tuple[TypedValue, ...] | None:
    if value is None or value.kind != "list":
        return None
    payload = value.value
    if not isinstance(payload, tuple) or len(payload) != 2 or not isinstance(payload[0], tuple):
        return None
    return payload[0]


def _match_predicate(
    predicate: ComparePredicate | ContainsPredicate | CountPredicate | PresencePredicate,
    facts: dict,
) -> MatchFailure | None:
    if isinstance(predicate, ComparePredicate):
        observed = facts.get(predicate.fact)
        if observed is None:
            return MatchFailure(f"observation omitted {predicate.fact}")
        if _compare_values(predicate.operator, predicate.expected, observed):
            return None
        return MatchFailure(
            f"{predicate.fact}: expected {predicate.operator.value} "
            f"{predicate.expected!r}; observed {observed!r}"
        )
    if isinstance(predicate, ContainsPredicate):
        observed = facts.get(predicate.collection)
        items = _items(observed)
        if items is None:
            return MatchFailure(f"expected collection {predicate.collection}; observed {observed!r}")
        if predicate.expected in items:
            return None
        return MatchFailure(
            f"{predicate.collection}: expected to contain {predicate.expected!r}; "
            f"observed {items!r}"
        )
    if isinstance(predicate, CountPredicate):
        observed = facts.get(predicate.collection)
        items = _items(observed)
        if items is None:
            return MatchFailure(f"expected collection {predicate.collection}; observed {observed!r}")
        count = items.count(predicate.selector)
        if _compare_values(predicate.operator, predicate.expected, count):
            return None
        return MatchFailure(
            f"count({predicate.collection}): expected {predicate.operator.value} "
            f"{predicate.expected}; observed {count}"
        )
    observed = facts.get(predicate.fact)
    matches = (
        (predicate.expected is Presence.PRESENT and observed is not None)
        or (predicate.expected is Presence.ABSENT and observed is None)
        or (predicate.expected is Presence.EMPTY and _items(observed) == ())
    )
    if matches:
        return None
    return MatchFailure(
        f"{predicate.fact}: expected {predicate.expected.value}; observed {observed!r}"
    )


def compare_case_result(
    expected: ComplianceExpectation,
    result_code: int,
    output: bytes,
    source: str = "<adapter-output>",
) -> list[MatchFailure]:
    if expected.result is ExpectedResult.ILLEGAL:
        if result_code == 1:
            return []
        return [MatchFailure(f"expected illegal; adapter returned category {result_code}")]
    if result_code != 0:
        return [MatchFailure(f"expected legal; adapter returned category {result_code}")]
    try:
        observation = deserialize_observation(output, source)
    except SyntaxFailure as error:
        return [MatchFailure(f"invalid legal observation: {error}")]
    failures = []
    for predicate in expected.final_assertions:
        failure = _match_predicate(predicate, observation.facts)
        if failure is not None:
            failures.append(failure)
    return failures
