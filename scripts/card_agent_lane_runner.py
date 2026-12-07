"""Poll independent cohorts with shared child ownership and fixed build slots.

The runner consumes already-admitted lane records. It never takes over a legacy
canary, resets attempts, grants retries, or advances an unfinished cohort.
"""

from contextlib import closing
import json
from pathlib import Path
import subprocess
import sys
import time
import uuid

import card_agent_lanes as lanes
import card_agent_lane_claims as claims
import card_agent_claim_ready as claim_eligibility
import card_agent_store as store
from card_agent_process import OperationalFailure
from card_agent_workset_dispatch import Dispatcher
from card_agent_paths import ROOT


class Parent:
    def __init__(self, database, authority, repo, state, slots, ledger, start, *,
                 publish=False, epoch_factory=None, dispatcher_factory=Dispatcher):
        from card_agent_lane_epoch import LaneEpoch
        self.database, self.authority, self.repo = database, authority, repo
        self.state, self.slots, self.ledger, self.start = state, slots, ledger, start
        self.publish_enabled = publish
        self.epoch_factory = epoch_factory or LaneEpoch
        self.dispatcher_factory = dispatcher_factory
        self.pumps, self.epochs, self.validators, self.tasks, self.editors = {}, {}, {}, {}, {}
        self.exited_editors = {}
        self.exited_validators = {}
        self.results, self.turn = {}, 0
        self.refill_waits = {}
        self.cleanup_waits = {}
        with closing(store.connect(database)) as db:
            parent = lanes._parent(db, authority)
            self.config = json.loads(parent["config_json"])
            if not lanes.list_lanes(db, authority):
                raise ValueError("prepare explicit lane membership before starting the lane runner")
        self.workers = int(self.config.get("workers", 12))
        self.validator_count = int(self.config.get("validators", 2))
        if not 2 <= self.workers <= 12 or not 1 <= self.validator_count <= 3:
            raise ValueError("lanes require 2–12 shared workers (one reserved) and 1–3 validators")

    def saved(self):
        with closing(store.connect(self.database)) as db:
            lanes._parent(db, self.authority, include_paused=True)
            return lanes.list_lanes(db, self.authority)

    def pause(self, saved, reason):
        with closing(store.connect(self.database)) as db, db:
            lanes.pause_lane(db, saved["id"], saved["generation"], str(reason)[:2000], self.authority)

    def poll_children(self):
        for job_id, owned in list(self.editors.items()):
            child = owned["child"]
            code = child.poll()
            if code is not None:
                with closing(store.connect(self.database)) as db:
                    live = db.execute("SELECT 1 FROM jobs WHERE id=? AND status='leased' AND worker=?",
                                      (job_id, owned["worker"])).fetchone()
                del self.editors[job_id]
                if live:
                    # Leader exit does not prove its process group is stopped.
                    # Keep ownership until the CLI's trusted pool cleanup ends.
                    self.exited_editors[(job_id, owned["worker"])] = owned
                    raise OperationalFailure("editor", child.args, "editor exited with a still-live owned job lease")
                if code:
                    with closing(store.connect(self.database)) as db:
                        saved = lanes.lane(db, owned["lane_id"])
                    if code != 75 and not live:
                        if saved["generation"] == owned["generation"] and not saved["pause_reason"]:
                            self.pause(saved, f"editor exited {code} without a live owned job lease")
                        continue
                    raise OperationalFailure("editor", child.args, "shared editor exited operationally")
        for slot, owned in list(self.validators.items()):
            child = owned["child"]
            code = child.poll()
            live = self.observe_validation(owned)
            if code is not None:
                del self.validators[slot]
                self.exited_validators[owned["worker"]] = owned
                if code or live:
                    raise OperationalFailure("validator", child.args, "shared validator exited operationally")
        for key, task in list(self.tasks.items()):
            code = task["child"].poll()
            if code is None:
                continue
            del self.tasks[key]
            if code == 75:
                reason = "shared build infrastructure failed"
                try:
                    report = json.loads(task["report"].read_text())
                    if isinstance(report.get("reason"), str) and report["reason"]:
                        reason = report["reason"][:2000]
                except (OSError, ValueError, AttributeError):
                    pass
                raise OperationalFailure("lane-task", task["child"].args, reason)
            if task["kind"] == "packet-refill":
                self.finish_refill(task, code)
                continue
            if not task["report"].is_file():
                self.pause(task["lane"], f"{task['kind']} exited {code} without a retained report")
            # The next epoch tick reads the exact retained build/review failure.
            # A semantic failure is never an instruction to stop peer children.
        # The pool retains zombie leaders for PID/group safety until all status
        # handling above finishes and a fresh census proves their groups idle.
        if reap_finished := getattr(self.start, "reap_finished", None):
            reap_finished()

    def launch_validators(self):
        with closing(store.connect(self.database)) as db:
            waiting = any(claims.ready(db, row, self.authority) for row in db.execute(
                "SELECT * FROM jobs WHERE status='candidate-unverified' ORDER BY priority,id"))
        if not waiting:
            return
        for index in range(1, self.validator_count + 1):
            if index in self.validators:
                continue
            worker = f"lane-validator-{index:02d}-" + uuid.uuid4().hex[:16]
            command = (sys.executable, str(ROOT / "scripts/card-agent-validation-worker.py"), str(self.database),
                "--worker", worker, "--slot", str(self.slots / f"slot-{index:02d}"),
                "--state-dir", str(self.state), "--once")
            self.validators[index] = {"worker": worker, "validation": None, "child": self.start(command)}

    def observe_validation(self, owned):
        """Retain the exact DB lease of this unique, once-only child owner."""
        with closing(store.connect(self.database)) as db:
            db.execute("BEGIN")
            rows = db.execute("SELECT v.id,c.job_id FROM validations v JOIN candidates c ON c.id=v.candidate_id "
                "JOIN jobs j ON j.id=c.job_id WHERE v.worker=? AND v.status='leased' "
                "AND j.status='validating' AND j.validation_worker=?", (owned["worker"], owned["worker"])).fetchall()
            if not rows:
                return None
            if len(rows) != 1:
                raise OperationalFailure("validator", owned["child"].args, "validator owns ambiguous live validation receipts")
            row = rows[0]
            claims.require_validation_identity(db, row["job_id"], owned["worker"], row["id"])
            value = {"job_id": row["job_id"], "validation_id": row["id"],
                     "lane": claims.receipt(db, "validation", row["id"], "validation-leased")}
            if value["lane"] is None or value["lane"]["authority"] != self.authority:
                raise ValueError("validator receipt belongs to another parent authority")
        if owned["validation"] is not None and owned["validation"] != value:
            raise ValueError("once-only validator changed its retained validation identity")
        owned["validation"] = value
        return value

    def launch_editors(self):
        with closing(store.connect(self.database)) as db:
            active = db.execute("SELECT COUNT(*) FROM jobs WHERE status='leased'").fetchone()[0]
            pending = sum(db.execute("SELECT status FROM jobs WHERE id=?", (job_id,)).fetchone()[0] != "leased"
                          for job_id in self.editors)
            capacity = max(0, self.workers - 1 - active - pending)
            rows = [dict(row) for row in db.execute("SELECT * FROM jobs WHERE status='queued' "
                "AND COALESCE(json_extract(job_json,'$.execution_profile'),'luna-edit')='luna-edit' ORDER BY priority,id")
                if row["id"] not in self.editors and claim_eligibility.ready(
                    db, row, self.authority, scoped_base=json.loads(row["job_json"])["base_ref"])]
            for row in rows[:capacity]:
                member = lanes.job_membership(db, row["id"])
                saved = lanes.lane(db, member["lane_id"])
                worker = "lane-editor-" + uuid.uuid4().hex[:16]
                command = (sys.executable, str(ROOT / "scripts/card-agent-worker.py"), str(self.database),
                    "--worker", worker, "--state-dir", str(self.state), "--once", "--job-id", row["id"],
                    "--base-commit", saved["base_commit"], "--lane-id", member["lane_id"],
                    "--lane-generation", str(member["generation"]))
                self.editors[row["id"]] = {"worker": worker, "lane_id": member["lane_id"],
                                           "generation": member["generation"], "child": self.start(command)}

    def pump(self, saved):
        key = (saved["id"], saved["generation"])
        if key not in self.pumps:
            self.pumps[key] = self.dispatcher_factory(self.database, saved["active_epoch_id"], saved["base_commit"],
                self.state, self.workers, self.authority, self.repo, self.start,
                lane_id=saved["id"], generation=saved["generation"], launch_workers=False, resume=True)
        return self.pumps[key]

    def epoch(self, saved):
        key = (saved["id"], saved["generation"])
        if key not in self.epochs:
            self.epochs[key] = self.epoch_factory(self.database, saved["id"], saved["generation"], self.authority,
                self.repo, self.state / "lanes" / saved["id"], self.config["workflow_versions"],
                int(self.config.get("max_cards", 12)),
                ready_min_cards=int(self.config.get("lane_min_cards", 1)))
        return self.epochs[key]

    def build(self, saved, request):
        # One heavy integration slot for the entire parent, not one per lane.
        if any(task["kind"] == "build" for task in self.tasks.values()):
            return {"status": "waiting-build-slot", "reason": "shared integration slot is active"}
        with closing(store.connect(self.database)) as db:
            active = db.execute("SELECT id AS build_id,epoch_id,executor,started_at,updated_at FROM epoch_builds "
                                "WHERE status='building' ORDER BY started_at LIMIT 1").fetchone()
            if active:
                return {"status": "blocked-build-slot", **dict(active), "owner_liveness": "unknown",
                        "reason": "retained build lacks durable owner/process-tree quiescence proof"}
            import card_agent_fleet_resources as fleet
            if not fleet.available(db, {'integration': 1}, authority=self.authority):
                return {'status': 'waiting-build-slot', 'reason': 'shared fleet integration slot is occupied'}
        key = request["request_key"]
        token = uuid.uuid4().hex[:16]
        directory = self.state / "lane-builds" / token
        directory.mkdir(parents=True)
        report = directory / "report.json"
        command = (sys.executable, str(ROOT / "scripts/card-agent-epoch-build.py"), "build", str(self.database),
            request["epoch_id"], "--worktree", str(directory / "worktree"),
            "--branch", f"card-agent/epoch-lane-{token}", "--report", str(report),
            "--repo", str(self.repo), "--current-main", request["current_main"], "--review-timeout", "0")
        self.tasks[key] = {"kind": "build", "lane": saved, "report": report, "child": self.start(command)}
        return {"status": "building", "request_key": key}

    def publish(self, saved):
        if not self.publish_enabled or any(task["kind"] == "publish" for task in self.tasks.values()):
            return
        import card_agent_lane_publication_turn as turn
        with closing(store.connect(self.database)) as db:
            current = turn.active(db)
            publisher = db.execute("SELECT lane_id FROM lane_publications WHERE status='leased'").fetchone()
            owner_id = current["scope"]["lane_id"] if current else publisher[0] if publisher else None
            owner = lanes.lane(db, owner_id) if owner_id else None
            # Do not let a waiting peer repeatedly occupy the owner's child
            # slot. A non-publishable owner still needs a peer prepare to check
            # terminal failure under the publisher locks.
            preferred = (owner_id if owner and owner["phase"] in {"ready", "publishing"}
                         and not owner["pause_reason"] else turn.next_lane(db))
            if preferred not in {None, saved["id"]}:
                return
        token = uuid.uuid4().hex
        report = self.state / "lane-publications" / f"{token}.json"
        command = (sys.executable, str(ROOT / "scripts/card-agent-lane-publish.py"), str(self.database),
            "--prepare", "--lane-id", saved["id"], "--generation", str(saved["generation"]), "--authority", self.authority,
            "--repo", str(self.repo), "--ledger", str(self.ledger), "--report", str(report))
        self.tasks[token] = {"kind": "publish", "lane": saved, "report": report, "child": self.start(command)}

    def lane_children_pending(self, lane_id):
        if any(task["lane"]["id"] == lane_id for task in self.tasks.values()) or any(
                owned["lane_id"] == lane_id for owned in (*self.editors.values(), *self.exited_editors.values())):
            return True
        with closing(store.connect(self.database)) as db:
            for owned in self.validators.values():
                # A unique --once validator can finish its DB lease before the
                # parent observes it. Retained history still attributes its live
                # process; it cannot switch to another lane on the next pass.
                member = db.execute("SELECT m.lane_id FROM validations v JOIN candidates c ON c.id=v.candidate_id "
                    "JOIN lane_jobs m ON m.job_id=c.job_id WHERE v.worker=? ORDER BY v.created_at DESC LIMIT 1",
                    (owned["worker"],)).fetchone()
                if member is None or member[0] == lane_id:
                    return True
        return False

    def advanced_generation(self, saved):
        from card_agent_lane_generation import advanced
        return advanced(self.database, self.authority, saved)

    def next_cohort(self, saved):
        """Keep catalog preparation off the shared parent polling loop."""
        import card_agent_lane_packet_policy as policy
        with closing(store.connect(self.database)) as db:
            from card_agent_lane_drain import held
            stopped=held(db,saved['id'],saved['generation'],self.authority)
            if stopped:
                return stopped
            active = policy.active(db, self.database, saved["id"], self.authority)
        if active is None:
            if saved["phase"] != "published":
                return {"status": "cohort-exhausted", "reason": "no standing fresh-packet authority"}
            from card_agent_lane_continuation import advance
            return advance(self.database, saved["id"], saved["generation"], self.authority, self.repo)
        key = (saved["id"], saved["generation"])
        wait = self.refill_waits.get(key)
        if wait and time.monotonic() < wait[0]:
            return wait[1]
        if self.lane_children_pending(saved["id"]):
            return {"status": "preparing-next-cohort"}
        token = uuid.uuid4().hex
        report = self.state / "lane-refills" / f"{token}.json"
        command = (sys.executable, str(ROOT / "scripts/card-agent-lane-packet-policy.py"), "tick", str(self.database),
            "--lane-id", saved["id"], "--generation", str(saved["generation"]), "--authority", self.authority,
            "--report", str(report))
        self.tasks[token] = {"kind": "packet-refill", "lane": saved, "report": report, "child": self.start(command)}
        return {"status": "preparing-next-cohort"}

    def finish_refill(self, task, code):
        saved = task["lane"]
        try:
            report = json.loads(task["report"].read_text())
            if code or not isinstance(report, dict) or report.get("status") not in {"admitted", "already-admitted", "held"}:
                raise ValueError(f"packet refill exited {code}: {report}")
            expected = saved["generation"] + (report["status"] != "held")
            if report.get("lane_id") != saved["id"] or report.get("generation") != expected:
                raise ValueError("packet refill report differs from its owned lane generation")
            if report["status"] == "held":
                self.refill_waits[(saved["id"], saved["generation"])] = (time.monotonic() + 30, report)
        except (OSError, ValueError) as error:
            advanced = self.advanced_generation(saved)
            if advanced:
                self.results[saved["id"]] = advanced
                return
            self.pause(saved, str(error)[:2000])
            report = {"status": "paused", "reason": str(error)[:2000]}
        self.results[saved["id"]] = report

    def cleanup_integrations(self, *, prepare=True):
        """One local proof check per tick; failed maintenance never stops peers."""
        import card_agent_integration_reservations as cleanup
        pending = cleanup.pending(self.database, self.authority)
        now = time.monotonic()
        work = next((item for item in pending if now >= self.cleanup_waits.get(item["epoch_id"], (0,))[0]), None) if prepare else None
        if work:
            try:
                cleanup.release_published(self.database, work["epoch_id"], self.repo,
                    lane_id=work["lane_id"], generation=work["generation"], authority=self.authority)
                self.cleanup_waits.pop(work["epoch_id"], None)
            except (ValueError, OSError, subprocess.SubprocessError) as error:
                result = cleanup.record_failure(self.database, work, error)
                self.cleanup_waits[work["epoch_id"]] = (time.monotonic() + 30, result)
            pending = cleanup.pending(self.database, self.authority)
        held = {}
        for item in pending:
            wait = self.cleanup_waits.get(item["epoch_id"])
            held.setdefault(item["lane_id"], wait[1] if wait else {
                "status": "integration-cleanup-pending", "epoch_id": item["epoch_id"],
                "lane_id": item["lane_id"], "generation": item["generation"]})
        self.results.update(held)
        return held

    def tick(self):
        self.poll_children()
        with closing(store.connect(self.database)) as db:
            paused = store.leasing_paused(db)
        if paused:
            return {"status": "emergency-paused", "lanes": self.saved()}
        cleanup_pending = self.cleanup_integrations()
        from card_agent_lane_continuation import initialize_budget, stop_at_target, terminal_status
        if self.publish_enabled:
            remaining = initialize_budget(self.database, self.authority)
            with closing(store.connect(self.database)) as db:
                terminal = terminal_status(db, self.authority, remaining)
            if terminal:
                self.close_claims()
                cleanup_pending = self.cleanup_integrations(prepare=False)
                if cleanup_pending:
                    return {"status": "integration-cleanup-pending", "lanes": self.results, **remaining}
                if not (self.editors or self.validators or self.tasks or self.exited_editors) and stop_at_target(
                        self.database, self.authority):
                    return {"status": terminal, "lanes": self.saved(), **remaining}
                return {"status": "draining-target", "lanes": self.saved(), **remaining}
        self.launch_validators()
        saved = self.saved()
        # Rotate the first lane so one continuously ready cohort cannot monopolize
        # the shared build slot. Every live child remains in this parent's pool.
        offset = self.turn % len(saved)
        self.turn += 1
        for item in saved[offset:] + saved[:offset]:
            key = (item["id"], item["generation"])
            try:
                if item["id"] in cleanup_pending:
                    continue  # No fresh discovery until this lane's old publication is settled.
                if item["pause_reason"] or item["phase"] == "parked":
                    self.results[item["id"]] = {"status": "paused", "reason": item["pause_reason"]}
                    continue
                if item["phase"] not in {"ready", "publishing", "published"}:
                    self.pump(item).tick()
                result = self.epoch(item).tick()
                advanced = self.advanced_generation(item)
                if advanced:
                    self.results[item["id"]] = advanced
                    continue
                self.results[item["id"]] = result
                if result["status"] in {"draining", "ready-publication", "published"} and key in self.pumps:
                    self.pumps[key].close_claims()
                if result["status"] == "build":
                    self.results[item["id"]] = {**result, **self.build(item, result["build"])}
                if result["status"] in {"ready-publication", "publishing"}:
                    with closing(store.connect(self.database)) as db:
                        current = lanes.lane(db, item["id"])
                    if current["authority"] != self.authority:
                        raise ValueError("lane authority changed before publisher launch")
                    if current["generation"] != item["generation"]:
                        self.results[item["id"]] = self.advanced_generation(item)
                        continue
                    self.publish(current)
                if result["status"] in {"published", "cohort-exhausted"} and self.publish_enabled:
                    if not self.lane_children_pending(item["id"]):
                        if item["id"] not in self.cleanup_integrations(prepare=False):
                            self.results[item["id"]] = self.next_cohort(item)
            except ValueError as error:
                advanced = self.advanced_generation(item)
                if advanced:
                    self.results[item["id"]] = advanced
                    continue
                self.pause(item, error)
                self.results[item["id"]] = {"status": "paused", "reason": str(error)}
        self.launch_editors()
        return {"status": "running", "lanes": self.results}

    def close_claims(self):
        """Stop admission threads before the parent process pool is cleaned up."""
        for pump in self.pumps.values():
            pump.close_claims()

    def release_stopped(self):
        """Release exact ownership only after the caller proves pool quiescence."""
        import subprocess
        owned_editors = {(job_id, owned["worker"]): owned for job_id, owned in self.editors.items()}
        owned_editors.update(self.exited_editors)
        for (job_id, _), owned in owned_editors.items():
            with closing(store.connect(self.database)) as db:
                live = db.execute("SELECT 1 FROM jobs WHERE id=? AND status='leased' AND worker=?",
                                  (job_id, owned["worker"])).fetchone()
            if live:
                subprocess.run((sys.executable, str(ROOT / "scripts/card-agent-coordinator.py"), "release",
                                str(self.database), job_id, "--worker", owned["worker"]), check=True, cwd=self.repo)
        owned_validators = {owned["worker"]: owned for owned in self.validators.values()}
        owned_validators.update(self.exited_validators)
        for owned in owned_validators.values():
            value = self.observe_validation(owned)
            if value is not None:
                subprocess.run((sys.executable, str(ROOT / "scripts/card-agent-coordinator.py"), "release",
                    str(self.database), value["job_id"], "--worker", owned["worker"], "--validation",
                    "--validation-id", value["validation_id"]), check=True, cwd=self.repo)
        for pump in self.pumps.values():
            pump.release_stopped()
