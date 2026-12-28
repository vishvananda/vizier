#!/usr/bin/env python3
"""Inventory card-scale architecture debt and reject new instances."""

from __future__ import annotations

import argparse
from collections import Counter, defaultdict
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import tempfile
import unicodedata
from typing import Any, Iterable

from repository_paths import ROOT
import lowering_reset
import supported_pack
import vocabulary_budget

sys.path.insert(0, str(ROOT / "compliance/runner"))
from mtg_compliance.syntax import SyntaxFailure, parse_document

BASELINE_PATH = Path("policy/card-scale-architecture.json")
DESCRIPTORS_PATH = Path("policy/native-extension-descriptors.json")
VERSION_BOUNDARIES_PATH = Path("policy/compatibility-versions.json")
MIGRATIONS_PATH = Path("policy/version-migrations.json")
MIDDLE_TIER_CENSUS_PATH = Path("policy/card-scale-middle-tier-census.json")
BUNDLED_DUNGEON_SOURCES = (
    Path("fixtures/cards/dungeons.jsonl"),
    Path("fixtures/cards/undercity.jsonl"),
)
SUPPORTED_SOURCE_PATH = Path("fixtures/cards/supported-playtest.jsonl")
ORACLE_FACES_PATH = Path("research/snapshots/oracle-faces.jsonl.gz")

MIDDLE_TIER_ENUMS = {
    "AbilityAst": (Path("crates/vizier-content-text/src/ability.rs"), "AbilityAst"),
    "EffectSpec": (Path("crates/vizier-content-magic-compiler/src/ability_spec.rs"), "EffectSpec"),
    "ActionKind": (Path("crates/vizier-rules/src/model.rs"), "ActionKind"),
}
PROGRAM_HASH_OWNERS = (
    Path("crates/vizier-rules/src"),
    Path("crates/vizier-content-magic/src"),  # Magic compatibility adapters and numeric expressions.
)
PROGRAM_HASH_FUNCTIONS = (
    "hash_programs",
    "hash_operations",
    "hash_operation",
    "hash_rule_operand",
    "hash_capability",
    "hash_action_kind",
    "hash_duration_kind",
    "hash_value_type",
    "hash_capture_kind",
    "hash_proposal_kind",
    "hash_query_kind",
    "hash_number",
    "hash_registers",
    "hash_register",
    "hash_option_register",
    "hash_program_kind",
)
MIDDLE_TIER_FIELDS = {
    "AbilityAst": "ability_ast",
    "EffectSpec": "effect_spec",
    "ActionKind": "action_kind",
}
SIBLING_AXIS_TOKENS = {
    "Activated",
    "All",
    "Attached",
    "Chosen",
    "Combat",
    "Controller",
    "Each",
    "End",
    "Of",
    "Self",
    "Source",
    "Static",
    "Targeted",
    "Turn",
    "Until",
    "While",
}

NATIVE_RE = re.compile(
    r"^\s*(?:pub const )?(NATIVE_[A-Z0-9_]+)(?:: u32)? = ([0-9_]+)(?:;|\s*=>)",
    re.MULTILINE,
)
VERSION_RE = re.compile(
    r"^(?:pub )?const ([A-Z0-9_]*(?:VERSION|PROFILE|ABI)[A-Z0-9_]*): "
    r"(?:u(?:16|32|64)|CodecVersion) = (?:CodecVersion\()?(0x[0-9a-fA-F_]+|[0-9_]+)\)?;$",
    re.MULTILINE,
)
ENUM_RE = re.compile(r"\benum\s+([A-Z][A-Za-z0-9_]*)(?:\s*<[^{};]*>)?\s*\{")
CONST_STR_RE = re.compile(r"^const ([A-Z0-9_]+): &str\s*=", re.MULTILINE)
STRIP_PREFIX_RE = re.compile(r"\.strip_prefix\(")
RUST_STRING_RE = re.compile(r'"(?:\\.|[^"\\])*"', re.DOTALL)
TEST_FUNCTION_RE = re.compile(r"#\[test\]\s*fn\s+([a-z][a-z0-9_]*)\s*\(")
LOCAL_OPERATION_KINDS = {"spell", "activated", "static", "trigger", "keyword"}
FUNCTION_RE = re.compile(
    r"^(?:pub(?:\([^)]*\))?\s+)?fn\s+"
    r"([a-z][a-z0-9_]*(?:cleanup|expire|end_step|end_combat|trigger)[a-z0-9_]*)\s*\(",
    re.MULTILINE,
)
INLINE_COMPILER_EFFECT_TAG_RE = re.compile(r"\bhash\.tag\(\s*([0-9][0-9_]*)")
COMPILER_METADATA_KEY_RE = re.compile(
    r'"([a-z][a-z0-9_]*(?:\.[a-z0-9_]+)+)"'
)
PROGRAM_EFFECT_MATCH_ARM_RE = re.compile(
    r"^\s*\[(?P<pattern>.*?)\]\s*(?:if\b.*?)?=>",
    re.MULTILINE | re.DOTALL,
)
PROGRAM_EFFECT_VARIANT_RE = re.compile(r"\bProgramEffect::([A-Z][A-Za-z0-9_]*)")
RUNTIME_FUNCTION_RE = re.compile(
    r"^\s*(?:pub(?:\([^)]*\))?\s+)?fn\s+([a-z][a-z0-9_]*)\b", re.MULTILINE
)
LITERAL_OPERAND_ARM_RE = re.compile(
    r"\bOperation::(Const[A-Z][A-Za-z0-9_]*)\s*\{([^{}]*)\}"
    r"\s*(?:if\b[^{};]*?)?=>", re.DOTALL
)

RUNTIME_ENUM_PATHS = (
    "crates/vizier-magic/src/game/command.rs",
    "crates/vizier-magic-evaluator/src/evaluator_effect.rs",
    "crates/vizier-magic/src/game/in_flight.rs",
    "crates/vizier-magic/src/game/types.rs",
)
COMPOSITE_NATIVE_MARKERS = (
    "_AND_",
    "_OR_LOSE",
    "_THEN_",
    "_WITH_DELAYED_",
    "_ATTACK_OR_DESTROY",
    "_PREVENTION_AND_",
)
GENERIC_NATIVE_NAME_EXCEPTIONS = {
    "NATIVE_SACRIFICE_SOURCE",
}
# Card names that are also rules terms. An identifier named after the term
# is the rule, not the card, in every classification: CLU's Library (batch
# d8cabb37) otherwise made ZoneKind::Library and each library_* compiler key
# and module card-shaped. The list is policy, not checker code, so an
# integrator can add a name its batch needs without changing the gate.
GENERIC_RULE_TERM_CARD_NAMES_PATH = Path("policy/generic-rule-term-card-names.json")
GENERIC_RULE_TERM_CARD_NAMES = frozenset(
    json.loads((ROOT / GENERIC_RULE_TERM_CARD_NAMES_PATH).read_text(encoding="utf-8"))["names"]
)
GENERIC_COMPILER_MODULE_KEYS = {
    # "Control Magic" makes the prefix heuristic otherwise classify the
    # rules-level control family as a card module.
    "control",
}
SEMANTIC_COMPILER_KEY_EXCEPTIONS = {
    "cost.sacrifice_permanent_and_mana.add_mana_value",
    "modal.counter_spell_or_destroy_permanent",
    "replacement.regeneration",
    "replacement.regeneration_counter_cost",
    "structured.counter_spell_or_destroy_permanent",
    "structured.sacrifice_creature_for_mana_value",
    "zone.sacrifice_linked_animated_creature",
}
COMPILER_CALLER_EXCLUSIONS = {
    "compiler_fingerprint.rs",
    "compiler_ruleset.rs",
}
DESCRIPTOR_FIELDS = {
    "name",
    "id",
    "semantic_owner",
    "rationale",
    "input_schema",
    "output_schema",
    "suspension_schema",
    "visibility",
    "item_bound",
    "callers",
    "tests",
}


def relative(path: Path, root: Path) -> str:
    return path.relative_to(root).as_posix()


def read(path: Path) -> str:
    return path.read_text(encoding="utf-8")


def compiler_source_paths(root: Path) -> list[Path]:
    source_root = root / "crates/vizier-content-magic-compiler/src"
    return sorted(
        set(source_root.glob("compiler*.rs"))
        | set(source_root.glob("compiler*/**/*.rs"))
    )


def authoring_owner_failures(root: Path) -> list[str]:
    """Check source ownership even for files absent from Cargo's module graph."""
    owners = {
        name: path for name, (path, _) in MIDDLE_TIER_ENUMS.items()
        if name in {"AbilityAst", "EffectSpec"}
    }
    owners["NumberExpr"] = Path("crates/vizier-content-text/src/number.rs")
    owners["AdditionalCostSpec"] = Path("crates/vizier-content-text/src/cost.rs")
    owners["EffectPrimitive"] = Path("crates/vizier-content-text/src/effect.rs")
    owners["ModeChoiceSpec"] = Path("crates/vizier-content-text/src/mode.rs")
    owners["ModeSpec"] = Path("crates/vizier-content-text/src/mode.rs")
    declaration = re.compile(
        r"^\s*(?:pub(?:\([^)]*\))?\s+)?(?:enum|struct)\s+(" + "|".join(owners) + r")\b",
        re.MULTILINE,
    )
    hash_declaration = re.compile(
        r"^\s*(?:pub(?:\([^)]*\))?\s+)?fn\s+(" + "|".join(PROGRAM_HASH_FUNCTIONS) + r")\b",
        re.MULTILINE,
    )
    failures = []
    for package in (
        "vizier-content-magic", "vizier-content-magic-compiler", "vizier-content-text", "vizier-rules",
    ):
        for path in sorted((root / "crates" / package / "src").rglob("*.rs")):
            source = read(path)
            for match in declaration.finditer(source):
                name = match.group(1)
                if path.relative_to(root) != owners[name]:
                    failures.append(
                        f"{relative(path, root)} declares {name}; "
                        f"its only authoring owner is {owners[name]}"
                    )
            if path.name == "tests.rs" or path.name.endswith("_tests.rs"):
                continue
            if any(path.relative_to(root).is_relative_to(owner) for owner in PROGRAM_HASH_OWNERS):
                continue
            for match in hash_declaration.finditer(source):
                failures.append(
                    f"{relative(path, root)} declares {match.group(1)}; "
                    f"program hashing is owned by {', '.join(map(str, PROGRAM_HASH_OWNERS))}"
                )
    return failures


def json_file(root: Path, path: Path) -> Any:
    return json.loads(read(root / path))


def ascii_words(value: str) -> tuple[str, ...]:
    normalized = unicodedata.normalize("NFKD", value)
    ascii_value = normalized.encode("ascii", "ignore").decode("ascii").replace("'", "")
    return tuple(re.findall(r"[a-z0-9]+", ascii_value.lower()))


def compact(value: str) -> str:
    return "".join(ascii_words(value))


def snake(value: str) -> str:
    return "_".join(ascii_words(value))


def braced_body(source: str, start: int) -> str:
    opening = source.find("{", start)
    if opening < 0:
        return ""
    depth = 0
    for index in range(opening, len(source)):
        if source[index] == "{":
            depth += 1
        elif source[index] == "}":
            depth -= 1
            if depth == 0:
                return source[opening + 1 : index]
    return ""


def identity_independent_test_bodies(source: str) -> tuple[str, ...]:
    markers = ("without_card_identity", "across_identities", "identity_independent")
    return tuple(
        braced_body(source, match.end())
        for match in TEST_FUNCTION_RE.finditer(source)
        if any(marker in match.group(1) for marker in markers)
    )


def full_clause_test_coverage(
    source: str, test_source: str | None = None
) -> tuple[list[str], list[str]]:
    covered: list[str] = []
    uncovered: list[str] = []
    test_bodies = identity_independent_test_bodies(
        source if test_source is None else test_source
    )
    normalized_bodies = tuple(" ".join(ascii_words(body)) for body in test_bodies)
    for match in CONST_STR_RE.finditer(source):
        end = source.find(";", match.end())
        statement = source[match.start() : end + 1] if end >= 0 else ""
        words = ascii_words(
            " ".join(re.findall(r'"([^"\\]*(?:\\.[^"\\]*)*)"', statement))
        )
        if len(words) < 8:
            continue
        name = match.group(1)
        normalized_clause = " ".join(words)
        if any(
            re.search(rf"\b{re.escape(name)}\b", body)
            or normalized_clause in normalized_body
            for body, normalized_body in zip(test_bodies, normalized_bodies)
        ):
            covered.append(name)
        else:
            uncovered.append(name)
    return covered, uncovered


def production_source(source: str) -> str:
    """Mask individual test-only items while retaining later production code.

    Keep offsets unchanged: the literal inventory examines neighboring tokens
    in the original source. In particular, a test-only method or import must
    not hide the rest of its file.
    """
    lexical = re.sub(
        r'"(?:\\.|[^"\\])*"|\'(?:\\.|[^\'\\])\'|//[^\n]*|/\*.*?\*/',
        lambda match: " " * len(match.group()), source, flags=re.DOTALL,
    )
    result = list(source)
    item = re.compile(
        r"#\[cfg\(test\)\]\s*(?:#\[[^]]*\]\s*)*"
        r"(?:pub(?:\([^)]*\))?\s+)?(?:(?:async|unsafe|const)\s+)?"
        r"(?P<kind>fn|mod|use|struct|enum|impl|type|static|const)\b"
    )
    for match in item.finditer(lexical):
        delimiter = re.search(r"[;{]", lexical[match.end():])
        if delimiter is None:
            continue
        end = match.end() + delimiter.end()
        if lexical[end - 1] == "{":
            depth = 1
            while end < len(lexical) and depth:
                depth += (lexical[end] == "{") - (lexical[end] == "}")
                end += 1
            if depth:
                continue  # Malformed input must not conceal later matches.
            if match.group("kind") in {"use", "type", "static", "const"}:
                terminator = lexical.find(";", end)
                if terminator < 0:
                    continue
                end = terminator + 1
        result[match.start():end] = " " * (end - match.start())
    return "".join(result)


def inline_full_clause_match_count(source: str) -> int:
    """Count sentence-sized string literals used as direct parser matches.

    A literal counts when it is compared for equality, matched as an arm, or
    consumed whole by a clause cursor's ``take``.
    """
    count = 0
    for match in RUST_STRING_RE.finditer(production_source(source)):
        literal = match.group(0)
        if " " not in literal or len(ascii_words(literal)) < 8:
            continue
        before = source[max(0, match.start() - 12) : match.start()]
        after = source[match.end() : match.end() + 12]
        if (
            re.search(r"(?:==|!=)\s*$", before)
            or re.search(r"\.take\(\s*$", before)
            or re.match(r"\s*(?:==|!=|=>|\|)", after)
        ):
            count += 1
    return count


def card_names(root: Path, source_path: Path = SUPPORTED_SOURCE_PATH) -> tuple[str, ...]:
    source = root / source_path
    names = {
        value["name"]
        for line in read(source).splitlines()
        if line.strip()
        for value in (json.loads(line),)
    }
    return tuple(sorted(names))


def publication_card_names(root: Path) -> tuple[str, ...]:
    """The card names publication's supported source will carry: the verified support records, assembled
    exactly as `supported_cards.py sources` writes them at normalization.

    A card packet verifies a card by its support record and never edits the checked-in source, which only
    publication rewrites. Batch 04cb4ce2 (2026-09-26) verified M10's Lifelink: the checked-in source lacked
    it, so the narrow check on the batch tree passed, and the gate's check on the normalized tree named
    crates/vizier-magic/src/game/lifelink.rs a card-shaped module 55 minutes later. Reading the names from
    the records costs about twenty seconds and predicts the normalized tree's result.
    """
    import supported_cards

    codes = supported_cards.selected_set_codes(None, root)
    data = supported_cards.assemble_sources(codes, root=root).decode("utf-8")
    return tuple(sorted({json.loads(line)["name"] for line in data.splitlines() if line.strip()}))


def card_keys(names: Iterable[str]) -> dict[str, str]:
    keys: dict[str, str] = {}
    for name in names:
        if name not in GENERIC_RULE_TERM_CARD_NAMES:
            # Keep the first name for any shared normalized spelling.
            keys.setdefault(compact(name), name)
    return keys


def card_module_prefixes(names: Iterable[str]) -> set[str]:
    prefixes: set[str] = set()
    for name in names:
        key = snake(name)
        prefixes.update(
            key[:offset] for offset, letter in enumerate(key)
            if letter == "_" and offset >= 5
        )
    return prefixes


def word_ends(identifier: str) -> frozenset[int]:
    """Offsets in `compact(identifier)` where one of its words ends, camelCase humps included."""
    normalized = unicodedata.normalize("NFKD", identifier)
    ascii_value = normalized.encode("ascii", "ignore").decode("ascii").replace("'", "")
    words = re.findall(r"[A-Z]+(?![a-z])|[A-Z]?[a-z]+|[0-9]+", ascii_value)
    ends, offset = set(), 0
    for word in words:
        offset += len(word)
        ends.add(offset)
    return frozenset(ends)


def card_match(identifier: str, keys: dict[str, str]) -> str | None:
    """The card an identifier is named after: a card name its words begin with.

    The name must end where one of the identifier's words ends. Batch 442cb1dd (2026-09-30) verified the card
    Sear, and a bare prefix match named SearchLibrary, SearchRegion and library.search_* after it.
    """
    identity = compact(identifier)
    ends = word_ends(identifier)
    if len(identity) != max(ends, default=0):
        ends = frozenset(range(len(identity) + 1))   # words the split cannot see: keep the prefix rule
    for end in sorted(ends, reverse=True):
        if (name := keys.get(identity[:end])) is not None:
            return name
    return None


def runtime_card_match(
    identifier: str, keys: dict[str, str]
) -> str | None:
    card = card_match(identifier, keys)
    return None if card in GENERIC_RULE_TERM_CARD_NAMES else card


def compiler_module_is_card_shaped(
    module_key: str,
    name_prefixes: set[str],
    keys: dict[str, str],
) -> bool:
    if module_key in GENERIC_COMPILER_MODULE_KEYS:
        return False
    return (
        module_key == "final_lane"
        or card_match(module_key, keys) is not None
        or module_key in name_prefixes
    )


def enum_blocks(source: str) -> Iterable[tuple[str, str]]:
    for match in ENUM_RE.finditer(source):
        opening = source.find("{", match.start())
        depth = 0
        for index in range(opening, len(source)):
            if source[index] == "{":
                depth += 1
            elif source[index] == "}":
                depth -= 1
                if depth == 0:
                    yield match.group(1), source[opening + 1 : index]
                    break


def enum_variants(source: str, wanted: set[str] | None = None) -> list[dict[str, str]]:
    variants: list[dict[str, str]] = []
    for enum_name, body in enum_blocks(source):
        if wanted is not None and enum_name not in wanted:
            continue
        depth = 0
        for line in body.splitlines():
            if depth == 0:
                match = re.match(r"\s*([A-Z][A-Za-z0-9_]*)\b", line)
                if match is not None:
                    variants.append({"enum": enum_name, "variant": match.group(1)})
            depth += line.count("{") + line.count("(")
            depth -= line.count("}") + line.count(")")
            depth = max(depth, 0)
    return variants


def program_effect_dispatch_patterns(source: str) -> list[str]:
    patterns = []
    for match in PROGRAM_EFFECT_MATCH_ARM_RE.finditer(source):
        variants = PROGRAM_EFFECT_VARIANT_RE.findall(match.group("pattern"))
        if variants:
            patterns.append(f"resolution_dispatch::[{', '.join(variants)}]")
    return sorted(set(patterns))


def runtime_literal_decoders(root: Path) -> list[str]:
    """Inventory literal operand extraction outside the production evaluator.

    This ratchet catches constant-payload match arms, not all raw-IR dispatch.
    Presence-only action checks still need the staged-resolution case audit.
    """
    found: set[str] = set()
    game = root / "crates/vizier-magic/src/game"
    for path in sorted(game.rglob("*.rs")):
        if path.name.endswith("_tests.rs") or path.name in {"tests.rs", "tests_casting.rs"}:
            continue
        if path == game / "evaluator_constant.rs":
            continue
        source = read(path)
        if "Operation::Const" not in source:
            continue
        # Ignore prose before identifying function bodies and payload matches.
        source = RUST_STRING_RE.sub(lambda match: " " * len(match.group()), source)
        source = re.sub(r"//[^\n]*|/\*.*?\*/", "", source, flags=re.DOTALL)
        if not LITERAL_OPERAND_ARM_RE.search(source):
            continue
        for function in RUNTIME_FUNCTION_RE.finditer(source):
            body = braced_body(source, function.end())
            for arm in LITERAL_OPERAND_ARM_RE.finditer(body):
                if re.search(r"\bvalue\b", arm.group(2)):
                    found.add(f"{relative(path, root)}::{function.group(1)}::{arm.group(1)}")
    return sorted(found)


def camel_tokens(value: str) -> tuple[str, ...]:
    return tuple(
        re.findall(r"[A-Z]+(?=[A-Z][a-z]|[0-9]|$)|[A-Z]?[a-z]+|[0-9]+", value)
    )


def supported_evidence(root: Path, evidence_path: Path | None) -> Path:
    """The evidence a caller names, or that of the supported pack of `root`."""
    return Path(supported_pack.evidence_path(root)) if evidence_path is None else evidence_path


def middle_tier_input_paths(
    root: Path,
    source_path: Path = SUPPORTED_SOURCE_PATH,
    evidence_path: Path | None = None,
) -> list[Path]:
    paths = [
        root / source_path,
        root / supported_evidence(root, evidence_path),
        root / "research/snapshot-manifest.json",
        root / "crates/vizier-content-magic-compiler/src/ability_spec.rs",
        root / "crates/vizier-content-magic-compiler/src/compiler_types.rs",
        root / "crates/vizier-content-magic-compiler/src/middle_tier.rs",
        root / "crates/vizier-content-magic-compiler/src/authoring.rs",
        root / "crates/vizier-content-magic-compiler/src/bin/middle-tier-census.rs",
        root / "crates/vizier-rules/src/model.rs",
        *(root / path for path in BUNDLED_DUNGEON_SOURCES),
    ]
    paths.extend(
        path
        for path in compiler_source_paths(root)
        if not path.name.endswith("_tests.rs")
    )
    paths.extend(
        sorted((root / "crates/vizier-content-magic-compiler/src/ability_spec").glob("*.rs"))
    )
    paths.extend(
        path
        for path in sorted((root / "crates/vizier-content-text/src").glob("*.rs"))
        if path.name != "tests.rs" and not path.name.endswith("_tests.rs")
    )
    for package, pattern in [
        ("vizier-rules", "program_hash*.rs"),
        ("vizier-content-magic", "hash_program*.rs"),
    ]:
        paths.extend(
            path for path in sorted((root / "crates" / package / "src").glob(pattern))
            if not path.name.endswith("_tests.rs")
        )
    return sorted(set(paths))


def middle_tier_input_fingerprint(
    root: Path,
    source_path: Path = SUPPORTED_SOURCE_PATH,
    evidence_path: Path | None = None,
) -> str:
    digest = hashlib.sha256()
    for path in middle_tier_input_paths(root, source_path, evidence_path):
        value = path.read_bytes()
        digest.update(relative(path, root).encode())
        digest.update(b"\0")
        digest.update(str(len(value)).encode())
        digest.update(b"\0")
        digest.update(value)
        digest.update(b"\0")
    return digest.hexdigest()


def sibling_clusters(tier: str, variants: Iterable[str]) -> list[dict[str, Any]]:
    groups: dict[str, set[str]] = defaultdict(set)
    for variant in variants:
        tokens = camel_tokens(variant)
        if len(tokens) > 1:
            groups[f"prefix:{tokens[0]}"].add(variant)
        signature = tuple(token for token in tokens if token not in SIBLING_AXIS_TOKENS)
        if signature and signature != tokens:
            groups[f"axes:{'_'.join(signature)}"].add(variant)
    clusters = [
        {
            "id": f"{tier}::{group}",
            "members": sorted(members),
        }
        for group, members in groups.items()
        if len(members) >= 3
    ]
    unique: dict[tuple[str, ...], dict[str, Any]] = {}
    for cluster in sorted(clusters, key=lambda value: value["id"]):
        members = tuple(cluster["members"])
        unique.setdefault(members, cluster)
    return sorted(unique.values(), key=lambda value: value["id"])


def effect_variants(root: Path, variants: list[str]) -> list[str]:
    """Count shared verbs individually, retaining the census's semantic names."""
    if "Primitive" not in variants:
        return variants
    source = read(root / "crates/vizier-content-text/src/effect.rs")
    return [variant for variant in variants if variant != "Primitive"] + [
        value["variant"] for value in enum_variants(source, {"EffectPrimitive"})
    ]


def middle_tier_inventory(
    root: Path,
    source_path: Path = SUPPORTED_SOURCE_PATH,
    evidence_path: Path | None = None,
    trace: dict[str, Any] | None = None,
) -> dict[str, Any]:
    if trace is None:
        trace = json_file(root, MIDDLE_TIER_CENSUS_PATH)
    if trace.get("schema_version") != 2 or any(
        not isinstance(trace.get(field), list) for field in ("cards", "bundled_cards")
    ):
        raise ValueError("middle-tier census has an unsupported schema")
    cards = trace["cards"]
    bundled_cards = trace["bundled_cards"]
    errors: list[str] = []
    identities: dict[str, str] = {}
    listed_identities: set[str] = set()
    bundled_sources = {
        row["oracle_id"]: row["name"]
        for path in BUNDLED_DUNGEON_SOURCES
        for line in read(root / path).splitlines()
        if line.strip()
        for row in (json.loads(line),)
    }
    usage: dict[str, dict[str, set[str]]] = {
        tier: defaultdict(set) for tier in MIDDLE_TIER_ENUMS
    }
    defined = {
        tier: sorted(
            value["variant"]
            for value in enum_variants(read(root / path), {enum_name})
        )
        for tier, (path, enum_name) in MIDDLE_TIER_ENUMS.items()
    }
    defined["EffectSpec"] = sorted(effect_variants(root, defined["EffectSpec"]))
    for index, card in enumerate(cards + bundled_cards):
        if not isinstance(card, dict):
            errors.append(f"card {index} is not an object")
            continue
        oracle_id = card.get("oracle_id")
        name = card.get("name")
        if not isinstance(oracle_id, str) or not isinstance(name, str):
            errors.append(f"card {index} has an invalid identity")
            continue
        if index >= len(cards) and not oracle_id and (name.endswith(" Emblem") or name == "The Ring"):
            continue  # An emblem template has no source: the card that makes it, or a rule, holds it.
        if oracle_id in identities:
            errors.append(f"duplicate card identity {oracle_id}")
            continue
        if index < len(cards):
            listed_identities.add(oracle_id)
        elif bundled_sources.get(oracle_id) != name:
            errors.append(f"census has unexpected bundled identity {oracle_id}")
            continue
        identities[oracle_id] = name
        for tier, field in MIDDLE_TIER_FIELDS.items():
            values = card.get(field)
            if not isinstance(values, list) or any(
                not isinstance(value, str) for value in values
            ):
                errors.append(f"{oracle_id} has invalid {field} usage")
                continue
            if len(values) != len(set(values)):
                errors.append(f"{oracle_id} has duplicate {field} usage")
            for variant in values:
                usage[tier][variant].add(oracle_id)

    source_identities = {
        value["oracle_id"]: value["name"]
        for line in read(root / source_path).splitlines()
        if line.strip()
        for value in (json.loads(line),)
    }
    for oracle_id in sorted(source_identities.keys() - listed_identities):
        errors.append(f"census is missing supported identity {oracle_id}")
    for oracle_id in sorted(listed_identities - source_identities.keys()):
        errors.append(f"census has unexpected identity {oracle_id}")
    if trace.get("card_count") != len(listed_identities):
        errors.append("middle-tier census card_count does not match its cards")

    variant_usage: dict[str, dict[str, dict[str, Any]]] = {}
    single_consumer: list[str] = []
    clusters: list[dict[str, Any]] = []
    for tier, variants in defined.items():
        unknown = sorted(set(usage[tier]) - set(variants))
        errors.extend(f"census names unknown {tier} variant {value}" for value in unknown)
        variant_usage[tier] = {}
        for variant in variants:
            card_ids = sorted(usage[tier].get(variant, set()))
            variant_usage[tier][variant] = {
                "count": len(card_ids),
                "cards": card_ids,
            }
            if len(card_ids) == 1:
                single_consumer.append(f"{tier}::{variant}")
        clusters.extend(sibling_clusters(tier, variants))
    return {
        "input_fingerprint": trace.get("input_fingerprint"),
        "expected_input_fingerprint": middle_tier_input_fingerprint(root, source_path, evidence_path),
        "card_count": len(listed_identities),
        "bundled_card_count": len(identities) - len(listed_identities),
        "variant_usage": variant_usage,
        "single_consumer_variants": sorted(single_consumer),
        "sibling_clusters": clusters,
        "errors": errors,
    }


def compile_middle_tier_census(
    root: Path,
    source_path: Path = SUPPORTED_SOURCE_PATH,
    evidence_path: Path | None = None,
) -> dict[str, Any]:
    faces = os.environ.get("VIZIER_ORACLE_FACES") or root / ORACLE_FACES_PATH
    with tempfile.TemporaryDirectory(prefix="vizier-middle-tier-") as directory:
        raw = Path(directory) / "census.json"
        command = [
            "cargo",
            "run",
            "--locked",
            "--quiet",
            "--package",
            "vizier-content-magic-compiler",
            "--features",
            "oracle-grammar",
            "--bin",
            "middle-tier-census",
            "--",
            str(faces),
            str(root / source_path),
            str(root / supported_evidence(root, evidence_path)),
            str(raw),
        ]
        subprocess.run(command, cwd=root, check=True)
        census = json.loads(raw.read_text(encoding="utf-8"))
    census["input_fingerprint"] = middle_tier_input_fingerprint(root, source_path, evidence_path)
    return census


def refresh_middle_tier_census(root: Path) -> int:
    output = root / MIDDLE_TIER_CENSUS_PATH
    output.parent.mkdir(parents=True, exist_ok=True)
    census = compile_middle_tier_census(root)
    temporary = output.with_suffix(".json.tmp")
    temporary.write_text(
        json.dumps(census, indent=2, sort_keys=True) + "\n", encoding="utf-8"
    )
    temporary.replace(output)
    print(f"Updated {MIDDLE_TIER_CENSUS_PATH} from verified compiler output")
    return 0


def native_operations(root: Path) -> list[dict[str, int | str]]:
    source_root = root / "crates/vizier-content-magic/src"
    paths = [source_root / "native.rs", *sorted((source_root / "native").glob("*.rs"))]
    operations = [
        {"name": name, "id": int(value.replace("_", ""))}
        for path in paths
        for name, value in NATIVE_RE.findall(read(path))
    ]
    return sorted(operations, key=lambda value: (value["id"], value["name"]))


def compiler_callers(root: Path, operations: Iterable[str]) -> dict[str, dict[str, int]]:
    operation_set = set(operations)
    callers: dict[str, dict[str, int]] = {operation: {} for operation in operation_set}
    sources = compiler_source_paths(root)
    for path in sources:
        if path.name.endswith("_tests.rs") or path.name in COMPILER_CALLER_EXCLUSIONS:
            continue
        counts = Counter(re.findall(r"\bNATIVE_[A-Z0-9_]+\b", read(path)))
        for operation, count in counts.items():
            if operation in operation_set:
                callers[operation][relative(path, root)] = count
    return callers


def inline_compiler_effect_tags(root: Path) -> list[dict[str, int | str]]:
    tags: list[dict[str, int | str]] = []
    sources = compiler_source_paths(root)
    for path in sources:
        if path.name.endswith("_tests.rs"):
            continue
        source = read(path)
        for match in INLINE_COMPILER_EFFECT_TAG_RE.finditer(source):
            tags.append(
                {
                    "path": relative(path, root),
                    "line": source.count("\n", 0, match.start()) + 1,
                    "tag": int(match.group(1).replace("_", "")),
                }
            )
    return tags


def metadata_key_card(
    value: str, keys: dict[str, str]
) -> str | None:
    if value in SEMANTIC_COMPILER_KEY_EXCEPTIONS:
        return None
    parts = value.split(".")
    return next(
        (
            card
            for index in range(1, len(parts))
            if (card := card_match("_".join(parts[index:]), keys)) is not None
        ),
        None,
    )


def card_shaped_compiler_keys(
    root: Path, keys: dict[str, str]
) -> list[dict[str, int | str]]:
    records: list[dict[str, int | str]] = []
    sources = compiler_source_paths(root)
    for path in sources:
        if path.name.endswith("_tests.rs"):
            continue
        source = read(path)
        for match in COMPILER_METADATA_KEY_RE.finditer(source):
            value = match.group(1)
            card = metadata_key_card(value, keys)
            if card is not None:
                records.append(
                    {
                        "path": relative(path, root),
                        "line": source.count("\n", 0, match.start()) + 1,
                        "key": value,
                        "card": card,
                    }
                )
    return records


def runtime_card_debt(
    root: Path,
    names: tuple[str, ...],
    keys: dict[str, str],
    operations: list[dict[str, int | str]],
) -> list[dict[str, str]]:
    debt: list[dict[str, str]] = []
    game = root / "crates/vizier-magic/src/game"
    names_by_snake = {snake(name): name for name in names}
    for path in sorted(game.glob("*.rs")):
        if path.name.endswith("_tests.rs") or path.name in {"tests.rs", "tests_casting.rs"}:
            continue
        card = names_by_snake.get(path.stem)
        if card in GENERIC_RULE_TERM_CARD_NAMES:
            card = None
        if card is not None:
            debt.append(
                {"kind": "engine_module", "card": card, "location": relative(path, root)}
            )
    for operation in operations:
        card = runtime_card_match(
            str(operation["name"]).removeprefix("NATIVE_"), keys
        )
        if card is not None:
            debt.append(
                {
                    "kind": "native_operation",
                    "card": card,
                    "location": f"crates/vizier-content-magic/src/native.rs::{operation['name']}",
                }
            )
    enum_paths = [root / path for path in RUNTIME_ENUM_PATHS]
    enum_paths.extend(sorted((root / "crates/vizier-magic-state/src/state").glob("*.rs")))
    for path in enum_paths:
        if not path.exists() or path.name.endswith("_tests.rs"):
            continue
        for variant in enum_variants(read(path)):
            card = runtime_card_match(variant["variant"], keys)
            if card is not None:
                debt.append(
                    {
                        "kind": "runtime_variant",
                        "card": card,
                        "location": (
                            f"{relative(path, root)}::{variant['enum']}::{variant['variant']}"
                        ),
                    }
                )
    return sorted(debt, key=lambda item: (item["kind"], item["location"]))


def compiler_inventory(
    root: Path, names: tuple[str, ...], keys: dict[str, str]
) -> dict[str, Any]:
    sources = compiler_source_paths(root)
    name_prefixes = card_module_prefixes(names)
    modules: list[str] = []
    clauses: list[str] = []
    uncovered_clauses: list[str] = []
    strip_prefix_calls = 0
    inline_full_clause_matches = 0
    for path in sources:
        if path.name.endswith("_tests.rs"):
            continue
        module_key = path.stem.removeprefix("compiler_")
        if compiler_module_is_card_shaped(module_key, name_prefixes, keys):
            modules.append(relative(path, root))
        source = read(path)
        strip_prefix_calls += len(STRIP_PREFIX_RE.findall(source))
        inline_full_clause_matches += inline_full_clause_match_count(source)
        companion = path.with_name(f"{path.stem}_tests.rs")
        test_source = source
        if companion.is_file():
            test_source = f"{source}\n{read(companion)}"
        covered, uncovered = full_clause_test_coverage(source, test_source)
        clauses.extend(
            f"{relative(path, root)}::{name}" for name in [*covered, *uncovered]
        )
        uncovered_clauses.extend(
            f"{relative(path, root)}::{name}" for name in uncovered
        )
    variants: dict[str, list[str]] = {}
    for path, enum_name in (
        (root / MIDDLE_TIER_ENUMS["AbilityAst"][0], "AbilityAst"),
        (root / "crates/vizier-content-magic-compiler/src/ability_spec.rs", "EffectSpec"),
        (root / "crates/vizier-magic-evaluator/src/evaluator_effect.rs", "ProgramEffect"),
        (root / "crates/vizier-rules/src/model.rs", "Operation"),
        (root / "crates/vizier-rules/src/model.rs", "ActionKind"),
    ):
        variants[enum_name] = [
            value["variant"] for value in enum_variants(read(path), {enum_name})
        ]
    variants["EffectSpec"] = effect_variants(root, variants["EffectSpec"])
    card_shaped = {
        enum_name: [
            variant
            for variant in values
            if runtime_card_match(variant, keys) is not None
        ]
        for enum_name, values in variants.items()
    }
    card_shaped["ProgramEffect"] = sorted(
        set(card_shaped["ProgramEffect"])
        | set(
            program_effect_dispatch_patterns(
                read(root / "crates/vizier-magic/src/game/resolution_dispatch.rs")
            )
        )
    )
    return {
        "variants": variants,
        "card_shaped_variants": card_shaped,
        "card_shaped_modules": modules,
        "card_shaped_metadata_keys": card_shaped_compiler_keys(root, keys),
        "full_clause_constants": sorted(clauses),
        "full_clause_constants_without_identity_test": sorted(uncovered_clauses),
        "inline_full_clause_matches": inline_full_clause_matches,
        "strip_prefix_calls": strip_prefix_calls,
    }


def lifecycle_inventory(root: Path) -> list[dict[str, Any]]:
    records: list[dict[str, Any]] = []
    for directory in ("crates/vizier-magic/src/game", "crates/vizier-magic-state/src/state"):
        for path in sorted((root / directory).glob("*.rs")):
            if path.name.endswith("_tests.rs"):
                continue
            source = read(path)
            for match in FUNCTION_RE.finditer(source):
                function = match.group(1)
                opening = source.find("{", match.end())
                body = ""
                if opening >= 0:
                    depth = 0
                    for index in range(opening, len(source)):
                        if source[index] == "{":
                            depth += 1
                        elif source[index] == "}":
                            depth -= 1
                            if depth == 0:
                                body = source[opening + 1 : index]
                                break
                boundary_words = sorted(
                    {
                        word
                        for word in (
                            "end_step",
                            "end_combat",
                            "end_of_turn",
                            "upkeep",
                            "step",
                            "phase",
                            "duration",
                            "mana",
                        )
                        if word in function or word in body
                    }
                )
                records.append(
                    {
                        "function": function,
                        "location": relative(path, root),
                        "boundary_terms": boundary_words,
                    }
                )
    return records


def version_inventory(root: Path) -> list[dict[str, Any]]:
    records: list[dict[str, Any]] = []
    rust_sources = sorted((root / "crates").glob("*/src/**/*.rs"))
    sources = {relative(path, root): read(path) for path in rust_sources}
    usages: dict[str, set[str]] = defaultdict(set)
    for candidate, candidate_source in sources.items():
        for token in set(re.findall(r"\b[A-Z][A-Z0-9_]+\b", candidate_source)):
            usages[token].add(candidate)
    for path, source in sources.items():
        for constant, value in VERSION_RE.findall(source):
            if not {"VERSION", "PROFILE", "ABI"}.intersection(constant.split("_")):
                continue
            importers = sorted(
                candidate
                for candidate in usages[constant]
                if candidate != path
            )
            records.append(
                {
                    "path": path,
                    "constant": constant,
                    "value": int(value.replace("_", ""), 16 if value.startswith("0x") else 10),
                    "importers": importers,
                }
            )
    return sorted(records, key=lambda item: (item["path"], item["constant"]))


def compliance_declarations(source: str, name: str) -> tuple[Counter, Counter, Counter]:
    document = parse_document(source, "input", name)
    local_operations: Counter[str] = Counter()
    pending = list(document.statements)
    while pending:
        statement = pending.pop()
        head = statement.head
        if (
            len(head) >= 2
            and head[0].kind == head[1].kind == "word"
            and head[0].value in LOCAL_OPERATION_KINDS
        ):
            local_operations[f"{head[0].value} {head[1].value}"] += 1
        pending.extend(statement.children or ())

    actions: Counter[str] = Counter()
    directives: Counter[str] = Counter()
    for block in document.statements:
        if len(block.head) != 1 or block.head[0].value != "actions":
            continue
        for statement in block.children or ():
            head = statement.head
            if len(head) > 2 and head[1].value == ":":
                head = head[2:]  # Optional action label.
            if head and head[0].kind == "word" and str(head[0].value)[0].isupper():
                head = head[1:]  # Player labels are not limited to A-D.
            if not head or head[0].kind != "word":
                continue
            verb = str(head[0].value)
            counter = directives if verb in {"checkpoint", "assert_replay"} else actions
            counter[verb] += 1
    return actions, directives, local_operations


def compliance_inventory(root: Path) -> dict[str, Any]:
    actions: Counter[str] = Counter()
    directives: Counter[str] = Counter()
    local_operations: Counter[str] = Counter()
    assertions: Counter[str] = Counter()
    mtg_paths = sorted((root / "compliance/cases").glob("**/*.mtg"))
    check_paths = sorted((root / "compliance/cases").glob("**/*.check"))
    for path in mtg_paths:
        found_actions, found_directives, found_operations = compliance_declarations(read(path), str(path))
        actions.update(found_actions)
        directives.update(found_directives)
        local_operations.update(found_operations)
    for path in check_paths:
        for line in read(path).splitlines():
            stripped = line.strip()
            if not stripped or stripped.startswith(("#", "legal", "illegal")):
                continue
            left = stripped.split("=", 1)[0].strip().rstrip(";")
            left = re.sub(r"\$[a-zA-Z0-9_]+", "$object", left)
            left = re.sub(r"\b[ABCD]\b", "$player", left)
            assertions[left] += 1
    return {
        "case_count": len(mtg_paths),
        "check_count": len(check_paths),
        "actions": dict(sorted(actions.items())),
        "directives": dict(sorted(directives.items())),
        "local_operations": dict(sorted(local_operations.items())),
        "assertions": dict(sorted(assertions.items())),
    }


def inventory(
    root: Path,
    source_path: Path = SUPPORTED_SOURCE_PATH,
    evidence_path: Path | None = None,
    census: dict[str, Any] | None = None,
    *,
    names: tuple[str, ...] | None = None,
) -> dict[str, Any]:
    names = card_names(root, source_path) if names is None else names
    keys = card_keys(names)
    operations = native_operations(root)
    callers = compiler_callers(root, (str(value["name"]) for value in operations))
    restricted = {
        str(operation["name"]): callers[str(operation["name"])]
        for operation in operations
        if str(operation["name"]) not in GENERIC_NATIVE_NAME_EXCEPTIONS
        and (
            card_match(str(operation["name"]).removeprefix("NATIVE_"), keys)
            or any(marker in str(operation["name"]) for marker in COMPOSITE_NATIVE_MARKERS)
        )
    }
    return {
        "schema": 1,
        "card_count": len(names),
        "native_operations": operations,
        "native_definition_callers": callers,
        "inline_compiler_effect_tags": inline_compiler_effect_tags(root),
        "restricted_native_callers": restricted,
        "runtime_card_debt": runtime_card_debt(root, names, keys, operations),
        "runtime_literal_decoders": runtime_literal_decoders(root),
        "compiler": compiler_inventory(root, names, keys),
        "middle_tier": middle_tier_inventory(root, source_path, evidence_path, census),
        "lifecycle": lifecycle_inventory(root),
        "versions": version_inventory(root),
        "compliance": compliance_inventory(root),
    }


def entry_key(value: dict[str, Any]) -> str:
    return json.dumps(value, sort_keys=True, separators=(",", ":"))


def descriptor_failures(
    root: Path,
    new_operations: list[dict[str, Any]],
    descriptors: list[dict[str, Any]],
) -> list[str]:
    failures: list[str] = []
    by_name = {value.get("name"): value for value in descriptors}
    if len(by_name) != len(descriptors):
        failures.append("native extension descriptors contain duplicate names")
    descriptor_ids = [value.get("id") for value in descriptors]
    if len(set(descriptor_ids)) != len(descriptor_ids):
        failures.append("native extension descriptors contain duplicate IDs")
    for operation in new_operations:
        name = str(operation["name"])
        descriptor = by_name.get(name)
        if descriptor is None:
            failures.append(f"new native operation {name} has no semantic descriptor")
            continue
        missing = sorted(DESCRIPTOR_FIELDS - descriptor.keys())
        if missing:
            failures.append(f"native descriptor {name} is missing {', '.join(missing)}")
            continue
        if descriptor["id"] != operation["id"]:
            failures.append(f"native descriptor {name} has the wrong ID")
        for field in DESCRIPTOR_FIELDS - {"name", "id", "item_bound", "callers", "tests"}:
            if not isinstance(descriptor[field], str) or not descriptor[field].strip():
                failures.append(f"native descriptor {name} has an empty {field}")
        if not isinstance(descriptor["item_bound"], int) or descriptor["item_bound"] <= 0:
            failures.append(f"native descriptor {name} needs a positive item_bound")
        for field in ("callers", "tests"):
            paths = descriptor[field]
            if not isinstance(paths, list) or not paths:
                failures.append(f"native descriptor {name} needs at least one {field} path")
                continue
            for value in paths:
                if not isinstance(value, str):
                    failures.append(f"native descriptor {name} has a non-string {field} path")
                    continue
                path = root / value
                if not path.is_file():
                    failures.append(f"native descriptor {name} has missing {field} path {value}")
                elif field == "callers" and name not in read(path):
                    failures.append(f"native descriptor {name} caller {value} does not name it")
    return failures


def version_failures(
    actual: dict[str, Any],
    boundaries: list[dict[str, Any]],
    migrations: list[dict[str, Any]],
    reset: bool = False,
) -> list[str]:
    """While the lowering reset is open, a boundary may move past its
    migration chain: reset close records one entry per boundary."""
    declarations = {
        (value["path"], value["constant"]): value["value"]
        for value in actual["versions"]
    }
    boundary_fields = {"id", "path", "constant", "baseline", "owner", "decision"}
    migration_fields = {
        "boundary",
        "from",
        "to",
        "reason",
        "compatibility_test",
        "migration",
    }
    failures: list[str] = []
    by_id: dict[str, dict[str, Any]] = {}
    by_location: dict[tuple[str, str], dict[str, Any]] = {}
    for index, value in enumerate(boundaries):
        missing = sorted(boundary_fields - value.keys())
        if missing:
            failures.append(
                f"compatibility boundary {index} is missing {', '.join(missing)}"
            )
            continue
        boundary_id = value["id"]
        location = (value["path"], value["constant"])
        if boundary_id in by_id:
            failures.append(f"duplicate compatibility boundary ID {boundary_id}")
        if location in by_location:
            failures.append(
                f"duplicate compatibility boundary declaration {location[0]}::{location[1]}"
            )
        by_id[boundary_id] = value
        by_location[location] = value
        for field in ("id", "path", "constant", "owner", "decision"):
            if not isinstance(value[field], str) or not value[field].strip():
                failures.append(f"compatibility boundary {index} has an empty {field}")
        constant = value["constant"]
        if isinstance(constant, str) and re.search(r"_\d+$", constant):
            failures.append(
                f"compatibility boundary {boundary_id} encodes its value in "
                f"constant name {constant}"
            )
        if not isinstance(value["baseline"], int) or value["baseline"] < 0:
            failures.append(f"compatibility boundary {boundary_id} has an invalid baseline")

    missing_declarations = sorted(by_location.keys() - declarations.keys())
    extra_declarations = sorted(declarations.keys() - by_location.keys())
    for path, constant in missing_declarations:
        failures.append(f"compatibility boundary declaration is missing: {path}::{constant}")
    for path, constant in extra_declarations:
        failures.append(f"version declaration has no compatibility owner: {path}::{constant}")

    by_boundary: dict[str, list[dict[str, Any]]] = defaultdict(list)
    for index, value in enumerate(migrations):
        missing = sorted(migration_fields - value.keys())
        if missing:
            failures.append(
                f"version migration {index} is missing {', '.join(missing)}"
            )
            continue
        boundary_id = value["boundary"]
        if boundary_id not in by_id:
            failures.append(f"version migration {index} names unknown boundary {boundary_id}")
            continue
        by_boundary[boundary_id].append(value)
        for field in ("reason", "compatibility_test", "migration"):
            if not isinstance(value[field], str) or not value[field].strip():
                failures.append(f"version migration {index} has an empty {field}")
        if not isinstance(value["from"], int) or not isinstance(value["to"], int):
            failures.append(f"version migration {index} has non-integer versions")
        elif value["to"] <= value["from"]:
            failures.append(f"version migration {index} is not monotonic")

    for boundary_id, boundary in by_id.items():
        expected = boundary["baseline"]
        for migration in by_boundary[boundary_id]:
            if migration["from"] != expected:
                failures.append(
                    f"version migration for {boundary_id} starts at {migration['from']}; "
                    f"expected {expected}"
                )
            expected = migration["to"]
        location = (boundary["path"], boundary["constant"])
        actual_value = declarations.get(location)
        if actual_value is None:
            continue
        if actual_value != expected and not (reset and actual_value > expected):
            failures.append(
                f"compatibility boundary {boundary_id} is {actual_value}; "
                f"migration chain ends at {expected}"
            )
    return failures


def middle_tier_failures(
    baseline: dict[str, Any], actual: dict[str, Any]
) -> list[str]:
    current = actual.get("middle_tier")
    if current is None:
        return []
    failures = [f"middle-tier census: {value}" for value in current.get("errors", [])]
    fingerprint = current.get("input_fingerprint")
    expected = current.get("expected_input_fingerprint")
    if not isinstance(fingerprint, str) or fingerprint != expected:
        failures.append(
            "middle-tier census is stale; run "
            "scripts/check-card-scale-architecture.py refresh-census"
        )
    registered = baseline.get("middle_tier")
    if registered is None:
        failures.append("middle-tier debt has not been registered in the policy baseline")
        return failures

    allowed_single = set(registered.get("single_consumer_variants", []))
    for variant in current.get("single_consumer_variants", []):
        if variant not in allowed_single:
            failures.append(f"new single-consumer middle-tier variant {variant}")

    allowed_clusters = {
        value["id"]: set(value["members"])
        for value in registered.get("sibling_clusters", [])
    }
    for cluster in current.get("sibling_clusters", []):
        identifier = cluster["id"]
        if identifier not in allowed_clusters:
            failures.append(f"new middle-tier sibling cluster {identifier}")
            continue
        new_members = sorted(set(cluster["members"]) - allowed_clusters[identifier])
        for member in new_members:
            failures.append(
                f"middle-tier sibling cluster {identifier} gained variant {member}"
            )
    return failures


def validate(
    root: Path,
    baseline: dict[str, Any],
    actual: dict[str, Any],
    descriptors: list[dict[str, Any]],
    version_boundaries: list[dict[str, Any]],
    migrations: list[dict[str, Any]],
) -> list[str]:
    failures: list[str] = []
    operation_ids: dict[int, list[str]] = defaultdict(list)
    for operation in actual["native_operations"]:
        operation_ids[operation["id"]].append(operation["name"])
    for operation_id, names in sorted(operation_ids.items()):
        if len(names) > 1:
            failures.append(f"native ID {operation_id} is shared by {', '.join(names)}")

    old_operations = {entry_key(value) for value in baseline["native_operations"]}
    new_operations = [
        value
        for value in actual["native_operations"]
        if entry_key(value) not in old_operations
    ]
    # The native registry is empty on purpose: a card is parsed from Oracle text into typed IR, and a
    # capability the IR lacks becomes a typed action in its canonical owner. A described native operation
    # still passed every packet gate (2026-09-19) and the integrator spent an hour replacing it, so a new
    # one fails here, where the packet's own author sees it. An owner who wants one registers it in the
    # policy baseline, which is what makes it not new.
    for value in new_operations:
        failures.append(
            f"new native operation {value['name']}: add a typed action in the rules IR and its "
            "canonical owners instead; the native registry stays empty"
        )
    failures.extend(descriptor_failures(root, new_operations, descriptors))
    for value in actual.get("inline_compiler_effect_tags", []):
        failures.append(
            "compiler effect tag is allocated outside a domain registry: "
            f"{value['path']}:{value['line']} ({value['tag']})"
        )

    old_debt = {entry_key(value) for value in baseline["runtime_card_debt"]}
    for value in actual["runtime_card_debt"]:
        if entry_key(value) not in old_debt:
            failures.append(
                f"new card-shaped runtime {value['kind']}: {value['location']} ({value['card']})"
            )

    registered_decoders = set(baseline.get("runtime_literal_decoders", []))
    for decoder in actual.get("runtime_literal_decoders", []):
        if decoder not in registered_decoders:
            failures.append(f"new runtime literal-operand decoder: {decoder}")

    for value in actual["compiler"].get("card_shaped_metadata_keys", []):
        failures.append(
            "card-shaped compiler metadata key: "
            f"{value['path']}:{value['line']} ({value['key']} names {value['card']})"
        )
    registered_card_shaped = baseline["compiler"].get("card_shaped_variants", {})
    for tier, values in actual["compiler"].get("card_shaped_variants", {}).items():
        allowed = set(registered_card_shaped.get(tier, []))
        for value in values:
            if value not in allowed:
                failures.append(f"new card-shaped {tier} compiler/runtime debt: {value}")
    for value in actual["compiler"].get(
        "full_clause_constants_without_identity_test", []
    ):
        failures.append(
            "full compiler clause has no identity-independent sibling test: "
            f"{value}"
        )
    old_clauses = set(baseline["compiler"].get("full_clause_constants", []))
    for value in actual["compiler"].get("full_clause_constants", []):
        if value not in old_clauses:
            failures.append(f"new full compiler clause constant: {value}")
    previous_strip_prefix_calls = baseline["compiler"].get("strip_prefix_calls")
    current_strip_prefix_calls = actual["compiler"].get("strip_prefix_calls", 0)
    if (
        previous_strip_prefix_calls is not None
        and current_strip_prefix_calls > previous_strip_prefix_calls
    ):
        failures.append(
            "compiler strip_prefix call count grew from "
            f"{previous_strip_prefix_calls} to {current_strip_prefix_calls}"
        )
    previous_inline_matches = baseline["compiler"].get("inline_full_clause_matches")
    current_inline_matches = actual["compiler"].get("inline_full_clause_matches", 0)
    if (
        previous_inline_matches is not None
        and current_inline_matches > previous_inline_matches
    ):
        failures.append(
            "inline full-clause compiler match count grew from "
            f"{previous_inline_matches} to {current_inline_matches}"
        )

    old_callers = baseline["restricted_native_callers"]
    for operation, callers in actual["restricted_native_callers"].items():
        if operation not in old_callers:
            if len(callers) > 1:
                failures.append(
                    f"new restricted native {operation} has more than one definition caller"
                )
            continue
        allowed = old_callers.get(operation, {})
        for path, count in callers.items():
            if count > allowed.get(path, 0):
                failures.append(
                    f"restricted native {operation} gained a caller occurrence in {path}"
                )
    failures.extend(middle_tier_failures(baseline, actual))
    failures.extend(authoring_owner_failures(root))
    failures.extend(
        version_failures(
            actual, version_boundaries, migrations, lowering_reset.open_at(root)
        )
    )
    return failures


def growth_report(baseline: dict[str, Any], actual: dict[str, Any]) -> dict[str, int]:
    before_compiler = baseline["compiler"]
    after_compiler = actual["compiler"]
    before_middle = baseline.get("middle_tier", {})
    after_middle = actual.get("middle_tier", {})
    return {
        "native_operations": len(actual["native_operations"])
        - len(baseline["native_operations"]),
        "runtime_card_debt": len(actual["runtime_card_debt"])
        - len(baseline["runtime_card_debt"]),
        "runtime_literal_decoders": len(actual.get("runtime_literal_decoders", []))
        - len(baseline.get("runtime_literal_decoders", [])),
        "card_shaped_compiler_modules": len(after_compiler["card_shaped_modules"])
        - len(before_compiler["card_shaped_modules"]),
        "card_shaped_compiler_variants": sum(
            len(values) for values in after_compiler["card_shaped_variants"].values()
        )
        - sum(len(values) for values in before_compiler["card_shaped_variants"].values()),
        "card_shaped_compiler_metadata_keys": len(
            after_compiler.get("card_shaped_metadata_keys", [])
        )
        - len(before_compiler.get("card_shaped_metadata_keys", [])),
        "full_clause_constants": len(after_compiler["full_clause_constants"])
        - len(before_compiler["full_clause_constants"]),
        "full_clause_constants_without_identity_test": len(
            after_compiler.get("full_clause_constants_without_identity_test", [])
        )
        - len(
            before_compiler.get("full_clause_constants_without_identity_test", [])
        ),
        "compiler_strip_prefix_calls": after_compiler.get("strip_prefix_calls", 0)
        - before_compiler.get(
            "strip_prefix_calls", after_compiler.get("strip_prefix_calls", 0)
        ),
        "inline_full_clause_matches": after_compiler.get(
            "inline_full_clause_matches", 0
        )
        - before_compiler.get(
            "inline_full_clause_matches",
            after_compiler.get("inline_full_clause_matches", 0),
        ),
        "middle_tier_single_consumer_variants": len(
            after_middle.get("single_consumer_variants", [])
        )
        - len(before_middle.get("single_consumer_variants", [])),
        "middle_tier_sibling_clusters": len(after_middle.get("sibling_clusters", []))
        - len(before_middle.get("sibling_clusters", [])),
        "compliance_local_operations": len(actual["compliance"]["local_operations"])
        - len(baseline["compliance"]["local_operations"]),
        "compliance_assertion_forms": len(actual["compliance"]["assertions"])
        - len(baseline["compliance"]["assertions"]),
    }


def budget_failures(root: Path) -> list[str]:
    """Growth of a vocabulary the lowering reset budgets (scripts/vocabulary_budget.py)."""
    current = vocabulary_budget.counts(root, enum_variants)
    return [f"vocabulary budget: {failure}" for failure in vocabulary_budget.failures(root, current)]


STALE_MIDDLE_TIER_FAILURE = (
    "middle-tier census is stale; run "
    "scripts/check-card-scale-architecture.py refresh-census"
)


def check(
    root: Path,
    source_path: Path = SUPPORTED_SOURCE_PATH,
    evidence_path: Path | None = None,
    census: dict[str, Any] | None = None,
    *,
    defer_middle_tier_refresh: bool = False,
    names: tuple[str, ...] | None = None,
) -> int:
    baseline = json_file(root, BASELINE_PATH)
    descriptors = json_file(root, DESCRIPTORS_PATH)
    version_boundaries = json_file(root, VERSION_BOUNDARIES_PATH)["boundaries"]
    migrations = json_file(root, MIGRATIONS_PATH)
    actual = inventory(root, source_path, evidence_path, census, names=names)
    failures = validate(
        root, baseline, actual, descriptors, version_boundaries, migrations
    ) + budget_failures(root)
    failures = architecture_failures(failures, defer_middle_tier_refresh)
    print("card-scale architecture growth:")
    for name, change in growth_report(baseline, actual).items():
        print(f"  {name}: {change:+d}")
    print("vocabulary budget (design/oracle-lowering-reset.md#vocabulary-budget):")
    limits = vocabulary_budget.allowed(vocabulary_budget.budget(root))
    for name, count in vocabulary_budget.counts(root, enum_variants).items():
        print(f"  {name}: {count} of {limits[name]}")
    print("middle-tier verified-card census:")
    for tier, usage in actual["middle_tier"]["variant_usage"].items():
        used = sum(value["count"] > 0 for value in usage.values())
        single = sum(value["count"] == 1 for value in usage.values())
        print(f"  {tier}: {used}/{len(usage)} used; {single} single-consumer")
    if failures:
        for failure in failures:
            print(f"architecture debt: {failure}", file=sys.stderr)
        if any("census is stale" in failure for failure in failures):
            # A card agent that obeyed "run refresh-census" edited a path outside its grant and gave up.
            print("note: refresh the census only on main or in an integration. In a card packet it is not yours: "
                  "publication regenerates it and the `check` tool defers it, so fix only the other lines.",
                  file=sys.stderr)
        return 1
    print("Card-scale architecture check passed")
    return 0


# A candidate that removes or renames an IR variant (a `definition` migration's fold) leaves the generated census
# naming it: the census is then both stale and "names unknown ... variant", and publication regenerates both. The
# first definition packet (2026-10-17, EntersChooseCharacteristics) passed its paired proof and stopped here, so a
# deferred check also defers the unknown-variant lines, but only beside the stale fingerprint: with a current census
# an unknown variant is a real inconsistency.
UNKNOWN_VARIANT_PREFIX = "middle-tier census: census names unknown "


def architecture_failures(failures: list[str], defer_middle_tier_refresh: bool) -> list[str]:
    if not defer_middle_tier_refresh:
        return failures
    stale = STALE_MIDDLE_TIER_FAILURE in failures
    return [failure for failure in failures if failure != STALE_MIDDLE_TIER_FAILURE
            and not (stale and failure.startswith(UNKNOWN_VARIANT_PREFIX))]


def update(root: Path) -> int:
    baseline = json_file(root, BASELINE_PATH)
    descriptors = json_file(root, DESCRIPTORS_PATH)
    version_boundaries = json_file(root, VERSION_BOUNDARIES_PATH)["boundaries"]
    migrations = json_file(root, MIGRATIONS_PATH)
    actual = inventory(root)
    validation_baseline = baseline
    if "middle_tier" not in baseline:
        validation_baseline = {**baseline, "middle_tier": actual["middle_tier"]}
    failures = validate(
        root, validation_baseline, actual, descriptors, version_boundaries, migrations
    ) + budget_failures(root)
    if failures:
        for failure in failures:
            print(f"architecture debt: {failure}", file=sys.stderr)
        return 1
    path = root / BASELINE_PATH
    temporary = path.with_suffix(".json.tmp")
    temporary.write_text(
        json.dumps(actual, indent=2, sort_keys=True) + "\n", encoding="utf-8"
    )
    temporary.replace(path)
    print(f"Updated {BASELINE_PATH} with the current architecture inventory")
    return 0


def parse_args(arguments: list[str] | None = None) -> argparse.Namespace:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "command", choices=("check", "report", "update", "refresh-census", "lower-budget")
    )
    parser.add_argument("--root", type=Path, default=ROOT)
    parser.add_argument(
        "--defer-middle-tier-refresh",
        action="store_true",
        help="defer only the generated census fingerprint to cohort publication",
    )
    parser.add_argument("--candidate-source", type=Path)
    parser.add_argument("--candidate-evidence", type=Path)
    parser.add_argument(
        "--publication-membership",
        action="store_true",
        help="read the card names from the verified support records, as publication will write them, "
             "instead of the checked-in supported source (for a tree publication has not normalized)",
    )
    args = parser.parse_args(arguments)
    if (args.candidate_source is None) != (args.candidate_evidence is None):
        parser.error("candidate checking requires both source and evidence")
    if args.candidate_source is not None and args.command != "check":
        parser.error("candidate inputs are read-only and may only be used with check")
    if args.publication_membership and (args.command != "check" or args.candidate_source is not None):
        parser.error("--publication-membership predicts the published source and may only be used with a plain check")
    return args


def source_cards(path: Path) -> dict[str, dict[str, Any]]:
    cards: dict[str, dict[str, Any]] = {}
    for line in read(path).splitlines():
        if not line.strip():
            continue
        card = json.loads(line)
        oracle_id = card.get("oracle_id") if isinstance(card, dict) else None
        if not isinstance(oracle_id, str) or not oracle_id:
            raise ValueError(f"source has an invalid Oracle identity: {path}")
        if oracle_id in cards:
            raise ValueError(f"source repeats Oracle identity {oracle_id}: {path}")
        cards[oracle_id] = card
    return cards


def validate_candidate_source(root: Path, source_path: Path) -> None:
    published = source_cards(root / SUPPORTED_SOURCE_PATH)
    candidate = source_cards(root / source_path)
    for oracle_id, card in published.items():
        if candidate.get(oracle_id) != card:
            raise ValueError(f"candidate must retain published source {oracle_id} unchanged")
    additions = set(candidate) - set(published)
    for collection in sorted((root / "fixtures/card-support").glob("*/collection.json")):
        code = collection.parent.name
        path = root / (
            "fixtures/cards/unlimited-candidates.jsonl" if code == "2ED"
            else f"fixtures/cards/sets/{code}/candidates.jsonl"
        )
        for oracle_id, card in source_cards(path).items():
            if oracle_id in additions and candidate[oracle_id] == card:
                additions.remove(oracle_id)
    if additions:
        raise ValueError(
            f"candidate additions must match pinned set source: {', '.join(sorted(additions))}"
        )


def check_candidate(root: Path, source_path: Path, evidence_path: Path) -> int:
    # Keep the fingerprint's source identities relative to the selected repository.
    source_path = (root / source_path).resolve().relative_to(root)
    evidence_path = (root / evidence_path).resolve().relative_to(root)
    validate_candidate_source(root, source_path)
    census = compile_middle_tier_census(root, source_path, evidence_path)
    print("Candidate architecture check; publication and support records are unchanged")
    return check(root, source_path, evidence_path, census)


def main(arguments: list[str] | None = None) -> int:
    args = parse_args(arguments)
    root = args.root.resolve()
    if args.command == "refresh-census":
        try:
            return refresh_middle_tier_census(root)
        except (OSError, subprocess.CalledProcessError, json.JSONDecodeError) as error:
            print(f"cannot refresh middle-tier census: {error}", file=sys.stderr)
            return 2
    if args.command == "report":
        print(json.dumps(inventory(root), indent=2, sort_keys=True))
        return 0
    if args.command == "lower-budget":
        lowered = vocabulary_budget.lower(root, vocabulary_budget.counts(root, enum_variants))
        print(f"Lowered {vocabulary_budget.BUDGET_PATH}: " + ", ".join(f"{k} {v}" for k, v in lowered.items()))
        return 0
    try:
        if args.candidate_source is not None:
            return check_candidate(root, args.candidate_source, args.candidate_evidence)
        if args.command == "update":
            return update(root)
        names = publication_card_names(root) if args.publication_membership else None
        return check(root, defer_middle_tier_refresh=args.defer_middle_tier_refresh, names=names)
    except (OSError, KeyError, TypeError, ValueError, subprocess.CalledProcessError) as error:
        print(f"cannot check card-scale architecture: {error}", file=sys.stderr)
        return 2


if __name__ == "__main__":
    raise SystemExit(main())
