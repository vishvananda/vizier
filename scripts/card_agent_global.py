#!/usr/bin/env python3
"""Import, plan, and activate cross-set card-agent work."""

from __future__ import annotations

import argparse
from collections import Counter, defaultdict
from contextlib import closing
from datetime import datetime, timezone
import gzip
import hashlib
import json
from pathlib import Path
import re
import sqlite3
import sys

import card_agent_contract as contract
import card_agent_store as store
import card_corpus
import card_agent_supersession as supersession
from card_agent_paths import ROOT


PRIORITY = {
    "typed-foundation": 10,
    "compiler-cluster": 20,
    "parsed-consumer": 30,
}
FOUNDATION_JOB_KINDS = frozenset({"typed-foundation", "compiler-cluster"})
MAX_FOUNDATION_SLOTS = 3


def main() -> int:
    parser = argument_parser()
    arguments = parser.parse_args()
    if arguments.command == "inventory":
        result = import_inventory(
            arguments.database,
            arguments.source,
            [value.upper() for value in arguments.set_code],
            arguments.audit_root,
            arguments.support_root,
        )
        print(store.pretty_json(result), end="")
    elif arguments.command == "import-drafts":
        result = import_drafts(arguments.database, arguments.manifest)
        print(store.pretty_json(result), end="")
    elif arguments.command == "plan":
        report = plan(
            arguments.database,
            arguments.output,
            slots=arguments.slots,
            base_commit=arguments.base_commit,
        )
        print(store.pretty_json(summary(report)), end="")
    elif arguments.command == "activate":
        print(store.pretty_json(activate(arguments.database, arguments.plan)), end="")
    elif arguments.command == "reserve-owner":
        reserve_owner(
            arguments.database,
            arguments.claim,
            arguments.owner,
            arguments.reason,
            arguments.expires_epoch,
        )
    elif arguments.command == "release-owner":
        release_owner(arguments.database, arguments.claim)
    elif arguments.command == "prepare-supersession":
        review = supersession.prepare(arguments.database, arguments.old_job, arguments.replacement_job)
        arguments.output.parent.mkdir(parents=True, exist_ok=True)
        with arguments.output.open("x", encoding="utf-8") as output:
            output.write(store.pretty_json(review))
        print(arguments.output)
    elif arguments.command == "apply-supersession":
        print(store.pretty_json(supersession.apply(arguments.database, arguments.review)), end="")
    elif arguments.command == "policy":
        set_policy(
            arguments.database,
            horizon_epochs=arguments.horizon_epochs,
            epoch_candidate_limit=arguments.epoch_candidate_limit,
        )
    else:
        print(store.pretty_json(global_status(arguments.database)), end="")
    return 0


def argument_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(description=__doc__)
    subparsers = parser.add_subparsers(dest="command", required=True)
    prepare = subparsers.add_parser("prepare-supersession", help="draft a terminal-job replacement review")
    prepare.add_argument("database", type=Path)
    prepare.add_argument("--old-job", action="append", required=True)
    prepare.add_argument("--replacement-job", action="append", required=True)
    prepare.add_argument("--output", type=Path, required=True)
    replace = subparsers.add_parser("apply-supersession", help="apply a reviewed replacement on a paused queue")
    replace.add_argument("database", type=Path)
    replace.add_argument("review", type=Path)
    inventory = subparsers.add_parser(
        "inventory", help="import printing and implementation state from pinned sources"
    )
    inventory.add_argument("database", type=Path)
    inventory.add_argument(
        "--source",
        type=Path,
        default=ROOT / "research" / "snapshots" / "default-cards.jsonl.gz",
    )
    inventory.add_argument("--set-code", action="append", required=True)
    inventory.add_argument(
        "--audit-root", type=Path, default=ROOT / "fixtures" / "cards" / "sets"
    )
    inventory.add_argument(
        "--support-root", type=Path, default=ROOT / "fixtures" / "card-support"
    )
    drafts = subparsers.add_parser(
        "import-drafts", help="store reviewed set-local drafts as global proposals"
    )
    drafts.add_argument("database", type=Path)
    drafts.add_argument("--manifest", action="append", required=True, type=Path)
    planner = subparsers.add_parser(
        "plan", help="write a weighted conflict-free cross-set plan"
    )
    planner.add_argument("database", type=Path)
    planner.add_argument("--output", required=True, type=Path)
    planner.add_argument("--slots", type=int, default=12)
    planner.add_argument("--base-commit")
    activation = subparsers.add_parser(
        "activate", help="atomically acquire claims for a saved planner run"
    )
    activation.add_argument("database", type=Path)
    activation.add_argument("plan", type=Path)
    reserve = subparsers.add_parser(
        "reserve-owner", help="reserve one semantic or source owner for a job"
    )
    reserve.add_argument("database", type=Path)
    reserve.add_argument("claim")
    reserve.add_argument("--owner", required=True)
    reserve.add_argument("--reason", required=True)
    reserve.add_argument("--expires-epoch", type=int)
    release = subparsers.add_parser("release-owner", help="remove an owner reservation")
    release.add_argument("database", type=Path)
    release.add_argument("claim")
    policy = subparsers.add_parser("policy", help="set the implementation horizon")
    policy.add_argument("database", type=Path)
    policy.add_argument("--horizon-epochs", required=True, type=int)
    policy.add_argument("--epoch-candidate-limit", required=True, type=int)
    status = subparsers.add_parser("status", help="summarize global planning state")
    status.add_argument("database", type=Path)
    return parser


def import_inventory(
    database: Path,
    source_path: Path,
    set_codes: list[str],
    audit_root: Path,
    support_root: Path | None = None,
    released_by: str | None = None,
) -> dict:
    requested = set(set_codes)
    # Members are the set's playable paper printings, chosen as the set importer
    # chose them (card_set.select_members); a reversible card's identity is on
    # its faces. Released means by the pinned snapshot's date.
    if released_by is None:
        manifest = json.loads((ROOT / "research" / "snapshot-manifest.json").read_text(encoding="utf-8"))
        released_by = card_corpus.snapshot_date(manifest["entries"])
    if not requested or any(contract.SET_CODE.fullmatch(value) is None for value in requested):
        raise ValueError("inventory requires valid set codes")
    source_path = source_path.resolve()
    if not source_path.is_file():
        raise ValueError(
            "pinned card snapshot is absent; run "
            "`python3 scripts/sync_research.py restore` or pass --source"
        )
    source_digest = store.sha256(source_path)
    printings: dict[str, list[dict]] = defaultdict(list)
    with gzip.open(source_path, "rt", encoding="utf-8") as stream:
        for line in stream:
            card = json.loads(line)
            set_code = str(card.get("set", "")).upper()
            if set_code in requested and card.get("lang") == "en":
                identity = card_corpus.printing_identity(card)
                if identity is None:
                    raise ValueError(f"{set_code} source contains an invalid Oracle ID")
                if card_corpus.playable_printing(card, released_by):
                    printings[set_code].append({**card, "oracle_id": identity[0], "name": identity[1]})
    missing = sorted(requested - set(printings))
    if missing:
        raise ValueError("pinned source contains no cards for: " + ", ".join(missing))

    with closing(store.connect(database)) as connection:
        store.create_schema(connection)
        with connection:
            source_id = source_record(
                connection,
                "oracle-snapshot",
                source_path.name,
                source_digest,
                str(source_path),
            )
            result = {}
            for set_code in sorted(requested):
                statuses, audit_digest = load_audit(audit_root, set_code)
                verified, support_digest = load_verified_support(
                    support_root or ROOT / "fixtures" / "card-support", set_code
                )
                statuses.update({oracle_id: "verified" for oracle_id in verified})
                audit_digest = combined_inventory_digest(audit_digest, support_digest)
                unique: set[str] = set()
                for card in printings[set_code]:
                    oracle_id = card.get("oracle_id")
                    if not isinstance(oracle_id, str) or contract.ORACLE_ID.fullmatch(oracle_id) is None:
                        raise ValueError(f"{set_code} source contains an invalid Oracle ID")
                    name = card.get("name")
                    if not isinstance(name, str) or not name:
                        raise ValueError(f"{set_code} source contains a card without a name")
                    status = statuses.get(oracle_id, "unknown")
                    upsert_card_identity(connection, oracle_id, name, status, source_id)
                    printing_id = str(card.get("id") or card.get("collector_number") or "")
                    connection.execute(
                        "INSERT OR IGNORE INTO card_sets(oracle_id, set_code, printing_id, "
                        "source_id) VALUES(?, ?, ?, ?)",
                        (oracle_id, set_code, printing_id, source_id),
                    )
                    unique.add(oracle_id)
                implemented = sum(
                    statuses.get(oracle_id) == "verified" for oracle_id in unique
                )
                stamp = store.now()
                connection.execute(
                    "INSERT INTO set_inventory(set_code, source_id, audit_digest, "
                    "total_cards, implemented_cards, updated_at) VALUES(?, ?, ?, ?, ?, ?) "
                    "ON CONFLICT(set_code) DO UPDATE SET source_id=excluded.source_id, "
                    "audit_digest=excluded.audit_digest, total_cards=excluded.total_cards, "
                    "implemented_cards=excluded.implemented_cards, updated_at=excluded.updated_at",
                    (set_code, source_id, audit_digest, len(unique), implemented, stamp),
                )
                store.record_event(
                    connection,
                    "set",
                    set_code,
                    "inventory-imported",
                    {
                        "source_digest": source_digest,
                        "audit_digest": audit_digest,
                        "total_cards": len(unique),
                        "implemented_cards": implemented,
                    },
                )
                result[set_code] = {
                    "cards": len(unique),
                    "implemented": implemented,
                }
    return {"source_digest": source_digest, "sets": result}


def load_audit(audit_root: Path, set_code: str) -> tuple[dict[str, str], str | None]:
    path = audit_root / set_code / "audit.json"
    if not path.is_file():
        return {}, None
    audit = json.loads(path.read_text(encoding="utf-8"))
    statuses = {
        card["oracle_id"]: card["status"]
        for card in audit.get("cards", [])
        if isinstance(card, dict)
        and isinstance(card.get("oracle_id"), str)
        and isinstance(card.get("status"), str)
    }
    return statuses, store.sha256(path)


def load_verified_support(
    support_root: Path, set_code: str
) -> tuple[set[str], str | None]:
    root = support_root / set_code / "cards"
    paths = sorted(root.glob("*/*.json"))
    if not paths:
        return set(), None
    verified = set()
    inventory = []
    for path in paths:
        value = json.loads(path.read_text(encoding="utf-8"))
        oracle_id = value.get("oracle_id")
        if not isinstance(oracle_id, str) or contract.ORACLE_ID.fullmatch(oracle_id) is None:
            raise ValueError(f"{set_code} support shard contains an invalid Oracle ID")
        if value.get("verification_status") == "verified":
            verified.add(oracle_id)
        inventory.append((str(path.relative_to(support_root)), store.sha256(path)))
    digest = hashlib.sha256(store.canonical_json(inventory).encode()).hexdigest()
    return verified, digest


def combined_inventory_digest(*digests: str | None) -> str | None:
    retained = [digest for digest in digests if digest is not None]
    if not retained:
        return None
    return hashlib.sha256(store.canonical_json(retained).encode()).hexdigest()


def source_record(
    connection: sqlite3.Connection,
    kind: str,
    name: str,
    digest: str,
    uri: str,
) -> int:
    connection.execute(
        "INSERT OR IGNORE INTO sources(kind, name, digest, uri, created_at) "
        "VALUES(?, ?, ?, ?, ?)",
        (kind, name, digest, uri, store.now()),
    )
    return int(
        connection.execute(
            "SELECT id FROM sources WHERE kind=? AND name=? AND digest=?",
            (kind, name, digest),
        ).fetchone()[0]
    )


def upsert_card_identity(
    connection: sqlite3.Connection,
    oracle_id: str,
    name: str,
    status: str,
    source_id: int,
) -> None:
    row = connection.execute(
        "SELECT name, implementation_status FROM card_identities WHERE oracle_id=?",
        (oracle_id,),
    ).fetchone()
    if row is not None and row["name"] != name:
        raise ValueError(f"Oracle identity changed name: {oracle_id}")
    rank = {"unknown": 0, "unsupported": 1, "parsed": 2, "verified": 3}
    current = row["implementation_status"] if row is not None else "unknown"
    selected = status if rank.get(status, 0) >= rank.get(current, 0) else current
    stamp = store.now()
    connection.execute(
        "INSERT INTO card_identities(oracle_id, name, implementation_status, source_id, "
        "created_at, updated_at) VALUES(?, ?, ?, ?, ?, ?) "
        "ON CONFLICT(oracle_id) DO UPDATE SET implementation_status=excluded.implementation_status, "
        "source_id=excluded.source_id, updated_at=excluded.updated_at",
        (oracle_id, name, selected, source_id, stamp, stamp),
    )


def import_drafts(database: Path, manifests: list[Path]) -> dict:
    imported = 0
    existing = 0
    with closing(store.connect(database)) as connection:
        store.create_schema(connection)
        with connection:
            for manifest_path in manifests:
                manifest, jobs = load_draft_manifest(manifest_path)
                wave = connection.execute(
                    "SELECT id, green_base FROM waves WHERE set_code=? AND base_commit=?",
                    (manifest["set_code"], manifest["base_commit"]),
                ).fetchone()
                if wave is None or not wave["green_base"]:
                    raise ValueError(
                        f"drafts require a green queued wave: {manifest['set_code']}"
                    )
                for job, digest in jobs:
                    row = connection.execute(
                        "SELECT job_json, created_at FROM jobs WHERE id=?", (job["job_id"],)
                    ).fetchone()
                    encoded = store.canonical_json(job)
                    if row is not None:
                        try:
                            same_job = json.loads(row["job_json"]) == job
                        except json.JSONDecodeError:
                            same_job = False
                        if not same_job:
                            raise ValueError(f"job ID changed contents: {job['job_id']}")
                        store.record_job_metadata(connection, job)
                        connection.execute(
                            "INSERT OR IGNORE INTO job_planning(job_id, source_digest, "
                            "available_at) VALUES(?, ?, ?)",
                            (job["job_id"], digest, row["created_at"]),
                        )
                        existing += 1
                        continue
                    validate_proposal_identities(connection, job)
                    stamp = store.now()
                    connection.execute(
                        "INSERT INTO jobs(id, wave_id, kind, route, priority, status, "
                        "job_json, created_at, updated_at) VALUES(?, ?, ?, ?, ?, 'proposed', ?, ?, ?)",
                        (
                            job["job_id"],
                            wave["id"],
                            job["job_kind"],
                            job["route"],
                            PRIORITY[job["job_kind"]],
                            encoded,
                            stamp,
                            stamp,
                        ),
                    )
                    for dependency in job["dependencies"]:
                        connection.execute(
                            "INSERT INTO dependencies(job_id, dependency_id) VALUES(?, ?)",
                            (job["job_id"], dependency),
                        )
                    store.record_job_metadata(connection, job)
                    connection.execute(
                        "INSERT INTO job_planning(job_id, source_digest, available_at) "
                        "VALUES(?, ?, ?)",
                        (job["job_id"], digest, stamp),
                    )
                    store.record_event(
                        connection,
                        "job",
                        job["job_id"],
                        "job-proposed",
                        {"set_code": job["set_code"], "source_digest": digest},
                    )
                    imported += 1
    return {"imported": imported, "existing": existing}


def validate_proposal_identities(
    connection: sqlite3.Connection, job: dict
) -> None:
    dependencies = set(job["dependencies"])
    for card in job["cards"]:
        identity = connection.execute(
            "SELECT implementation_status FROM card_identities WHERE oracle_id=?",
            (card["oracle_id"],),
        ).fetchone()
        if identity is not None and identity["implementation_status"] == "verified":
            raise ValueError(f"Oracle identity is already implemented: {card['oracle_id']}")
        owners = connection.execute(
            "SELECT j.id, j.kind, j.status FROM job_cards c JOIN jobs j ON j.id=c.job_id "
            "WHERE c.oracle_id=? AND j.id<>?",
            (card["oracle_id"], job["job_id"]),
        ).fetchall()
        for owner in owners:
            transferable = (
                owner["id"] in dependencies
                and owner["kind"] == "investigation"
                and owner["status"] == "investigated"
            )
            if not transferable and owner["status"] not in {
                "failed",
                "needs_foundation",
                "needs_review",
                "refused",
                "split",
                "superseded",
            }:
                raise ValueError(
                    f"Oracle identity already has a job: {card['oracle_id']} ({owner['id']})"
                )


def load_draft_manifest(path: Path) -> tuple[dict, list[tuple[dict, str]]]:
    path = path.resolve()
    manifest = json.loads(path.read_text(encoding="utf-8"))
    required = {
        "contract",
        "schema_version",
        "set_code",
        "base_commit",
        "drafts",
        "rejected",
    }
    if (
        not isinstance(manifest, dict)
        or set(manifest) != required
        or manifest.get("contract") != "card-edit-draft-batch-v1"
        or manifest.get("schema_version") != 1
        or manifest.get("rejected")
    ):
        raise ValueError(f"invalid or rejected draft manifest: {path}")
    jobs = []
    for entry in manifest["drafts"]:
        job_path = (path.parent / entry["path"]).resolve()
        if not job_path.is_relative_to(path.parent) or not job_path.is_file():
            raise ValueError(f"draft path is missing or unsafe: {entry['path']}")
        digest = store.sha256(job_path)
        if digest != entry["sha256"]:
            raise ValueError(f"draft digest changed: {entry['job_id']}")
        job = contract.parse_job(json.loads(job_path.read_text(encoding="utf-8")))
        if (
            job["job_id"] != entry["job_id"]
            or job["set_code"] != manifest["set_code"]
            or job["base_ref"] != manifest["base_commit"]
            or job["job_kind"] == "investigation"
        ):
            raise ValueError(f"draft metadata changed: {entry['job_id']}")
        jobs.append((job, digest))
    if not jobs:
        raise ValueError(f"draft manifest contains no jobs: {path}")
    return manifest, jobs


def plan(
    database: Path,
    output: Path,
    *,
    slots: int,
    base_commit: str | None = None,
    at: datetime | None = None,
) -> dict:
    if not 1 <= slots <= 12:
        raise ValueError("planner slots must be from 1 through 12")
    output = output.resolve()
    if output.exists():
        raise ValueError(f"planner output already exists: {output}")
    at = at or datetime.now(timezone.utc)
    with closing(store.connect(database)) as connection:
        store.create_schema(connection)
        proposals = load_proposals(connection, base_commit)
        if not proposals:
            raise ValueError("no reviewed global proposals are available")
        bases = {job["base_ref"] for job in proposals}
        if len(bases) != 1:
            raise ValueError("select one base when proposals span several bases")
        selected_base = next(iter(bases))
        snapshot = planning_snapshot(connection, selected_base)
        active_editors = connection.execute(
            "SELECT COUNT(*) FROM jobs WHERE kind != 'investigation' "
            "AND status IN ('queued', 'leased')"
        ).fetchone()[0]
        active_foundations = connection.execute(
            "SELECT COUNT(*) FROM jobs WHERE kind IN ('typed-foundation', "
            "'compiler-cluster') AND status IN ('queued', 'leased')"
        ).fetchone()[0]
        pipeline_jobs = connection.execute(
            "SELECT COUNT(*) FROM jobs WHERE kind != 'investigation' "
            "AND status IN ('blocked-base', 'queued', 'leased', "
            "'candidate-unverified', 'validating', 'verified-candidate')"
        ).fetchone()[0]
        pipeline_cards = connection.execute(
            "SELECT COALESCE(SUM(json_array_length(job_json, '$.cards')), 0) "
            "FROM jobs WHERE kind != 'investigation' AND status IN ("
            "'blocked-base', 'queued', 'leased', 'candidate-unverified', "
            "'validating', 'verified-candidate')"
        ).fetchone()[0]
        policy = connection.execute("SELECT * FROM planner_policy WHERE singleton=1").fetchone()
        horizon_limit = policy["horizon_epochs"] * policy["epoch_candidate_limit"]
        horizon_available = max(0, horizon_limit - pipeline_cards)
        editor_slots_available = max(0, slots - active_editors)
        foundation_slots_available = max(
            0, MAX_FOUNDATION_SLOTS - active_foundations
        )
        available = min(editor_slots_available, horizon_available)
        reservations = active_reservations(connection)
        active_claims = active_claim_owners(connection)
        prepared = prepare_scores(
            connection, proposals, reservations, active_claims, at
        )
        eligible = [job for job in prepared if not job["blocked_by"]]
        fairness_set = fairness_set_for_jobs(eligible)
        selected = select_jobs(
            eligible,
            available,
            fairness_set=fairness_set,
            card_capacity=horizon_available,
            foundation_capacity=foundation_slots_available,
        )
        selected_ids = {job["job_id"] for job in selected}
        selected_foundations = sum(is_foundation_job(job) for job in selected)
        selected_cards = sum(len(job["cards"]) for job in selected)
        selected_claims = {
            claim for job in selected for claim in job["requirement_keys"]
        }
        deferred = []
        for job in prepared:
            if job["job_id"] in selected_ids:
                continue
            conflicts = sorted(set(job["requirement_keys"]) & selected_claims)
            if job["blocked_by"]:
                reason = "blocked-owner"
            elif conflicts:
                reason = "selected-conflict"
            elif (
                is_foundation_job(job)
                and selected_foundations >= foundation_slots_available
            ):
                reason = "foundation-slot-limit"
            elif selected_cards + len(job["cards"]) > horizon_available:
                reason = "horizon-card-limit"
            else:
                reason = "lower-score"
            if available == 0:
                reason = (
                    "editor-slots-full"
                    if editor_slots_available == 0 and horizon_available > 0
                    else "horizon-full"
                )
            deferred.append(
                {
                    "job_id": job["job_id"],
                    "set_code": job["set_code"],
                    "reason": reason,
                    "blockers": job["blocked_by"] or conflicts[:8],
                    "score": job["score"],
                }
            )
        run_id = "plan-" + hashlib.sha256(
            f"{selected_base}:{snapshot['digest']}:{at.isoformat()}".encode()
        ).hexdigest()[:20]
        report = {
            "contract": "card-edit-global-plan-v1",
            "schema_version": 1,
            "run_id": run_id,
            "created_at": at.isoformat(),
            "base_commit": selected_base,
            "input_digest": snapshot["digest"],
            "requested_slots": slots,
            "available_slots": available,
            "scheduling_policy": {
                "foundation_slot_limit": MAX_FOUNDATION_SLOTS,
                "active_foundation_slots": active_foundations,
                "available_foundation_slots": foundation_slots_available,
                "active_editor_slots": active_editors,
                "available_editor_slots": editor_slots_available,
                "selected_foundation_slots": selected_foundations,
                "selected_cards": selected_cards,
                "fairness_set": fairness_set,
            },
            "horizon": {
                "epochs": policy["horizon_epochs"],
                "candidate_limit_per_epoch": policy["epoch_candidate_limit"],
                "pipeline_obligations": pipeline_jobs,
                "pipeline_obligation_cards": pipeline_cards,
                "available_cards": horizon_available,
                "capacity": horizon_limit,
            },
            "selected": [planner_job_result(job) for job in selected],
            "deferred": deferred,
        }
        with connection:
            connection.execute(
                "INSERT INTO planner_runs(id, status, base_commit, requested_slots, "
                "available_slots, input_digest, selection_json, created_at) "
                "VALUES(?, 'shadow', ?, ?, ?, ?, ?, ?)",
                (
                    run_id,
                    selected_base,
                    slots,
                    available,
                    snapshot["digest"],
                    store.canonical_json(report),
                    at.isoformat(),
                ),
            )
            for job in prepared:
                connection.execute(
                    "UPDATE job_planning SET score_json=? WHERE job_id=?",
                    (store.canonical_json(job["score_components"]), job["job_id"]),
                )
            store.record_event(
                connection,
                "planner-run",
                run_id,
                "plan-created",
                {"selected": sorted(selected_ids), "input_digest": snapshot["digest"]},
            )
    output.parent.mkdir(parents=True, exist_ok=True)
    output.write_text(store.pretty_json(report), encoding="utf-8")
    return report


def load_proposals(
    connection: sqlite3.Connection, base_commit: str | None
) -> list[dict]:
    parameters: tuple[object, ...] = ()
    clause = ""
    if base_commit is not None:
        if re.fullmatch(r"[0-9a-f]{40}", base_commit) is None:
            raise ValueError("base commit must be a 40-character lowercase hash")
        clause = "AND w.base_commit=?"
        parameters = (base_commit,)
    rows = connection.execute(
        "SELECT j.*, w.set_code, w.base_commit, p.available_at, p.source_digest "
        "FROM jobs j JOIN waves w ON w.id=j.wave_id "
        "JOIN job_planning p ON p.job_id=j.id "
        f"WHERE j.status='proposed' {clause} ORDER BY p.available_at, j.id",
        parameters,
    ).fetchall()
    return [
        {
            **json.loads(row["job_json"]),
            "available_at": row["available_at"],
            "source_digest": row["source_digest"],
        }
        for row in rows
    ]


def planning_snapshot(connection: sqlite3.Connection, base_commit: str) -> dict:
    proposals = [
        dict(row)
        for row in connection.execute(
            "SELECT j.id, j.status, p.source_digest FROM jobs j "
            "JOIN waves w ON w.id=j.wave_id JOIN job_planning p ON p.job_id=j.id "
            "WHERE w.base_commit=? AND j.status='proposed' ORDER BY j.id",
            (base_commit,),
        ).fetchall()
    ]
    claims = [
        dict(row)
        for row in connection.execute(
            "SELECT c.claim_key, c.job_id, j.status FROM claims c "
            "JOIN jobs j ON j.id=c.job_id ORDER BY c.claim_key"
        ).fetchall()
    ]
    reservations = [
        dict(row)
        for row in connection.execute(
            "SELECT claim_key, owner, reason, expires_epoch FROM owner_reservations "
            "ORDER BY claim_key"
        ).fetchall()
    ]
    policy = dict(
        connection.execute(
            "SELECT horizon_epochs, epoch_candidate_limit FROM planner_policy "
            "WHERE singleton=1"
        ).fetchone()
    )
    value = {
        "base_commit": base_commit,
        "proposals": proposals,
        "claims": claims,
        "reservations": reservations,
        "policy": policy,
    }
    return {
        "value": value,
        "digest": hashlib.sha256(store.canonical_json(value).encode()).hexdigest(),
    }


def active_claim_owners(connection: sqlite3.Connection) -> dict[str, dict]:
    return {
        row["claim_key"]: dict(row)
        for row in connection.execute(
            "SELECT c.claim_key, c.job_id, j.kind, j.status FROM claims c "
            "JOIN jobs j ON j.id=c.job_id ORDER BY c.claim_key"
        ).fetchall()
    }


def active_reservations(connection: sqlite3.Connection) -> dict[str, dict]:
    current_epoch = connection.execute(
        "SELECT COALESCE(MAX(epoch_number), 0) FROM epochs"
    ).fetchone()[0]
    return {
        row["claim_key"]: dict(row)
        for row in connection.execute(
            "SELECT * FROM owner_reservations ORDER BY claim_key"
        ).fetchall()
        if row["expires_epoch"] is None or row["expires_epoch"] >= current_epoch
    }


def prepare_scores(
    connection: sqlite3.Connection,
    proposals: list[dict],
    reservations: dict[str, dict],
    active_claims: dict[str, dict],
    at: datetime,
) -> list[dict]:
    requirement_counts = Counter(
        claim
        for job in proposals
        for claim, _ in store.job_requirement_rows(job)
    )
    dependent_counts = Counter(
        dependency for job in proposals for dependency in job["dependencies"]
    )
    inventory = {
        row["set_code"]: dict(row)
        for row in connection.execute("SELECT * FROM set_inventory").fetchall()
    }
    oldest_by_set = {}
    for job in proposals:
        stamp = parse_time(job["available_at"])
        oldest_by_set[job["set_code"]] = min(
            oldest_by_set.get(job["set_code"], stamp), stamp
        )
    oldest = min(oldest_by_set.values()) if oldest_by_set else at
    newest = max(oldest_by_set.values()) if oldest_by_set else at
    age_span = max((newest - oldest).total_seconds(), 1)
    prepared = []
    for job in proposals:
        requirements = [key for key, _ in store.job_requirement_rows(job)]
        dependencies = set(job["dependencies"])
        blocked = []
        for claim in requirements:
            owner = active_claims.get(claim)
            transferable = (
                owner is not None
                and owner["job_id"] in dependencies
                and owner["kind"] == "investigation"
                and owner["status"] == "investigated"
            )
            if owner is not None and owner["job_id"] != job["job_id"] and not transferable:
                blocked.append(claim)
            reservation = reservations.get(claim)
            if reservation is not None and reservation["owner"] != job["job_id"]:
                blocked.append(claim)
        available_at = parse_time(job["available_at"])
        age_days = max(0.0, (at - available_at).total_seconds() / 86400)
        set_row = inventory.get(job["set_code"])
        completion = (
            set_row["implemented_cards"] / set_row["total_cards"]
            if set_row and set_row["total_cards"]
            else 0.0
        )
        validation_items = len(job["path_grant"]["exact"]) + sum(
            len(value) for value in job["evidence"].values()
        )
        overlap = sum(max(0, requirement_counts[value] - 1) for value in requirements)
        hot_owner = sum(requirement_counts[value] >= 3 for value in requirements)
        fairness = (
            (newest - oldest_by_set[job["set_code"]]).total_seconds() / age_span
            if age_span
            else 0.0
        )
        components = {
            "cards_unlocked": 10.0 * len(job["cards"]),
            "dependent_jobs": 6.0 * dependent_counts[job["job_id"]],
            "age": min(age_days, 30.0) * 1.5,
            "set_completion": completion * 8.0,
            "set_fairness": fairness * 6.0,
            "foundation": 8.0 if job["job_kind"] == "typed-foundation" else 0.0,
            "compiler": 4.0 if job["job_kind"] == "compiler-cluster" else 0.0,
            "hot_owner": hot_owner * 2.0,
            "route_cost": -{"A": 0.0, "B": 5.0, "C": 9.0}[job["route"]],
            "validation_cost": -validation_items * 0.1,
            "overlap_risk": -overlap * 0.5,
        }
        prepared.append(
            {
                **job,
                "requirement_keys": requirements,
                "blocked_by": sorted(set(blocked)),
                "score_components": components,
                "score": round(sum(components.values()), 3),
            }
        )
    return prepared


def fairness_set_for_jobs(jobs: list[dict]) -> str | None:
    if not jobs:
        return None
    completion_by_set = {
        set_code: max(
            job["score_components"]["set_completion"]
            for job in jobs
            if job["set_code"] == set_code
        )
        for set_code in {job["set_code"] for job in jobs}
    }
    highest = max(completion_by_set.values())
    leaders = {
        set_code
        for set_code, completion in completion_by_set.items()
        if completion == highest
    }
    candidates = jobs
    if len(leaders) == 1:
        outside = [job for job in jobs if job["set_code"] not in leaders]
        if outside:
            candidates = outside
    oldest = min(
        candidates,
        key=lambda job: (parse_time(job["available_at"]), job["job_id"]),
    )
    return oldest["set_code"]


def select_jobs(
    jobs: list[dict],
    available: int,
    *,
    fairness_set: str | None = None,
    card_capacity: int | None = None,
    foundation_capacity: int = MAX_FOUNDATION_SLOTS,
) -> list[dict]:
    if available <= 0 or not jobs:
        return []
    if card_capacity is None:
        card_capacity = sum(len(job["cards"]) for job in jobs)
    if card_capacity < 1:
        return []
    by_score = sorted(
        (
            job
            for job in jobs
            if len(job["cards"]) <= card_capacity
            and (not is_foundation_job(job) or foundation_capacity > 0)
        ),
        key=lambda job: (-job["score"], -len(job["cards"]), job["job_id"]),
    )
    if not by_score:
        return []
    options = []
    for seed in [None, *by_score]:
        selected = [] if seed is None else [seed]
        occupied = set() if seed is None else set(seed["requirement_keys"])
        foundation_slots = int(is_foundation_job(seed)) if seed is not None else 0
        selected_cards = len(seed["cards"]) if seed is not None else 0
        for job in by_score:
            if job is seed or len(selected) >= available:
                continue
            foundation = is_foundation_job(job)
            if (
                occupied.isdisjoint(job["requirement_keys"])
                and foundation_slots + int(foundation) <= foundation_capacity
                and selected_cards + len(job["cards"]) <= card_capacity
            ):
                selected.append(job)
                occupied.update(job["requirement_keys"])
                foundation_slots += int(foundation)
                selected_cards += len(job["cards"])
        options.append(selected)
    fullest = max(len(values) for values in options)
    if fairness_set is not None:
        fair = fill_independent_slots(
            by_score,
            fullest,
            fairness_set=fairness_set,
            card_capacity=card_capacity,
            foundation_capacity=foundation_capacity,
        )
        if fair is not None:
            options.append(fair)
    for target in range(min(available, len(by_score)), fullest, -1):
        filled = fill_independent_slots(
            by_score,
            target,
            fairness_set=fairness_set,
            card_capacity=card_capacity,
            foundation_capacity=foundation_capacity,
        )
        if filled is None and fairness_set is not None:
            filled = fill_independent_slots(
                by_score,
                target,
                card_capacity=card_capacity,
                foundation_capacity=foundation_capacity,
            )
        if filled is not None:
            options.append(filled)
            break
    selected = max(
        options,
        key=lambda values: (
            len(values),
            int(
                fairness_set is not None
                and any(job["set_code"] == fairness_set for job in values)
            ),
            round(sum(job["score"] for job in values), 3),
            sum(len(job["cards"]) for job in values),
            len({job["set_code"] for job in values}),
            tuple(sorted(job["job_id"] for job in values)),
        ),
    )
    return sorted(selected, key=lambda job: (-job["score"], job["job_id"]))


def is_foundation_job(job: dict | None) -> bool:
    return job is not None and job.get("job_kind") in FOUNDATION_JOB_KINDS


def fill_independent_slots(
    jobs: list[dict],
    target: int,
    *,
    fairness_set: str | None = None,
    card_capacity: int | None = None,
    foundation_capacity: int = MAX_FOUNDATION_SLOTS,
) -> list[dict] | None:
    """Find a target-sized conflict-free set after the weighted greedy pass misses it."""

    if card_capacity is None:
        card_capacity = sum(len(job["cards"]) for job in jobs)

    frequencies = Counter(
        claim for job in jobs for claim in set(job["requirement_keys"])
    )
    empty: list[tuple[dict, frozenset[str]]] = []
    empty_counts: Counter[tuple[bool, int, bool]] = Counter()
    constrained: list[tuple[dict, frozenset[str]]] = []
    for job in sorted(
        jobs,
        key=lambda value: (
            len(
                {
                    claim
                    for claim in value["requirement_keys"]
                    if frequencies[claim] > 1
                }
            ),
            -value["score"],
            value["job_id"],
        ),
    ):
        conflicts = frozenset(
            claim for claim in job["requirement_keys"] if frequencies[claim] > 1
        )
        if not conflicts:
            profile = (
                is_foundation_job(job),
                len(job["cards"]),
                fairness_set is not None and job["set_code"] == fairness_set,
            )
            if empty_counts[profile] < target:
                empty.append((job, conflicts))
                empty_counts[profile] += 1
            continue
        if any(
            kept.issubset(conflicts)
            and is_foundation_job(kept_job) <= is_foundation_job(job)
            and len(kept_job["cards"]) <= len(job["cards"])
            and kept_job["score"] >= job["score"]
            and (
                fairness_set is None
                or (kept_job["set_code"] == fairness_set)
                == (job["set_code"] == fairness_set)
            )
            for kept_job, kept in constrained
        ):
            continue
        constrained.append((job, conflicts))
    prepared = [*empty, *constrained]

    def search(
        candidates: list[tuple[dict, frozenset[str]]],
        selected: list[dict],
        foundation_slots: int,
        selected_cards: int,
    ) -> list[dict] | None:
        needed = target - len(selected)
        if needed == 0:
            if fairness_set is not None and not any(
                job["set_code"] == fairness_set for job in selected
            ):
                return None
            return selected
        if len(candidates) < needed:
            return None
        if (
            fairness_set is not None
            and not any(job["set_code"] == fairness_set for job in selected)
            and not any(job["set_code"] == fairness_set for job, _ in candidates)
        ):
            return None
        for position, (job, claims) in enumerate(candidates):
            next_foundation_slots = foundation_slots + int(is_foundation_job(job))
            if next_foundation_slots > foundation_capacity:
                continue
            next_selected_cards = selected_cards + len(job["cards"])
            if next_selected_cards > card_capacity:
                continue
            compatible = [
                candidate
                for candidate in candidates[position + 1 :]
                if claims.isdisjoint(candidate[1])
            ]
            if len(compatible) < needed - 1:
                continue
            result = search(
                compatible,
                [*selected, job],
                next_foundation_slots,
                next_selected_cards,
            )
            if result is not None:
                return result
        return None

    return search(prepared, [], 0, 0)


def planner_job_result(job: dict) -> dict:
    return {
        "job_id": job["job_id"],
        "set_code": job["set_code"],
        "job_kind": job["job_kind"],
        "route": job["route"],
        "card_count": len(job["cards"]),
        "source_digest": job["source_digest"],
        "score": job["score"],
        "score_components": job["score_components"],
        "claims": job["requirement_keys"],
    }


def activate(database: Path, plan_path: Path) -> dict:
    report = json.loads(plan_path.read_text(encoding="utf-8"))
    if report.get("contract") != "card-edit-global-plan-v1" or report.get(
        "schema_version"
    ) != 1:
        raise ValueError("unsupported global planner report")
    selected_ids = [row["job_id"] for row in report["selected"]]
    if len(selected_ids) != len(set(selected_ids)):
        raise ValueError("global planner report repeats a job")
    with closing(store.connect(database)) as connection:
        store.create_schema(connection)
        connection.execute("BEGIN IMMEDIATE")
        try:
            run = connection.execute(
                "SELECT * FROM planner_runs WHERE id=?", (report["run_id"],)
            ).fetchone()
            if (
                run is None
                or run["status"] != "shadow"
                or json.loads(run["selection_json"]) != report
            ):
                raise ValueError("planner run is absent, changed, or already activated")
            snapshot = planning_snapshot(connection, report["base_commit"])
            if snapshot["digest"] != report["input_digest"]:
                raise ValueError("planner inputs changed; create a new plan")
            selected_jobs = []
            for job_id in selected_ids:
                row = connection.execute(
                    "SELECT job_json FROM jobs WHERE id=? AND status='proposed'",
                    (job_id,),
                ).fetchone()
                if row is None:
                    raise ValueError(f"proposal changed before activation: {job_id}")
                selected_jobs.append(json.loads(row["job_json"]))
            ensure_conflict_free(selected_jobs)
            for job in selected_jobs:
                acquire_job_claims(connection, job)
                changed = connection.execute(
                    "UPDATE jobs SET status='queued', updated_at=? "
                    "WHERE id=? AND status='proposed'",
                    (store.now(), job["job_id"]),
                ).rowcount
                if changed != 1:
                    raise ValueError(f"proposal changed before activation: {job['job_id']}")
                store.record_event(
                    connection,
                    "job",
                    job["job_id"],
                    "job-activated",
                    {"planner_run": report["run_id"]},
                )
            stamp = store.now()
            connection.execute(
                "UPDATE planner_runs SET status='activated', activated_at=? "
                "WHERE id=? AND status='shadow'",
                (stamp, report["run_id"]),
            )
            store.record_event(
                connection,
                "planner-run",
                report["run_id"],
                "plan-activated",
                {"jobs": selected_ids},
            )
            connection.commit()
        except Exception:
            connection.rollback()
            raise
    return {"run_id": report["run_id"], "activated": selected_ids}


def acquire_job_claims(connection: sqlite3.Connection, job: dict) -> None:
    dependencies = set(job["dependencies"])
    reservations = active_reservations(connection)
    for claim_key, claim_kind in store.job_requirement_rows(job):
        reservation = reservations.get(claim_key)
        if reservation is not None and reservation["owner"] != job["job_id"]:
            raise ValueError(f"owner reservation blocks {job['job_id']}: {claim_key}")
        owner = connection.execute(
            "SELECT c.job_id, j.kind, j.status FROM claims c "
            "JOIN jobs j ON j.id=c.job_id WHERE c.claim_key=?",
            (claim_key,),
        ).fetchone()
        if owner is not None:
            if owner["job_id"] == job["job_id"]:
                continue
            transferable = (
                owner["job_id"] in dependencies
                and owner["kind"] == "investigation"
                and owner["status"] == "investigated"
            )
            if not transferable:
                raise ValueError(f"active claim blocks {job['job_id']}: {claim_key}")
            connection.execute("DELETE FROM claims WHERE claim_key=?", (claim_key,))
        connection.execute(
            "INSERT INTO claims(claim_key, job_id, claim_kind) VALUES(?, ?, ?)",
            (claim_key, job["job_id"], claim_kind),
        )


def ensure_conflict_free(jobs: list[dict]) -> None:
    owners = {}
    for job in jobs:
        for claim, _ in store.job_requirement_rows(job):
            if claim in owners:
                raise ValueError(
                    f"planner selected conflicting jobs: {owners[claim]}, {job['job_id']}"
                )
            owners[claim] = job["job_id"]


def reserve_owner(
    database: Path,
    claim: str,
    owner: str,
    reason: str,
    expires_epoch: int | None,
) -> None:
    if ":" not in claim or not owner or not reason.strip():
        raise ValueError("owner reservation requires a claim, owner, and reason")
    if expires_epoch is not None and expires_epoch < 1:
        raise ValueError("reservation epoch must be positive")
    with closing(store.connect(database)) as connection:
        store.create_schema(connection)
        stamp = store.now()
        with connection:
            connection.execute(
                "INSERT INTO owner_reservations(claim_key, owner, reason, expires_epoch, "
                "created_at, updated_at) VALUES(?, ?, ?, ?, ?, ?) "
                "ON CONFLICT(claim_key) DO UPDATE SET owner=excluded.owner, "
                "reason=excluded.reason, expires_epoch=excluded.expires_epoch, "
                "updated_at=excluded.updated_at",
                (claim, owner, reason.strip(), expires_epoch, stamp, stamp),
            )
            store.record_event(
                connection,
                "owner-reservation",
                claim,
                "owner-reserved",
                {"owner": owner, "reason": reason.strip(), "expires_epoch": expires_epoch},
            )


def release_owner(database: Path, claim: str) -> None:
    with closing(store.connect(database)) as connection:
        store.create_schema(connection)
        with connection:
            changed = connection.execute(
                "DELETE FROM owner_reservations WHERE claim_key=?", (claim,)
            ).rowcount
            if changed != 1:
                raise ValueError(f"unknown owner reservation: {claim}")
            store.record_event(
                connection, "owner-reservation", claim, "owner-released", {}
            )


def set_policy(
    database: Path, *, horizon_epochs: int, epoch_candidate_limit: int
) -> None:
    if not 1 <= horizon_epochs <= 4 or not 1 <= epoch_candidate_limit <= 32:
        raise ValueError("planner policy exceeds bounded limits")
    with closing(store.connect(database)) as connection:
        store.create_schema(connection)
        with connection:
            connection.execute(
                "UPDATE planner_policy SET horizon_epochs=?, epoch_candidate_limit=?, "
                "updated_at=? WHERE singleton=1",
                (horizon_epochs, epoch_candidate_limit, store.now()),
            )
            store.record_event(
                connection,
                "planner-policy",
                "global",
                "planner-policy-updated",
                {
                    "horizon_epochs": horizon_epochs,
                    "epoch_candidate_limit": epoch_candidate_limit,
                },
            )


def global_status(database: Path) -> dict:
    with closing(store.connect(database)) as connection:
        store.create_schema(connection)
        queue = connection.execute(
            "SELECT leasing_paused, reason, lease_authority, updated_at "
            "FROM queue_control WHERE singleton=1"
        ).fetchone()
        return {
            "queue": dict(queue),
            "sets": [
                dict(row)
                for row in connection.execute(
                    "SELECT set_code, total_cards, implemented_cards FROM set_inventory "
                    "ORDER BY set_code"
                ).fetchall()
            ],
            "jobs": [
                dict(row)
                for row in connection.execute(
                    "SELECT status, COUNT(*) AS count FROM jobs GROUP BY status ORDER BY status"
                ).fetchall()
            ],
            "reservations": [
                dict(row)
                for row in connection.execute(
                    "SELECT claim_key, owner, reason, expires_epoch FROM owner_reservations "
                    "ORDER BY claim_key"
                ).fetchall()
            ],
        }


def parse_time(value: str) -> datetime:
    parsed = datetime.fromisoformat(value)
    return parsed if parsed.tzinfo is not None else parsed.replace(tzinfo=timezone.utc)


def summary(report: dict) -> dict:
    return {
        "run_id": report["run_id"],
        "available_slots": report["available_slots"],
        "selected": [row["job_id"] for row in report["selected"]],
        "deferred": len(report["deferred"]),
    }


if __name__ == "__main__":
    try:
        raise SystemExit(main())
    except (OSError, ValueError, KeyError, json.JSONDecodeError, sqlite3.Error) as error:
        print(f"global card-agent failed: {error}", file=sys.stderr)
        raise SystemExit(2) from error
