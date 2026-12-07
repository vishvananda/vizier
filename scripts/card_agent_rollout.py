"""Publish a bounded chain of accepted epochs through the existing coordinator."""

from contextlib import closing
from pathlib import Path
import re
import tempfile
import json

import card_agent_store as store


CONTRACT = "card-agent-rolling-publication-v1"


class Rollout:
    def __init__(self, database, repo, config, base):
        if set(config) != {"contract", "expected_main", "remote", "branch", "ledger_dir"}:
            raise ValueError("rolling publication requires an exact target and receipt directory")
        if config["contract"] != CONTRACT or config["expected_main"] != base:
            raise ValueError("rolling publication must start at the reviewed expected main")
        if re.fullmatch(r"[0-9a-f]{40}", base) is None:
            raise ValueError("rolling publication requires an exact initial main commit")
        if not re.fullmatch(r"[A-Za-z0-9][A-Za-z0-9._-]*", config["remote"]):
            raise ValueError("publication remote must be a configured Git remote name")
        if config["branch"] != "refs/heads/main":
            raise ValueError("rolling publication only targets refs/heads/main")
        if not Path(config["ledger_dir"]).is_absolute():
            raise ValueError("publication ledger must be an absolute retained directory")
        self.database, self.repo, self.config = database, repo, config
        self.head = base
        self.receipts = []
        self.intake = []
        self.stop_reason = "batch-limit"

    def require_admission(self, max_cards):
        with closing(store.connect(self.database)) as db:
            policy = db.execute("SELECT * FROM planner_policy WHERE singleton=1").fetchone()
            if policy is None or policy["horizon_epochs"] != 2 or policy["epoch_candidate_limit"] != max_cards:
                raise ValueError("rolling batches require a two-epoch policy matching --max-cards")
            if store.leasing_paused(db):
                raise ValueError("queue leases are paused; explicitly resume leases before rolling")

    def arguments(self):
        return {"expected_main": self.head, "remote": self.config["remote"], "branch": self.config["branch"]}

    def accept(self, build, *, recovered=False):
        import card_agent_publish as publisher
        if build["frozen_base"] != self.head or build["publication_base"] != self.head:
            raise ValueError("rolling publication cannot silently incorporate another main writer")
        args = (self.database, build["build_id"], self.repo, Path(self.config["ledger_dir"]))
        receipt = publisher.verify_receipt(*args, **self.arguments()) if recovered else None
        if receipt is None:
            receipt = publisher.publish(*args, **self.arguments())
        if (receipt["binding"]["proof"]["delivery_commit"] != build["delivery_commit"]
                or receipt["observed_main"] != build["delivery_commit"]):
            raise ValueError("publication receipt does not match the accepted delivery")
        self.receipts.append(receipt)
        self.head = build["delivery_commit"]

    def require_remote_head(self):
        import card_agent_publish as publisher
        if publisher.remote_head(self.repo, self.config["remote"], self.config["branch"]) != self.head:
            raise ValueError("remote main moved outside this publication chain; reconcile before more work")

    def stage_next(self, coordinator, base, state_dir, workers):
        """Admit at most the planner's bounded horizon; preserve its normal grants."""
        if not coordinator.proposed_count(self.database, base):
            return
        root = state_dir / "rolling-plans"
        root.mkdir(parents=True, exist_ok=True)
        path = Path(tempfile.mkdtemp(prefix="next-", dir=root)) / "plan.json"
        report = coordinator.GLOBAL.plan(self.database, path, slots=workers, base_commit=base)
        if report["selected"] and self.plan_guard(report):
            coordinator.GLOBAL.activate(self.database, path)

    @staticmethod
    def edit_obstacle(db, job, base):
        if job["base_ref"] != base:
            return "queued assignment needs base reconciliation"
        if job.get("execution_profile", "luna-edit") != "luna-edit":
            return "implementation profile needs its dedicated foundation drain"
        if any(not db.execute("SELECT 1 FROM jobs WHERE id=? AND status IN ('promoted','investigated')",
                              (dependency,)).fetchone() for dependency in job["dependencies"]):
            return "implementation dependency is not integrated"
        return None

    def plan_guard(self, report):
        """Do not activate a mixed plan that the scoped Luna pool cannot drain."""
        deferred = []
        with closing(store.connect(self.database)) as db:
            for selected in report["selected"]:
                row = db.execute("SELECT job_json FROM jobs WHERE id=?", (selected["job_id"],)).fetchone()
                reason = self.edit_obstacle(db, json.loads(row[0]), report["base_commit"]) if row else "proposal disappeared"
                if reason:
                    deferred.append({"job_id": selected["job_id"], "reason": reason})
        if deferred:
            self.intake.append({"plan_id": report["run_id"], "needs_admission": True, "deferred": deferred})
        return not deferred

    def require_edit_scope(self, base):
        with closing(store.connect(self.database)) as db:
            rows = db.execute("SELECT id,job_json FROM jobs WHERE status IN ('queued','leased') "
                              "AND kind IN ('parsed-consumer','compiler-cluster','typed-foundation')").fetchall()
            for row in rows:
                reason = self.edit_obstacle(db, json.loads(row["job_json"]), base)
                if reason:
                    raise ValueError(f"rolling editor scope: {row['id']}: {reason}")

    def reconcile_waiting(self, coordinator, latest, state_dir, validate):
        """Recover a crash between publication and classification of staged edits."""
        validate()
        with closing(store.connect(self.database)) as db:
            waiting = db.execute(
                "SELECT 1 FROM candidates c JOIN jobs j ON j.id=c.job_id "
                "WHERE j.status='verified-candidate' AND c.status='verified' AND c.base_commit!=? "
                "AND NOT EXISTS (SELECT 1 FROM epoch_candidates e WHERE e.epoch_id=? AND e.candidate_id=c.id)",
                (self.head, latest["epoch_id"])).fetchone()
        if waiting:
            root = state_dir / "rolling-recovery"
            root.mkdir(parents=True, exist_ok=True)
            path = Path(tempfile.mkdtemp(prefix="classified-", dir=root)) / "report.json"
            coordinator.EPOCH.classify_waiting(self.database, latest["epoch_id"], self.head, self.repo, path)

    def continue_intake(self, max_cards, authority):
        from card_agent_rollout_intake import continue_proposals
        self.intake.append(continue_proposals(self.database, self.head, self.repo,
                                             max_cards=max_cards, authority=authority))

    def summary(self):
        return {"contract": CONTRACT, "published_epochs": len(self.receipts),
                "published_head": self.head, "stop_reason": self.stop_reason,
                "receipts": self.receipts, "intake": self.intake}
