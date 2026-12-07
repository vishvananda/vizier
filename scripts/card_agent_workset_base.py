"""Permit read-only reassessment across an explicitly reviewed baseline merge."""

from pathlib import Path
import subprocess

from card_agent_epoch_checkpoint import artifact


def require_review_base(db, original, base, repo=None):
    from card_agent_worksets import require_accepted_descendant
    try:
        require_accepted_descendant(db, original, base)
        return {"kind": "accepted-delivery-chain", "source_base": original, "execution_base": base}
    except ValueError:
        pass
    repo = repo or Path(__file__).resolve().parents[1]
    reviews = db.execute("SELECT r.id,r.review_digest,x.rebased_commit,x.report_digest "
        "FROM workflow_reviews r JOIN workflow_reconciliations x ON x.review_id=r.id "
        "WHERE r.status='frozen' ORDER BY r.created_at DESC").fetchall()
    for row in reviews:
        try:
            require_accepted_descendant(db, row["rebased_commit"], base)
        except ValueError:
            continue
        # These are the same immutable artifacts required at canary startup.
        # An ancestry check alone must not substitute for a reviewed baseline.
        for checksum in (row["review_digest"], row["report_digest"]):
            artifact(db, checksum)
        result = subprocess.run(["git", "merge-base", "--is-ancestor", original, row["rebased_commit"]],
                                cwd=repo, stdout=subprocess.DEVNULL, stderr=subprocess.PIPE, timeout=30)
        if result.returncode == 1:
            continue
        if result.returncode != 0:
            raise ValueError("review source commit is absent from the trusted repository")
        return {"kind": "reviewed-baseline-reassessment-v1", "source_base": original, "execution_base": base,
                "review_id": row["id"], "review_digest": row["review_digest"],
                "rebase_report_digest": row["report_digest"], "reviewed_baseline": row["rebased_commit"],
                "candidate_credit": False, "requires_fresh_assignment_review": True}
    raise ValueError("source needs an accepted delivery chain or reviewed ancestor baseline")
