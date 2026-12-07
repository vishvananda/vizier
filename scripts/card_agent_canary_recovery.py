"""Restore accepted canary history without rebuilding or resetting review lineage."""

from contextlib import closing
import json
from pathlib import Path
import subprocess

import card_agent_store as store
import card_agent_reports as reports
from card_agent_epoch_checkpoint import artifact


def ready_build(database, epoch_id, publication_base, repo, require_review):
    """Resume acceptance of an immutable, gated delivery without another build."""
    with closing(store.connect(database)) as db:
        build = db.execute("SELECT * FROM epoch_builds WHERE epoch_id=? ORDER BY build_number DESC LIMIT 1",
                           (epoch_id,)).fetchone()
        if build is None or build['status'] != 'ready':
            return None
        epoch = db.execute("SELECT * FROM epochs WHERE id=?", (epoch_id,)).fetchone()
        report = json.loads(artifact(db, build['report_digest']).read_text())
        selected = [r[0] for r in db.execute(
            "SELECT candidate_id FROM epoch_candidates WHERE epoch_id=? AND disposition='selected' ORDER BY position",
            (epoch_id,))]
        if (epoch['status'] != 'frozen' or report.get('status') != 'ready'
                or report.get('candidate_ids') != selected
                or report.get('frozen_base') != epoch['base_commit']
                or report.get('publication_base') != publication_base
                or any(report.get(key) != build[key] for key in
                       ('epoch_id', 'delivery_commit', 'delivery_tree', 'frozen_base', 'publication_base'))
                or report.get('build_id') != build['id']):
            raise ValueError('ready delivery no longer matches the frozen publication boundary')
        bundle = report.get('delivery_bundle')
        if not bundle or reports.describe(Path(bundle['path'])) != bundle:
            raise ValueError('ready delivery bundle changed')
        artifact(db, bundle['sha256'])
        stages = report.get('stages', [])
        gates = [s for s in stages if s['stage'].endswith('production-gate')]
        if not stages or any(s.get('status') != 'passed' for s in stages) or not gates:
            raise ValueError('ready delivery lacks passing stages')
        proof = gates[-1].get('gate_report')
        if not proof or reports.describe(Path(proof['path'])) != proof:
            raise ValueError('ready delivery gate evidence changed')
        artifact(db, proof['sha256'])
        gate = json.loads(Path(proof['path']).read_text())
        if (gate.get('schema_version') != 1 or gate.get('verification_lane') != 'production-integration'
                or gate.get('failures') != []):
            raise ValueError('ready delivery requires a passing production gate')
    tree = subprocess.check_output(('git', 'rev-parse', f"{build['delivery_commit']}^{{tree}}"), cwd=repo, text=True).strip()
    if tree != build['delivery_tree'] or subprocess.run(
            ('git', 'merge-base', '--is-ancestor', publication_base, build['delivery_commit']), cwd=repo,
            stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL).returncode:
        raise ValueError('ready delivery is not the retained descendant tree')
    require_review(database, dict(build))
    return report


def accepted_prefix(database, config, repo, require_review):
    with closing(store.connect(database)) as db:
        rolling = config.get("rolling_publication") is not None
        priors = db.execute(
            "SELECT * FROM canary_runs WHERE (status='failed' OR (? AND status='ready-for-publication')) AND initial_base=? "
            "AND review_id=? AND completed_epochs>0 ORDER BY completed_epochs DESC, started_at DESC, id DESC",
            (rolling, config["base_commit"], config["review_id"]),
        ).fetchall()
        prior = next((row for row in priors if bool(json.loads(row["config_json"]).get("rolling_publication")) == rolling), None)
        if prior is None or not prior["completed_epochs"]:
            return None, []
        previous = json.loads(prior["config_json"])
        for key in ("base_commit", "review_id", "review_rebase_report_digest",
                    "workflow_versions", "target_epochs", "max_cards", "publication_ref", "rolling_publication", "initial_prefill"):
            if previous.get(key) != config.get(key):
                raise ValueError(f"accepted canary prefix requires matching {key}")
        if previous["workflow_commit"] != config["workflow_commit"]:
            from card_agent_workflow_upgrade import require_upgrade
            require_upgrade(db, prior, config["workflow_commit"])
        retained = json.loads(artifact(db, prior["report_digest"]).read_text())
        links = db.execute(
            "SELECT * FROM canary_epochs WHERE canary_id=? AND status='completed' ORDER BY sequence",
            (prior["id"],),
        ).fetchall()
        if len(links) != prior["completed_epochs"] or len(retained["epochs"]) != len(links):
            raise ValueError("accepted canary prefix is incomplete")
        base = config["base_commit"]
        reports = []
        for sequence, link in enumerate(links, 1):
            build = db.execute("SELECT * FROM epoch_builds WHERE id=?", (link["build_id"],)).fetchone()
            epoch = db.execute("SELECT * FROM epochs WHERE id=?", (link["epoch_id"],)).fetchone()
            if (link["sequence"] != sequence or build is None or build["status"] != "accepted"
                    or epoch["status"] != "completed" or build["epoch_id"] != epoch["id"]
                    or build["frozen_base"] != base or epoch["base_commit"] != base
                    or build["delivery_commit"] != link["delivery_commit"]
                    or epoch["delivery_commit"] != link["delivery_commit"]):
                raise ValueError("accepted canary prefix has a broken delivery chain")
            report = json.loads(artifact(db, build["report_digest"]).read_text())
            if (report["build_id"] != build["id"] or report["epoch_id"] != epoch["id"]
                    or report["delivery_commit"] != build["delivery_commit"]
                    or retained["epochs"][sequence - 1]["build_id"] != build["id"]):
                raise ValueError("accepted canary report does not match its delivery")
            require_review(database, dict(build))
            delivery = build["delivery_commit"]
            tree = subprocess.check_output(("git", "rev-parse", f"{delivery}^{{tree}}"), cwd=repo, text=True).strip()
            if tree != build["delivery_tree"] or subprocess.run(
                    ("git", "merge-base", "--is-ancestor", base, delivery), cwd=repo,
                    stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL).returncode:
                raise ValueError("accepted delivery is not the retained descendant tree")
            reports.append(report)
            base = delivery
        if base != prior["current_base"] or base != retained["current_base"]:
            raise ValueError("accepted canary prefix head changed")
        return prior["id"], reports
