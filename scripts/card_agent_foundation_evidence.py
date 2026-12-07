"""Foundation evidence selected by card authors or an explicit retained-epoch repair."""

from __future__ import annotations

from contextlib import closing
import json
from pathlib import Path
import re

import card_agent_store as store


def validate_cases(cases: object, label: str, *, required: bool = True) -> list[str]:
    if (not isinstance(cases, list) or len(cases) > 24
            or any(not isinstance(case, str) or re.fullmatch(r"foundation\.[a-z0-9_.-]+", case) is None for case in cases)
            or len(set(cases)) != len(cases) or (required and not cases)):
        raise ValueError(f"{label}: select relevant existing foundation case IDs in the support shard before check; missing foundations require escalation")
    return cases


def card_cases(root: Path, job: dict, card: dict, *, required: bool = True) -> list[str]:
    """Preserve explicit card links; job-wide checks are not per-card links."""
    assigned = job.get("evidence", {}).get("foundation_cases", [])
    oracle = card["oracle_id"]
    # The card's own set: a corpus-wide packet's cards come from several.
    code = card.get("source", {}).get("set") or job["set_code"]
    path = root / "fixtures" / "card-support" / code / "cards" / oracle[:2] / f"{oracle}.json"
    if path.is_symlink():
        raise ValueError("per-card foundation evidence must be a regular support shard")
    selected = json.loads(path.read_text())["foundation_cases"] if path.is_file() else []
    selected = validate_cases(selected, card["name"], required=False)
    # A legacy one-card assignment has an unambiguous default. A batch does
    # not: each card must select its own evidence instead of inheriting every
    # sibling's foundation. Neither path removes the job's execution duties.
    if not selected and len(job["cards"]) == 1:
        selected = assigned
    return validate_cases(selected, card["name"], required=required)


def read_repair(path: Path | None) -> dict | None:
    if path is None:
        return None
    value = json.loads(path.read_text())
    fields = {"contract", "epoch_id", "base_commit", "failed_build_id", "reviewed_by", "reason", "candidates"}
    if not isinstance(value, dict) or set(value) != fields or value["contract"] != "card-foundation-evidence-repair-v1":
        raise ValueError("invalid foundation evidence repair")
    for field in fields - {"candidates"}:
        if not isinstance(value[field], str) or not value[field].strip() or len(value[field]) > 2000:
            raise ValueError(f"invalid evidence repair {field}")
    if not isinstance(value["candidates"], list) or not 1 <= len(value["candidates"]) <= 32:
        raise ValueError("evidence repair requires a bounded candidate list")
    return value


def validate_repair(value: dict, epoch: dict, contexts: list[dict]) -> dict[str, list[str]]:
    if value["epoch_id"] != epoch["id"] or value["base_commit"] != epoch["base_commit"]:
        raise ValueError("evidence repair does not match the frozen epoch")
    expected = {context["candidate"]["id"]: context for context in contexts}
    seen = set()
    evidence = {}
    for entry in value["candidates"]:
        if not isinstance(entry, dict) or set(entry) != {"candidate_id", "commit", "cards"}:
            raise ValueError("invalid evidence repair candidate")
        identity = entry["candidate_id"]
        if not isinstance(identity, str) or identity in seen or identity not in expected:
            raise ValueError("evidence repair repeats or replaces a frozen candidate")
        seen.add(identity)
        context = expected[identity]
        if entry["commit"] != context["candidate"]["commit_hash"]:
            raise ValueError("evidence repair candidate commit changed")
        cards = {card["oracle_id"] for card in context["job"]["cards"]}
        if not isinstance(entry["cards"], dict) or set(entry["cards"]) != cards:
            raise ValueError("evidence repair must cover exactly the candidate's cards")
        for oracle, proof in entry["cards"].items():
            if (not isinstance(proof, dict) or set(proof) != {"foundation_cases", "reason"}
                    or not isinstance(proof["reason"], str) or not proof["reason"].strip() or len(proof["reason"]) > 2000):
                raise ValueError("each repaired card needs an evidence rationale")
            evidence[oracle] = validate_cases(proof["foundation_cases"], oracle)
    if seen != set(expected):
        raise ValueError("evidence repair must cover exactly the frozen candidate batch")
    return evidence


def record_repair(database: Path, build_id: str, path: Path, value: dict) -> None:
    with closing(store.connect(database)) as connection, connection:
        digest = store.register_artifact(connection, path, "application/json")
        store.record_event(connection, "epoch-build", build_id, "foundation-evidence-repair", {
            "artifact_digest": digest, "reviewed_by": value["reviewed_by"],
            "failed_build_id": value["failed_build_id"], "reason": value["reason"],
        })


def require_publication_failure(database: Path, epoch: dict, value: dict) -> None:
    with closing(store.connect(database)) as connection:
        build = connection.execute("SELECT id,status FROM epoch_builds WHERE epoch_id=? ORDER BY build_number DESC LIMIT 1", (epoch["id"],)).fetchone()
        stage = connection.execute("SELECT stage,status FROM epoch_build_stages WHERE build_id=? ORDER BY position DESC LIMIT 1", (value["failed_build_id"],)).fetchone()
        review = connection.execute("SELECT id FROM jobs WHERE kind='semantic-review' AND json_extract(job_json,'$.lineage_id')=? LIMIT 1", (f"epoch-{epoch['id'][:70]}",)).fetchone()
    if (not build or build["id"] != value["failed_build_id"] or build["status"] != "failed"
            or not stage or stage["stage"] != "publication" or stage["status"] != "failed" or review):
        raise ValueError("evidence repair requires the latest publication failure before semantic review")


def retained_cases(connection, epoch_id: str, contexts: list[dict]) -> dict[str, list[str]]:
    """Carry only exact-candidate, artifact-backed evidence through later builds."""
    from card_agent_epoch_checkpoint import artifact
    rows = connection.execute(
        "SELECT e.payload_json FROM events e JOIN epoch_builds b ON b.id=e.entity_id "
        "WHERE e.entity_type='epoch-build' AND e.event_type='foundation-evidence-repair' "
        "AND b.epoch_id=? ORDER BY e.id", (epoch_id,),
    ).fetchall()
    selected = {c["candidate"]["id"]: c for c in contexts}
    evidence = {}
    for row in rows:
        value = read_repair(artifact(connection, json.loads(row[0])["artifact_digest"]))
        if value["epoch_id"] != epoch_id:
            raise ValueError("retained evidence belongs to another epoch")
        for entry in value["candidates"]:
            context = selected.get(entry["candidate_id"])
            if context is None:
                continue  # A reviewed replacement supplies its own evidence.
            partial = {**value, "candidates": [entry]}
            epoch = {"id": epoch_id, "base_commit": context["candidate"]["base_commit"]}
            evidence.update(validate_repair(partial, epoch, [context]))
    return evidence


def permits_shard_change(context, path, before, after, evidence) -> bool:
    """Publication may change reviewed foundation links, not other card facts."""
    for card in context["job"]["cards"]:
        oracle = card["oracle_id"]
        code = card.get("source", {}).get("set") or context["job"]["set_code"]
        expected = f"fixtures/card-support/{code}/cards/{oracle[:2]}/{oracle}.json"
        if path != expected or oracle not in evidence:
            continue
        try:
            original, delivered = json.loads(before), json.loads(after)
        except (ValueError, TypeError):
            return False
        if not isinstance(original, dict) or not isinstance(delivered, dict):
            return False
        return {**original, "foundation_cases": sorted(evidence[oracle])} == delivered
    return False
