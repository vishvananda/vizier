"""Explicitly retire one rejected epoch after its repair was integrated elsewhere.

This is not candidate acceptance, a retry, or a green-base certificate. The owner
reviews an exact queue snapshot and independently gated descendant. Only the
selected job's claims are released; all attempts, reviews and budgets survive.
"""

from contextlib import closing
import ast
import hashlib
import json
from pathlib import Path
import re
import sqlite3
import subprocess

import card_agent_store as store
from card_agent_store import canonical_digest as digest
from card_agent_epoch_checkpoint import artifact
from card_agent_epoch_repair import pending
import card_evidence
from card_agent_process import git


CONTRACT = "card-agent-baseline-retirement-v1"
EVENT = "baseline-retired"
LEGACY_STAGES = frozenset({
    "toolchain", "build-cache", "verify-runner-self-test", "dependency-policy",
    "service-boundaries", "card-scale-architecture", "research-provenance",
    "unlimited-tracker", "card-sets", "cardpack", "unlimited-playtest-cardpack",
    "supported-playtest-cardpack", "format", "structure", "clippy-all-features",
    "web-dependencies", "web-build", "workspace-test-build", "workspace-tests",
    "browser-adapter", "compliance-release-adapter", "protocol-minimal-check",
    "client-transcript-build", "client-transcript", "conformance",
    "wasm-release-artifact", "wasm-abi", "web-typecheck", "web-unit-tests", "browser-tests",
})
ADDITIONAL_STAGES = frozenset({'puzzle-runtime-wasm', 'required-analysis-tests', 'puzzle-fixture-binding',
                               'web-engine-product-tests', 'meta-starter-decks', 'client-wasm-build'})
# The hosted service's stages, which left this gate with the service (2026-12-04). A tree whose verify.py
# still declares one runs it; a later tree does not.
SERVICE_STAGES = frozenset({
    'service-boundaries', 'web-dependencies', 'web-build', 'browser-adapter', 'wasm-release-artifact',
    'web-typecheck', 'web-unit-tests', 'browser-tests', 'puzzle-runtime-wasm', 'puzzle-fixture-binding',
    'web-engine-product-tests', 'meta-starter-decks',
})
STAGES = LEGACY_STAGES | ADDITIONAL_STAGES


def required_gate_stages(repo, tested):
    """Keep old receipts readable; a tree declaring the new build must run it."""
    path = 'scripts/verify.py'
    entry = git(repo, 'ls-tree', tested, '--', path, text=False, strip=False)
    if not entry:
        return LEGACY_STAGES
    if not entry.startswith((b'100644 blob ', b'100755 blob ')):
        raise ValueError('gate runner must be a committed regular file')
    tree = ast.parse(git(repo, 'show', f'{tested}:{path}', text=False, strip=False))
    names = {node.args[0].value for node in ast.walk(tree)
             if isinstance(node, ast.Call) and isinstance(node.func, ast.Name) and node.func.id == 'Stage'
             and node.args and isinstance(node.args[0], ast.Constant) and isinstance(node.args[0].value, str)}
    return (LEGACY_STAGES - (SERVICE_STAGES - names)) | (names & ADDITIONAL_STAGES)


def commit(repo, value):
    if not isinstance(value, str) or re.fullmatch(r"[0-9a-f]{40}", value) is None:
        raise ValueError("baseline requires exact commit SHA")
    if git(repo, "rev-parse", f"{value}^{{commit}}", text=False, strip=False).decode().strip() != value:
        raise ValueError("baseline object is not a commit")
    return git(repo, "rev-parse", f"{value}^{{tree}}", text=False, strip=False).decode().strip()


def ancestor(repo, before, after):
    if subprocess.run(("git", "merge-base", "--is-ancestor", before, after), cwd=repo,
                      stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL).returncode:
        raise ValueError("baseline must retain the exact old base and selected candidate ancestry")


def blob(repo, target, name):
    if (not isinstance(name, str) or not name or name.startswith("/")
            or any(part in {"", ".", ".."} for part in name.split("/"))
            or "\\" in name or "\0" in name):
        raise ValueError("invalid committed evidence path")
    rows = git(repo, "ls-tree", "-z", target, "--", name, text=False, strip=False).split(b"\0")
    if len(rows) != 2 or not rows[0].startswith(b"100644 blob ") or rows[0].split(b"\t", 1)[1] != name.encode():
        raise ValueError(f"baseline evidence must be an existing regular committed file: {name}")
    return git(repo, "show", f"{target}:{name}", text=False, strip=False)


# The retained production gate report grows with the test inventory: batch 2f9485d7 (2026-10-09) passed its gate
# with an 8,397,461-byte report and full preflight refused it at the old 8 MiB bound. The retained integrator
# attestation already allows 32 MiB; the gate report and the publisher's evidence reads share this bound.
GATE_REPORT_MAX_BYTES = 32 * 1024 * 1024


def gate_proof(repo, target, path, *, base=None):
    target_tree = commit(repo, target)
    if path.is_symlink() or not path.is_file() or path.stat().st_size > GATE_REPORT_MAX_BYTES:
        raise ValueError("gate report must be a bounded retained regular file")
    encoded = path.read_bytes()
    report = json.loads(encoded)
    stages = report.get("stages", [])
    tested = report.get("git", {}).get("commit")
    tested_tree = commit(repo, tested)
    required = required_gate_stages(repo, tested)
    conditional = report.get('verification_lane') == 'card-integration'
    selection_proof = {}
    if conditional:
        from card_agent_validation_scope import require_report
        selection_proof = require_report(repo, tested, report, base=base)
        required = {s['name'] for s in stages}
    if (report.get("schema_version") != 1 or report.get("lane") != "required"
            or report.get("verification_lane") not in {"production-integration", "card-integration"}
            or report.get("failures") != [] or report.get("failed_stage") is not None
            or "failed_stage" not in report or report.get("worktree_changed") is not False
            or report.get("budgets_enforced") is not True
            or not isinstance(stages, list)
            or any(not isinstance(s, dict) or s.get("result_code") != 0 for s in stages)
            or len(stages) != len({s.get('name') for s in stages})
            or (not conditional and not required <= {s.get('name') for s in stages} <= STAGES)):
        names = {s.get('name') for s in stages if isinstance(s, dict) and isinstance(s.get('name'), str)} if isinstance(stages, list) else set()
        raise ValueError("retirement requires a complete passing production-integration gate; "
                         f"missing stages: {sorted(required - names)}; "
                         f"unrecognized stages: {sorted(names - STAGES)}")
    if 'required-analysis-tests' in required:
        import rust_test_lanes as analysis
        analysis_policy = json.loads(blob(repo, tested, analysis.POLICY))
        names = {row['name'] for row in analysis_policy['tests']}
        source = {'commit': tested, 'tree': tested_tree,
                  'policy_sha256': hashlib.sha256(blob(repo, tested, analysis.POLICY)).hexdigest()}
        adjacent = report.get('analysis_report')
        if (analysis.failures(adjacent, names, source)
                or adjacent.get('passed') is not True or adjacent.get('complete') is not True
                or adjacent.get('budgets_enforced') is not True or adjacent.get('failures') != []):
            raise ValueError('production gate lacks its complete required analysis proof')
    # verify.py includes advisory reference-runner group overruns in this list;
    # enforced failures are in failures above. Keep the original report verbatim.
    ancestor(repo, tested, target)
    paths = [p.decode() for p in git(repo, "diff", "--name-only", "-z", tested, target, text=False, strip=False).split(b"\0") if p]
    for name in paths:
        if not re.fullmatch(r"design/(?:[A-Za-z0-9_-]+/)*[A-Za-z0-9_.-]+\.md", name):
            raise ValueError("post-gate baseline changes must be existing design Markdown only")
        blob(repo, tested, name)
        blob(repo, target, name)
    return {"path": str(path.resolve()), "sha256": hashlib.sha256(encoded).hexdigest(),
            "tested_commit": tested, "tested_tree": tested_tree, "target_tree": target_tree,
            "documentation_paths": paths, **selection_proof}


def rows(db, query, *args):
    return [dict(row) for row in db.execute(query, args)]


def snapshot(db, epoch_id, candidate_id):
    epoch = db.execute("SELECT * FROM epochs WHERE id=?", (epoch_id,)).fetchone()
    candidate = db.execute("SELECT * FROM candidates WHERE id=?", (candidate_id,)).fetchone()
    if epoch is None or candidate is None:
        raise ValueError("unknown retirement epoch or selected candidate")
    job_id = candidate["job_id"]
    result = {
        "epoch": dict(epoch), "candidate": dict(candidate),
        "selection": rows(db, "SELECT * FROM epoch_candidates WHERE epoch_id=? ORDER BY position", epoch_id),
        "builds": rows(db, "SELECT * FROM epoch_builds WHERE epoch_id=? ORDER BY build_number", epoch_id),
        "epoch_events": rows(db, "SELECT * FROM events WHERE entity_type='epoch' AND entity_id=? ORDER BY id", epoch_id),
        "reviews": rows(db, "SELECT * FROM jobs WHERE kind='semantic-review' AND "
                        "json_extract(job_json,'$.lineage_id')=? ORDER BY id", f"epoch-{epoch_id[:70]}"),
        "job": dict(db.execute("SELECT * FROM jobs WHERE id=?", (job_id,)).fetchone()),
    }
    for table, order in (("claims", "claim_key"), ("attempts", "attempt_number"),
                         ("candidates", "generation"), ("refresh_requests", "id")):
        result[table] = rows(db, f"SELECT * FROM {table} WHERE job_id=? ORDER BY {order}", job_id)
    for table, order in (("validations", "id"), ("candidate_lifecycle", "candidate_id")):
        result[table] = rows(db, f"SELECT * FROM {table} WHERE candidate_id IN "
                            f"(SELECT id FROM candidates WHERE job_id=?) ORDER BY {order}", job_id)
    for table in ("epoch_build_candidates", "epoch_build_stages"):
        result[table] = rows(db, f"SELECT * FROM {table} WHERE build_id IN "
                            "(SELECT id FROM epoch_builds WHERE epoch_id=?) ORDER BY build_id,position", epoch_id)
    result["job_events"] = rows(db, "SELECT * FROM events WHERE entity_type='job' AND entity_id=? ORDER BY id", job_id)
    return result


def publication(repo, target, saved):
    job = json.loads(saved["job"]["job_json"])
    cards = job["cards"]
    if not 1 <= len(cards) <= 32 or len({c["oracle_id"] for c in cards}) != len(cards):
        raise ValueError("retirement requires 1–32 exact selected cards")
    set_code = job["set_code"]
    if re.fullmatch(r"[A-Z0-9]{3}", set_code) is None:
        raise ValueError("invalid selected set identity")
    published = []
    for card in cards:
        oracle = card["oracle_id"]
        if re.fullmatch(r"[0-9a-f]{8}(?:-[0-9a-f]{4}){3}-[0-9a-f]{12}", oracle) is None:
            raise ValueError("invalid selected Oracle identity")
        suffix = f"{set_code}/cards/{oracle[:2]}/{oracle}"
        support_path = f"fixtures/card-support/{suffix}.json"
        evidence_path = (
            "fixtures/cardpacks/unlimited-playtest.evidence"
            if set_code == "2ED"
            else f"fixtures/cardpacks/sets/{set_code}-playtest.evidence"
        )
        support_bytes = blob(repo, target, support_path)
        support = json.loads(support_bytes)
        if (support.get("schema") != 2 or support.get("oracle_id") != oracle
                or support.get("name") != card["name"] or support.get("import_status") != "compiled"
                or support.get("verification_status") != "verified"
                or card["case_id"] not in support.get("set_cases", [])):
            raise ValueError("baseline does not publish verified support for the exact selected card")
        evidence = blob(repo, target, evidence_path)
        evidence_lines = card_evidence.parse_text(evidence.decode("utf-8"), evidence_path).get(oracle)
        if evidence_lines is None:
            raise ValueError("baseline aggregate has no selected card evidence")
        card_evidence.evidence_keys(evidence_lines, evidence_path, oracle)
        case_path = card["case_path"]
        if not re.fullmatch(rf"compliance/cases/sets/{set_code}/[a-z0-9-]+\.mtg", case_path):
            raise ValueError("selected card case path is not canonical")
        files = {support_path: support_bytes, evidence_path: evidence}
        # A card whose own case runs as a listed template instance has no case pair in the tree.
        if card["case_id"] not in {value.get("case_id") for value in support.get("instances") or ()
                                   if isinstance(value, dict)}:
            files[case_path] = blob(repo, target, case_path)
            files[case_path[:-4] + ".check"] = blob(repo, target, case_path[:-4] + ".check")
        published.append({"oracle_id": oracle, "case_id": card["case_id"],
                          "files": {name: hashlib.sha256(data).hexdigest() for name, data in files.items()}})
    return published


def require_quiescence(db):
    store.require_lease_authority(db, None)
    if (not store.leasing_paused(db) or store.live_lease_count(db)
            or db.execute("SELECT 1 FROM canary_runs WHERE status='running'").fetchone()
            or db.execute("SELECT 1 FROM epoch_builds WHERE status IN ('building','ready')").fetchone()):
        raise ValueError("baseline retirement requires a paused, quiescent queue without an active build")


def validate_snapshot(db, saved, repo, target):
    epoch = saved["epoch"]
    candidate = saved["candidate"]
    selected = [r["candidate_id"] for r in saved["selection"] if r["disposition"] == "selected"]
    if (epoch["status"] != "frozen" or selected != [candidate["id"]]
            or candidate["status"] != "verified" or saved["job"]["status"] != "verified-candidate"
            or not saved["builds"] or any(b["status"] != "failed" for b in saved["builds"])
            or pending(db, epoch["id"])
            or any(r["status"] in {"pending", "leased"} for r in saved["refresh_requests"])):
        raise ValueError("retirement requires one verified selection in a rejected, unrepaired frozen epoch")
    if not saved["reviews"] or any(r["status"] != "needs_review" for r in saved["reviews"]):
        raise ValueError("retirement requires retained completed rejecting reviews")
    if db.execute("SELECT 1 FROM epoch_candidates ec JOIN epochs e ON e.id=ec.epoch_id "
                  "WHERE ec.candidate_id=? AND e.id<>? AND e.status='frozen' AND ec.disposition='selected'",
                  (candidate["id"], epoch["id"])).fetchone():
        raise ValueError("selected candidate belongs to another frozen epoch")
    ancestor(repo, epoch["base_commit"], target)
    ancestor(repo, candidate["commit_hash"], target)
    if commit(repo, candidate["commit_hash"]) != candidate["tree_hash"]:
        raise ValueError("retained candidate tree identity changed")
    for item in saved["candidates"]:
        artifact(db, item["bundle_digest"])
    for build in saved["builds"]:
        artifact(db, build["report_digest"])
    for validation in saved["validations"]:
        if validation["report_digest"]:
            artifact(db, validation["report_digest"])
    for event in saved["epoch_events"]:
        if event["event_type"] == "review-boundary-retained":
            boundary = json.loads(artifact(db, json.loads(event["payload_json"])["digest"]).read_text())
            artifact(db, boundary["bundle_digest"])


def prepare(database, epoch_id, candidate_id, target, gate_path, repo):
    proof = gate_proof(repo, target, gate_path)
    # Preparing a review never initializes or updates the queue.
    with closing(sqlite3.connect(f"{database.resolve().as_uri()}?mode=ro", uri=True)) as db:
        db.row_factory = sqlite3.Row
        db.execute("BEGIN")
        require_quiescence(db)
        saved = snapshot(db, epoch_id, candidate_id)
        validate_snapshot(db, saved, repo, target)
        return {"contract": CONTRACT, "schema_version": 1, "epoch_id": epoch_id,
                "candidate_id": candidate_id, "target_commit": target, "gate": proof,
                "snapshot_sha256": store.canonical_digest(saved), "publication": publication(repo, target, saved),
                "reviewed_by": "", "reason": ""}


def apply(database, review_path, repo):
    if review_path.is_symlink() or not review_path.is_file() or review_path.stat().st_size > 1024 * 1024:
        raise ValueError("retirement review must be a bounded regular file")
    encoded = review_path.read_bytes()
    review = json.loads(encoded)
    if (not isinstance(review, dict) or set(review) != {
        "contract", "schema_version", "epoch_id", "candidate_id", "target_commit", "gate",
        "snapshot_sha256", "publication", "reviewed_by", "reason",
    } or review["contract"] != CONTRACT or review["schema_version"] != 1):
        raise ValueError("invalid baseline retirement review")
    for key, maximum in (("reviewed_by", 120), ("reason", 2000)):
        if not isinstance(review[key], str) or not review[key].strip() or len(review[key]) > maximum:
            raise ValueError(f"baseline retirement requires an explicit {key}")
    receipt_digest = hashlib.sha256(encoded).hexdigest()
    proof = gate_proof(repo, review["target_commit"], Path(review["gate"]["path"]))
    if proof != review["gate"]:
        raise ValueError("retirement gate or target identity changed since review")
    if not database.is_file():
        raise ValueError("baseline retirement requires an existing queue")
    with closing(store.connect(database)) as db, db:
        db.execute("BEGIN IMMEDIATE")
        existing = db.execute("SELECT payload_json FROM events WHERE entity_type='epoch' AND entity_id=? "
                              "AND event_type=?", (review["epoch_id"], EVENT)).fetchone()
        if existing:
            if json.loads(existing[0])["review_digest"] != receipt_digest:
                raise ValueError("epoch already has a different baseline retirement")
            artifact(db, receipt_digest)
            return {"status": "already-applied", "epoch_id": review["epoch_id"], "review_digest": receipt_digest}
        require_quiescence(db)
        saved = snapshot(db, review["epoch_id"], review["candidate_id"])
        if store.canonical_digest(saved) != review["snapshot_sha256"]:
            raise ValueError("retirement epoch, selection, claims or history changed since review")
        validate_snapshot(db, saved, repo, review["target_commit"])
        if publication(repo, review["target_commit"], saved) != review["publication"]:
            raise ValueError("retirement published card evidence changed since review")
        if (store.register_artifact(db, review_path, "application/json") != receipt_digest
                or store.register_artifact(db, Path(proof["path"]), "application/json") != proof["sha256"]):
            raise ValueError("retirement evidence changed while registering")
        artifact(db, receipt_digest)
        artifact(db, proof["sha256"])
        stamp = store.now()
        job_id = saved["job"]["id"]
        db.execute("DELETE FROM claims WHERE job_id=?", (job_id,))
        db.execute("UPDATE jobs SET status='superseded',updated_at=? WHERE id=?", (stamp, job_id))
        db.execute("UPDATE candidates SET status='superseded',updated_at=? WHERE id=?", (stamp, review["candidate_id"]))
        db.execute("UPDATE epoch_candidates SET disposition='superseded' WHERE epoch_id=? AND candidate_id=?",
                   (review["epoch_id"], review["candidate_id"]))
        db.execute("UPDATE epochs SET status='retired',updated_at=? WHERE id=?", (stamp, review["epoch_id"]))
        payload = {"review_digest": receipt_digest, "target_commit": review["target_commit"],
                   "gate_digest": proof["sha256"], "previous": saved, "publication": review["publication"]}
        store.record_event(db, "epoch", review["epoch_id"], EVENT, payload)
        store.record_event(db, "job", job_id, EVENT, {
            "review_digest": receipt_digest, "epoch_id": review["epoch_id"], "target_commit": review["target_commit"],
        })
    return {"status": "applied", "epoch_id": review["epoch_id"], "review_digest": receipt_digest}
