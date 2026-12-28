"""Resolve codec proof authority from retained host admissions, never a report.

This authorizes a proof attempt, not a candidate, migration or publication.
The native proof still checks protected sources and every retained case; normal
independent validation, exact-tree Astra review and the full gate remain due.
"""

from contextlib import closing
from dataclasses import dataclass
import json
from pathlib import Path
import re
import sqlite3

import card_agent_characterization as characterization
import card_agent_contract as contract
import card_agent_foundation_approval as foundation
import card_agent_lanes as lanes
import card_agent_store as store
import card_agent_supervisor_contract as supervisor_contract
from card_agent_epoch_checkpoint import artifact
from card_agent_review import digest

CONTRACT = "card-characterization-codec-authority-v1"
TOPOLOGY = "crates/vizier-magic-state/src/state/topology.rs"
LEDGERS = {"policy/compatibility-versions.json", "policy/version-migrations.json"}


@dataclass(frozen=True)
class CodecTransitionAuthority:
    """An in-process host handle; reconstruction always rechecks its database."""
    database: str
    candidate_ids: tuple[str, ...]
    epoch_id: str | None
    base_commit: str
    source_commit: str
    _bound_json: str


def _commit(repo, commit):
    if not isinstance(commit, str) or not re.fullmatch(r"[0-9a-f]{40}", commit):
        raise ValueError("codec authority requires exact commits")
    if characterization.git(repo, "rev-parse", commit + "^{commit}") != commit:
        raise ValueError("codec authority commit changed")
    return commit


def _versions(repo, commit):
    entry = characterization.git(repo, "ls-tree", commit, "--", TOPOLOGY)
    if not re.fullmatch(r"100644 blob [0-9a-f]{40}\t" + re.escape(TOPOLOGY), entry):
        raise ValueError("codec authority requires the regular topology owner")
    data = characterization.blob(repo, commit, TOPOLOGY)
    patterns = (rb"pub const MTG_STATE_CODEC_VERSION: CodecVersion = CodecVersion\(([0-9]+)\);",
                rb"pub const MTG_EVENT_CODEC_VERSION: CodecVersion = CodecVersion\(([0-9]+)\);",
                rb"pub const MTG_STATE_HASH_PROFILE: u32 = ([0-9]+);")
    values = [re.findall(rb"(?m)^" + pattern + rb"$", data) for pattern in patterns]
    if any(len(value) != 1 for value in values):
        raise ValueError("codec authority requires exact state/event/hash constants")
    return tuple(int(value[0]) for value in values)


def _candidate(db, identity):
    row = db.execute("SELECT * FROM candidates WHERE id=?", (identity,)).fetchone()
    if not row:
        raise ValueError("codec authority candidate is missing")
    job = db.execute("SELECT * FROM jobs WHERE id=?", (row["job_id"],)).fetchone()
    if not job:
        raise ValueError("codec authority candidate lost its job")
    parsed = contract.parse_job(json.loads(job["job_json"]))
    metadata = json.loads(row["metadata_json"])
    if (parsed["job_id"] != row["job_id"] or parsed["base_ref"] != row["base_commit"]
            or any(metadata.get(key) != row[column] for key, column in (
                ("base_commit", "base_commit"), ("commit", "commit_hash"),
                ("tree", "tree_hash"), ("bundle_sha256", "bundle_digest")))):
        raise ValueError("codec authority candidate metadata or source job changed")
    immutable = {key: row[key] for key in ("id", "job_id", "attempt_id", "generation", "base_commit",
                                          "commit_hash", "tree_hash", "bundle_digest", "metadata_json")}
    return row, parsed, {"candidate": immutable, "job_digest": digest(parsed),
                         "membership": lanes.job_membership(db, row["job_id"])}


def _admission(db, candidate, job):
    transfers = db.execute("SELECT * FROM events WHERE entity_type='job' AND event_type='repair-ownership-transferred' "
        "AND json_extract(payload_json,'$.replacement')=?", (job["job_id"],)).fetchall()
    if len(transfers) != 1:
        raise ValueError("codec transition needs its exact repair ownership transfer")
    transfer = json.loads(transfers[0]["payload_json"])
    matches = db.execute("SELECT * FROM events WHERE entity_type='epoch' AND event_type='epoch-repair-admitted' "
        "AND json_extract(payload_json,'$.manifest_digest')=?", (transfer["manifest_digest"],)).fetchall()
    if len(matches) != 1:
        raise ValueError("codec transition needs one exact retained repair admission")
    event = dict(matches[0])
    payload = json.loads(event["payload_json"])
    manifest = json.loads(artifact(db, payload["manifest_digest"]).read_text())
    replacements = [item for item in manifest["replacements"] if item["job"]["job_id"] == job["job_id"]]
    if len(replacements) != 1:
        raise ValueError("codec transition job is absent or duplicated in its manifest")
    item = replacements[0]
    if (item["job"] != job or manifest["epoch_id"] != event["entity_id"]
            or any(payload.get(key) != manifest[key] for key in ("review_id", "failed_build_id"))):
        raise ValueError("codec transition job differs from the admitted manifest")
    approval = payload.get("owner_approval")
    if not approval or not approval.get("approval_kind"):
        raise ValueError("codec transition requires delegated Astra foundation approval")
    foundation.require_retained(db, manifest, payload)
    decision = approval["compatibility_decision"]
    if (not decision or decision["strategy"] != "retain-pinned-engine"
            or not {"semantic-hash", "snapshot-codec", "version-migration"} <= set(job["claims"]["serialized_boundaries"])
            or not (LEDGERS | {TOPOLOGY}) <= set(job["path_grant"]["exact"])):
        raise ValueError("codec transition is outside the retained compatibility decision")
    epoch = db.execute("SELECT * FROM epochs WHERE id=?", (manifest["epoch_id"],)).fetchone()
    original = db.execute("SELECT * FROM candidates WHERE id=?", (item["candidate_id"],)).fetchone()
    if (not epoch or epoch["base_commit"] != candidate["base_commit"] or not original
            or original["commit_hash"] != item["commit"] or original["base_commit"] != candidate["base_commit"]
            or transfer.get("candidate_id") != original["id"] or transfer.get("base_commit") != candidate["base_commit"]
            or transfers[0]["entity_id"] != original["job_id"]):
        raise ValueError("codec transition changed its original candidate/epoch base")
    member = lanes.job_membership(db, job["job_id"])
    epoch_member = lanes.epoch_membership(db, epoch["id"])
    if member or epoch_member or payload.get("lane_id"):
        if (not member or not epoch_member or member["role"] != "work"
                or (member["lane_id"], member["generation"]) != (epoch_member["lane_id"], epoch_member["generation"])
                or (payload.get("lane_id"), payload.get("lane_generation")) != (member["lane_id"], member["generation"])):
            raise ValueError("codec transition changed its admitted lane generation")
    supervisor = payload.get("supervisor", {})
    if (supervisor.get("job_id") != approval["supervisor_job_id"]
            or supervisor.get("receipt_digest") != approval["supervisor_receipt_digest"]
            or supervisor.get("delegation_policy") != approval["approval_kind"]
            or supervisor.get("compatibility") != decision):
        raise ValueError("codec transition lost its original supervisor authority")
    receipt = json.loads(artifact(db, approval["supervisor_receipt_digest"]).read_text())
    original_job = db.execute("SELECT job_json FROM jobs WHERE id=?", (original["job_id"],)).fetchone()
    if not original_job:
        raise ValueError("codec transition lost its original source job")
    planner = db.execute("SELECT job_json FROM jobs WHERE id=?", (approval["supervisor_job_id"],)).fetchone()
    _, sources = supervisor_contract.context(supervisor_contract.parse_job(json.loads(planner[0])))
    pinned = [source for source in sources if source["candidate_id"] == original["id"]]
    if len(pinned) != 1 or pinned[0]["job"] != json.loads(original_job[0]) or pinned[0]["commit"] != original["commit_hash"]:
        raise ValueError("codec transition original source differs from the reviewed planner input")
    return {"epoch_id": epoch["id"], "manifest_digest": payload["manifest_digest"],
        "approval_receipt_digest": approval["supervisor_receipt_digest"], "manifest": manifest,
        "approval": approval, "approval_receipt": receipt, "compatibility": decision,
        "admission_event": event, "transfer_event": dict(transfers[0]), "epoch_membership": epoch_member,
        "original_source": {"job_digest": digest(json.loads(original_job[0])),
            **{key: original[key] for key in ("id", "job_id", "attempt_id", "generation", "base_commit",
                                             "commit_hash", "tree_hash", "bundle_digest", "metadata_json")}},
        "epoch_boundary": {key: epoch[key] for key in ("id", "base_commit", "source_digests_json", "workflow_versions_json")}}


def resolve_many(db, candidate_ids, repo, base, source, *, epoch_id=None):
    """Resolve one state-codec transition within trusted candidate selection.

    Reconciled source trees may cherry-pick the approved candidate together with
    peers. Their old/new tuples must still match its exact original transition;
    native comparison, not ancestry or these ledgers, proves the resulting tree.
    """
    repo = Path(repo)
    ids = tuple(sorted(candidate_ids))
    if not ids or len(ids) != len(set(ids)) or len(ids) > 24:
        raise ValueError("codec authority needs a bounded distinct candidate selection")
    if epoch_id is not None:
        selected = tuple(sorted(row[0] for row in db.execute("SELECT candidate_id FROM epoch_candidates "
            "WHERE epoch_id=? AND disposition='selected'", (epoch_id,))))
        if selected != ids:
            raise ValueError("codec authority differs from the exact epoch selection")
    candidates, changing = [], []
    for identity in ids:
        candidate, job, immutable = _candidate(db, identity)
        candidates.append(immutable)
        if job["job_kind"] != "typed-foundation" or "snapshot-codec" not in job["claims"]["serialized_boundaries"]:
            continue  # Ordinary v1 remains responsible for every protected source.
        original, commit = _commit(repo, candidate["base_commit"]), _commit(repo, candidate["commit_hash"])
        before, after = _versions(repo, original), _versions(repo, commit)
        if before == after:
            continue
        if after != (before[0] + 1, *before[1:]):
            raise ValueError("codec proof permits only one state-codec step with unchanged event/hash versions")
        if characterization.git(repo, "rev-parse", commit + "^{tree}") != candidate["tree_hash"]:
            raise ValueError("codec authority candidate tree changed")
        changed = set(characterization.git(repo, "diff", "--name-only", original, commit, "--").splitlines())
        if not changed <= set(job["path_grant"]["exact"]):
            raise ValueError("codec candidate changed a path outside its admitted grant")
        artifact(db, candidate["bundle_digest"])
        admitted = _admission(db, candidate, job)
        if epoch_id is not None and admitted["epoch_id"] != epoch_id:
            raise ValueError("codec candidate approval belongs to another epoch")
        changing.append({**admitted, "candidate_id": identity, "job_id": job["job_id"],
            "candidate_base": original, "candidate_commit": commit, "candidate_tree": candidate["tree_hash"],
            "old_state_codec": before[0], "new_state_codec": after[0], "event_codec": before[1],
            "hash_profile": before[2], "path_grant": job["path_grant"]["exact"]})
    if not changing:
        return None
    if len(changing) != 1:
        raise ValueError("codec proof requires a single unambiguous approved transition")
    value = changing[0]
    base, source = _commit(repo, base), _commit(repo, source)
    if (_versions(repo, base) != (value["old_state_codec"], value["event_codec"], value["hash_profile"])
            or _versions(repo, source) != (value["new_state_codec"], value["event_codec"], value["hash_profile"])):
        raise ValueError("codec proof trees differ from the approved old/new tuple")
    bound = {"contract": CONTRACT, **value, "base_commit": base, "source_commit": source,
             "base_tree": characterization.git(repo, "rev-parse", base + "^{tree}"),
             "source_tree": characterization.git(repo, "rev-parse", source + "^{tree}"),
             "selection_epoch": epoch_id, "candidates": candidates}
    bound["authority_digest"] = digest(bound)
    database = db.execute("PRAGMA database_list").fetchone()[2]
    if not database:
        raise ValueError("codec authority requires a retained database, not process memory")
    return CodecTransitionAuthority(str(Path(database).resolve()), ids, epoch_id, base, source, store.canonical_json(bound))


def require_authority(authority, repo, base, source):
    """Re-resolve host authority on every proof recheck; JSON cannot mint it."""
    if type(authority) is not CodecTransitionAuthority or (base, source) != (authority.base_commit, authority.source_commit):
        raise ValueError("codec proof requires its actual host-resolved authority")
    uri = Path(authority.database).as_uri() + "?mode=ro"
    with closing(sqlite3.connect(uri, uri=True)) as db:
        db.row_factory = sqlite3.Row
        db.execute("BEGIN")
        checked = resolve_many(db, authority.candidate_ids, repo, base, source, epoch_id=authority.epoch_id)
    if checked != authority:
        raise ValueError("codec proof authority changed after host resolution")
    return json.loads(authority._bound_json)
