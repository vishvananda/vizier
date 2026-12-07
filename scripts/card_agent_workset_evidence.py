"""Current trusted tooling and retained drafts, delivered as read-only evidence."""

import ast
import json
from pathlib import Path

import card_agent_draft as draft
from card_agent_epoch_checkpoint import artifact
from card_agent_review_evidence import attachment, binding
from card_agent_semantic_gate import git
from card_agent_supervisor import evidence
from card_agent_paths import ROOT

VERSION = "card-workset-evidence-v3"


def concurrent_owners(db):
    rows = db.execute("SELECT c.claim_key,c.job_id,j.status FROM claims c JOIN jobs j ON j.id=c.job_id "
        "WHERE c.claim_kind IN ('path','semantic','source-domain') "
        "AND j.status IN ('queued','leased','candidate-unverified','validating','verified-candidate') "
        "ORDER BY c.claim_key LIMIT 97").fetchall()
    return evidence("concurrent-owners", {"claims": [dict(row) for row in rows[:96]],
        "truncated": len(rows) > 96, "instruction": "Avoid adding these owners to unrelated work. "
        "Verified candidates still hold claims until integration. Do not drop original grants to bypass ownership."})


def executor():
    commit = git(ROOT, "rev-parse", "HEAD")
    source = git(ROOT, "show", commit + ":scripts/card_agent_tools.py")
    functions = {node.name: node for node in ast.parse(source).body if isinstance(node, ast.FunctionDef)}
    checks = {name: "\n".join(source.splitlines()[functions[name].lineno - 1:functions[name].end_lineno])
              for name in ("check_implementation_job", "check_implementation_obligations")}
    return evidence("execution-tooling", {
        "version": VERSION, "workflow_commit": commit,
        "scope": "Trusted executor tools, not the possibly older scripts in the engine checkout.",
        **checks,
        "canonical_source_preparation": git(ROOT, "show", commit + ":scripts/card_agent_canonical_sources.py"),
        "official_card_witness": "case-check and check require the assigned set case to instantiate "
            "its catalog card in state or cast it by name. Local @ substitutes do not count. "
            "Supporting fixtures and generic foundation cases remain allowed; semantic review "
            "must still check that the assertions prove the assigned behavior.",
        "limits": "contract_spec <= 4000 characters; summary <= 2000; examples <= 8. "
                  "Canonical source preparation establishes no behavior or promotion credit.",
    })


def retained(db, job, base, repo):
    row = db.execute("SELECT e.payload_json FROM events e JOIN attempts a "
        "ON e.entity_type='attempt' AND e.entity_id=a.id WHERE a.job_id=? "
        "AND e.event_type='draft-retained' ORDER BY e.id DESC LIMIT 1", (job["job_id"],)).fetchone()
    if not row:
        return evidence("retained-draft", {"status": "unavailable", "verification": "unverified"})
    metadata = json.loads(row[0])
    checkpoint = draft.validate_checkpoint(json.loads(draft.read_bounded(artifact(db, metadata["digest"]))),
                                          job, metadata["attempt_id"])
    selected, omitted = [], []
    for path, mode, content in draft.validate_files(checkpoint, job):
        # Keep exact canonical witnesses; runtime changes remain a summary, not
        # a restored or authorized patch on the new engine base.
        if path.startswith("compliance/cases/") and path.endswith((".mtg", ".check")):
            selected.append({"path": path, "mode": mode,
                             "content": None if content is None else content.decode("utf-8")})
        else:
            omitted.append(path)
    packet = {"verification": "unverified", "restore_authorized": False,
              "checkpoint_digest": metadata["digest"], "binding": checkpoint["binding"],
              "attempt_id": metadata["attempt_id"], "case_files": selected,
              "other_changed_paths": omitted, "diagnostics": checkpoint["notes"]}
    return attachment("retained-draft", "retained-draft.json", json.dumps(packet).encode(),
                      binding(repo, job["base_ref"], base))
