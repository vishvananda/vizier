"""Quiescent executor upgrades preserve accepted source and review history."""

from contextlib import closing
import json
from pathlib import Path
import subprocess

import card_agent_store as store
from card_agent_epoch_checkpoint import artifact
from card_agent_review import digest, bounded_text
from card_agent_semantic_gate import git


def approve(database, canary_id, new_commit, repo, output, approved_by, reason, *, supersedes=None):
    for key, value in (("approved_by", approved_by), ("reason", reason)):
        bounded_text(value, key, 2000)
        if not value.strip():
            raise ValueError(f"upgrade requires {key}")
    with closing(store.connect(database)) as db, db:
        db.execute("BEGIN IMMEDIATE")
        store.require_lease_authority(db, None)
        if not store.leasing_paused(db) or store.live_lease_count(db) or db.execute(
                "SELECT 1 FROM canary_runs WHERE status='running'").fetchone():
            raise ValueError("workflow upgrade requires a paused, quiescent queue")
        prior = db.execute("SELECT * FROM canary_runs WHERE id=?", (canary_id,)).fetchone()
        if not prior or prior["status"] != "failed" or not prior["completed_epochs"]:
            raise ValueError("workflow upgrade requires a stopped canary with accepted history")
        artifact(db, prior["report_digest"])
        config = json.loads(prior["config_json"])
        old = config["workflow_commit"]
        if git(repo, "rev-parse", f"{new_commit}^{{commit}}") != new_commit or old == new_commit:
            raise ValueError("workflow upgrade requires a different exact commit")
        if subprocess.run(("git", "merge-base", "--is-ancestor", old, new_commit), cwd=repo,
                          stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL).returncode:
            raise ValueError("workflow upgrade must descend from the pinned executor")
        paths = git(repo, "diff", "--name-only", old, new_commit).splitlines()
        if not paths or any(not p.startswith(("scripts/", "design/")) for p in paths):
            raise ValueError("workflow-only upgrade cannot change engine, cards or source pins")
        value = {"canary_id": canary_id, "old_commit": old, "new_commit": new_commit,
                 "prior_config_digest": digest(config), "prior_report_digest": prior["report_digest"],
                 "changed_paths": paths, "approved_by": approved_by, "reason": reason,
                 "approved_at": store.now()}
        existing = db.execute("SELECT payload_json FROM events WHERE entity_type='canary' AND entity_id=? "
                              "AND event_type='workflow-upgrade-authorized' ORDER BY id DESC LIMIT 1",
                              (canary_id,)).fetchone()
        if existing:
            previous = json.loads(artifact(db, json.loads(existing[0])["digest"]).read_text())
            if all(previous[k] == v for k, v in value.items() if k != "approved_at"):
                return previous
            if supersedes != previous["new_commit"]:
                raise ValueError("canary already has a different workflow upgrade approval; name --supersedes")
            if subprocess.run(("git", "merge-base", "--is-ancestor", supersedes, new_commit), cwd=repo,
                              stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL).returncode:
                raise ValueError("replacement workflow approval must descend from its predecessor")
            value["supersedes_digest"] = json.loads(existing[0])["digest"]
        elif supersedes is not None:
            raise ValueError("there is no prior workflow approval to supersede")
        output = Path(output).resolve()
        output.parent.mkdir(parents=True, exist_ok=True)
        with output.open("x") as stream:
            stream.write(store.canonical_json(value))
        receipt = store.register_artifact(db, output, "application/json")
        event_id = store.record_event(db, "canary", canary_id, "workflow-upgrade-authorized", {"digest": receipt})
        from card_agent_candidate_upgrade import bridge_unused
        bridge_unused(db, repo, event_id, new_commit)
        return value


def require_upgrade(db, prior, new_commit):
    event = db.execute("SELECT payload_json FROM events WHERE entity_type='canary' AND entity_id=? "
                       "AND event_type='workflow-upgrade-authorized' ORDER BY id DESC LIMIT 1",
                       (prior["id"],)).fetchone()
    if event is None:
        raise ValueError("accepted canary prefix requires matching workflow_commit or an approved upgrade")
    value = json.loads(artifact(db, json.loads(event[0])["digest"]).read_text())
    config = json.loads(prior["config_json"])
    if (value["canary_id"] != prior["id"] or value["old_commit"] != config["workflow_commit"]
            or value["new_commit"] != new_commit or value["prior_config_digest"] != digest(config)
            or value["prior_report_digest"] != prior["report_digest"]):
        raise ValueError("workflow upgrade no longer matches the retained canary")
