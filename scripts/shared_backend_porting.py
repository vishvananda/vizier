#!/usr/bin/env python3
"""Report shared effect ownership and read-only in-flight porting conflicts.

This is planning evidence, not a worker reservation or a landing gate. Runtime
ownership comes from reviewed family records, never from an effect's name or
the fact that its authoring type is shared.
"""
from __future__ import annotations

import argparse
from collections import Counter
import importlib.util
import json
from pathlib import Path
import re
import sqlite3
import subprocess
import sys


ROOT = Path(__file__).resolve().parents[1]
POLICY = Path("policy/shared-effect-porting.json")
DISPOSITIONS = Path("policy/shared-effect-dispositions.json")
SPEC = importlib.util.spec_from_file_location(
    "porting_architecture", Path(__file__).with_name("check-card-scale-architecture.py")
)
assert SPEC is not None and SPEC.loader is not None
architecture = importlib.util.module_from_spec(SPEC)
sys.modules[SPEC.name] = architecture
SPEC.loader.exec_module(architecture)


def git(repo: Path, *args: str) -> str:
    return subprocess.run(
        ["git", "-C", str(repo), *args], check=True, capture_output=True, text=True
    ).stdout.strip()


def changed_variants(diff: str, variants: set[str]) -> list[str]:
    """Conservatively include declarations, qualified and imported variants.

    Only changed Rust lines count; context and filenames cannot manufacture an
    overlap. Comments/strings can cause a false positive requiring manual review.
    """
    rust = False
    found: set[str] = set()
    for line in diff.splitlines():
        if line.startswith("diff --git "):
            rust = False
        elif line.startswith(("+++ ", "--- ")):
            rust |= line.endswith(".rs")
        elif rust and line.startswith(("+", "-")):
            found.update(set(re.findall(r"\b[A-Za-z_]\w*\b", line[1:])) & variants)
    return sorted(found)


def candidate_snapshot(database: Path, repo: Path, variants: set[str]) -> dict:
    """Read a coherent DB snapshot; do not fetch, reserve, pause or update it."""
    with sqlite3.connect(database.resolve().as_uri() + "?mode=ro", uri=True) as db:
        rows = db.execute(
            "SELECT id, status, candidate, job FROM packets "
            "WHERE status NOT IN ('released', 'parked') ORDER BY id"
        ).fetchall()
    candidates = []
    for packet, status, raw, job_raw in rows:
        job = json.loads(job_raw)
        item = {"packet": packet, "status": status, "kind": job.get("job_kind")}
        if status not in {"reviewed", "consolidating", "reviewing", "running"}:
            item["error"] = f"unrecognized active status: {status}"
        elif status == "running" or not raw:
            item["error"] = "active work or no candidate commit; inspect the worker before scheduling"
        else:
            candidate = json.loads(raw)
            item.update(base=candidate["base_commit"], commit=candidate["commit"])
            try:
                # Resolve exact commits, avoiding revision/path ambiguity.
                base = git(repo, "rev-parse", "--verify", item["base"] + "^{commit}")
                head = git(repo, "rev-parse", "--verify", item["commit"] + "^{commit}")
                diff = git(repo, "diff", "--no-ext-diff", "--no-textconv", "--no-renames", "--unified=0",
                           base, head, "--", "crates")
                item["variants"] = changed_variants(diff, variants)
            except subprocess.CalledProcessError:
                item["error"] = "candidate objects unavailable; overlap is unknown"
        candidates.append(item)
    return {"database": str(database.resolve()), "repo": str(repo.resolve()),
            "candidates": candidates}


def validate_policy(root: Path, policy: dict, variants: set[str]) -> dict[str, str]:
    if policy.get("schema_version") != 1 or not isinstance(policy.get("families"), list):
        raise ValueError("unsupported shared-effect porting policy")
    names: set[str] = set()
    assigned: set[str] = set()
    legacy_names: dict[str, str] = {}
    for family in policy["families"]:
        name = family["name"]
        if name in names:
            raise ValueError(f"duplicate family: {name}")
        names.add(name)
        members = family["variants"]
        if not members or len(members) != len(set(members)):
            raise ValueError(f"empty or duplicate variants in {name}")
        unknown = set(members) - variants
        overlap = set(members) & assigned
        if unknown or overlap:
            raise ValueError(f"{name}: unknown variants {sorted(unknown)}, duplicate ownership {sorted(overlap)}")
        assigned.update(members)
        for old, current in family.get("legacy_names", {}).items():
            if (not re.fullmatch(r"[A-Z][A-Za-z0-9_]*", old) or old in variants
                    or old in legacy_names or current not in members):
                raise ValueError(f"invalid legacy effect name in {name}: {old} -> {current}")
            legacy_names[old] = current
        runtime = family["runtime"]
        if runtime["status"] not in {"shared", "partial", "game_owned", "unreviewed"}:
            raise ValueError(f"invalid runtime status in {name}")
        if not runtime["note"] or not runtime["evidence"]:
            raise ValueError(f"missing runtime review in {name}")
        for value in runtime["evidence"]:
            path = (root / value).resolve()
            if not path.is_relative_to(root.resolve()) or not path.is_file():
                raise ValueError(f"invalid runtime evidence in {name}: {value}")
    return legacy_names


def shared_operand_envelopes(root: Path, policy: dict, primitives: set[str]) -> set[str]:
    """Reviewed game wrappers may compose shared operands without becoming primitives."""
    envelopes: set[str] = set()
    for family in policy["families"]:
        for variant, review in family.get("shared_operand_envelopes", {}).items():
            if (variant not in family["variants"] or variant in primitives
                    or not re.fullmatch(r"[A-Z][A-Za-z0-9_]*", review.get("operand", ""))
                    or not review.get("note") or not review.get("evidence")):
                raise ValueError(f"invalid shared operand envelope: {variant}")
            for value in review["evidence"]:
                path = (root / value).resolve()
                if not path.is_relative_to(root.resolve()) or not path.is_file():
                    raise ValueError(f"invalid shared operand evidence: {variant}: {value}")
            envelopes.add(variant)
    return envelopes


def validate_dispositions(root: Path, value: dict, variants: set[str], scheduled: set[str]) -> dict:
    """Validate explicit placement reviews without inferring runtime ownership."""
    if value.get("schema_version") != 1 or not isinstance(value.get("groups"), list):
        raise ValueError("unsupported effect disposition policy")
    categories = {"portable_verb", "game_envelope", "game_rule", "runtime_seam"}
    groups: set[str] = set()
    reviewed = {}
    for group in value["groups"]:
        name = group["name"]
        if name in groups:
            raise ValueError(f"duplicate disposition group: {name}")
        groups.add(name)
        members = group["variants"]
        if not members or len(members) != len(set(members)):
            raise ValueError(f"empty or duplicate disposition variants in {name}")
        unknown = set(members) - variants
        overlap = set(members) & (scheduled | reviewed.keys())
        if unknown or overlap:
            raise ValueError(f"{name}: unknown disposition variants {sorted(unknown)}, duplicate review {sorted(overlap)}")
        if group["category"] not in categories or not group["note"] or not group["evidence"]:
            raise ValueError(f"missing or invalid disposition review in {name}")
        for evidence in group["evidence"]:
            path = (root / evidence).resolve()
            if not path.is_relative_to(root.resolve()) or not path.is_file():
                raise ValueError(f"invalid disposition evidence in {name}: {evidence}")
        reviewed.update((member, group) for member in members)
    return reviewed


def report(root: Path, inventory: dict, policy: dict, snapshot: dict | None,
           dispositions: dict | None = None) -> dict:
    if inventory["errors"]:
        raise ValueError("invalid census: " + "; ".join(inventory["errors"]))
    if inventory["input_fingerprint"] != inventory["expected_input_fingerprint"]:
        raise ValueError("stale census; run scripts/check-card-scale-architecture.py refresh-census")
    usage = inventory["variant_usage"]["EffectSpec"]
    legacy_names = validate_policy(root, policy, set(usage))
    shared = {row["variant"] for row in architecture.enum_variants(
        (root / "crates/vizier-content-text/src/effect.rs").read_text(), {"EffectPrimitive"}
    )}
    envelopes = shared_operand_envelopes(root, policy, shared)
    families = {variant: family for family in policy["families"] for variant in family["variants"]}
    reviewed = (validate_dispositions(root, dispositions, set(usage), set(families))
                if dispositions is not None else {})
    candidates = snapshot["candidates"] if snapshot else []
    uncertain = [row["packet"] for row in candidates if "error" in row]
    rows = []
    for variant, count in sorted(usage.items()):
        family = families.get(variant)
        disposition = reviewed.get(variant)
        rows.append({
            "variant": variant, "card_count": count["count"],
            "effect_is_primitive": variant in shared,
            "uses_shared_operand_envelope": variant in envelopes,
            "family": family["name"] if family else None,
            "runtime_status": family["runtime"]["status"] if family else "unreviewed",
            "disposition": ("priority_family" if family else disposition["category"]
                            if disposition else "unreviewed"),
            "disposition_group": disposition["name"] if disposition else None,
        })
    batches = []
    for family in policy["families"]:
        members = family["variants"]
        pending = set(members) - shared - envelopes
        overlaps = []
        for candidate in candidates:
            tokens = set(candidate.get("variants", []))
            matched = set(members) & {legacy_names.get(token, token) for token in tokens}
            if matched:
                overlap = {"packet": candidate["packet"], "commit": candidate["commit"],
                           "variants": sorted(matched)}
                renamed = sorted(token for token in tokens if token in legacy_names
                                 and legacy_names[token] in matched)
                if renamed:
                    overlap["legacy_tokens"] = renamed
                overlaps.append(overlap)
        state = ("not_checked" if snapshot is None
                 else "overlap" if overlaps else "unknown" if uncertain
                 else "no_observed_overlap")
        batches.append({
            **family, "pending_variants": sorted(pending),
            "authoring_status": "ported" if not pending else "pending",
            "card_count": len(set().union(*(set(usage[name]["cards"]) for name in members))),
            "overlap_status": state, "overlaps": overlaps,
        })
    return {
        "schema_version": 4,
        "census_fingerprint": inventory["input_fingerprint"],
        "summary": {
            "supported_cards": inventory["card_count"],
            "defined_effects": len(rows),
            "used_effects": sum(row["card_count"] > 0 for row in rows),
            "shared_primitives": len(shared),
            "shared_operand_envelopes": len(envelopes),
            "game_owned_effects": len(rows) - len(shared),
            "unassigned_effects": sum(row["family"] is None for row in rows),
            "unclassified_effects": sum(row["disposition"] == "unreviewed" for row in rows),
            "dispositions": dict(sorted(Counter(row["disposition"] for row in rows).items())),
            "runtime_status": dict(sorted(Counter(row["runtime_status"] for row in rows).items())),
        },
        "families": batches, "effects": rows,
        "disposition_groups": dispositions["groups"] if dispositions else [],
        "candidate_snapshot": snapshot, "uninspected_candidates": uncertain,
        "scheduling_note": "No observed overlap is not a reservation or approval; recheck at packet start and landing.",
    }


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--root", type=Path, default=ROOT)
    parser.add_argument("--staging-db", type=Path)
    parser.add_argument("--candidate-repo", type=Path)
    args = parser.parse_args()
    if bool(args.staging_db) != bool(args.candidate_repo):
        parser.error("--staging-db and --candidate-repo must be supplied together")
    try:
        inventory = architecture.middle_tier_inventory(args.root)
        policy = json.loads((args.root / POLICY).read_text())
        dispositions = json.loads((args.root / DISPOSITIONS).read_text())
        variants = set(inventory["variant_usage"]["EffectSpec"])
        legacy_names = validate_policy(args.root, policy, variants)
        snapshot = candidate_snapshot(args.staging_db, args.candidate_repo,
                                      variants | legacy_names.keys()) if args.staging_db else None
        result = report(args.root, inventory, policy, snapshot, dispositions)
        result["source_commit"] = git(args.root, "rev-parse", "HEAD")
        result["source_dirty"] = bool(git(args.root, "status", "--porcelain"))
        print(json.dumps(result, indent=2, sort_keys=True))
    except (ValueError, OSError, sqlite3.Error, subprocess.CalledProcessError) as error:
        print(str(error), file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
