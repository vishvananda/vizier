"""Review and atomically replace terminal jobs without discarding their evidence."""

from __future__ import annotations

from contextlib import closing
import hashlib
import json
from pathlib import Path

import card_agent_contract as contract
import card_agent_store as store
from card_agent_store import canonical_digest as digest


CONTRACT = "card-job-supersession-v1"
TERMINAL = frozenset({"failed", "needs_foundation", "needs_review", "refused", "split"})
RETRY_FLOOR = "automatic_edit_retries_floor"


def job_row(connection, job_id: str):
    row = connection.execute("SELECT * FROM jobs WHERE id=?", (job_id,)).fetchone()
    if row is None:
        raise ValueError(f"unknown job: {job_id}")
    return row


def snapshot(connection, job_id: str) -> dict:
    return {
        "job": dict(job_row(connection, job_id)),
        "claims": [dict(row) for row in connection.execute(
            "SELECT * FROM claims WHERE job_id=? ORDER BY claim_key", (job_id,),
        )],
        "candidates": [dict(row) for row in connection.execute(
            "SELECT * FROM candidates WHERE job_id=? ORDER BY generation", (job_id,),
        )],
    }


def prepare(database: Path, old_ids: list[str], replacement_ids: list[str]) -> dict:
    """Make an unsigned draft; ambiguous/released claims need explicit review."""
    require_ids(old_ids, "old jobs")
    require_ids(replacement_ids, "replacement jobs")
    if set(old_ids) & set(replacement_ids):
        raise ValueError("a job cannot replace itself")
    with closing(store.connect(database)) as connection:
        store.create_schema(connection)
        replacements = [json.loads(job_row(connection, value)["job_json"]) for value in replacement_ids]
        bases = {job["base_ref"] for job in replacements}
        if len(bases) != 1:
            raise ValueError("replacement jobs must share one exact base")
        claims = []
        sources = []
        for job_id in old_ids:
            saved = snapshot(connection, job_id)
            old = json.loads(saved["job"]["job_json"])
            if saved["job"]["status"] not in TERMINAL:
                raise ValueError(f"only terminal work can be superseded: {job_id}")
            successors = [job["job_id"] for job in replacements if card_ids(old) & card_ids(job)]
            sources.append({"job_id": job_id, "snapshot_sha256": store.canonical_digest(saved), "successors": successors})
            for claim in saved["claims"]:
                targets = [job["job_id"] for job in replacements if job["job_id"] in successors
                           and claim["claim_key"] in dict(store.job_requirement_rows(job))]
                claims.append({"claim_key": claim["claim_key"], "owner": job_id,
                               "target": targets[0] if len(targets) == 1 else None, "release_reason": ""})
        return {
            "contract": CONTRACT, "schema_version": 1, "base_commit": bases.pop(),
            "reviewed_by": "", "reason": "", "sources": sources, "claims": claims,
            "replacements": [{"job_id": job["job_id"], "job_sha256": store.canonical_digest(job)} for job in replacements],
        }


def apply(database: Path, review_path: Path) -> dict:
    encoded = review_path.read_bytes()
    review = json.loads(encoded)
    validate_review(review)
    review_digest = hashlib.sha256(encoded).hexdigest()
    source_ids = [source["job_id"] for source in review["sources"]]
    with closing(store.connect(database)) as connection:
        store.create_schema(connection)
        connection.execute("BEGIN IMMEDIATE")
        try:
            existing = [connection.execute(
                "SELECT review_digest FROM job_supersessions WHERE job_id=?", (job_id,),
            ).fetchone() for job_id in source_ids]
            if any(existing):
                if not all(row and row[0] == review_digest for row in existing):
                    raise ValueError("a source job already has a different supersession")
                connection.rollback()
                return {"status": "already-applied", "review_digest": review_digest, "superseded": source_ids}
            store.require_lease_authority(connection, None)
            if not store.leasing_paused(connection) or store.live_lease_count(connection):
                raise ValueError("supersession requires a paused, quiescent queue")
            jobs = validate_replacements(connection, review)
            saved = validate_sources(connection, review, jobs)
            validate_claims(connection, review, jobs, saved)
            if store.register_artifact(connection, review_path, "application/json") != review_digest:
                raise ValueError("supersession review changed during application")
            apply_checked(connection, review, review_digest, saved)
            connection.commit()
        except Exception:
            connection.rollback()
            raise
    return {"status": "applied", "review_digest": review_digest, "superseded": source_ids}




def apply_checked(connection, review, review_digest, saved):
    """Mutate a validated supersession inside the caller's authority transaction."""
    retry_floors = []
    for replacement in review["replacements"]:
        if RETRY_FLOOR not in replacement:
            continue
        job_id = replacement["job_id"]
        previous = job_row(connection, job_id)["automatic_edit_retries"]
        floor = replacement[RETRY_FLOOR]
        # A replacement's initial dispatch can spend a reviewed remaining
        # attempt. Floor 1 prevents another --retry-failures 1 retry; it
        # grants no new attempts and never resets existing consumption.
        connection.execute(
            "UPDATE jobs SET automatic_edit_retries=MAX(automatic_edit_retries, ?) WHERE id=?",
            (floor, job_id),
        )
        retry_floors.append({"job_id": job_id, RETRY_FLOOR: floor,
                             "previous": previous, "applied": max(previous, floor)})
    for claim in review["claims"]:
        if claim["target"] is None:
            connection.execute("DELETE FROM claims WHERE claim_key=? AND job_id=?",
                               (claim["claim_key"], claim["owner"]))
        else:
            connection.execute("UPDATE claims SET job_id=? WHERE claim_key=? AND job_id=?",
                               (claim["target"], claim["claim_key"], claim["owner"]))
    stamp = store.now()
    for source in review["sources"]:
        job_id = source["job_id"]
        connection.execute("UPDATE jobs SET status='superseded', updated_at=? WHERE id=?", (stamp, job_id))
        connection.execute(
            "UPDATE candidates SET status='superseded', updated_at=? WHERE job_id=? "
            "AND status NOT IN ('promoted','absorbed','superseded')", (stamp, job_id),
        )
        connection.execute(
            "UPDATE candidate_quarantine SET status='superseded',resolved_at=? "
            "WHERE job_id=? AND status='parked'", (stamp, job_id),
        )
        connection.execute(
            "INSERT INTO job_supersessions(job_id, review_digest, snapshot_digest, prior_status, "
            "successors_json, created_at) VALUES(?, ?, ?, ?, ?, ?)",
            (job_id, review_digest, source["snapshot_sha256"], saved[job_id]["job"]["status"],
             store.canonical_json(source["successors"]), stamp),
        )
        payload = {
            "review_digest": review_digest, "successors": source["successors"],
            "previous": saved[job_id], "claims": [c for c in review["claims"] if c["owner"] == job_id],
        }
        if retry_floors:
            payload["replacement_retry_floors"] = [
                item for item in retry_floors if item["job_id"] in source["successors"]
            ]
        store.record_event(connection, "job", job_id, "job-superseded", payload)

def validate_review(review: dict) -> None:
    if not isinstance(review, dict) or set(review) != {
        "contract", "schema_version", "base_commit", "reviewed_by", "reason", "sources", "replacements", "claims",
    } or review["contract"] != CONTRACT or review["schema_version"] != 1:
        raise ValueError("invalid supersession review")
    require_text(review["reviewed_by"], "reviewer", 120)
    require_text(review["reason"], "review reason", 2000)
    for key, fields in (("sources", {"job_id", "snapshot_sha256", "successors"}),
                        ("replacements", {"job_id", "job_sha256"}),
                        ("claims", {"claim_key", "owner", "target", "release_reason"})):
        if not isinstance(review[key], list) or len(review[key]) > 4096:
            raise ValueError(f"invalid supersession {key}")
        optional = {RETRY_FLOOR} if key == "replacements" else set()
        if any(not isinstance(row, dict) or set(row) - optional != fields for row in review[key]):
            raise ValueError(f"invalid supersession {key} entry")
    for row in review["replacements"]:
        if RETRY_FLOOR in row and (
            type(row[RETRY_FLOOR]) is not int or row[RETRY_FLOOR] not in (0, 1)
        ):
            raise ValueError("automatic edit retries floor must be integer 0 or 1")
    old_ids = [row["job_id"] for row in review["sources"]]
    new_ids = [row["job_id"] for row in review["replacements"]]
    require_ids(old_ids, "old jobs")
    require_ids(new_ids, "replacement jobs")
    if set(old_ids) & set(new_ids):
        raise ValueError("a job cannot replace itself")
    for row in review["sources"]:
        require_ids(row["successors"], "successors")
        if not set(row["successors"]) <= set(new_ids):
            raise ValueError("successor is absent from replacement jobs")


def validate_replacements(connection, review: dict) -> dict:
    jobs = {}
    old_ids = {row["job_id"] for row in review["sources"]}
    used = {value for row in review["sources"] for value in row["successors"]}
    for item in review["replacements"]:
        row = job_row(connection, item["job_id"])
        job = contract.parse_job(json.loads(row["job_json"]))
        if row["status"] != "proposed" or store.canonical_digest(job) != item["job_sha256"]:
            raise ValueError(f"replacement proposal changed: {item['job_id']}")
        wave = connection.execute("SELECT * FROM waves WHERE id=?", (row["wave_id"],)).fetchone()
        planning = connection.execute("SELECT 1 FROM job_planning WHERE job_id=?", (row["id"],)).fetchone()
        if (
            not planning or not wave["green_base"]
            or wave["base_commit"] != review["base_commit"]
            or job["base_ref"] != review["base_commit"]
        ):
            raise ValueError("replacement requires a reviewed proposal on the green target base")
        if job["job_id"] not in used or old_ids & set(job["dependencies"]):
            raise ValueError("replacement is unrelated or depends on the superseded work")
        for oracle_id in card_ids(job):
            known = connection.execute(
                "SELECT implementation_status FROM card_identities WHERE oracle_id=?", (oracle_id,),
            ).fetchone()
            if known and known[0] == "verified":
                raise ValueError(f"replacement card is already implemented: {oracle_id}")
        jobs[job["job_id"]] = job
    return jobs


def validate_sources(connection, review: dict, jobs: dict) -> dict:
    saved = {}
    for source in review["sources"]:
        job_id = source["job_id"]
        old = snapshot(connection, job_id)
        if old["job"]["status"] not in TERMINAL or store.canonical_digest(old) != source["snapshot_sha256"]:
            raise ValueError(f"source job changed since review: {job_id}")
        for candidate in old["candidates"]:
            artifact = connection.execute(
                "SELECT uri FROM artifacts WHERE digest=?", (candidate["bundle_digest"],),
            ).fetchone()
            if not artifact or not Path(artifact[0]).is_file() or store.sha256(Path(artifact[0])) != candidate["bundle_digest"]:
                raise ValueError(f"retained candidate bundle is missing or corrupt: {candidate['id']}")
        previous_cards = card_ids(json.loads(old["job"]["job_json"]))
        successors = [jobs[value] for value in source["successors"]]
        if not previous_cards <= set().union(*(card_ids(job) for job in successors)):
            raise ValueError(f"replacement drops cards from {job_id}")
        if any(not previous_cards & card_ids(job) for job in successors):
            raise ValueError(f"replacement has no card in common with {job_id}")
        if connection.execute(
            "SELECT 1 FROM refresh_requests WHERE job_id=? AND status='pending'", (job_id,),
        ).fetchone() or connection.execute(
            "SELECT 1 FROM epoch_candidates e JOIN epochs p ON p.id=e.epoch_id "
            "JOIN candidates c ON c.id=e.candidate_id WHERE c.job_id=? AND p.status='frozen' "
            "AND e.disposition='selected'", (job_id,),
        ).fetchone():
            raise ValueError("source still belongs to pending refresh work or a frozen epoch")
        saved[job_id] = old
    return saved


def validate_claims(connection, review: dict, jobs: dict, saved: dict) -> None:
    held = {claim["claim_key"]: claim for value in saved.values() for claim in value["claims"]}
    claims = review["claims"]
    if (
        any(not isinstance(claim["claim_key"], str) for claim in claims)
        or len({c["claim_key"] for c in claims}) != len(claims)
    ):
        raise ValueError("supersession repeats or misnames a claim")
    if set(held) != {claim["claim_key"] for claim in claims}:
        raise ValueError("review must account for exactly the retained claims")
    successors = {row["job_id"]: row["successors"] for row in review["sources"]}
    epoch = connection.execute("SELECT COALESCE(MAX(epoch_number),0) FROM epochs").fetchone()[0]
    for claim in claims:
        key, target = claim["claim_key"], claim["target"]
        if claim["owner"] != held[key]["job_id"]:
            raise ValueError("claim ownership changed since review")
        if target is None:
            require_text(claim["release_reason"], "claim release reason", 1000)
            if held[key]["claim_kind"] == "oracle" or any(
                key in dict(store.job_requirement_rows(job)) for job in jobs.values()
            ):
                raise ValueError("required or Oracle claims must transfer, not be released")
            continue
        if (
            target not in successors[claim["owner"]]
            or key not in dict(store.job_requirement_rows(jobs[target]))
            or claim["release_reason"] != ""
        ):
            raise ValueError("claim target must be a successor that requires the claim")
        reservation = connection.execute("SELECT * FROM owner_reservations WHERE claim_key=?", (key,)).fetchone()
        if reservation and reservation["owner"] != target and (
            reservation["expires_epoch"] is None or reservation["expires_epoch"] >= epoch
        ):
            raise ValueError(f"owner reservation blocks claim transfer: {key}")


def card_ids(job: dict) -> set[str]:
    return {card["oracle_id"] for card in job["cards"]}


def require_ids(values, label: str) -> None:
    if (
        not isinstance(values, list) or not 1 <= len(values) <= 128
        or any(not isinstance(value, str) or not value for value in values)
        or len(set(values)) != len(values)
    ):
        raise ValueError(f"{label} must be a nonempty, distinct bounded list")


def require_text(value, label: str, maximum: int) -> None:
    if not isinstance(value, str) or not 1 <= len(value.strip()) <= maximum:
        raise ValueError(f"{label} is required")
