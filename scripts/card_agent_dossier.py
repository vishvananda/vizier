#!/usr/bin/env python3
"""Build a bounded, deterministic source dossier for one card investigation."""

from __future__ import annotations

from functools import lru_cache
import json
from pathlib import Path
import re

import card_agent_contract as contract


OWNER_GROUPS = (
    ("compiler", Path("crates/vizier-content-magic-compiler/src"), 7),
    ("typed rules", Path("crates/vizier-rules/src"), 2),
    ("content and rules text", Path("crates/vizier-content-magic/src"), 4),
    ("runtime", Path("crates/vizier-magic/src"), 2),
    ("foundation evidence", Path("compliance/cases/foundation"), 3),
)
PRIORITY_ORDER = (
    "activated",
    "trigger",
    "static",
    "continuous",
    "replacement",
    "targetspec",
    "destroy",
    "damage",
    "move",
    "counter",
)
PRIORITY_HINTS = {
    "activated": (
        "crates/vizier-content-magic-compiler/src/compiler_activated.rs",
        "crates/vizier-content-magic-compiler/src/compiler_activated_cost.rs",
        "crates/vizier-content-magic-compiler/src/compiler_activated_tests.rs",
    ),
    "destroy": ("crates/vizier-content-magic-compiler/src/compiler_destruction.rs",),
    "targetspec": (
        "crates/vizier-content-magic-compiler/src/ability_spec.rs",
        "crates/vizier-content-magic-compiler/src/ability_spec/target_predicates.rs",
        "crates/vizier-content-magic/src/ability_spec.rs",
        "crates/vizier-content-magic/src/model.rs",
        "crates/vizier-content-magic/src/rules_text/action_render.rs",
        "crates/vizier-magic/src/game/query.rs",
    ),
    "nonbasic": (
        "crates/vizier-content-magic-compiler/src/authoring.rs",
        "crates/vizier-content-magic-compiler/src/compiler_static.rs",
        "crates/vizier-content-magic-compiler/src/compiler_static_tests.rs",
        "crates/vizier-content-magic-compiler/src/catalog_builder.rs",
        "crates/vizier-content-magic-compiler/src/hash_static_selector.rs",
        "crates/vizier-content-magic/src/model.rs",
        "crates/vizier-content-magic/src/hash.rs",
        "crates/vizier-content-magic/src/artifact/catalog_values.rs",
        "crates/vizier-content-magic/src/rules_text/static_render.rs",
        "crates/vizier-content-magic/src/rules_text/decode.rs",
        "crates/vizier-magic-state/src/state/characteristics.rs",
    ),
    "forestwalk": (
        "crates/vizier-content-magic-compiler/src/compiler_static_power_toughness.rs",
        "crates/vizier-content-magic-compiler/src/compiler_static_grant_tests.rs",
        "crates/vizier-content-magic-compiler/src/compiler_keywords.rs",
        "crates/vizier-content-magic/src/static_program.rs",
    ),
}
MAX_WINDOWS_PER_FILE = 2
WINDOW_RADIUS = 4
SHARED_TEST_HOTSPOTS = {
    Path("crates/vizier-content-magic-compiler/src/rules_text_tests.rs"),
}


def build_dossier(root: Path, job: dict) -> str:
    terms = discovery_terms(job)
    active = active_rust_files(root / "crates")
    sections = [
        "# Assignment",
        json.dumps(assignment(job), indent=2, ensure_ascii=False),
        "# Classification contract",
        classification_contract(),
        "# Relevant representation facts",
        "\n".join(representation_facts(root, terms)) or "(none)",
    ]
    for label, relative, limit in OWNER_GROUPS:
        preferred_terms = [term for term in PRIORITY_ORDER if term in terms]
        preferred_terms.extend(term for term in terms if term not in preferred_terms)
        preferred = [
            Path(value)
            for term in preferred_terms
            for value in PRIORITY_HINTS.get(term, ())
            if value == relative.as_posix() or value.startswith(f"{relative.as_posix()}/")
            if (root / value).is_file()
            if not active or (root / value).suffix != ".rs" or root / value in active
        ]
        selected = unique_paths(
            preferred + ranked_files(root / relative, root, terms, active or None)
        )
        if job["route"] == "A":
            selected = [path for path in selected if path not in SHARED_TEST_HOTSPOTS]
        selected = selected[:limit]
        sections.append(f"# Candidate {label} owners")
        sections.append("\n".join(path.as_posix() for path in selected) or "(none)")
        for path in selected:
            excerpt = matching_excerpt(root / path, terms)
            if excerpt:
                sections.extend((f"## {path.as_posix()}", excerpt))
    sections.extend(
        (
            "# Serialization ownership when typed representation changes",
            "\n".join(
                (
                    "Name concrete files only; a directory is not an edit grant.",
                    "crates/vizier-content-magic/src/model.rs (catalog representation when affected)",
                    "crates/vizier-content-magic/src/hash.rs or hash_program_ir.rs (the matching semantic hash owner)",
                    "crates/vizier-content-magic/src/artifact.rs",
                    "crates/vizier-content-magic/src/artifact/catalog_values.rs (or the concrete codec owner)",
                    "crates/vizier-content-magic/src/rules_text/static_render.rs (or the concrete render owner)",
                    "crates/vizier-content-magic/src/rules_text/decode.rs (or the concrete decoder owner)",
                    "crates/vizier-rules/src/ruleset.rs",
                    "policy/compatibility-versions.json",
                    "policy/version-migrations.json",
                    "Every proposed compliance .mtg path must include its paired .check path.",
                )
            ),
            "# Terminal result skeletons",
            "Route A completed proposal:\n"
            + json.dumps(result_skeleton(job, "completed", route="A"), indent=2),
            "Route B completed proposal:\n"
            + json.dumps(result_skeleton(job, "completed", route="B"), indent=2),
            "Route C completed proposal:\n"
            + json.dumps(result_skeleton(job, "completed", route="C"), indent=2),
            "Needs review:\n" + json.dumps(result_skeleton(job, "needs_review"), indent=2),
        )
    )
    dossier = "\n\n".join(sections) + "\n"
    if len(dossier.encode("utf-8")) > 64 * 1024:
        raise ValueError("investigation dossier exceeds 64 KiB")
    return dossier


def assignment(job: dict) -> dict:
    return {
        "job_id": job["job_id"],
        "set_code": job["set_code"],
        "provisional_route": job["route"],
        "cluster": job["cluster"],
        "cards": [
            {
                "name": card["name"],
                "oracle_id": card["oracle_id"],
                "case_id": card["case_id"],
                "case_path": card["case_path"],
                "oracle_text": card["source"]["oracle_text"],
                "proof": card["proof"],
            }
            for card in job["cards"]
        ],
    }


def representation_facts(root: Path, terms: list[str]) -> list[str]:
    facts = []
    cost_owner = (
        root / "crates/vizier-content-magic-compiler/src/oracle_node/activation.rs"
    )
    cost_source = cost_owner.read_text(encoding="utf-8") if cost_owner.is_file() else ""
    if {"activated", "sacrifice"}.issubset(terms) and all(
        token in cost_source
        for token in (
            "ir::CostPart::Sacrifice",
            "ir::ObjectSet::One(ir::ObjectRef::Source)",
            "dispose(activation, ActivationSourceDisposition::Sacrifice)",
            "std::mem::replace(&mut activation.source_disposition, disposition)",
        )
    ):
        facts.append(
            "oracle_node/activation.rs already lowers the Oracle Grammar "
            "cost for 'Sacrifice this <type>' "
            "as ActivationSourceDisposition::Sacrifice. "
            "AdditionalCostSpec::Sacrifice asks for a matching permanent. "
            "The chosen permanent can differ from the source. Inspect the complete "
            "effect and existing tests before classifying the missing capability."
        )
    if "creatures" in terms and any(
        keyword in terms
        for keyword in (
            "banding",
            "firststrike",
            "flying",
            "forestwalk",
            "islandwalk",
            "mountainwalk",
            "swampwalk",
            "trample",
            "vigilance",
        )
    ):
        facts.append(
            "EffectSpec::StaticPowerToughness already composes a StaticPermanentSelector "
            "with power/toughness deltas and an optional GrantedKeyword. The selector already "
            "has permanent_types and color, and a zero/zero contribution can grant only the "
            "keyword. Prefer a Route A parser extension through this existing typed/runtime "
            "path before proposing a color- or creature-specific grant leaf. Its focused test "
            "owner is compiler_static_grant_tests.rs."
        )
    selector = root / "crates/vizier-content-magic-compiler/src/authoring.rs"
    if "nonbasic" in terms and selector.is_file():
        source = selector.read_text(encoding="utf-8")
        declaration = source.partition("pub struct StaticPermanentSelector")[2].partition("}")[0]
        if "basic" not in declaration.lower():
            facts.append(
                "At this pinned base StaticPermanentSelector has no basic/nonbasic field. "
                "StaticBasicLandType can reuse the land-type operation, but matching all and "
                "only nonbasic lands requires a reusable typed selector change. This is Route B "
                "with every serialization boundary, not Route A recognition. "
                "StaticPermanentSelector is a struct, not an enum: specify a neutral selector "
                "field such as basic_land: Option<bool> (None means unconstrained) and mirror it "
                "into StaticSelectorDefinition rather than inventing "
                "StaticPermanentSelector::NonbasicLands."
            )
            impacted = reference_files(root, "StaticPermanentSelector")
            if impacted:
                facts.append(
                    "StaticPermanentSelector constructor/reference census; include every concrete "
                    "file that the field addition actually changes:\n" + "\n".join(impacted)
                )
            runtime = reference_files(root, "StaticSelectorDefinition")
            if runtime:
                facts.append(
                    "StaticSelectorDefinition catalog/runtime census; use these to name exact "
                    "lowering, codec, hash, validation, and runtime owners:\n" + "\n".join(runtime)
                )
    return facts


def classification_contract() -> str:
    return """Route A: source recognition only; existing typed IR/runtime/codec meaning.
Route B: one reusable typed leaf and every serialization boundary below.
Route C: characterize and replace an overly narrow typed owner, including every boundary.
Route D/E: needs_review; no patch proposal.

A single Oracle identity is indivisible. If its clauses use several existing typed owners but
need no representation change, return one Route A compiler cluster with all narrow compiler
source domains. Return needs_review only when that one card needs multiple incompatible new
typed contracts; keep the whole card in remaining_clauses instead of proposing a card split.

Route A evidence names full-clause fictional-source exact-output and near-miss compiler tests,
an exact source-to-typed-to-rendered rules-text roundtrip, and canonical set tests. Route B/C
evidence also names compiler reachability, identity-independent foundation and runtime tests,
exact artifact and rules-text roundtrips, and canonical set tests. A typed representation change
must set every serialization flag true. A mixed cluster returns needs_review with exact card
partitions in remaining_clauses. Capability and source-domain IDs match [a-z0-9][a-z0-9.-]+.
Route A source ownership uses a narrow compiler.<domain> key, never generic compiler or oracle.
Rust tests use package::module::exact_test_name; compliance evidence uses case IDs, never paths.
Performance workloads use only existing harness IDs: o2, u100, l200, t500, p32, ptap, c4,
or x. A Route B/C proposal touching state/characteristics.rs or game/lingering_static.rs must
name l200. Other workloads are optional unless the affected owner maps to them; never invent a name.
Route B/C must propose a paired identity-independent foundation .mtg/.check case and name its
case ID under foundation_cases. Existing regression cases may supplement, but cannot replace it.
Recognition and near-miss tests belong in compiler_tests; exact source-to-render or artifact
roundtrips belong in roundtrip_tests, and a completed route always names both categories.
For Route A, keep the render proof in the domain-specific compiler test module; do not create
or edit a shared rules-text test hotspot when the renderer implementation is unchanged.
Real package names include vizier-content-magic-compiler, vizier-content-magic, vizier-rules,
and vizier-magic. For example: vizier-content-magic-compiler::compiler_activated_tests::fictional_source_name.
Dependencies are concrete job IDs, not prose. A reusable contract must not fix a mana cost,
card name, or Oracle ID unless that value changes semantics. Never dispatch on identity."""


def discovery_terms(job: dict) -> list[str]:
    values: list[str] = []
    for value in job["cluster"].get("likely_primitives", []):
        values.append(value.rsplit("::", 1)[-1])
        values.extend(re.findall(r"[A-Z]?[a-z]+|[A-Z]+(?![a-z])", value))
    for value in job["cluster"].get("semantic_fragments", []):
        values.append(value.rsplit(":", 1)[-1])
    for value in job["cluster"].get("ability_clauses", []):
        values.extend(re.findall(r"[A-Za-z]{5,}", value))
    ignored = {
        "ability", "action", "cards", "control", "kind", "move", "object", "oracle",
        "player", "proposal", "selection", "source", "spec", "target", "until", "zone",
    }
    result: list[str] = []
    for value in values:
        lowered = value.lower()
        if len(value) < 4 or lowered in ignored or lowered in result:
            continue
        result.append(lowered)
    return result[:18]


def ranked_files(
    directory: Path, root: Path, terms: list[str], active: frozenset[Path] | None = None
) -> list[Path]:
    if not directory.exists():
        return []
    scored: list[tuple[int, Path]] = []
    for path in directory.rglob("*"):
        if not path.is_file() or path.suffix not in {".rs", ".mtg", ".check"}:
            continue
        if path.suffix == ".rs" and active is not None and path not in active:
            continue
        try:
            value = path.read_text(encoding="utf-8")
        except UnicodeDecodeError:
            continue
        name = path.stem.lower()
        name_score = sum(term[:5] in name for term in terms if len(term) >= 5)
        content_score = sum(min(value.lower().count(term), 3) for term in terms)
        score = name_score * 100 + content_score
        if score:
            scored.append((score, path.relative_to(root)))
    return [path for _, path in sorted(scored, key=lambda item: (-item[0], item[1].as_posix()))]


def unique_paths(paths: list[Path]) -> list[Path]:
    seen: set[Path] = set()
    return [path for path in paths if not (path in seen or seen.add(path))]


def reference_files(root: Path, identifier: str) -> list[str]:
    crates = root / "crates"
    if not crates.is_dir():
        return []
    active = active_rust_files(crates)
    found = []
    for path in crates.rglob("*.rs"):
        if path not in active:
            continue
        try:
            if identifier in path.read_text(encoding="utf-8"):
                found.append(path.relative_to(root).as_posix())
        except UnicodeDecodeError:
            continue
    return sorted(found)[:32]


@lru_cache(maxsize=16)
def active_rust_files(crates: Path) -> frozenset[Path]:
    roots = [*crates.glob("*/src/lib.rs"), *crates.glob("*/src/main.rs")]
    roots.extend(crates.glob("*/src/bin/*.rs"))
    active: set[Path] = set()
    pending = list(roots)
    declaration = re.compile(
        r'(?:#\s*\[\s*path\s*=\s*"([^"]+)"\s*\]\s*)?'
        r'(?:pub(?:\([^)]*\))?\s+)?mod\s+([A-Za-z_][A-Za-z0-9_]*)\s*;'
    )
    # A file pulled in with include! is as much a part of its crate as a declared module, and this compiler
    # composes several that way. Following only `mod` called them inactive, and every tool that asks what a
    # crate contains then refused to touch them: on 2026-09-21 an investigation proposing a change to
    # compiler_static_tests.rs, which compiler_static_tail.rs includes, was rejected as an inactive module.
    inclusion = re.compile(r'include!\s*\(\s*"([^"]+)"\s*\)')
    while pending:
        path = pending.pop()
        if path in active or not path.is_file():
            continue
        active.add(path)
        try:
            source = path.read_text(encoding="utf-8")
        except UnicodeDecodeError:
            continue
        for explicit, name in declaration.findall(source):
            if explicit:
                candidates = [path.parent / explicit]
            else:
                base = path.parent if path.name in {"lib.rs", "main.rs", "mod.rs"} else path.parent / path.stem
                candidates = [base / f"{name}.rs", base / name / "mod.rs"]
            pending.extend(candidate for candidate in candidates if candidate.is_file())
        for target in inclusion.findall(source):
            included = path.parent / target
            if included.is_file():
                pending.append(included)
    return frozenset(active)


def matching_excerpt(path: Path, terms: list[str]) -> str:
    lines = path.read_text(encoding="utf-8").splitlines()
    lowered = "\n".join(lines).lower()
    frequency = {term: max(1, lowered.count(term)) for term in terms}
    matches = sorted(
        (
            (
                sum(1000 // frequency[term] for term in terms if term in line.lower()),
                index,
            )
            for index, line in enumerate(lines)
            if any(term in line.lower() for term in terms)
        ),
        key=lambda item: (-item[0], item[1]),
    )
    windows: list[tuple[int, int]] = []
    for _, index in matches:
        start = max(0, index - WINDOW_RADIUS)
        end = min(len(lines), index + WINDOW_RADIUS + 1)
        if any(start <= prior_end and end >= prior_start for prior_start, prior_end in windows):
            continue
        if len(windows) < MAX_WINDOWS_PER_FILE:
            windows.append((start, end))
        else:
            break
    windows.sort()
    output: list[str] = []
    for position, (start, end) in enumerate(windows):
        if position:
            output.append("...")
        output.extend(f"{index + 1}: {lines[index]}" for index in range(start, end))
    return "\n".join(output)


def result_skeleton(job: dict, decision: str, *, route: str | None = None) -> dict:
    completed = decision == "completed"
    route = route or job["route"]
    return {
        "contract": contract.RESULT_CONTRACT,
        "schema_version": 1,
        "job_id": job["job_id"],
        "decision": decision,
        "summary": "",
        "route": route,
        "capability_id": "",
        "implementation_kind": (
            "compiler-cluster"
            if completed and route == "A"
            else "typed-foundation"
            if completed
            else "review-only"
        ),
        "contract_spec": "",
        "existing_owner_paths": [],
        "source_domains": [] if completed else [f"review.{job['job_id'].replace('-', '.')}"],
        "proposed_changed_paths": [],
        "serialization": {key: False for key in sorted(contract.SERIALIZATION_KEYS)},
        "evidence": {
            "compiler_tests": [],
            "foundation_cases": [],
            "set_cases": [card["case_id"] for card in job["cards"]] if completed else [],
            "roundtrip_tests": [],
            "runtime_tests": [],
            "performance_workloads": [],
        },
        "dependencies": [],
        "remaining_clauses": [],
        "reason": "",
    }
