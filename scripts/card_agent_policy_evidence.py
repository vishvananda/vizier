"""Deliver the exact approved timing migration separately from card grants."""

import hashlib
import subprocess

from card_agent_test_budget import POLICY_COMMIT, ROOT
from card_agent_process import git

LABEL = "operational-policy-test-budget"
FILES = ("design/test-lanes.md", "design/test-performance/plan.md", "scripts/run-rust-tests.py",
         "scripts/tests/test_run_rust_tests.py", "scripts/tests/test_verify.py", "scripts/verify.py")


def policy():
    changed = git(ROOT, "diff", "--name-only", POLICY_COMMIT + "^", POLICY_COMMIT, text=False, strip=False).decode().splitlines()
    if sorted(changed) != sorted(FILES):
        raise ValueError("timing policy commit changed its exact six-file scope")
    patch = git(ROOT, "diff", "--binary", POLICY_COMMIT + "^", POLICY_COMMIT, text=False, strip=False)
    files = []
    for name in FILES:
        files.append({"path": name, **{label: {
            "blob": git(ROOT, "rev-parse", revision + ":" + name, text=False, strip=False).decode().strip(),
            "sha256": hashlib.sha256(git(ROOT, "show", revision + ":" + name, text=False, strip=False)).hexdigest(),
        } for label, revision in (("before", POLICY_COMMIT + "^"), ("after", POLICY_COMMIT))}})
    document = git(ROOT, "show", POLICY_COMMIT + ":design/test-lanes.md", text=False, strip=False).decode()
    statement = next((part for part in document.split("\n\n") if "The owner approved this headroom" in part), None)
    if statement is None:
        raise ValueError("timing policy lost its committed operational-owner approval")
    return {"policy_commit": POLICY_COMMIT, "patch_sha256": hashlib.sha256(patch).hexdigest(),
            "files": files, "rust_limit_seconds": 10, "rust_target_seconds": 2,
            "approval_source": {"commit": POLICY_COMMIT, "path": "design/test-lanes.md", "statement": statement},
            "scope_limit": "Operational-owner timing policy only. No card grant, behavioral assertion, native/browser limit, "
                           "aggregate budget, production-performance guard, semantic review or publication is waived."}


def items(db, repo, scope):
    from card_agent_review_evidence import item
    changed = git(repo, "diff", "--name-only", scope["base_commit"], scope["target_commit"], "--", *FILES, text=False, strip=False).decode().splitlines()
    if not changed:
        return []  # The accepted baseline already owns unchanged policy files.
    record = policy()
    if sorted(changed) != sorted(FILES):
        raise ValueError("timing policy evidence requires the exact six-file migration")
    for entry in record["files"]:
        for label, revision in (("before", scope["base_commit"]), ("after", scope["target_commit"])):
            blob = git(repo, "rev-parse", revision + ":" + entry["path"], text=False, strip=False).decode().strip()
            if blob != entry[label]["blob"]:
                raise ValueError("timing policy evidence differs from its approved blob: " + entry["path"])
    tree = git(repo, "rev-parse", scope["target_commit"] + "^{tree}", text=False, strip=False).decode().strip()
    if tree != scope["target_tree"]:
        raise ValueError("timing policy evidence names another target tree")
    return [item(LABEL, {"binding": scope, **record, "historical_approval": historical_approval(db)})]


def historical_approval(db):
    """Corroborating context, never broaden the original job's retry authority."""
    row = db.execute("SELECT id,entity_id,created_at,payload_json FROM events WHERE event_type='terminal-retry-authorized' "
                     "AND json_extract(payload_json,'$.policy_commit')=? ORDER BY id LIMIT 1", (POLICY_COMMIT,)).fetchone()
    if row is None:
        return None
    import json
    receipt = json.loads(row["payload_json"])
    return {"event_id": row["id"], "job_id": row["entity_id"], "created_at": row["created_at"],
            "approved_by": receipt["approved_by"], "reason": receipt["reason"],
            "receipt_sha256": hashlib.sha256(row["payload_json"].encode()).hexdigest(),
            "scope_limit": "Historical job-specific retry receipt; not permission to edit policy or expand another grant."}
