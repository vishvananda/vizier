"""Keep disjoint intake/editing moving while the one validator or gate blocks."""

from contextlib import closing, contextmanager
import json
from pathlib import Path
import subprocess
import sys
import threading
import time
import uuid

import card_agent_store as store
import card_agent_workset_claim as claims
from card_agent_pool import process_pool
from card_agent_process import OperationalFailure
from card_agent_workset_refill import cycle
from card_agent_paths import ROOT

_ACTIVE = {}
DEFERRED = "Workset dispatch phase ended before claim"


class Dispatcher:
    def __init__(self, database, epoch, base, state, workers, authority, repo, start, *, lane_id=None, generation=None,
                 launch_workers=True, resume=False):
        self.database, self.epoch, self.base = database, epoch, base
        self.state, self.workers, self.authority, self.repo = state, workers, authority, repo
        self.scope = {"lane_id": lane_id, "generation": generation}
        self.entity = ("lane", lane_id) if lane_id is not None else ("canary", authority)
        self.start = start
        self.launch_workers = launch_workers
        self.children, self.owners = {}, {}
        self.stop = threading.Event()
        self.error = None
        self.intake_state = None
        self.prefix = "workset-" + uuid.uuid4().hex[:16]
        self.closed = False
        with closing(store.connect(database)) as db, db:
            db.execute("BEGIN IMMEDIATE")
            from card_agent_worksets import authority as require_authority
            require_authority(db, authority, base, **self.scope)
            retained = claims.scope(db, authority, **self.scope)
            if retained and not (lane_id is not None and resume):
                raise ValueError("another workset dispatcher already owns this phase")
            if lane_id is None and not db.execute("SELECT 1 FROM epochs WHERE id=? AND base_commit=? AND status='frozen'", (epoch, base)).fetchone():
                raise ValueError("workset dispatcher needs the exact frozen epoch")
            if retained:
                self.event = retained["started_event"]
                store.record_event(db, *self.entity, "workset-dispatch-reattached", {"started_event": self.event})
            else:
                self.event = store.record_event(db, *self.entity, "workset-dispatch-started",
                    {"epoch_id": epoch, "base_commit": base, "workers": workers, **self.scope})
            membership = (" AND EXISTS(SELECT 1 FROM lane_jobs m WHERE m.job_id=jobs.id AND m.lane_id=? AND m.generation=?)"
                          if lane_id is not None else "")
            parameters = (lane_id, generation) if lane_id is not None else ()
            db.execute("UPDATE jobs SET status='queued',failure_reason=NULL,updated_at=? "
                       "WHERE status='blocked-base' AND failure_reason=? AND "
                       "EXISTS(SELECT 1 FROM card_worksets w WHERE w.base_commit=? "
                       "AND jobs.id IN(w.review_job_id,w.implementation_job_id) AND w.status<>'parked') "
                       "AND NOT EXISTS(SELECT 1 FROM attempts WHERE attempts.job_id=jobs.id)" + membership,
                       (store.now(), DEFERRED, base, *parameters))
            from card_agent_workset_retry import retry_authorized
            deferred = db.execute(
                "SELECT j.id FROM jobs j JOIN card_worksets w ON w.implementation_job_id=j.id "
                "WHERE j.status='blocked-base' AND j.failure_reason=? AND w.base_commit=? "
                "AND w.status='admitted' AND json_extract(j.job_json,'$.base_ref')=?",
                (DEFERRED, base, base),
            ).fetchall()
            for row in deferred:
                if not self.owns(db, row["id"]):
                    continue
                if retry_authorized(db, row["id"]):
                    db.execute("UPDATE jobs SET status='queued',failure_reason=NULL,updated_at=? WHERE id=?",
                               (store.now(), row["id"]))
        self.thread = threading.Thread(target=self.run, name="card-workset-refill", daemon=True)
        self.thread.start()

    def run(self):
        try:
            while not self.stop.is_set():
                allowed, paused = self.dispatch_state()
                if not allowed or allowed["started_event"] != self.event:
                    break  # Publication advanced the base; never retarget edits.
                if not paused:
                    try:
                        self.intake_state = cycle(self.database, self.base, self.repo, self.state / "workset-receipts",
                                                 owner=self.authority, **self.scope)
                        if self.launch_workers:
                            self.launch()
                    except ValueError:
                        allowed, paused = self.dispatch_state()
                        if not allowed or allowed["started_event"] != self.event:
                            break
                        if not paused:
                            raise
                        # A pause raced the admission transaction. Keep this
                        # same scope alive for an explicit same-generation resume.
                self.stop.wait(2)
        except BaseException as error:
            self.error = error

    def dispatch_state(self):
        with closing(store.connect(self.database)) as db:
            allowed = claims.scope(db, self.authority, include_paused=True, **self.scope)
            paused = store.leasing_paused(db)
            if self.scope["lane_id"] is not None:
                from card_agent_lanes import lane
                saved = lane(db, self.scope["lane_id"])
                paused = paused or bool(saved["pause_reason"]) or saved["phase"] == "parked"
        return allowed, paused

    def command(self, job_id):
        return (sys.executable, str(ROOT / "scripts/card-agent-worker.py"), str(self.database),
                "--state-dir", str(self.state), "--worker", self.owners[job_id], "--once",
                "--job-id", job_id, "--base-commit", self.base,
                *(("--lane-id", self.scope["lane_id"], "--lane-generation", str(self.scope["generation"]))
                  if self.scope["lane_id"] is not None else ()))

    def owns(self, db, job_id):
        from card_agent_lanes import job_membership
        member = job_membership(db, job_id)
        if self.scope["lane_id"] is None:
            return member is None
        return member and (member["lane_id"], member["generation"]) == (self.scope["lane_id"], self.scope["generation"])

    def launch(self):
        for process in self.children.values():
            if process.poll() not in (None, 0):
                raise OperationalFailure("child", process.args, "workset editor process failed operationally")
        with closing(store.connect(self.database)) as db:
            ready = claims.claim_scope(db, self.authority, "luna-edit", **self.scope)
            active = db.execute("SELECT COUNT(*) FROM jobs WHERE status='leased'").fetchone()[0]
        capacity = max(0, self.workers - 1 - active)
        for job_id in (ready or {}).get("job_ids", []):
            if not capacity:
                break
            if job_id in self.children:
                continue
            self.owners[job_id] = f"{self.prefix}-{len(self.owners):02d}"
            self.children[job_id] = self.start(self.command(job_id))
            capacity -= 1

    def tick(self):
        if self.error:
            raise self.error
        return self.intake_state

    def has_candidates(self):
        with closing(store.connect(self.database)) as db:
            return any(self.owns(db, row[0]) for row in db.execute(
                "SELECT j.id FROM card_worksets w JOIN jobs j ON j.id=w.implementation_job_id "
                "WHERE w.base_commit=? AND j.status='candidate-unverified'", (self.base,)))

    def close_claims(self):
        if self.closed:
            return
        self.stop.set()
        # Each pass has bounded DB transactions and git receipt reads; do not
        # let pool cleanup race a thread that can still create a process.
        self.thread.join()
        with closing(store.connect(self.database)) as db, db:
            db.execute("BEGIN IMMEDIATE")
            store.record_event(db, *self.entity, "workset-dispatch-closed", {"started_event": self.event})
            rows = db.execute("SELECT w.source_id,j.id FROM card_worksets w JOIN jobs j "
                              "ON j.id IN(w.review_job_id,w.implementation_job_id) "
                              "WHERE w.base_commit=? AND j.status='queued'", (self.base,)).fetchall()
            current = db.execute("SELECT current_base FROM canary_runs WHERE id=?", (self.authority,)).fetchone()
            stale = current is None or current[0] != self.base
            if self.scope["lane_id"] is not None:
                from card_agent_lanes import lane
                saved = lane(db, self.scope["lane_id"])
                stale = saved["base_commit"] != self.base or saved["generation"] != self.scope["generation"]
            for row in rows:
                if not self.owns(db, row["id"]):
                    continue
                # No active attempt is cancelled or reset. Keep claims and the
                # one-review budget when a frozen phase ends before dispatch.
                db.execute("UPDATE jobs SET status=?,failure_reason=?,updated_at=? WHERE id=?",
                           ("needs_review" if stale else "blocked-base", DEFERRED, store.now(), row["id"]))
                if stale:
                    db.execute("UPDATE card_worksets SET status='parked',reason=?,updated_at=? WHERE source_id=?",
                               ("Accepted base advanced before dispatch; retained for explicit review", store.now(), row["source_id"]))
        self.closed = True

    def pending(self):
        with closing(store.connect(self.database)) as db:
            external = any(self.owns(db, row[0]) for row in db.execute(
                "SELECT j.id FROM card_worksets w JOIN jobs j ON j.id IN(w.review_job_id,w.implementation_job_id) "
                "WHERE w.base_commit=? AND j.status='leased'", (self.base,)))
        return external or any(process.poll() is None for process in self.children.values())

    def drain(self, deadline):
        self.close_claims()
        while self.pending():
            self.tick()
            if time.monotonic() >= deadline:
                raise OperationalFailure("timeout", (), "workset editors did not join before the phase deadline")
            time.sleep(.1)
        self.tick()
        with closing(store.connect(self.database)) as db, db:
            current = db.execute("SELECT current_base FROM canary_runs WHERE id=?", (self.authority,)).fetchone()
            if self.scope["lane_id"] is None and (current is None or current[0] != self.base):
                db.execute("UPDATE card_worksets SET status='parked',reason=?,updated_at=? "
                           "WHERE base_commit=? AND implementation_job_id IS NULL AND status<>'parked'",
                           ("Intake review finished on an older accepted base", store.now(), self.base))

    def release_stopped(self):
        for job_id, owner in self.owners.items():
            with closing(store.connect(self.database)) as db:
                leased = db.execute("SELECT 1 FROM jobs WHERE id=? AND status='leased' AND worker=?", (job_id, owner)).fetchone()
            if leased:
                subprocess.run((sys.executable, str(ROOT / "scripts/card-agent-coordinator.py"), "release",
                                str(self.database), job_id, "--worker", owner), cwd=self.repo, check=True)


@contextmanager
def running(database, epoch, base, state, workers, *, authority, repo=ROOT, lane_id=None, generation=None):
    key = (str(database), authority, lane_id, generation, epoch)
    previous = _ACTIVE.get(key)
    if previous and not previous.closed:
        yield previous
        return
    pump = None
    cleanup_complete = False
    failure = None
    try:
        with process_pool(repo) as start:
            pump = Dispatcher(database, epoch, base, state, workers, authority, repo, start,
                              lane_id=lane_id, generation=generation)
            _ACTIVE[key] = pump
            try:
                yield pump
                pump.drain(time.monotonic() + 7200)
            except BaseException as error:
                failure = error
            finally:
                pump.close_claims()
        cleanup_complete = True
    finally:
        if _ACTIVE.get(key) is pump:
            _ACTIVE.pop(key, None)
        # No release follows failed process-group cleanup. Remote Astra leases
        # are separately owned and fenced by the canary's failure transition.
        if pump and cleanup_complete:
            pump.release_stopped()
    if failure is not None:
        raise failure


class Combined:
    def __init__(self, *pumps):
        self.pumps = [pump for pump in pumps if pump]

    def tick(self):
        for pump in self.pumps:
            pump.tick()

    def has_candidates(self):
        return any(pump.has_candidates() for pump in self.pumps)

    def drain(self, deadline):
        for pump in self.pumps:
            pump.drain(deadline)
