"""User-delegated Astra authority for card-engine foundation decisions."""

from pathlib import PurePosixPath

from card_agent_contract import SERIALIZED_BOUNDARIES as BOUNDARIES
from card_agent_review import bounded_text

LEGACY_VERSION = "card-foundation-authority-v1"
VERSION = "card-foundation-authority-v2"
RUST_ROOTS = tuple(f"crates/{name}/" for name in (
    "vizier-core", "vizier-rules", "vizier-content-magic", "vizier-content-magic-compiler",
    "vizier-magic", "vizier-magic-evaluator", "vizier-magic-state"))
FORMAT_PATHS = {
    "policy/compatibility-versions.json", "policy/version-migrations.json",
    "proto/vizier/core/v1/core.proto",
    *(f"proto/vizier/mtg/v2/{name}.proto" for name in ("state", "event", "boundary", "semantic", "private")),
}

# Formats an open-authority foundation (`card_agent_serialized_admission.open_authority`) may also need beyond
# FORMAT_PATHS, which stays the delegated authority's exact list. The compliance test protocol carries the actions
# a mechanic's canonical cases take: exert's foundation corpus-fnd-df0f2d86 (2026-10-01) needed an additive
# attack-time exert choice in DeclareAttackersAction, and its grant refused the file.
OPEN_FORMAT_PATHS = frozenset({"proto/vizier/test/compliance/v1/compliance.proto"})


def rust_roots(version):
    if version not in {LEGACY_VERSION, VERSION}:
        raise ValueError("unknown foundation authority")
    return RUST_ROOTS + (("crates/vizier-magic-wire/",) if version == VERSION else ())


def authority(legacy, version=VERSION):
    return {**legacy, "version": version, "max_added_paths": 48, "max_total_paths": 96,
            "foundation_rust_roots": list(rust_roots(version)), "foundation_format_paths": sorted(FORMAT_PATHS),
            "foundation_boundaries": sorted(BOUNDARIES),
            "foundation_paths": "Rust src/tests under foundation_rust_roots (new files allowed); exact foundation_format_paths; "
            "design/card-foundations/*.md; original canonical card cases/support/evidence; generic foundation .mtg/.check cases.",
            "compatibility": "Astra decides card-engine state, IR, hash and codec evolution. "
            "Record exact boundaries, compatibility strategy and executable hash/checkpoint/replay/compatibility proof. "
            "Preserve pinned old engines or provide a tested upcaster. No auth, hosting, deployment, user-data deletion, "
            "budget waiver, security policy or unrelated product changes."}


def delegated(value):
    from card_agent_supervisor_contract import AUTHORITY
    return any(value == authority(AUTHORITY, version) for version in (LEGACY_VERSION, VERSION))


def owner_kind(path, version=VERSION):
    if path.startswith(rust_roots(version)) and path.endswith(".rs") and "/src/" in path and not path.endswith("_tests.rs"):
        return "compiler" if path.startswith(("crates/vizier-content-magic/", "crates/vizier-content-magic-compiler/")) else "runtime"
    return None


def allowed_path(path, original, version=VERSION):
    # The caller rejects traversal/absolute paths and checks tree entry modes.
    if path in FORMAT_PATHS:
        return True
    if path.startswith(rust_roots(version)) and path.endswith(".rs") and ("/src/" in path or "/tests/" in path):
        return True
    if path.startswith("design/card-foundations/") and path.endswith(".md"):
        return True
    return (path in original["path_grant"]["exact"]
            and path.startswith(("compliance/cases/sets/", "fixtures/card-support/", "fixtures/cardpacks/"))) or (
                path.startswith("compliance/cases/foundation/") and path.endswith((".mtg", ".check")))


def normalize(value):
    """Resolve one boundary-name alias and order without changing a decision."""
    fields = {"strategy", "boundaries", "reason", "tests"}
    if not isinstance(value, dict) or set(value) not in (fields, fields - {"boundaries"} | {"serialized_boundaries"}):
        raise ValueError("foundation compatibility needs strategy, boundaries, reason and tests")
    boundaries = value.get("boundaries", value.get("serialized_boundaries"))
    if (not isinstance(boundaries, list) or any(not isinstance(b, str) for b in boundaries)
            or len(boundaries) != len(set(boundaries)) or set(boundaries) - BOUNDARIES):
        raise ValueError("foundation compatibility must match supported serialized boundaries")
    return {**{key: value[key] for key in fields - {"boundaries"}}, "boundaries": sorted(boundaries)}


def validate_schema(value):
    """Bound the structured decision independently of its assigned job group."""
    value = normalize(value)
    if not isinstance(value["strategy"], str) or value["strategy"] not in {"unchanged", "retain-pinned-engine", "tested-upcaster"}:
        raise ValueError("foundation compatibility strategy is outside delegated authority")
    bounded_text(value["reason"], "compatibility reason", 2000)
    if not value["reason"].strip():
        raise ValueError("foundation compatibility requires a reason")
    tests = value["tests"]
    if not isinstance(tests, dict) or set(tests) != {"hash", "checkpoint", "replay", "compatibility"}:
        raise ValueError("foundation compatibility requires four proof groups")
    from card_agent_contract import validate_strings
    from card_agent_rust_test import parse
    for group, ids in tests.items():
        try:
            validate_strings(ids, group, minimum=1, maximum=8)
            for test in ids:
                parse(test)
        except ValueError as error:
            raise ValueError(f"foundation {group} proof must name declared exact Rust tests") from error
    return value


def validate(value, jobs):
    required = sorted({b for job in jobs for b in job["claims"]["serialized_boundaries"]})
    if value is None and not required:
        return
    value = validate_schema(value)
    if value["boundaries"] != required:
        raise ValueError("foundation compatibility must match supported serialized boundaries")
    declared = {test for job in jobs for key in ("compiler_tests", "runtime_tests", "roundtrip_tests")
                for test in job["evidence"][key]}
    for group, ids in value["tests"].items():
        if not set(ids) <= declared:
            raise ValueError(f"foundation {group} proof must name declared exact Rust tests")
    for job in jobs:
        if job["claims"]["serialized_boundaries"] and (
                job["job_kind"] != "typed-foundation" or job["execution_profile"] != "astra-implement"):
            raise ValueError("serialized foundations require Astra and typed-foundation evidence")
    if value["strategy"] != "unchanged":
        paths = {p for job in jobs for p in job["path_grant"]["exact"]}
        if not {"policy/compatibility-versions.json", "policy/version-migrations.json"} <= paths:
            raise ValueError("versioned foundations must grant both compatibility ledgers")
        if "version-migration" not in required:
            raise ValueError("versioned foundations must claim version-migration")


def requires_decision(jobs):
    return any(job["claims"]["serialized_boundaries"] or any(
        p in FORMAT_PATHS or any(part in PurePosixPath(p).name for part in ("hash", "codec", "snapshot", "persist", "schema", "migration"))
        for p in job["path_grant"]["exact"] if not p.endswith("_tests.rs")) for job in jobs)
