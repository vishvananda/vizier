"""Immutable build boundaries: a review wait never repeats candidate work."""

from contextlib import closing
import json
from pathlib import Path

import card_agent_store as store
from card_agent_semantic_gate import git


def retain(database, epoch, contexts, repo, directory, state):
    directory.mkdir(parents=True, exist_ok=True)
    target = git(repo, "rev-parse", "HEAD")
    bundle = directory / "boundary.bundle"
    git(repo, "bundle", "create", str(bundle), "HEAD", f"^{epoch['base_commit']}")
    git(repo, "bundle", "verify", str(bundle))
    checkpoint = {
        "epoch_id": epoch["id"],
        "candidate_ids": [c["candidate"]["id"] for c in contexts],
        "target": target,
        "tree": git(repo, "rev-parse", "HEAD^{tree}"),
        "bundle_digest": store.sha256(bundle),
        **state,
    }
    path = directory / "boundary.json"
    with path.open("x", encoding="utf-8") as output:
        output.write(store.canonical_json(checkpoint))
    with closing(store.connect(database)) as db, db:
        store.register_artifact(db, bundle, "application/x-git-bundle")
        digest = store.register_artifact(db, path, "application/json")
        store.record_event(db, "epoch", epoch["id"], "review-boundary-retained", {"digest": digest})
    return checkpoint


def restore(database, epoch, contexts, repo):
    with closing(store.connect(database)) as db:
        from card_agent_epoch_repair import pending, event as repair_event
        if pending(db, epoch["id"]):
            raise ValueError("epoch repair is not independently verified yet")
        event = db.execute(
            "SELECT id,payload_json FROM events WHERE entity_type='epoch' AND entity_id=? "
            "AND event_type='review-boundary-retained' ORDER BY id DESC LIMIT 1", (epoch["id"],),
        ).fetchone()
        if event is None:
            return None
        applied = repair_event(db, epoch["id"], "epoch-repair-applied")
        if applied and applied["id"] > event["id"]:
            artifact(db, json.loads(applied["payload_json"])["manifest_digest"])
            return None  # A changed candidate needs fresh checks and a fresh review.
        quarantine = db.execute(
            "SELECT id FROM events WHERE entity_type='epoch' AND entity_id=? "
            "AND event_type='epoch-quarantine-applied' ORDER BY id DESC LIMIT 1",
            (epoch["id"],),
        ).fetchone()
        if quarantine and quarantine["id"] > event["id"]:
            return None  # A reduced cohort also needs fresh checks and review.
        digest = json.loads(event["payload_json"])["digest"]
        path = artifact(db, digest)
        checkpoint = json.loads(path.read_text())
        if checkpoint["epoch_id"] != epoch["id"] or checkpoint["candidate_ids"] != [c["candidate"]["id"] for c in contexts]:
            raise ValueError("review checkpoint no longer matches the frozen epoch")
        bundle = artifact(db, checkpoint["bundle_digest"])
    git(repo, "fetch", "--no-tags", "--no-write-fetch-head", str(bundle), checkpoint["target"])
    if git(repo, "rev-parse", f"{checkpoint['target']}^{{tree}}") != checkpoint["tree"]:
        raise ValueError("review checkpoint tree changed")
    return checkpoint


def accepted_reconciliation(database, epoch, contexts, repo, current_main, checkpoint):
    """Reuse a passed exact-tree gate only at its first recorded reconciliation.

    A failed or newer build, changed selection, missing receipt or another main
    target cannot acquire this shortcut. The rebased delivery still needs every
    focused check, characterization, semantic review and production gate.
    """
    if not checkpoint:
        return None
    import card_agent_lanes as lanes
    import card_agent_lane_observation as observation
    import card_agent_lane_publication as publication
    import card_agent_publish as publisher
    with closing(store.connect(database)) as db:
        db.execute("BEGIN")
        member = lanes.epoch_membership(db, epoch["id"])
        if member is None:
            return None
        authority = lanes.lane(db, member["lane_id"])["authority"]
        saved = lanes.require_lane(db, member["lane_id"], member["generation"], authority, epoch_id=epoch["id"])
        event = db.execute("SELECT payload_json FROM events WHERE entity_type='lane' AND entity_id=? "
            "AND event_type='lane-reconciliation-started' AND json_extract(payload_json,'$.generation')=?",
            (saved["id"], saved["generation"])).fetchone()
        latest = db.execute("SELECT id,status FROM epoch_builds WHERE epoch_id=? ORDER BY build_number DESC LIMIT 1", (epoch["id"],)).fetchone()
        if not event or not latest or latest["status"] != "accepted":
            return None
        retained = json.loads(event[0])
        proof = publication._ready_proof(db, saved, latest["id"])
        if (saved["phase"] != "validating" or retained["previous_proof"] != proof
                or retained["expected_main"] != git(repo, "rev-parse", "--verify", f"{current_main}^{{commit}}")
                or proof["candidate_ids"] != [context["candidate"]["id"] for context in contexts]
                or proof["delivery_commit"] != checkpoint["target"] or proof["delivery_tree"] != checkpoint["tree"]
                or checkpoint["rebase_count"] != 0 or proof["publication_base"] != checkpoint["publication_base"]):
            raise ValueError("accepted reconciliation differs from its exact checkpoint and observation")
        if not retained.get("observation_digest"):
            return None
        observation.require_observation(db, retained["observation_digest"], saved, retained["expected_main"])
        report = json.loads(artifact(db, proof["report_digest"]).read_text())
    checked = publisher.accepted_proof(database, proof["id"], repo)
    return {**checkpoint, "stages": report["stages"], "semantic_reviews": report["semantic_reviews"],
            "accepted_proof": checked}


def artifact(db, digest):
    row = db.execute("SELECT uri FROM artifacts WHERE digest=?", (digest,)).fetchone()
    path = Path(row[0]) if row else None
    if path is None or not path.is_file() or store.sha256(path) != digest:
        raise ValueError("review checkpoint artifact is missing or corrupt")
    return path
