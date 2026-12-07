#!/usr/bin/env python3
"""Validation for route-aware isolated card-agent jobs and results."""

from __future__ import annotations

import json
import re
from pathlib import Path
from card_agent_profiles import FOUNDATION_EDIT, PROFILES


JOB_CONTRACT = "card-edit-job-v1"
RESULT_CONTRACT = "card-edit-result-v1"
COMPATIBILITY_SUFFIX = "\nAstra compatibility decision: "
JOB_KINDS = {
    "investigation",
    "parsed-consumer",
    "compiler-cluster",
    "typed-foundation",
    "discovery-repair",
    "migration",
}
# A discovery fix (design/discovery-fix-lane.md) repairs an engine or recipient fault a PlayerView sweep found.
# It assigns no card: the fault is a rule's, its source card is already supported, and the legacy fence admits
# only unimplemented cards. Its proof is the one foundation case its job declares, which the editor writes.
DISCOVERY_KIND = "discovery-repair"
DISCOVERY_SET = "XDS"   # no printed set; a card-less job's set_code
DISCOVERY_KEYS = {"issues", "class", "case_id", "case_path", "manifest", "source_cards", "base"}
# A migration packet (design/migration-lane.md) changes how supported behaviour is represented, never the
# behaviour: it assigns no card either. Its marker names exactly what it migrates; `subject` is the stable key
# its staging reservation and semantic claim use, so two packets never migrate the same thing.
MIGRATION_KIND = "migration"
MIGRATION_SET = "XMG"
# The lane's packet kinds. Only `template-unit` is planned yet; the others are part of the contract so their
# reports, claims and prompts can be built against it (card_agent_migration_planner).
MIGRATION_KINDS = ("template-unit", "text-form", "definition", "template")
MIGRATION_KEYS = {"kind", "subject", "unit", "exemplars", "exemplar_cases", "manifest", "report_digest", "base"}
MIGRATION_EXEMPLAR_KEYS = {"name", "oracle_id", "set"}
MIGRATION_EXEMPLARS = 12
# A `definition` migration's group (card_agent_migration_reports.consolidation_groups): the single-consumer
# variants it folds (`moved`), the generic owner they fold into (`target`), the Rust files that name them
# (`owners`) and whether the fold is representation-only. Only a representation-only group is admissible: one
# that changes an encoding waits for a declared format step (design/migration-lane.md, "Owner decisions").
DEFINITION_GROUP_KEYS = {"kind", "moved", "target", "owners", "representation_only"}
DEFINITION_ENUMS = {"effect_spec": "EffectSpec", "action_kind": "ActionKind"}
DEFINITION_SOURCES = {"effect_spec": "crates/vizier-content-magic-compiler/src/ability_spec.rs",
                      "action_kind": "crates/vizier-rules/src/model.rs"}
DEFINITION_VARIANT = re.compile(r"[A-Z][A-Za-z0-9]*")
# Card-less kinds reserve their marker's key instead of cards and promote nothing.
CARDLESS_KINDS = frozenset({DISCOVERY_KIND, MIGRATION_KIND})
CARDLESS_SETS = frozenset({DISCOVERY_SET, MIGRATION_SET})
IMPLEMENTATION_KINDS = JOB_KINDS - {"investigation"}
ROUTES = {"A", "B", "C", "D", "E"}
PERFORMANCE_WORKLOADS = {"o2", "u100", "l200", "t500", "p32", "ptap", "c4", "x"}
ORACLE_ID = re.compile(r"^[0-9a-f]{8}(?:-[0-9a-f]{4}){3}-[0-9a-f]{12}$")
JOB_ID = re.compile(r"^[a-z0-9][a-z0-9-]{2,95}$")
SET_CODE = re.compile(r"^[A-Z0-9]{3}$")
# An implementation job's bounds: cards (an investigation reads six), declared set cases and foundation
# cases, the cases a completed result names, and exact granted paths.
IMPLEMENTATION_CARDS = 8
EVIDENCE_ITEMS = 24
RESULT_CASES = 32
GRANT_PATHS = 48

COMMON_JOB_KEYS = {
    "contract",
    "schema_version",
    "job_id",
    "base_ref",
    "set_code",
    "job_kind",
    "route",
    "delivery_scope",
    "cards",
    "examples",
}
INVESTIGATION_KEYS = COMMON_JOB_KEYS | {"cluster", "questions"}
IMPLEMENTATION_KEYS = COMMON_JOB_KEYS | {
    "capability_id",
    "contract_spec",
    "claims",
    "path_grant",
    "evidence",
    "dependencies",
}
CARD_KEYS = {
    "name",
    "oracle_id",
    "case_id",
    "case_path",
    "proof",
    "source",
    "blockers",
}
SOURCE_KEYS = {
    "set",
    "collector_number",
    "mana_cost",
    "type_line",
    "oracle_text",
    "power",
    "toughness",
    "keywords",
}

INVESTIGATION_RESULT_KEYS = {
    "contract",
    "schema_version",
    "job_id",
    "decision",
    "summary",
    "route",
    "capability_id",
    "implementation_kind",
    "contract_spec",
    "existing_owner_paths",
    "source_domains",
    "proposed_changed_paths",
    "serialization",
    "evidence",
    "dependencies",
    "remaining_clauses",
    "reason",
}
IMPLEMENTATION_RESULT_KEYS = {
    "contract",
    "schema_version",
    "job_id",
    "decision",
    "summary",
    "case_ids",
    "test_filters",
    "changed_semantics",
    "changed_serialization",
    "remaining_clauses",
    "commit_message",
    "reason",
}

SERIALIZATION_KEYS = {
    "representation_change",
    "semantic_hash",
    "artifact_codec",
    "rules_text_renderer",
    "rules_text_decoder",
    "version_migration",
}
# The delegated foundation authority uses this same existing vocabulary.
SERIALIZED_BOUNDARIES = frozenset({
    "typed-ir", "semantic-hash", "artifact-codec", "state-schema", "snapshot-codec",
    "event-codec", "version-migration", "rules-text-renderer", "rules-text-decoder",
})
# The paths each serialized boundary owns: the versioned formats of policy/compatibility-versions.json and
# the crates and schemas that encode them. A candidate whose diff touches one must have claimed a boundary
# that owns it. A card packet claims none, so its editor returns needs_foundation naming the family whose
# registry entry lists the boundary (policy/proven-features.json `boundaries`), and the family's foundation
# packet, which claims the boundary and carries a compatibility decision, makes the change. Harvest packet
# corpus-ev-7c96db31 (2026-09-26) added wire enum kinds for hybrid mana under empty claims; its integrator
# spent a third of its round registering them and moving both public versions to 42.
#
# An owner ending in `/` owns everything under it except `_tests.rs` files, which cannot change a format.
# typed-ir, rules-text-renderer and rules-text-decoder own no paths: every card packet edits their owners
# (vizier-rules model, vizier-content-magic rules text) to add a construct, so the diff cannot tell a boundary
# change from one; those claims stay with the result contract and the foundation authority.
#
# The table is policy/serialized-boundaries.json, which also names the compatibility-ledger constants a
# change to each boundary must move (card_agent_serialized_admission.require_obligations).
def _boundary_paths():
    from card_agent_serialized_admission import paths
    return paths()


BOUNDARY_PATHS = _boundary_paths()


# A packet review record that applied this rule says so under this key (`card-packet-review-v1`). The handoff
# repeats the rule only under a review that saw it: a candidate reviewed before the rule's runtime is
# grandfathered with a `boundary-grandfathered` history row instead of a refusal, and a review that started at
# or after BOUNDARY_RULE_SINCE (runtime a79300327d, 2026-09-26 19:31 UTC) without the attestation is refused.
# Batch 6c2813f2 froze corpus-cap-9e346f8e, reviewed and frozen under the old rules, and blocked at the handoff.
BOUNDARY_CHECK = "boundary_check"
BOUNDARY_RULE_SINCE = 1790451060.0


def boundary_owners(path: str) -> tuple[str, ...]:
    """The serialized boundaries that own `path`, sorted; empty for a path no boundary owns."""
    if path.endswith("_tests.rs"):
        return ()
    return tuple(sorted(boundary for boundary, owners in BOUNDARY_PATHS.items()
                        if any(path == owner or owner.endswith("/") and path.startswith(owner) for owner in owners)))


def undeclared_boundary_paths(changed, claimed) -> dict[str, tuple[str, ...]]:
    """{changed path: its owning boundaries} for every path no claimed boundary owns."""
    claimed = set(claimed)
    found = {}
    for path in sorted(set(changed)):
        owners = boundary_owners(path)
        if owners and not claimed.intersection(owners):
            found[path] = owners
    return found


def boundary_families(boundaries, cards=()) -> list[str]:
    """Registered families whose foundation changes one of `boundaries`: those a card of `cards` names, or all."""
    from card_agent_proven_features import features, named
    boundaries = set(boundaries)
    owners = sorted(entry["name"] for entry in features() if boundaries.intersection(entry.get("boundaries") or ()))
    printed = set()
    for card in cards:
        printed.update(named(card.get("source") or card))
    return [name for name in owners if name in printed] or owners


def require_declared_boundaries(changed, job) -> None:
    """Refuse a candidate whose diff touches serialized-boundary paths its job does not claim.

    The editor's `check`, its `audit`, the packet review's same commands and the handoff proof all apply this
    one rule, so an editor sees the refusal first and nothing downstream can complete what it refused. An
    open-authority foundation (`card_agent_serialized_admission.open_authority`) claims what its diff changes.
    """
    from card_agent_serialized_admission import effective
    claimed = effective(job, changed)
    found = undeclared_boundary_paths(changed, claimed)
    if not found:
        return
    boundaries = sorted({boundary for owners in found.values() for boundary in owners})
    from card_agent_serialized_admission import INTEGRATOR_VERSIONED
    # Any job, not only an open-authority foundation: no packet moves these versions, so no foundation can own the
    # change. Card packet corpus-ev-20c37a0d (2026-10-07) bumped them for a new face field, read the general message
    # below and returned needs_foundation; its encoding belonged in artifact/ with the versions left at base.
    if set(boundaries) <= INTEGRATOR_VERSIONED:
        lines = [f"  {path} ({', '.join(owners)})" for path, owners in found.items()]
        raise ValueError(
            "candidate changes serialized-boundary paths whose versions are the integrator's:\n" + "\n".join(lines)
            + "\nThe cardpack artifact versions (" + ", ".join(boundaries) + ") are moved by the integrator for "
            "each batch when it recompiles the packs; a version bump here makes every checked-in .vzc fail to "
            "load. Leave these files at their base: put an encoding change in a file no boundary owns.")
    families = boundary_families(boundaries, job.get("cards") or [])
    lines = [f"  {path} ({', '.join(owners)})" for path, owners in found.items()]
    raise ValueError(
        "candidate changes serialized-boundary paths the job does not claim:\n" + "\n".join(lines)
        + "\nThe job claims " + (", ".join(claimed) if claimed else "no serialized boundary")
        + "; a change to " + ", ".join(boundaries) + " belongs to a foundation packet that claims it and "
        "carries a compatibility decision. A completed result is refused while these paths differ from the "
        "base: return needs_foundation naming the family"
        + (f" ({', '.join(families)})" if families else "") + " whose foundation claims the boundary.")


EVIDENCE_KEYS = {
    "compiler_tests",
    "foundation_cases",
    "set_cases",
    "roundtrip_tests",
    "runtime_tests",
    "performance_workloads",
}
CLAIM_KEYS = {"semantic", "source_domains", "serialized_boundaries"}
PATH_GRANT_KEYS = {"exact", "required", "max_changed_files"}
# An open grant also lets the editor create or change anything under these
# roots. Conflicts with other work are resolved when candidates integrate.
# proto/ is the state-schema boundary's: the serialized-boundary rule
# (`require_declared_boundaries`) still refuses a change there from a job without
# that claim or open boundary authority, and holds one with it to the boundary's
# version, migration and additive-proto obligations. Exert's foundation
# corpus-fnd-df0f2d86 (2026-10-01) needed the compliance test protocol, and a
# grant naming files one at a time cannot hold all 24 protocol files.
OPEN_GRANT_ROOTS = ("compliance/", "crates/", "fixtures/", "proto/")
# A layout-level foundation touches every owner of the rule: the meld foundation corpus-fnd-22ee9e3d
# (2026-10-11) had 253 changed files after six one-hour attempts (78 in vizier-magic, 60 in the content compiler,
# 40 foundation cases), could add no case file within 256 and lost an attempt to refused retention. One step up.
OPEN_GRANT_MAX_FILES = 512
# A native class job (`native_class`) runs no model: its editor generates its cards' cases from admitted
# templates, so its size costs build time, not a model's context. On 2026-09-24 the owner raised its bounds
# to 16 cards, each allowed what the four-card class packets had under the bounds above: six set cases, six
# foundation cases and eight cases in the result. Its grant is a case pair per set case, a support shard per
# card and an evidence file per touched set (at most one a card), capped at the largest grant any job holds.
# Every other job, a model review of a class packet included, keeps the bounds above.
CLASS_CARDS = 16
CLASS_SET_CASES = 6 * CLASS_CARDS
CLASS_FOUNDATION_CASES = 6 * CLASS_CARDS
CLASS_RESULT_CASES = 8 * CLASS_CARDS


def class_grant_paths(cards: int, set_cases: int, sets: int) -> int:
    """The exact paths a class job over `cards` cards, `set_cases` cases and `sets` sets may be granted."""
    return 2 * set_cases + cards + sets


CLASS_GRANT_PATHS = min(OPEN_GRANT_MAX_FILES, class_grant_paths(CLASS_CARDS, CLASS_SET_CASES, CLASS_CARDS))


def native_class(job: dict) -> bool:
    """Whether a job takes the native class bounds (card_agent_class_assignment.native)."""
    from card_agent_class_assignment import native
    return job.get("job_kind") == "parsed-consumer" and native(job)


def card_set(card: dict) -> str:
    """The set whose case and support records this card updates.

    A packet may gather a feature's cards from the whole corpus, so each card
    carries its own set in `source.set`: its case is
    `compliance/cases/sets/<SET>/<slug>.mtg` with ID `set.<SET>.<slug>`, and
    its support shard and playtest evidence belong to that set. A job's
    `set_code` is its first card's set, which is every card's set in a job
    planned one set at a time.
    """
    return card["source"]["set"]


def job_sets(job: dict) -> list[str]:
    """Every set a job's cards update, sorted."""
    return sorted({card_set(card) for card in job["cards"]})


def cards_by_set(job: dict) -> dict[str, list[dict]]:
    """A job's cards grouped under their own sets, in set order, each keeping job order."""
    grouped: dict[str, list[dict]] = {}
    for card in job["cards"]:
        grouped.setdefault(card_set(card), []).append(card)
    return {code: grouped[code] for code in sorted(grouped)}


def case_set(case_id: str) -> str | None:
    """The set a `set.<SET>.<slug>` case belongs to; None for any other case."""
    parts = case_id.split(".")
    if len(parts) >= 3 and parts[0] == "set" and SET_CODE.fullmatch(parts[1]):
        return parts[1]
    return None


def grant_allows(grant: dict, path: str) -> bool:
    """Exact paths, plus anything under an open grant's roots."""
    return path in grant["exact"] or any(path.startswith(root) for root in grant.get("roots", ()))


def parse_job(value: object) -> dict:
    if not isinstance(value, dict):
        raise ValueError("card-edit job must be an object")
    kind = value.get("job_kind")
    expected_keys = INVESTIGATION_KEYS if kind == "investigation" else IMPLEMENTATION_KEYS
    if 'template_generation' in value:
        if kind != 'parsed-consumer':
            raise ValueError('template generation requires a parsed-consumer assignment')
        expected_keys = expected_keys | {'template_generation'}
    if 'registration' in value:
        # A discovered family's foundation carries the entry it registers (card_agent_foundation_family).
        if kind != 'typed-foundation':
            raise ValueError('a registration belongs to a family foundation assignment')
        expected_keys = expected_keys | {'registration'}
    if kind == DISCOVERY_KIND:
        expected_keys = expected_keys | {"discovery"}
    elif "discovery" in value:
        raise ValueError("a discovery marker belongs to a discovery-repair assignment")
    if kind == MIGRATION_KIND:
        expected_keys = expected_keys | {"migration"}
    elif "migration" in value:
        raise ValueError("a migration marker belongs to a migration assignment")
    if set(value) - {"execution_profile"} != expected_keys:
        raise ValueError(f"{kind or 'unknown'} job has invalid keys")
    if value.get("contract") != JOB_CONTRACT or value.get("schema_version") != 1:
        raise ValueError("unsupported card-edit job contract")
    if kind not in JOB_KINDS:
        raise ValueError("unsupported card-edit job kind")
    profile = value.get("execution_profile", "luna-edit")
    # A job names its role; which executor serves that role is deployment
    # policy, resolved at launch. Parsing never reads the bindings file.
    if profile not in PROFILES:
        raise ValueError(f"unknown execution profile: {profile}")
    if profile in {"astra-review", "astra-supervise"}:
        raise ValueError(f"{profile} uses a read-only review contract, not a card-edit job")
    if profile != "luna-edit" and kind == "investigation":
        raise ValueError("Astra investigations use a subsystem review task")
    if JOB_ID.fullmatch(value["job_id"]) is None:
        raise ValueError("invalid job_id")
    if not isinstance(value["base_ref"], str) or not 1 <= len(value["base_ref"]) <= 200:
        raise ValueError("invalid base_ref")
    if SET_CODE.fullmatch(value["set_code"]) is None:
        raise ValueError("invalid set_code")
    validate_route(kind, value["route"], value["delivery_scope"])
    if kind == DISCOVERY_KIND:
        validate_discovery(value)
    elif kind == MIGRATION_KIND:
        validate_migration(value)
    else:
        validate_cards(value["cards"], value["set_code"], implementation=kind != "investigation",
                       maximum=CLASS_CARDS if native_class(value) else None)
    if kind == "investigation" and len(job_sets(value)) != 1:
        raise ValueError("an investigation reads one set")
    validate_paths(value["examples"], "examples", maximum=8)
    if kind == "investigation":
        validate_investigation(value)
    else:
        validate_implementation(value)
    if 'registration' in value:
        from card_agent_foundation_family import validate_registration
        validate_registration(value)
    if (profile == FOUNDATION_EDIT and kind not in {"typed-foundation", MIGRATION_KIND}
            and not value["path_grant"].get("roots")):
        # Its lane contract carries the foundation and open-grant prompts only.
        raise ValueError(f"{FOUNDATION_EDIT} edits typed-foundation or open-grant packets")
    return value


def validate_discovery(job: dict) -> None:
    """A discovery fix: no card, an open grant, no boundary claim, and exactly the case it must add."""
    value = job.get("discovery")
    if job["cards"] != [] or job["set_code"] != DISCOVERY_SET:
        raise ValueError("a discovery fix assigns no card and uses the discovery set code")
    if not isinstance(value, dict) or set(value) != DISCOVERY_KEYS:
        raise ValueError("discovery marker has invalid keys")
    if (not isinstance(value["issues"], list) or not 1 <= len(value["issues"]) <= 8
            or any(not isinstance(issue, str) or not re.fullmatch(r"[0-9a-f]{64}", issue) for issue in value["issues"])
            or len(set(value["issues"])) != len(value["issues"])):
        raise ValueError("discovery marker needs one to eight exact intake issue IDs")
    if not isinstance(value["class"], str) or not re.fullmatch(r"[0-9a-f]{12}", value["class"]):
        raise ValueError("discovery marker needs its cause class")
    case_id, path = value["case_id"], value["case_path"]
    if case_id != f"foundation.discovery.{value['class']}" or path != f"compliance/cases/foundation/discovery/{value['class']}.mtg":
        raise ValueError("a discovery fix proves itself with its class's foundation case")
    if not isinstance(value["manifest"], str) or not value["manifest"].startswith("/") or len(value["manifest"]) > 500:
        raise ValueError("discovery marker needs the frozen manifest's absolute path")
    if not isinstance(value["base"], str) or not re.fullmatch(r"[0-9a-f]{40}", value["base"]) or value["base"] != job["base_ref"]:
        raise ValueError("discovery marker must name the job's base")
    validate_strings(value["source_cards"], "discovery source cards", maximum=8)
    if job["evidence"]["foundation_cases"] != [case_id] or job["evidence"]["set_cases"]:
        raise ValueError("a discovery fix declares exactly its own foundation case")
    if job["claims"]["serialized_boundaries"]:
        raise ValueError("a discovery fix claims no serialized boundary; return needs_foundation instead")
    if not job["path_grant"].get("roots") or path not in job["path_grant"]["required"]:
        raise ValueError("a discovery fix holds an open grant that requires its case")
    # Luna edits it (owner, 2026-10-04); the packet reviewer finishes it on a copy that names its own profile.
    if job.get("execution_profile", "luna-edit") not in {"luna-edit", "opus-packet-review"}:
        raise ValueError("a discovery fix runs on the Luna editor and the packet reviewer")


def migration_subject(kind: str, unit: str) -> str:
    """The stable 12-hex key of what a migration packet migrates: its kind and its unit, not its base."""
    import hashlib
    return hashlib.sha256(json.dumps([kind, unit]).encode()).hexdigest()[:12]


def definition_group(group: dict) -> dict:
    """The marker's `group`: the report's consolidation group reduced to what the contract and the acceptance
    read, so the frozen job says exactly what folds into what."""
    return {"kind": group["kind"],
            "moved": [{"variant": row["variant"], "consumers": list(row["consumers"])} for row in group["moved"]],
            "target": group["target"]["variant"], "owners": list(group["owners"]),
            "representation_only": bool(group["encoding"]["representation_only"])}


def validate_definition_group(value: object) -> None:
    """A definition's group: one enum's single-consumer variants folding into a different member of it,
    representation only, with the enum's source among the owners."""
    if not isinstance(value, dict) or set(value) != DEFINITION_GROUP_KEYS:
        raise ValueError("definition group has invalid keys")
    if value["kind"] not in DEFINITION_ENUMS:
        raise ValueError("definition group names an unknown definition kind")
    moved = value["moved"]
    if (not isinstance(moved, list) or not 1 <= len(moved) <= 8
            or any(not isinstance(row, dict) or set(row) != {"variant", "consumers"}
                   or not isinstance(row["variant"], str) or DEFINITION_VARIANT.fullmatch(row["variant"]) is None
                   or not isinstance(row["consumers"], list) or not 1 <= len(row["consumers"]) <= 8
                   or any(not isinstance(name, str) or not 1 <= len(name) <= 200 for name in row["consumers"])
                   for row in moved)
            or len({row["variant"] for row in moved}) != len(moved)):
        raise ValueError("definition group needs one to eight exact single-consumer variants with their consumers")
    target = value["target"]
    if (not isinstance(target, str) or DEFINITION_VARIANT.fullmatch(target) is None
            or target in {row["variant"] for row in moved}):
        raise ValueError("definition group needs a generic owner distinct from the moved variants")
    validate_paths(value["owners"], "definition owners", minimum=1, maximum=GRANT_PATHS)
    if DEFINITION_SOURCES[value["kind"]] not in value["owners"]:
        raise ValueError("definition owners include the enum's source")
    if value["representation_only"] is not True:
        raise ValueError("a definition migration folds a representation-only group; an encoding change waits "
                         "for a declared format step (return needs_foundation)")


def validate_migration(job: dict) -> None:
    """A migration packet: no card, an open grant, no boundary claim, and a marker naming exactly its unit."""
    value = job.get("migration")
    if job["cards"] != [] or job["set_code"] != MIGRATION_SET:
        raise ValueError("a migration assigns no card and uses the migration set code")
    if not isinstance(value, dict) or value.get("kind") not in MIGRATION_KINDS:
        raise ValueError("unknown migration kind")
    # A conversion (`template`) carries its exact outputs, as a class packet carries its descriptor; a
    # definition carries its consolidation group.
    extra = {"template": {"conversion"}, "definition": {"group"}}.get(value["kind"], set())
    if set(value) != MIGRATION_KEYS | extra:
        raise ValueError("migration marker has invalid keys")
    if not isinstance(value["unit"], str) or not 1 <= len(value["unit"]) <= 500:
        raise ValueError("migration marker needs its unit")
    if value["subject"] != migration_subject(value["kind"], value["unit"]):
        raise ValueError("migration subject must be its kind and unit's key")
    exemplars = value["exemplars"]
    if (not isinstance(exemplars, list) or not 1 <= len(exemplars) <= MIGRATION_EXEMPLARS
            or any(not isinstance(card, dict) or set(card) != MIGRATION_EXEMPLAR_KEYS
                   or not isinstance(card["name"], str) or not 1 <= len(card["name"]) <= 200
                   or not isinstance(card["oracle_id"], str) or ORACLE_ID.fullmatch(card["oracle_id"]) is None
                   or not isinstance(card["set"], str) or SET_CODE.fullmatch(card["set"]) is None
                   for card in exemplars)
            # A conversion's exemplars are one card's printings: distinct by Oracle ID and set.
            or len({(card["oracle_id"], card["set"]) for card in exemplars}) != len(exemplars)):
        raise ValueError(f"migration marker needs one to {MIGRATION_EXEMPLARS} exact exemplar cards")
    validate_paths(value["exemplar_cases"], "migration exemplar cases", maximum=48)
    if any(not path.startswith("compliance/cases/sets/") for path in value["exemplar_cases"]):
        raise ValueError("migration exemplar cases are set cases")
    if not isinstance(value["manifest"], str) or not value["manifest"].startswith("/") or len(value["manifest"]) > 500:
        raise ValueError("migration marker needs the frozen manifest's absolute path")
    if not isinstance(value["report_digest"], str) or not re.fullmatch(r"[0-9a-f]{64}", value["report_digest"]):
        raise ValueError("migration marker needs its report's digest")
    if not isinstance(value["base"], str) or not re.fullmatch(r"[0-9a-f]{40}", value["base"]) or value["base"] != job["base_ref"]:
        raise ValueError("migration marker must name the job's base")
    claim = f"migration:{value['kind']}:{value['subject']}"
    if claim not in job["claims"]["semantic"]:
        raise ValueError("a migration claims its kind and subject")
    if job["claims"]["serialized_boundaries"]:
        raise ValueError("a migration changes no serialized boundary; return needs_foundation instead")
    # Template units set a shared shape later conversions build on: the foundation editor takes them (owner,
    # 2026-10-14, design/migration-lane.md "Workers"); the packet reviewer may finish one on a copy. A
    # conversion runs no model at all, and its role keeps it off the model reviewers (card_agent_migration_conversion).
    # A text form moves clauses between recognizers without changing a program: Luna edits it under an exact
    # grant (design/migration-lane.md "One lane, four packet kinds").
    editor = "luna-edit" if value["kind"] == "text-form" else "sol-foundation-edit"
    if job.get("execution_profile", "luna-edit") not in {editor, "opus-packet-review"}:
        raise ValueError(f"a {value['kind']} migration runs on {editor}")
    if value["kind"] == "template":
        from card_agent_migration_conversion import validate
        validate(job)
    elif value["kind"] == "text-form":
        if job["path_grant"].get("roots") or not job["path_grant"]["required"]:
            raise ValueError("a text-form migration holds an exact grant over the form's owners")
    elif not job["path_grant"].get("roots"):
        raise ValueError("a migration holds an open grant")
    if value["kind"] == "definition":
        # A fold changes every constructor, match and hash adapter of its variants, which the report's search
        # predicts but cannot enumerate, so Sol holds an open grant whose exact list names the owners it found
        # and whose required path is the enum's source: every fold changes it (card_agent_migration_planner).
        validate_definition_group(value["group"])
        source = DEFINITION_SOURCES[value["group"]["kind"]]
        if (job["path_grant"]["required"] != [source] or not set(value["group"]["owners"]) <= set(job["path_grant"]["exact"])):
            raise ValueError("a definition migration requires the enum's source and is granted the group's owners")


def exclusive_keys(job: dict) -> list[str]:
    """The staging reservation keys a packet holds: its cards, or a card-less packet's marker key."""
    keys = ["oracle:" + card["oracle_id"] for card in job["cards"]]
    if job.get("job_kind") == DISCOVERY_KIND:
        keys.append("discovery:" + job["discovery"]["class"])
    elif job.get("job_kind") == MIGRATION_KIND:
        keys.append(f"migration:{job['migration']['kind']}:{job['migration']['subject']}")
    return keys


def cardless(job: dict) -> bool:
    """Whether a packet assigns no card by contract: a discovery fix or a migration."""
    return job.get("job_kind") in CARDLESS_KINDS and not job.get("cards")


def validate_route(kind: str, route: object, scope: object) -> None:
    if route not in ROUTES:
        raise ValueError("invalid route")
    expected = {
        "parsed-consumer": ({"A"}, {"card-local"}),
        "compiler-cluster": ({"A"}, {"card-local", "engine-local"}),
        "typed-foundation": ({"B", "C"}, {"engine-local"}),
        "discovery-repair": ({"B"}, {"engine-local"}),
        "migration": ({"B"}, {"engine-local"}),
        "investigation": (ROUTES, {"review"}),
    }[kind]
    if route not in expected[0] or scope not in expected[1]:
        raise ValueError(f"{kind} does not accept Route {route} / {scope}")


def validate_cards(cards: object, set_code: str, *, implementation: bool, maximum: int | None = None) -> None:
    """Each card's case belongs to its own set (`card_set`); the job's set is its first card's."""
    maximum = maximum or (IMPLEMENTATION_CARDS if implementation else 6)
    if not isinstance(cards, list) or not 1 <= len(cards) <= maximum:
        raise ValueError(f"job requires one to {maximum} cards")
    oracle_ids: list[str] = []
    for card in cards:
        if not isinstance(card, dict) or set(card) != CARD_KEYS:
            raise ValueError("card has invalid keys")
        if not isinstance(card["name"], str) or not 1 <= len(card["name"]) <= 200:
            raise ValueError("card has invalid name")
        if ORACLE_ID.fullmatch(card["oracle_id"]) is None:
            raise ValueError("card has invalid Oracle ID")
        oracle_ids.append(card["oracle_id"])
        source = card["source"]
        if not isinstance(source, dict) or set(source) != SOURCE_KEYS:
            raise ValueError("card source has invalid keys")
        code = source["set"]
        if not isinstance(code, str) or SET_CODE.fullmatch(code) is None:
            raise ValueError("card source names no valid set")
        if not isinstance(source["oracle_text"], str):
            raise ValueError("card source has invalid Oracle text")
        if not card["case_id"].startswith(f"set.{code}."):
            raise ValueError("card case ID does not belong to the card's set")
        expected_root = f"compliance/cases/sets/{code}/"
        if not card["case_path"].startswith(expected_root) or not card["case_path"].endswith(".mtg"):
            raise ValueError("card case path does not belong to the card's set")
        if not isinstance(card["proof"], str) or not 1 <= len(card["proof"]) <= 700:
            raise ValueError("card needs one bounded behavior proof")
        if not isinstance(card["blockers"], list) or len(card["blockers"]) > 12:
            raise ValueError("card blockers are invalid")
    if len(oracle_ids) != len(set(oracle_ids)):
        raise ValueError("job Oracle IDs must be unique")
    if cards[0]["source"]["set"] != set_code:
        raise ValueError("a job's set is its first card's set")


def validate_investigation(job: dict) -> None:
    cluster = job["cluster"]
    required = {"rank", "semantic_fragments", "ability_clauses", "likely_primitives"}
    if not isinstance(cluster, dict) or set(cluster) != required:
        raise ValueError("investigation cluster has invalid keys")
    if not isinstance(cluster["rank"], int) or cluster["rank"] < 1:
        raise ValueError("investigation cluster rank is invalid")
    for key in required - {"rank"}:
        validate_strings(cluster[key], key, maximum=32)
    validate_strings(job["questions"], "questions", minimum=1, maximum=8)


def validate_implementation(job: dict) -> None:
    if not isinstance(job["capability_id"], str) or not re.fullmatch(
        r"[a-z0-9][a-z0-9.-]{2,95}", job["capability_id"]
    ):
        raise ValueError("invalid capability_id")
    validate_contract_spec(job)
    claims = job["claims"]
    if not isinstance(claims, dict) or set(claims) != CLAIM_KEYS:
        raise ValueError("implementation claims have invalid keys")
    semantic_minimum = 0 if job["job_kind"] == "parsed-consumer" else 1
    validate_strings(
        claims["semantic"], "semantic claims", minimum=semantic_minimum, maximum=16
    )
    validate_strings(claims["source_domains"], "source-domain claims", minimum=1, maximum=16)
    # A delegated foundation can cross every supported boundary in one packet.
    # Capacity is not authority: admission still validates the exact decision.
    boundary_limit = len(SERIALIZED_BOUNDARIES) if (
        job.get("execution_profile") == "astra-implement"
        and job["job_kind"] == "typed-foundation") else 8
    validate_strings(claims["serialized_boundaries"], "serialized-boundary claims", maximum=boundary_limit)
    grant = job["path_grant"]
    if not isinstance(grant, dict) or not PATH_GRANT_KEYS <= set(grant) or set(grant) - PATH_GRANT_KEYS - {"roots"}:
        raise ValueError("path grant has invalid keys")
    roots = grant.get("roots")
    if roots is not None and (not isinstance(roots, list) or not roots or roots != sorted(set(roots))
                              or not set(roots) <= set(OPEN_GRANT_ROOTS)):
        raise ValueError("open path grant roots must be a sorted subset of " + ", ".join(OPEN_GRANT_ROOTS))
    # Cross-boundary IR repairs touch each typed constructor and codec owner.
    # Admission still requires an exact owner or delegated foundation manifest.
    native = native_class(job)
    path_limit = 96 if (job.get("execution_profile") == "astra-implement"
                        and job["job_kind"] == "typed-foundation"
                        and claims["serialized_boundaries"]) else CLASS_GRANT_PATHS if native else GRANT_PATHS
    validate_paths(grant["exact"], "path grant", minimum=1, maximum=path_limit)
    validate_paths(grant["required"], "required paths", minimum=1, maximum=path_limit)
    if not set(grant["required"]).issubset(grant["exact"]):
        raise ValueError("required paths exceed the exact path grant")
    file_limit = OPEN_GRANT_MAX_FILES if roots else path_limit
    if not isinstance(grant["max_changed_files"], int) or not 1 <= grant["max_changed_files"] <= file_limit:
        raise ValueError("invalid changed-file limit")
    if not roots and grant["max_changed_files"] > len(grant["exact"]):
        raise ValueError("changed-file limit exceeds exact path grant")
    evidence = job["evidence"]
    if not isinstance(evidence, dict) or set(evidence) != EVIDENCE_KEYS:
        raise ValueError("implementation evidence has invalid keys")
    limits = {"set_cases": CLASS_SET_CASES, "foundation_cases": CLASS_FOUNDATION_CASES} if native else {}
    for key in EVIDENCE_KEYS:
        validate_strings(evidence[key], key, maximum=limits.get(key, EVIDENCE_ITEMS))
    if job["job_kind"] in CARDLESS_KINDS:
        pass   # no card, so no set case; validate_discovery requires its one foundation case
    elif not evidence["set_cases"]:
        raise ValueError("implementation job requires canonical set evidence")
    expected_set_cases = sorted(card["case_id"] for card in job["cards"])
    if 'template_generation' in job:
        from card_agent_class_assignment import validate
        validate(job)
    elif job["job_kind"] == MIGRATION_KIND:
        pass   # a conversion's set evidence is its outputs' cases (card_agent_migration_conversion.validate)
    elif sorted(evidence["set_cases"]) != expected_set_cases:
        raise ValueError("implementation set evidence must cover every assigned card")
    # A reviewed Route B/C contract names its tests in advance. An open-grant
    # foundation builds a rule nobody has designed yet, so its editor writes the
    # tests and foundation cases, and the registry entry it must add cites them
    # (card_agent_foundation_family); check runs them and review requires them.
    declared = job["job_kind"] == "compiler-cluster" or not roots
    if declared and job["job_kind"] in {"compiler-cluster", "typed-foundation"}:
        for key in ("compiler_tests", "roundtrip_tests"):
            if not evidence[key]:
                raise ValueError(f"{job['job_kind']} job requires {key}")
    if declared and job["job_kind"] == "typed-foundation":
        for key in ("foundation_cases", "runtime_tests"):
            if not evidence[key]:
                raise ValueError(f"typed-foundation job requires {key}")
    validate_evidence_names(evidence)
    validate_strings(job["dependencies"], "dependencies", maximum=16)
    validate_serialization_evidence(job)


def validate_contract_spec(job: dict) -> None:
    spec = job["contract_spec"]
    if isinstance(spec, str) and 1 <= len(spec) <= 4000:
        return  # Preserve existing bounded contracts and their retained bytes.
    if (isinstance(spec, str) and job.get("execution_profile") == "astra-implement"
            and job["job_kind"] == "typed-foundation"
            and isinstance(job.get("claims"), dict) and job["claims"].get("serialized_boundaries")):
        authored, marker, encoded = spec.rpartition(COMPATIBILITY_SUFFIX)
        if marker and 1 <= len(authored) <= 4000:
            try:
                decision = json.loads(encoded)
            except ValueError:
                pass
            else:
                if encoded == json.dumps(decision, sort_keys=True, separators=(",", ":")):
                    from card_agent_foundation_authority import validate_schema
                    # The decision can cover several replacements. Their shared
                    # authorizer still checks exact claims and declared proofs.
                    validate_schema(decision)
                    return
    raise ValueError("implementation job needs a bounded typed contract")


def validate_serialization_evidence(job: dict) -> None:
    boundaries = set(job["claims"]["serialized_boundaries"])
    representation_change = "typed-ir" in boundaries
    if not representation_change:
        return
    required = {
        "semantic-hash",
        "artifact-codec",
        "rules-text-renderer",
        "rules-text-decoder",
        "version-migration",
    }
    missing = sorted(required - boundaries)
    if missing:
        raise ValueError(
            "typed-ir claim is missing serialization owners: " + ", ".join(missing)
        )
    if not job["evidence"]["roundtrip_tests"]:
        raise ValueError("typed-ir change requires exact serialization roundtrip tests")


def parse_result(value: object, job: dict) -> dict:
    if not isinstance(value, dict):
        raise ValueError("card-edit result must be an object")
    expected = INVESTIGATION_RESULT_KEYS if job["job_kind"] == "investigation" else IMPLEMENTATION_RESULT_KEYS
    if set(value) != expected:
        raise ValueError("card-edit result has invalid keys")
    if value.get("contract") != RESULT_CONTRACT or value.get("schema_version") != 1:
        raise ValueError("unsupported card-edit result contract")
    if value.get("job_id") != job["job_id"]:
        raise ValueError("result job_id does not match the job")
    if job["job_kind"] == "investigation":
        validate_investigation_result(value, job)
    else:
        validate_implementation_result(value, job)
    return value


# Free-text fields carry no obligations. Models miss these bounds even when a
# correction prompt states them, and a narrative a few hundred characters over
# would otherwise discard a finished turn. Decisions, contract-owned lists and
# commit messages are never clipped; they still fail validation.
NARRATIVE_LIMITS = {
    "implementation": {"summary": 2048, "reason": 2048},
    "investigation": {"summary": 4000, "reason": 4000},
}
NARRATIVE_TRUNCATION = " […clipped to the result contract limit; full text retained beside this result]"


def clip_narrative(value: object, job: dict) -> tuple[object, dict[str, int]]:
    """Clip only an overlong summary or reason; return the result and original lengths."""
    if not isinstance(value, dict):
        return value, {}
    limits = NARRATIVE_LIMITS["investigation" if job["job_kind"] == "investigation" else "implementation"]
    clipped = {}
    for key, limit in limits.items():
        text = value.get(key)
        if isinstance(text, str) and len(text) > limit:
            clipped[key] = len(text)
            value = {**value, key: text[: limit - len(NARRATIVE_TRUNCATION)].rstrip() + NARRATIVE_TRUNCATION}
    return value, clipped


def validate_investigation_result(value: dict, job: dict) -> None:
    if value["decision"] not in {"completed", "needs_review", "refused"}:
        raise ValueError("invalid investigation decision")
    if value["route"] not in ROUTES:
        raise ValueError("invalid investigated route")
    if value["implementation_kind"] not in {
        "compiler-cluster",
        "typed-foundation",
        "review-only",
    }:
        raise ValueError("invalid proposed implementation kind")
    for key in ("summary", "contract_spec", "reason"):
        bounded_text(value[key], key, 4000)
    if not isinstance(value["capability_id"], str) or len(value["capability_id"]) > 96:
        raise ValueError("invalid result capability_id")
    validate_paths(value["existing_owner_paths"], "existing owner paths", maximum=48)
    validate_strings(value["source_domains"], "source domains", minimum=1, maximum=16)
    validate_paths(value["proposed_changed_paths"], "proposed changed paths", maximum=48)
    serialization = value["serialization"]
    if not isinstance(serialization, dict) or set(serialization) != SERIALIZATION_KEYS:
        raise ValueError("investigation serialization matrix has invalid keys")
    if any(not isinstance(item, bool) for item in serialization.values()):
        raise ValueError("investigation serialization matrix must contain booleans")
    evidence = value["evidence"]
    if not isinstance(evidence, dict) or set(evidence) != EVIDENCE_KEYS:
        raise ValueError("investigation evidence has invalid keys")
    for key in EVIDENCE_KEYS:
        validate_strings(evidence[key], key, maximum=24)
    validate_strings(value["dependencies"], "dependencies", maximum=16)
    validate_strings(value["remaining_clauses"], "remaining clauses", maximum=24)
    if value["decision"] == "completed":
        validate_completed_investigation(value, job)
    elif value["proposed_changed_paths"]:
        raise ValueError("non-completed investigation cannot propose an implementation patch")


def validate_completed_investigation(value: dict, job: dict) -> None:
    if value["route"] in {"D", "E"} or value["implementation_kind"] == "review-only":
        raise ValueError("Route D/E investigation must return needs_review")
    expected_kind = "compiler-cluster" if value["route"] == "A" else "typed-foundation"
    if value["implementation_kind"] != expected_kind:
        raise ValueError("implementation kind does not match the investigated route")
    if not value["capability_id"] or not value["contract_spec"] or not value["proposed_changed_paths"]:
        raise ValueError("completed investigation needs a concrete implementation contract")
    if re.fullmatch(r"[a-z0-9][a-z0-9.-]{2,95}", value["capability_id"]) is None:
        raise ValueError("completed investigation has invalid capability_id syntax")
    if any(
        re.fullmatch(r"[a-z0-9][a-z0-9.-]{2,95}", domain) is None
        or domain.startswith("review.")
        or domain in {"compiler", "content", "oracle", "rules", "runtime"}
        for domain in value["source_domains"]
    ):
        raise ValueError("completed investigation has invalid source-domain ownership")
    if value["route"] == "A" and any(
        not domain.startswith("compiler.") for domain in value["source_domains"]
    ):
        raise ValueError("Route A source domains must name compiler ownership")
    source_sacrifice = any(
        any(
            "sacrifice this " in line.partition(":")[0].lower()
            for line in card["source"]["oracle_text"].splitlines()
            if ":" in line
        )
        for card in job["cards"]
    )
    if source_sacrifice and "sacrifices_source" not in value["contract_spec"]:
        raise ValueError("source-sacrifice contract must use the sacrifices_source representation")
    if source_sacrifice and claims_selected_source_sacrifice(value["contract_spec"]):
        raise ValueError("source sacrifice cannot use the selected-permanent cost representation")
    serialization = value["serialization"]
    if value["route"] == "A" and any(serialization.values()):
        raise ValueError("Route A investigation cannot change typed serialization")
    if value["route"] in {"B", "C"} and not serialization["representation_change"]:
        raise ValueError("Route B/C investigation must identify the typed representation change")
    if serialization["representation_change"]:
        for key in (
            "semantic_hash",
            "artifact_codec",
            "rules_text_renderer",
            "rules_text_decoder",
            "version_migration",
        ):
            if not serialization[key]:
                raise ValueError(f"typed representation change omits {key}")
        if not value["evidence"]["roundtrip_tests"]:
            raise ValueError("typed representation change omits roundtrip tests")
    if not value["evidence"]["set_cases"]:
        raise ValueError("completed investigation omits canonical set evidence")
    if sorted(value["evidence"]["set_cases"]) != sorted(
        card["case_id"] for card in job["cards"]
    ):
        raise ValueError("investigation set evidence does not cover every assigned card")
    for key in ("compiler_tests", "roundtrip_tests"):
        if not value["evidence"][key]:
            raise ValueError(f"completed investigation omits {key}")
    if value["route"] in {"B", "C"}:
        for key in ("foundation_cases", "runtime_tests", "roundtrip_tests"):
            if not value["evidence"][key]:
                raise ValueError(f"foundation investigation omits {key}")
    validate_evidence_names(value["evidence"])
    if any(JOB_ID.fullmatch(dependency) is None for dependency in value["dependencies"]):
        raise ValueError("investigation dependencies must be concrete job IDs")


def claims_selected_source_sacrifice(specification: str) -> bool:
    token = r"AdditionalCost(?:Spec::(?:SacrificePermanent|Sacrifice\b)|Extension::SacrificePermanent)"
    lowered = specification.lower()
    for match in re.finditer(token, specification):
        prefix = lowered[max(0, match.start() - 160) : match.start()]
        suffix = lowered[match.end() : match.end() + 120]
        if re.search(
            r"(?:do not|don't|must not|never|without)\b(?:(?![.!?]\s).){0,150}$",
            prefix,
        ):
            continue
        if re.match(r"\s*(?:does not|is not|must not|never)\b", suffix):
            continue
        return True
    return False


def validate_evidence_names(evidence: dict) -> None:
    from card_agent_rust_test import parse
    for key in ("compiler_tests", "roundtrip_tests", "runtime_tests"):
        for value in evidence[key]:
            try:
                parse(value)
            except ValueError as error:
                raise ValueError(f"{key} requires package::exact_test_filter or package@target::exact_test_filter") from error
    for value in evidence["foundation_cases"]:
        if re.fullmatch(r"foundation\.[a-z0-9_.-]+", value) is None:
            raise ValueError("foundation_cases must contain compliance case IDs")
    unknown_workloads = sorted(set(evidence["performance_workloads"]) - PERFORMANCE_WORKLOADS)
    if unknown_workloads:
        raise ValueError(
            "performance_workloads contains unsupported IDs: " + ", ".join(unknown_workloads)
        )


def validate_implementation_result(value: dict, job: dict) -> None:
    if value["decision"] not in {"completed", "needs_foundation", "needs_review", "refused"}:
        raise ValueError("invalid implementation decision")
    for key in ("summary", "reason"):
        bounded_text(value[key], key, 2048)
    for key in (
        "case_ids",
        "test_filters",
        "changed_semantics",
        "changed_serialization",
        "remaining_clauses",
    ):
        maximum = CLASS_RESULT_CASES if key == "case_ids" and native_class(job) else RESULT_CASES
        validate_strings(value[key], key, maximum=maximum)
    if not isinstance(value["commit_message"], str) or len(value["commit_message"]) > 72 or "\n" in value["commit_message"]:
        raise ValueError("invalid commit message")
    if value["decision"] != "completed":
        if any(not value[key].strip() for key in ("summary", "reason")):
            raise ValueError(
                "non-completed result requires nonblank summary and reason "
                "describing the outcome and concrete blocker"
            )
        if any(value[key] for key in ("case_ids", "test_filters", "changed_semantics", "changed_serialization", "commit_message")):
            raise ValueError("non-completed result must not claim a patch")
        return
    expected_cases = sorted(job["evidence"]["set_cases"] + job["evidence"]["foundation_cases"])
    if sorted(value["case_ids"]) != expected_cases:
        raise ValueError("completed result must name every required compliance case")
    required_tests = sorted(
        job["evidence"]["compiler_tests"]
        + job["evidence"]["roundtrip_tests"]
        + job["evidence"]["runtime_tests"]
    )
    if sorted(value["test_filters"]) != required_tests:
        raise ValueError("completed result must name every required Rust test filter")
    if job["path_grant"].get("roots"):
        # An open-grant editor builds whatever its cards need, so it reports the
        # semantics and serialization it touched; the integrator reconciles them.
        if not set(value["changed_serialization"]) <= set(SERIALIZED_BOUNDARIES):
            raise ValueError("completed result names an unknown serialization boundary")
    elif sorted(value["changed_semantics"]) != sorted(job["claims"]["semantic"]):
        raise ValueError("completed result semantic claims differ from the job")
    elif sorted(value["changed_serialization"]) != sorted(job["claims"]["serialized_boundaries"]):
        raise ValueError("completed result serialization claims differ from the job")
    if value["remaining_clauses"]:
        raise ValueError("completed result still has unimplemented Oracle clauses")
    if not value["commit_message"]:
        raise ValueError("completed result needs a commit message")


def validate_paths(values: object, label: str, *, minimum: int = 0, maximum: int) -> None:
    validate_strings(values, label, minimum=minimum, maximum=maximum)
    for value in values:
        path = Path(value)
        if value.startswith("-") or path.is_absolute() or ".." in path.parts:
            raise ValueError(f"{label} contains an unsafe path")


def validate_strings(
    values: object,
    label: str,
    *,
    minimum: int = 0,
    maximum: int,
) -> None:
    if not isinstance(values, list) or not minimum <= len(values) <= maximum:
        raise ValueError(f"{label} has an invalid item count")
    if any(not isinstance(value, str) or not 1 <= len(value) <= 500 for value in values):
        raise ValueError(f"{label} contains an invalid string")
    if len(values) != len(set(values)):
        raise ValueError(f"{label} contains duplicates")


def bounded_text(value: object, label: str, maximum: int) -> None:
    if not isinstance(value, str) or len(value) > maximum:
        raise ValueError(f"{label} is invalid")
