"""The engine vocabulary budget of the Oracle lowering reset (design/oracle-lowering-reset.md#vocabulary-budget).

`policy/vocabulary-budget.json` records a count per vocabulary. A count may rise above its recorded value only
by the growth records that name each added variant with the rule-level operation it serves and the consumers that
cannot compose existing parts. A fixed vocabulary never grows: the reset deletes it. `lower` writes each count down
to the current value less its records, so a removed variant cannot be added back silently.
"""

from __future__ import annotations

import json
from pathlib import Path
from typing import Any, Callable

BUDGET_PATH = Path("policy/vocabulary-budget.json")
VARIANT_SOURCES = {
    "EffectSpec": (Path("crates/vizier-content-magic-compiler/src/ability_spec.rs"), "EffectSpec"),
    "ActionKind": (Path("crates/vizier-rules/src/model.rs"), "ActionKind"),
    "QueryKind": (Path("crates/vizier-rules/src/model.rs"), "QueryKind"),
    "SelectorKind": (Path("crates/vizier-rules/src/model_selector.rs"), "SelectorKind"),
}
LEGACY_MODULES = "compiler_oracle_grammar_modules"
LEGACY_MODULE_GLOB = "crates/vizier-content-magic-compiler/src/compiler_oracle_grammar*.rs"
VOCABULARIES = (*VARIANT_SOURCES, LEGACY_MODULES)
FIXED = frozenset({"EffectSpec", LEGACY_MODULES})
RECORD_KEYS = frozenset({"vocabulary", "variant", "operation", "consumers"})


def counts(root: Path, enum_variants: Callable[[str, set[str]], list[Any]]) -> dict[str, int]:
    """The current size of every budgeted vocabulary. `enum_variants` is the architecture check's parser."""
    result = {}
    for vocabulary, (path, name) in VARIANT_SOURCES.items():
        result[vocabulary] = len(enum_variants((root / path).read_text(encoding="utf-8"), {name}))
    result[LEGACY_MODULES] = sum(1 for path in root.glob(LEGACY_MODULE_GLOB) if not path.name.endswith("_tests.rs"))
    return result


def budget(root: Path) -> dict[str, Any]:
    value = json.loads((root / BUDGET_PATH).read_text(encoding="utf-8"))
    if (not isinstance(value, dict) or value.get("schema") != 1 or set(value.get("counts", {})) != set(VOCABULARIES)
            or not all(type(count) is int and count >= 0 for count in value["counts"].values())
            or not isinstance(value.get("growth"), list)):
        raise ValueError(f"{BUDGET_PATH} needs schema 1, a count per vocabulary and a growth list")
    for index, record in enumerate(value["growth"]):
        if (not isinstance(record, dict) or set(record) != RECORD_KEYS
                or record["vocabulary"] not in VARIANT_SOURCES
                or not all(isinstance(record[key], str) and record[key].strip()
                           for key in ("variant", "operation"))
                or not isinstance(record["consumers"], list) or not record["consumers"]
                or not all(isinstance(consumer, str) and consumer.strip() for consumer in record["consumers"])):
            raise ValueError(f"{BUDGET_PATH} growth record {index} needs a budgeted, non-fixed vocabulary, its "
                             "variant, the rule-level operation and the consumers that cannot compose existing parts")
        if record["vocabulary"] in FIXED:
            raise ValueError(f"{BUDGET_PATH} growth record {index}: {record['vocabulary']} never grows")
    return value


def allowed(value: dict[str, Any]) -> dict[str, int]:
    """Each vocabulary's budget: its recorded count plus its growth records."""
    return {vocabulary: count + sum(record["vocabulary"] == vocabulary for record in value["growth"])
            for vocabulary, count in value["counts"].items()}


def failures(root: Path, current: dict[str, int]) -> list[str]:
    value = budget(root)
    found = []
    for vocabulary, limit in allowed(value).items():
        if current[vocabulary] <= limit:
            continue
        if vocabulary in FIXED:
            found.append(f"{vocabulary} grew from {limit} to {current[vocabulary]}; the lowering reset deletes it, "
                         "so it never grows")
        else:
            found.append(f"{vocabulary} grew from {limit} to {current[vocabulary]}; record each added variant in "
                         f"{BUDGET_PATH} with the rule-level operation and the consumers that cannot compose "
                         "existing parts")
    return found


def lower(root: Path, current: dict[str, int]) -> dict[str, int]:
    """Write each count down to its current value less its growth records; never raise one."""
    value = budget(root)
    for vocabulary in VOCABULARIES:
        records = sum(record["vocabulary"] == vocabulary for record in value["growth"])
        value["counts"][vocabulary] = min(value["counts"][vocabulary], max(current[vocabulary] - records, 0))
    (root / BUDGET_PATH).write_text(json.dumps(value, indent=2) + "\n", encoding="utf-8")
    return value["counts"]
