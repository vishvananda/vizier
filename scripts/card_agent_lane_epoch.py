"""Bounded lane phase transitions; the parent owns all worker/build processes."""

from contextlib import closing
import importlib
import json
from pathlib import Path
import time

import card_agent_lanes as lanes
import card_agent_store as store
import card_agent_epoch_repair as repair
import card_agent_epoch_quarantine as quarantine
import card_agent_repair_replan as replan
import card_agent_supervisor as supervisor
from card_agent_lane_publication import mark_ready

epoch_api = importlib.import_module("card_agent_epoch")
builder = importlib.import_module("card-agent-epoch-build")
CLAIM_RETRY_SECONDS = 30


class LaneEpoch:
    def __init__(self, database, lane_id, generation, authority, repo, state, workflows,
                 max_cards, ready_min_cards=1):
        if not workflows or not 1 <= ready_min_cards <= max_cards <= 24:
            raise ValueError("lane epoch requires pinned workflows and a bounded cohort target")
        self.database, self.lane_id, self.generation = Path(database), lane_id, generation
        self.authority, self.repo, self.state = authority, Path(repo), Path(state)
        self.workflows, self.max_cards, self.ready_min_cards = dict(workflows), max_cards, ready_min_cards
        self.scope = {"lane_id": lane_id, "generation": generation, "authority": authority}
        self.claim_hold = None
        self.claim_retry_at = 0

    def result(self, status, epoch_id=None, **detail):
        return {"status": status, "lane_id": self.lane_id, "generation": self.generation,
                "epoch_id": epoch_id, **detail}

    def tick(self):
        """Return one retained state or a build request; never sleep or run a model."""
        try:
            return self._tick()
        except repair.OwnershipHold as error:
            self.claim_hold = self.result("waiting-claims", error.epoch_id, reason=str(error),
                                          retry_after_seconds=CLAIM_RETRY_SECONDS, **error.details)
            self.claim_retry_at = time.monotonic() + CLAIM_RETRY_SECONDS
            self.record_claim_wait(error)
            return self.claim_hold
        except (ValueError, KeyError) as error:
            with closing(store.connect(self.database)) as db, db:
                try:
                    saved = lanes.require_lane(db, self.lane_id, self.generation, self.authority, include_paused=True)
                except ValueError:
                    return self.result("stale", reason=str(error)[:2000])
                paused = store.leasing_paused(db)
                if paused or saved["pause_reason"] or saved["phase"] == "parked":
                    return self.result("paused", saved["active_epoch_id"],
                        reason=saved["pause_reason"] or ("global emergency pause" if paused else "lane parked"))
                lanes.pause_lane(db, self.lane_id, self.generation, str(error)[:2000] or "Invalid epoch state", self.authority)
                return self.result("paused", saved["active_epoch_id"], reason=str(error)[:2000])

    def ownership_event(self, db, epoch_id):
        return db.execute("SELECT * FROM events WHERE entity_type='lane' AND entity_id=? "
            "AND event_type IN ('lane-repair-ownership-wait','lane-repair-ownership-cleared') "
            "AND json_extract(payload_json,'$.generation')=? AND json_extract(payload_json,'$.epoch_id')=? "
            "ORDER BY id DESC LIMIT 1", (self.lane_id, self.generation, epoch_id)).fetchone()

    def record_claim_wait(self, error):
        payload = {"generation": self.generation, "epoch_id": error.epoch_id,
                   "retry_after_seconds": CLAIM_RETRY_SECONDS, **error.details}
        with closing(store.connect(self.database)) as db, db:
            db.execute("BEGIN IMMEDIATE")
            lanes.require_lane(db, self.lane_id, self.generation, self.authority,
                               epoch_id=error.epoch_id, include_paused=True)
            previous = self.ownership_event(db, error.epoch_id)
            if (not previous or previous["event_type"] != "lane-repair-ownership-wait"
                    or json.loads(previous["payload_json"]) != payload):
                store.record_event(db, "lane", self.lane_id, "lane-repair-ownership-wait", payload)

    def clear_claim_wait(self, epoch_id):
        # Called only after ordinary admission or repair.complete revalidates
        # its retained proof. This also repairs admission->event crash windows.
        with closing(store.connect(self.database)) as db, db:
            previous = self.ownership_event(db, epoch_id)
            if not previous or previous["event_type"] != "lane-repair-ownership-wait":
                return  # Ordinary polling needs no extra writer transaction.
            db.execute("BEGIN IMMEDIATE")
            lanes.require_lane(db, self.lane_id, self.generation, self.authority,
                               epoch_id=epoch_id, include_paused=True)
            previous = self.ownership_event(db, epoch_id)
            admitted = repair.event(db, epoch_id, "epoch-repair-admitted")
            if not previous or previous["event_type"] != "lane-repair-ownership-wait" or not admitted:
                return
            payload, receipt = json.loads(previous["payload_json"]), json.loads(admitted["payload_json"])
            if receipt.get("supervisor", {}).get("job_id") == payload["job_id"]:
                store.record_event(db, "lane", self.lane_id, "lane-repair-ownership-cleared", {
                    **payload, "admission_event_id": admitted["id"], "manifest_digest": receipt["manifest_digest"]})

    def _tick(self):
        with closing(store.connect(self.database)) as db:
            saved = lanes.require_lane(db, self.lane_id, self.generation, self.authority, include_paused=True)
            epoch_id = saved["active_epoch_id"]
            if store.leasing_paused(db):
                return self.result("paused", epoch_id, reason="global emergency pause")
            if saved["pause_reason"] or saved["phase"] == "parked":
                return self.result("paused", epoch_id, reason=saved["pause_reason"] or "lane parked")
            if saved["phase"] in {"publishing", "published"}:
                return self.result(saved["phase"], epoch_id, build_id=saved["ready_build_id"])
            if saved["phase"] == "ready":
                return self.result("ready-publication", epoch_id, build_id=saved["ready_build_id"])
            if epoch_id is None:
                return self.freeze_ready(db, saved)
            epoch = db.execute("SELECT * FROM epochs WHERE id=?", (epoch_id,)).fetchone()
            if not epoch or epoch["status"] != "frozen" or json.loads(epoch["workflow_versions_json"]) != self.workflows:
                raise ValueError("active lane epoch differs from its frozen workflow boundary")
            # Authority, generation, epoch and pause fences are read on EVERY
            # tick. Only expensive proposal/admission replay waits; no budget
            # or lease is purchased by this in-memory, restart-safe cooldown.
            if (self.claim_hold and self.claim_hold["epoch_id"] == epoch_id
                    and time.monotonic() < self.claim_retry_at):
                return self.claim_hold
            self.claim_hold = None
            latest = db.execute("SELECT * FROM epoch_builds WHERE epoch_id=? ORDER BY build_number DESC LIMIT 1", (epoch_id,)).fetchone()
            latest = dict(latest) if latest else None
            pending = repair.pending(db, epoch_id)
            from card_agent_lane_owner_evidence import can_resume as resume_owner_evidence
            from card_agent_epoch_performance import can_resume as resume_performance_evidence
            from card_agent_lane_correction import can_resume as resume_metadata_correction
            from card_agent_reconciliation_patch import can_resume as resume_integration_patch
            import card_agent_integration_maintenance as maintenance
            maintained = maintenance.ticket(db, epoch_id)
            maintenance_pending = maintenance.pending_status(db, epoch_id)
            resume = bool(latest and not maintenance_pending and (maintenance.can_resume(db, epoch_id, latest["id"]) if maintained else
                                     (repair.can_resume(db, epoch_id, latest["id"])
                                      or quarantine.can_resume(db, epoch_id, latest["id"])
                                      or resume_owner_evidence(db, epoch_id, latest["id"])
                                      or resume_performance_evidence(db, epoch_id, latest["id"])
                                      or resume_metadata_correction(db, epoch_id, latest["id"])
                                      or resume_integration_patch(db, epoch_id, latest["id"]))))
        if pending:
            return self.repair_pending(epoch_id)
        if latest is None or latest["status"] == "failed" and resume:
            return self.build_request(saved, latest)
        if latest["status"] == "building":
            return self.result("waiting-build", epoch_id, build_id=latest["id"])
        if latest["status"] == "waiting-review":
            return self.waiting_review(saved, latest)
        if latest["status"] == "failed":
            return self.plan_repair(saved, latest)
        if latest["status"] in {"ready", "accepted"}:
            return self.accept_ready(saved, latest)
        raise ValueError("lane build has an unknown retained state: " + latest["status"])

    def freeze_ready(self, db, saved):
        from card_agent_workset_batch import cohort_pending, CohortPending
        from card_agent_lane_deferral import defer_blocked
        defer_blocked(self.database, self.lane_id, self.generation, self.authority)
        busy = cohort_pending(db, self.lane_id, self.generation)
        if busy:
            return self.result("waiting-cohort", job_id=busy["id"], job_status=busy["status"])
        rows = db.execute("SELECT c.id,j.job_json FROM candidates c JOIN jobs j ON j.id=c.job_id "
            "JOIN lane_jobs m ON m.job_id=j.id WHERE m.lane_id=? AND m.generation=? AND m.role='work' "
            "AND c.status='verified' AND j.status='verified-candidate' "
            "AND c.generation=(SELECT MAX(newer.generation) FROM candidates newer WHERE newer.job_id=j.id) "
            "ORDER BY j.priority,j.id", (self.lane_id, self.generation)).fetchall()
        count, selected = 0, []
        for row in rows:
            cards = len(json.loads(row["job_json"])["cards"])
            if count + cards <= self.max_cards:
                selected.append(row["id"])
                count += cards
        if count < self.ready_min_cards:
            from card_agent_workset_batch import lane_cohort
            cohort = lane_cohort(db, self.lane_id, self.generation)
            if cohort["status"] == "admitting":
                return self.result("waiting-cohort", ready_cards=count, target_cards=self.ready_min_cards)
            if not count:
                return self.result("cohort-exhausted", ready_cards=0, reason=cohort["reason"])
            # The initial source/card budget is spent. A smaller proved cohort
            # may freeze, but no poll may mint replacement cards to fill it.
        path = self.state / f"lane-{self.lane_id}-g{self.generation}-epoch.json"
        try:
            epoch_api.freeze_epoch(self.database, saved["base_commit"], self.workflows, path,
                candidate_ids=selected, max_cards=self.max_cards, **self.scope)
        except CohortPending:
            return self.result("waiting-cohort", reason="lane work arrived before freeze")
        with closing(store.connect(self.database)) as changed, changed:
            lanes.set_phase(changed, self.lane_id, self.generation, "validating", self.authority)
            saved = lanes.lane(changed, self.lane_id)
        return self.build_request(saved, None)

    def expected_main(self, saved):
        with closing(store.connect(self.database)) as db:
            row = db.execute("SELECT payload_json FROM events WHERE entity_type='lane' AND entity_id=? "
                "AND event_type='lane-reconciliation-started' AND json_extract(payload_json,'$.generation')=? ORDER BY id DESC LIMIT 1",
                (self.lane_id, self.generation)).fetchone()
        return json.loads(row[0])["expected_main"] if row else saved["base_commit"]

    def build_request(self, saved, latest):
        number = latest["build_number"] + 1 if latest else 1
        epoch_id = saved["active_epoch_id"]
        return self.result("build", epoch_id, build={"epoch_id": epoch_id,
            "current_main": self.expected_main(saved), "review_timeout": 0,
            "request_key": f"{self.lane_id}:g{self.generation}:{epoch_id}:build-{number}"})

    def waiting_review(self, saved, latest):
        with closing(store.connect(self.database)) as db:
            from card_agent_epoch_checkpoint import artifact
            boundary = db.execute("SELECT payload_json FROM events WHERE entity_type='epoch' AND entity_id=? "
                "AND event_type='review-boundary-retained' ORDER BY id DESC LIMIT 1", (latest["epoch_id"],)).fetchone()
            if not boundary:
                raise ValueError("waiting lane build lost its retained review boundary")
            checkpoint = json.loads(artifact(db, json.loads(boundary[0])["digest"]).read_text())
            if checkpoint["epoch_id"] != latest["epoch_id"]:
                raise ValueError("waiting review boundary belongs to another epoch")
            row = db.execute("SELECT j.id,j.status FROM jobs j JOIN lane_jobs m ON m.job_id=j.id "
                "WHERE m.lane_id=? AND m.generation=? AND j.kind='semantic-review' "
                "AND json_extract(j.job_json,'$.lineage_id')=? AND json_extract(j.job_json,'$.base_ref')=? "
                "ORDER BY j.created_at DESC,j.id DESC LIMIT 1",
                (self.lane_id, self.generation, f"epoch-{latest['epoch_id'][:70]}", checkpoint["target"])).fetchone()
        if not row:
            raise ValueError("waiting lane build lost its retained semantic review")
        if row["status"] in {"queued", "leased"}:
            return self.result("waiting-review", latest["epoch_id"], job_id=row["id"], job_status=row["status"])
        # The builder restores its checkpoint and records the actual approved
        # gate or rejected review. No new review/model attempt is manufactured.
        return self.build_request(saved, latest)

    def accept_ready(self, saved, latest):
        if latest["status"] == "accepted" and latest["publication_base"] != self.expected_main(saved):
            return self.build_request(saved, latest)
        builder.accept_build(self.database, latest["id"], self.repo)
        with closing(store.connect(self.database)) as db, db:
            if lanes.live_lane_leases(db, self.lane_id):
                return self.result("draining", latest["epoch_id"], build_id=latest["id"])
            mark_ready(db, self.lane_id, self.generation, latest["id"], self.authority)
        return self.result("ready-publication", latest["epoch_id"], build_id=latest["id"])

    def plan_repair(self, saved, latest):
        import card_agent_reconciliation_patch as reconciliation
        import card_agent_integration_maintenance as maintenance
        with closing(store.connect(self.database)) as db:
            patch = maintenance.pending_status(db, latest["epoch_id"])
            policy = maintenance if patch else reconciliation
            patch = patch or reconciliation.pending_status(db, latest["epoch_id"])
            if not patch and maintenance.ticket(db, latest["epoch_id"]):
                raise ValueError("integration maintenance cycle ended; a new checked proposal or lane disposition is required")
        if patch:
            if patch["status"] == "integration-approval-blocked":
                raise ValueError("integration patch approval did not authorize repair")
            if patch["status"] == "integration-approval-ready":
                policy.admit(self.database, patch["job_id"], self.repo,
                             self.state / "integration-patches", self.scope)
                return self.result("waiting-integration-patch", latest["epoch_id"], job_id=patch["job_id"])
            return self.result(patch["status"], latest["epoch_id"], job_id=patch["job_id"])
        with closing(store.connect(self.database)) as db:
            eligible = supervisor.failed_epoch(db, latest["epoch_id"], saved["base_commit"], self.workflows, **self.scope)
        if not eligible:
            raise ValueError(latest["failure_reason"] or "failed lane build needs owner action")
        with closing(store.connect(self.database)) as db, db:
            lanes.set_phase(db, self.lane_id, self.generation, "repairing", self.authority)
        plan = supervisor.enqueue_current(self.database, latest["epoch_id"], **self.scope)
        result = supervisor.apply(self.database, latest["epoch_id"], plan["job_id"],
                                  self.state / "repairs", self.repo, **self.scope)
        if result["status"] == "blocked":
            raise ValueError(result.get("reason") or "supervisor declined automatic lane repair")
        if result["status"] in {"admitted", "already-admitted"}:
            self.clear_claim_wait(latest["epoch_id"])
        return self.result("waiting-repair", latest["epoch_id"], repair=result)

    def repair_pending(self, epoch_id):
        result = repair.complete(self.database, epoch_id, **self.scope)
        self.clear_claim_wait(epoch_id)
        if result["status"] == "blocked":
            if result["job_status"] == "verification-failed":
                from card_agent_lane_candidate_retry import retry_failed
                retried = retry_failed(self.database, epoch_id, result["job_id"], self.repo,
                                       self.state / "candidate-retries", **self.scope)
                return self.result("waiting-repair", epoch_id, repair=retried)
            plan = replan.enqueue(self.database, epoch_id, **self.scope)
            proposed = replan.prepare(self.database, epoch_id, plan["job_id"], self.state / "repairs", self.repo, **self.scope)
            if proposed["status"] == "blocked":
                raise ValueError(proposed.get("reason") or "repair replan declined automatic work")
            if proposed["status"] == "ready":
                repair.admit(self.database, proposed["manifest_path"], supervisor_job_id=plan["job_id"], repo=self.repo, **self.scope)
                self.clear_claim_wait(epoch_id)
            return self.result("waiting-repair", epoch_id, repair=proposed)
        if result["status"] == "applied":
            with closing(store.connect(self.database)) as db, db:
                lanes.set_phase(db, self.lane_id, self.generation, "validating", self.authority)
        return self.result("waiting-repair", epoch_id, repair=result)
