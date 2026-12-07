"""Queue exact-tree reviews at integration boundaries; execute only on the Mac."""

from __future__ import annotations

from contextlib import closing
import hashlib
import importlib.util
import json
from pathlib import Path
import subprocess
import time

import card_agent_store as store
from card_agent_review import CONTRACT, digest, gate, parse_job
from card_agent_process import git

SCRIPTS = Path(__file__).resolve().parent


class ReviewPending(ValueError):
    """The immutable boundary can resume without another model job."""


def review_job(
    repo: Path, base: str, target: str, subject: str, lineage: str, evidence: dict,
    *, retained_evidence: list[dict] | None = None,
) -> dict:
    changed = git(repo, "diff", "--name-only", base, target).splitlines()
    if not changed:
        raise ValueError("semantic review needs a changed tree")
    # Keep concrete filenames in evidence; scope directories allow large
    # cohorts without a huge prompt or silently omitting later cards.
    scope = sorted({path.split("/")[0] for path in changed})
    if len(scope) > 32:
        raise ValueError("semantic review exceeds its bounded source scope")
    content = store.canonical_json(
        {"base": base, "target": target, "changed_paths": changed, "checks": evidence}
    )
    if len(content) > 32000:
        raise ValueError("semantic evidence exceeds 32 KiB; split the epoch")
    identity = store.canonical_json([content, retained_evidence]) if retained_evidence else content
    job = {
        "contract": CONTRACT,
        "job_id": "review-"
        + hashlib.sha256((target + identity).encode()).hexdigest()[:32],
        "base_ref": target,
        "execution_profile": "astra-review",
        "job_kind": "semantic-review",
        "subject": subject,
        "scope": scope,
        "questions": [
            "Does the exact change reuse the current compiler/runtime owners and keep Oracle rendering and rule/card tests complete? Identify concrete counterexamples, not style preferences.",
            "Check ownership, lifetime, public/private facts, persistence/hash coverage and shared-owner overlap. Are any new contracts or reserved tags outside the granted work?",
            "Do the retained checks support this change? Identify missing semantic or measured-performance evidence before consumers or a production gate proceed.",
        ],
        "evidence": [
            {
                "label": "integration-boundary",
                "content": content,
                "sha256": hashlib.sha256(content.encode()).hexdigest(),
            }
        ] + (retained_evidence or []),
        "lineage_id": lineage,
        "failure_fingerprint": "boundary-"
        + hashlib.sha256(identity.encode()).hexdigest()[:24],
    }
    return parse_job(job)


def enqueue(database: Path, wave_id: str, job: dict, *, lane_id=None, generation=None, authority=None) -> None:
    with closing(store.connect(database)) as db:
        if lane_id is not None:
            import card_agent_lanes as lanes
            lanes.require_lane(db, lane_id, generation, authority)
        prior = db.execute(
            "SELECT job_json FROM jobs WHERE id=?", (job["job_id"],)
        ).fetchone()
        if prior:
            if digest(json.loads(prior[0])) != digest(job):
                raise ValueError("review identity already refers to different evidence")
            if lane_id is not None:
                lanes.require_job_lane(db, job["job_id"], lane_id, generation, authority)
            return
        import card_agent_integration_maintenance as maintenance
        maintenance_authorization = maintenance.review_authorization(db, job,
            maintenance.history(db, job["lineage_id"][6:]))
        maintenance_digest = None
        evidence_digest = correction_digest = patch_digest = performance_digest = None
        if maintenance_authorization is not None:
            authorization = maintenance_authorization
            maintenance_digest = digest(maintenance.ticket(db, job["lineage_id"][6:]))
        elif maintenance.ticket(db, job["lineage_id"][6:]) is not None:
            raise ValueError("maintenance final review is spent or not bound to this exact checkpoint")
        else:
            from card_agent_repair_continuation import review_authorization
            authorization = review_authorization(db, job)
            from card_agent_lane_owner_evidence import review_authorization as evidence_authorization, ticket
            owner_evidence = evidence_authorization(db, job)
            evidence_digest = None
            if owner_evidence is not None:
                authorization = owner_evidence
                evidence_digest = digest(ticket(db, job["lineage_id"][6:]))
            import card_agent_epoch_performance as performance
            performance_authorization = performance.review_authorization(db, job)
            if performance_authorization is not None:
                if authorization is not None:
                    raise ValueError("epoch review has conflicting continuation authorities")
                authorization = performance_authorization
                performance_digest = digest(performance.ticket(db, job["lineage_id"][6:]))
            import card_agent_lane_correction as correction
            metadata_authorization = correction.review_authorization(db, job,
                correction.history(db, job["lineage_id"][6:]))
            correction_digest = None
            if metadata_authorization is not None:
                if authorization is not None:
                    raise ValueError("epoch review has conflicting continuation authorities")
                authorization = metadata_authorization
                correction_digest = digest(correction.ticket(db, job["lineage_id"][6:]))
            import card_agent_reconciliation_patch as reconciliation
            patch_authorization = reconciliation.review_authorization(db, job,
                correction.history(db, job["lineage_id"][6:]))
            patch_digest = None
            if patch_authorization is not None:
                if authorization is not None:
                    raise ValueError("epoch review has conflicting continuation authorities")
                authorization = patch_authorization
                patch_digest = digest(reconciliation.ticket(db, job["lineage_id"][6:]))
    spec = importlib.util.spec_from_file_location(
        "semantic_gate_bridge", SCRIPTS / "card-agent-bridge.py"
    )
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    module.dispatch(
        database,
        database.parent / "local-results",
        {
            "operation": "enqueue-review",
            "wave_id": wave_id,
            "job": job,
            **({"owner_authorization": authorization} if authorization else {}),
            **({"owner_evidence_digest": evidence_digest} if evidence_digest else {}),
            **({"performance_evidence_digest": performance_digest} if performance_digest else {}),
            **({"metadata_correction_digest": correction_digest} if correction_digest else {}),
            **({"reconciliation_patch_digest": patch_digest} if patch_digest else {}),
            **({"integration_maintenance_digest": maintenance_digest} if maintenance_digest else {}),
            **({"lane_id": lane_id, "generation": generation, "authority": authority} if lane_id is not None else {}),
        },
    )


def require_review(
    database: Path,
    wave_id: str,
    repo: Path,
    base: str,
    target: str,
    subject: str,
    lineage: str,
    evidence: dict,
    *,
    timeout: float = 1800,
    poll_seconds: float = 5,
    retained_evidence: list[dict] | None = None,
    lane_id=None,
    generation=None,
    authority=None,
) -> dict:
    """Retain a queued boundary across restarts; never run a fallback model."""
    job = review_job(repo, base, target, subject, lineage, evidence, retained_evidence=retained_evidence)
    enqueue(database, wave_id, job, lane_id=lane_id, generation=generation, authority=authority)
    ref = f"refs/card-agent/reviews/{job['job_id']}"
    previous = subprocess.run(
        ["git", "rev-parse", "--verify", ref], cwd=repo, text=True, capture_output=True
    )
    expected = previous.stdout.strip() if previous.returncode == 0 else "0" * 40
    if expected not in {target, "0" * 40}:
        raise ValueError("retained review ref points to a different target")
    # Advertise and retain the immutable target for the Mac's SSH fetch even
    # after a failed build removes its temporary integration branch.
    git(repo, "update-ref", ref, target, expected)
    tree = git(repo, "rev-parse", f"{target}^{{tree}}")
    deadline = time.monotonic() + timeout
    while True:
        with closing(store.connect(database)) as db:
            row = db.execute(
                "SELECT status,result_json FROM jobs WHERE id=?", (job["job_id"],)
            ).fetchone()
        if row["status"] == "reviewed":
            receipt = json.loads(row["result_json"])
            gate(job, receipt, target, tree)
            return {
                "job_id": job["job_id"],
                "receipt_digest": digest(receipt),
                "commit": target,
                "tree": tree,
            }
        if row["status"] not in {"queued", "leased"}:
            raise ValueError(
                f"semantic review {job['job_id']} requires owner action ({row['status']})"
            )
        if time.monotonic() >= deadline:
            raise ReviewPending(
                f"semantic review {job['job_id']} remains pending; local Astra is required"
            )
        time.sleep(min(poll_seconds, max(0, deadline - time.monotonic())))


def review_epoch(
    database: Path,
    epoch: dict,
    contexts: list[dict],
    repo: Path,
    base: str,
    stages: list[dict],
    *, timeout: float | None = None,
) -> dict:
    wave_id = contexts[0]["job"]["wave_id"] if "wave_id" in contexts[0]["job"] else None
    if wave_id is None:
        with closing(store.connect(database)) as db:
            wave_id = db.execute(
                "SELECT wave_id FROM jobs WHERE id=?", (contexts[0]["job"]["job_id"],)
            ).fetchone()[0]
    from card_agent_review_evidence import epoch_items
    target = git(repo, "rev-parse", "HEAD")
    from card_agent_epoch_performance_initial import ensure as ensure_performance
    exact_performance = ensure_performance(database, epoch, contexts, repo, base, target, stages)
    retained = epoch_items(database, epoch, contexts, repo, base, target, stages)
    if exact_performance is not None:
        from card_agent_epoch_performance_initial import item as performance_item
        item = performance_item(exact_performance)
        prior = [value for value in retained if value["label"] == item["label"]]
        if prior and prior != [item]:
            raise ValueError("declared performance attachment changed")
        if not prior:
            retained.append(item)
    with closing(store.connect(database)) as db:
        import card_agent_lanes as lanes
        member = lanes.epoch_membership(db, epoch["id"])
        if member:
            scope = lanes.lane(db, member["lane_id"])
            lanes.require_lane(db, member["lane_id"], member["generation"], scope["authority"], epoch_id=epoch["id"])
        lane_keywords = {"lane_id": member["lane_id"], "generation": member["generation"],
                         "authority": scope["authority"]} if member else {}
    return require_review(
        database,
        wave_id,
        repo,
        base,
        target,
        f"Frozen epoch {epoch['id']}",
        f"epoch-{epoch['id'][:70]}",
        {"candidate_ids": [c["candidate"]["id"] for c in contexts], "stages": stages},
        **({"retained_evidence": retained} if retained else {}),
        **lane_keywords,
        **({"timeout": timeout} if timeout is not None else {}),
    )


def review_foundations(database: Path, repo: Path) -> list[dict]:
    """Review verified foundations before the next consumer scheduling pass."""
    with closing(store.connect(database)) as db:
        rows = db.execute(
            "SELECT j.id,j.wave_id,j.job_json,j.verification_json,c.commit_hash,c.base_commit,c.bundle_digest,a.uri "
            "FROM jobs j JOIN candidates c ON c.job_id=j.id JOIN artifacts a ON a.digest=c.bundle_digest WHERE j.status='verified-candidate' "
            "AND j.kind IN ('typed-foundation','compiler-cluster') AND c.status='verified' ORDER BY j.id"
        ).fetchall()
    for row in rows:
        bundle = Path(row["uri"])
        if not bundle.is_file() or store.sha256(bundle) != row["bundle_digest"]:
            raise ValueError("foundation review bundle is missing or corrupt")
        git(
            repo,
            "fetch",
            "--no-tags",
            "--no-write-fetch-head",
            str(bundle),
            row["commit_hash"],
        )
    return [
        require_review(
            database,
            row["wave_id"],
            repo,
            row["base_commit"],
            row["commit_hash"],
            f"Foundation {row['id']}",
            f"foundation-{row['id'][:65]}",
            {
                "job": json.loads(row["job_json"]),
                "verification": json.loads(row["verification_json"]),
            },
        )
        for row in rows
    ]


def require_delivery_review(database: Path, build: dict) -> None:
    """Ready reports, including older ones, cannot bypass exact-tree approval."""
    with closing(store.connect(database)) as db:
        artifact = db.execute("SELECT uri FROM artifacts WHERE digest=?", (build["report_digest"],)).fetchone()
        path = Path(artifact[0]) if artifact else None
        if path is None or not path.is_file() or store.sha256(path) != build["report_digest"]:
            raise ValueError("ready build report is missing or corrupt")
        report = json.loads(path.read_text())
        proof = next((r for r in report.get("semantic_reviews", []) if r.get("commit") == build["delivery_commit"] and r.get("tree") == build["delivery_tree"]), None)
        if proof is None:
            raise ValueError("ready build requires an exact delivery review before acceptance")
        row = db.execute("SELECT job_json,result_json,status FROM jobs WHERE id=?", (proof["job_id"],)).fetchone()
        if row is None or row["status"] != "reviewed":
            raise ValueError("delivery review is not approved")
        receipt = json.loads(row["result_json"])
        if digest(receipt) != proof["receipt_digest"]:
            raise ValueError("delivery review receipt changed")
        gate(json.loads(row["job_json"]), receipt, build["delivery_commit"], build["delivery_tree"])
