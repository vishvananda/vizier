"""Bound accepted-base card editing beside one frozen epoch or retained repair."""

from collections import deque
from contextlib import closing, contextmanager
import json
from pathlib import Path
import subprocess
import sys
import time
import uuid

import card_agent_epoch_repair as repair
import card_agent_store as store
from card_agent_epoch_checkpoint import artifact
from card_agent_pool import process_pool
from card_agent_process import OperationalFailure
from card_agent_resources import ASTRA_SLOTS
from card_agent_paths import ROOT


IMPLEMENTATION_KINDS = {"parsed-consumer", "compiler-cluster", "typed-foundation"}
WAITING_STATES = {"leased", "candidate-unverified", "validating", "verified-candidate"}
ASTRA_PROFILES = {"astra-implement", "astra-optimize"}


def selection(db, epoch_id, base, max_cards, *, require_repair=True,
              profiles=frozenset({"luna-edit"}), job_ids=None):
    """Snapshot admitted jobs only; never plan, transfer claims, or change intake."""
    epochs = db.execute("SELECT * FROM epochs WHERE status='frozen'").fetchall()
    if len(epochs) != 1 or epochs[0]["id"] != epoch_id or epochs[0]["base_commit"] != base:
        raise ValueError("independent editing requires the exact retained frozen base")
    admitted = repair.pending(db, epoch_id)
    if (admitted is None and require_repair) or store.leasing_paused(db):
        return [], 0
    manifest = (repair.read_manifest(artifact(db, json.loads(admitted["payload_json"])["manifest_digest"]))
                if admitted is not None else {"replacements": []})
    frozen = [json.loads(r[0]) for r in db.execute(
        "SELECT j.job_json FROM epoch_candidates e JOIN candidates c ON c.id=e.candidate_id "
        "JOIN jobs j ON j.id=c.job_id WHERE e.epoch_id=? AND e.disposition='selected'", (epoch_id,))]
    protected = frozen + [item["job"] for item in manifest["replacements"]]
    protected_jobs = {job["job_id"] for job in protected}
    protected_claims = {key for job in protected for key, _ in store.job_requirement_rows(job)}
    policy = db.execute("SELECT * FROM planner_policy WHERE singleton=1").fetchone()
    # The retained epoch already occupies the first half of the horizon.
    frozen_cards = {card["oracle_id"] for job in frozen for card in job["cards"]}
    horizon_capacity = min(2, policy["horizon_epochs"]) * policy["epoch_candidate_limit"] - len(frozen_cards)
    capacity = max(0, min(max_cards, policy["epoch_candidate_limit"], horizon_capacity)) if policy["horizon_epochs"] >= 2 else 0
    rows = db.execute("SELECT j.*,w.green_base,w.base_commit AS wave_base FROM jobs j "
                      "JOIN waves w ON w.id=j.wave_id ORDER BY j.priority,j.id").fetchall()
    jobs = {row["id"]: json.loads(row["job_json"]) for row in rows}
    states = {row["id"]: row["status"] for row in rows}
    occupied = {card["oracle_id"] for row in rows
                if row["kind"] in IMPLEMENTATION_KINDS and row["status"] in WAITING_STATES
                and row["id"] not in protected_jobs for card in jobs[row["id"]]["cards"]}
    claims = {r["claim_key"]: r["job_id"] for r in db.execute("SELECT * FROM claims")}
    reservations = {r["claim_key"]: r["owner"] for r in db.execute(
        "SELECT * FROM owner_reservations WHERE expires_epoch IS NULL OR expires_epoch>=?",
        (epochs[0]["epoch_number"],))}
    selected, astra_count = [], 0
    for row in rows:
        job = jobs[row["id"]]
        if (row["kind"] not in IMPLEMENTATION_KINDS or row["status"] != "queued"
                or row["id"] in protected_jobs or job["base_ref"] != base
                or not row["green_base"] or row["wave_base"] != base
                or job.get("execution_profile", "luna-edit") not in profiles
                or job_ids is not None and row["id"] not in job_ids):
            continue
        astra = job.get("execution_profile") in ASTRA_PROFILES
        if astra:
            from card_agent_prefill import fresh_identity
            # Staging never retries a previously dispatched assignment. Reviewed
            # replacements retain their one-shot floor; fresh identities do not
            # need an invented retry allowance.
            if (astra_count >= ASTRA_SLOTS - 1
                    or db.execute("SELECT 1 FROM attempts WHERE job_id=?", (row["id"],)).fetchone()
                    or row["automatic_edit_retries"] < 1 and not fresh_identity(db, job)):
                continue
        if db.execute("SELECT 1 FROM card_worksets WHERE implementation_job_id=?", (row["id"],)).fetchone():
            continue  # The continuous dispatcher owns these, not a finite snapshot.
        dependencies = {r[0] for r in db.execute("SELECT dependency_id FROM dependencies WHERE job_id=?", (row["id"],))}
        # A verified but unpublished foundation is absent from the accepted base.
        if dependencies != set(job["dependencies"]) or any(
                dependency in protected_jobs or states.get(dependency) not in {"promoted", "investigated"}
                for dependency in dependencies):
            continue
        requirements = {key for key, _ in store.job_requirement_rows(job)}
        if not requirements.isdisjoint(protected_claims) or any(
                claims.get(key) != row["id"] or reservations.get(key, row["id"]) != row["id"]
                for key in requirements):
            continue
        identities = {card["oracle_id"] for card in job["cards"]}
        if len(occupied | identities) > capacity:
            continue
        occupied.update(identities)
        protected_claims.update(requirements)
        selected.append(row["id"])
        astra_count += astra
    # Reserve model slots for the repair, including work waiting for its peer.
    reserved = sum(row["kind"] in IMPLEMENTATION_KINDS and (
        row["status"] == "leased" or row["id"] in protected_jobs and row["status"] == "queued") for row in rows)
    return selected, reserved


def astra_scope(db, authority, *, event_id=None):
    """Read one exact open phase; never derive a new intake from bridge polls."""
    owner = db.execute("SELECT * FROM canary_runs WHERE id=? AND status='running'", (authority,)).fetchone()
    if owner is None or not json.loads(owner["config_json"]).get("rolling_publication"):
        return None
    event = db.execute("SELECT * FROM events WHERE entity_type='canary' AND entity_id=? "
                       "AND event_type='implementation-staging-started' ORDER BY id DESC LIMIT 1", (authority,)).fetchone()
    if event is None or event_id is not None and event["id"] != event_id:
        return None
    if db.execute("SELECT 1 FROM events WHERE entity_type='canary' AND entity_id=? "
                  "AND event_type='implementation-staging-finished' AND json_extract(payload_json,'$.started_event')=?",
                  (authority, event["id"])).fetchone():
        return None
    scope = json.loads(event["payload_json"])
    if owner["current_base"] != scope["base_commit"] or not db.execute(
            "SELECT 1 FROM epochs WHERE id=? AND status='frozen' AND base_commit=?",
            (scope["epoch_id"], scope["base_commit"])).fetchone():
        return None
    if not 1 <= len(scope["jobs"]) <= ASTRA_SLOTS - 1:
        raise ValueError("invalid retained Astra staging bound")
    from card_agent_prefill import digest
    for job_id, expected in scope["jobs"].items():
        row = db.execute("SELECT * FROM jobs WHERE id=?", (job_id,)).fetchone()
        job = json.loads(row["job_json"]) if row else {}
        if (digest(job) != expected or job.get("execution_profile") not in ASTRA_PROFILES
                or job.get("job_kind") not in IMPLEMENTATION_KINDS):
            raise ValueError(f"staged Astra job changed: {job_id}")
        if row["status"] == "queued" and db.execute("SELECT 1 FROM attempts WHERE job_id=?", (job_id,)).fetchone():
            raise ValueError(f"staged Astra cannot redispatch a started assignment: {job_id}")
    return {**scope, "started_event": event["id"]}


def astra_claim(db, authority, profile, *, event_id=None):
    if profile not in ASTRA_PROFILES:
        return None
    from card_agent_workset_claim import background_astra_available
    if not background_astra_available(db):
        return None
    scope = astra_scope(db, authority, event_id=event_id)
    if scope is None:
        return None
    ready, _ = selection(db, scope["epoch_id"], scope["base_commit"], scope["max_cards"],
                         require_repair=False, profiles={profile}, job_ids=scope["jobs"])
    if not ready:
        return None
    return {"job_ids": ready, "base_commit": scope["base_commit"],
            "job_digests": {job_id: scope["jobs"][job_id] for job_id in ready},
            "staging_event": scope["started_event"]}


def require_astra_claim(db, authority, profile, event_id, job_ids, base, digests):
    """Fence phase closure and readiness drift inside the lease transaction."""
    permitted = astra_claim(db, authority, profile, event_id=event_id)
    if (permitted is None or base != permitted["base_commit"] or not job_ids
            or not set(job_ids).issubset(permitted["job_ids"])
            or digests != {job_id: permitted["job_digests"][job_id] for job_id in job_ids}):
        raise ValueError("Astra staging phase no longer permits this exact claim")


class EditorPump:
    def __init__(self, jobs, start, command, check, slots, has_candidates, external_pending=lambda: False):
        self.pending = deque(jobs)
        self.start, self.command, self.check = start, command, check
        self.slots, self.has_candidates = slots, has_candidates
        self.running = {}
        self.external_pending = external_pending

    def tick(self):
        self.external_pending()
        for job_id, process in list(self.running.items()):
            self.check(job_id, process)
            if process.poll() is not None:
                del self.running[job_id]
        while self.pending and len(self.running) < self.slots:
            job_id = self.pending.popleft()
            self.running[job_id] = self.start(self.command(job_id))

    def drain(self, deadline):
        # Finish active attempts; the rest of the bounded snapshot stays queued.
        self.pending.clear()
        while self.running or self.external_pending():
            self.tick()
            if self.running or self.external_pending():
                if time.monotonic() >= deadline:
                    raise OperationalFailure("timeout", (), "independent editor drain exceeded overlap deadline")
                time.sleep(min(.1, max(0, deadline - time.monotonic())))


@contextmanager
def implementation(database, epoch_id, base, state_dir, workers, max_cards, *, authority=None, repo=ROOT,
                   require_repair=True, drain_jobs=False, reserve_workers=0, continuous=False):
    if not 1 <= workers <= 12 or not 1 <= max_cards <= 32 or not 0 <= reserve_workers <= workers:
        raise ValueError("invalid independent editor capacity")
    if continuous:
        from card_agent_workset_dispatch import Combined, running
        with running(database, epoch_id, base, state_dir, workers, authority=authority, repo=repo) as refill:
            with implementation(database, epoch_id, base, state_dir, workers, max_cards, authority=authority,
                                repo=repo, require_repair=require_repair, drain_jobs=drain_jobs,
                                reserve_workers=reserve_workers) as finite:
                yield Combined(refill, finite)
        return
    phase = None
    with closing(store.connect(database)) as db, db:
        db.execute("BEGIN IMMEDIATE")
        store.require_lease_authority(db, authority)
        owner = db.execute("SELECT config_json,current_base FROM canary_runs WHERE id=? AND status='running'",
                           (authority,)).fetchone()
        mixed = require_repair and owner is not None and bool(json.loads(owner[0]).get("rolling_publication"))
        if mixed and owner["current_base"] != base:
            raise ValueError("Astra staging requires the canary's current accepted base")
        jobs, reserved = selection(db, epoch_id, base, max_cards, require_repair=require_repair,
                                   profiles={"luna-edit", *ASTRA_PROFILES} if mixed else {"luna-edit"})
        available = max(0, workers - reserved - reserve_workers)
        external = [job_id for job_id in jobs if json.loads(db.execute(
            "SELECT job_json FROM jobs WHERE id=?", (job_id,)).fetchone()[0]).get("execution_profile") in ASTRA_PROFILES][:available]
        jobs = [job_id for job_id in jobs if json.loads(db.execute(
            "SELECT job_json FROM jobs WHERE id=?", (job_id,)).fetchone()[0]).get("execution_profile", "luna-edit") == "luna-edit"]
        slots = available - len(external)
        if not slots:
            jobs = []
        if external:
            if astra_scope(db, authority) is not None:
                raise ValueError("Astra staging phase is already open")
            from card_agent_prefill import digest
            phase = store.record_event(db, "canary", authority, "implementation-staging-started", {
                "epoch_id": epoch_id, "base_commit": base, "max_cards": max_cards,
                "jobs": {job_id: digest(json.loads(db.execute("SELECT job_json FROM jobs WHERE id=?",
                                                            (job_id,)).fetchone()[0])) for job_id in external}})
    if not jobs and phase is None:
        yield None
        return
    prefix = "staging-" + uuid.uuid4().hex[:16]
    # A draining worker can replenish its finite lane while the parent blocks
    # inside the epoch build/review. No thread, new intake, or unscoped claim.
    groups = [jobs[index::slots] for index in range(min(slots, len(jobs)))] if drain_jobs else [[job] for job in jobs]
    lanes = {group[0]: group for group in groups}
    owners = {job_id: f"{prefix}-{index:02d}" for index, group in enumerate(groups) for job_id in group}

    def command(job_id):
        scope = tuple(value for selected in lanes[job_id] for value in ("--job-id", selected))
        mode = ("--drain", "--max-jobs", str(len(lanes[job_id]))) if drain_jobs else ("--once",)
        return (sys.executable, str(ROOT / "scripts/card-agent-worker.py"), str(database),
                "--state-dir", str(state_dir), "--worker", owners[job_id], *mode,
                *scope, "--base-commit", base)

    def check(job_id, process):
        status = process.poll()
        if status == 75:
            raise OperationalFailure("child", process.args, "independent editor reported an operational failure")
        if status not in (None, 0):
            raise subprocess.CalledProcessError(status, process.args)

    def has_candidates():
        with closing(store.connect(database)) as db:
            return any(db.execute("SELECT 1 FROM jobs WHERE id=? AND status='candidate-unverified'", (job_id,)).fetchone()
                       for job_id in [*jobs, *external])

    def external_pending():
        if phase is None:
            return False
        with closing(store.connect(database)) as db:
            if store.leasing_paused(db):
                raise ValueError("Astra staging paused; retain unfinished attempts")
            scope = astra_scope(db, authority, event_id=phase)
            if scope is None:
                raise ValueError("Astra staging phase ended before its editors joined")
            rows = [db.execute("SELECT status,failure_reason FROM jobs WHERE id=?", (job_id,)).fetchone()
                    for job_id in external]
            if any(row["status"] == "failed" for row in rows):
                raise ValueError("staged Astra failed operationally; retain its attempt for owner review")
            from card_agent_prefill import ACTIVE, TERMINAL
            if any(row["status"] not in ACTIVE | TERMINAL for row in rows):
                raise ValueError("staged Astra left its bounded execution lifecycle")
            # Candidate checks remain with the caller's one validator pool.
            return any(row["status"] in {"queued", "leased"} for row in rows)

    cleanup_complete = False
    failure = None
    try:
        with process_pool(repo) as start:
            try:
                yield EditorPump(lanes, start, command, check, slots, has_candidates, external_pending)
                if external_pending():
                    raise ValueError("staged Astra editors were not joined before leaving their phase")
            except BaseException as error:
                # Let the pool finish cleanup before propagating the body error.
                # A cleanup error instead leaves the exact leases fenced.
                failure = error
        cleanup_complete = True
    finally:
        if phase is not None:
            with closing(store.connect(database)) as db, db:
                store.record_event(db, "canary", authority, "implementation-staging-finished",
                                   {"started_event": phase, "epoch_id": epoch_id})
        # Pool exit stops every child before the normal lease-release transition.
        # Never release the separately owned repair or a replacement attempt.
        if cleanup_complete:
            with closing(store.connect(database)) as db:
                stopped = [(job_id, worker) for job_id, worker in owners.items() if db.execute(
                    "SELECT 1 FROM jobs WHERE id=? AND status='leased' AND worker=?", (job_id, worker)).fetchone()]
            for job_id, worker in stopped:
                subprocess.run((sys.executable, str(ROOT / "scripts/card-agent-coordinator.py"), "release",
                                str(database), job_id, "--worker", worker), cwd=repo, check=True)
    if failure is not None:
        raise failure


@contextmanager
def overlap(database, epoch_id, base, state_dir, workers, max_cards, *, timeout=7200, authority=None, repo=ROOT,
            continuous=False):
    """Edit a bounded next cohort while the caller builds/reviews the frozen one.

    The caller may accept/publish the completed frozen cohort inside this scope.
    Keep staged jobs and their source waves pinned; exit before rebasing intake,
    classifying candidates, freezing another epoch or releasing authority.
    The caller retains sole ownership of validation/cache slots and validates
    staged candidates after the epoch gate releases them. Leave one editor slot
    free for a repair admitted during the build, beyond existing leases/repairs.
    """
    if not 0 < timeout <= 7200:
        raise ValueError("overlap drain timeout must be positive and at most 7200 seconds")
    deadline = time.monotonic() + timeout
    with implementation(database, epoch_id, base, state_dir, workers, max_cards,
                        authority=authority, repo=repo, require_repair=False,
                        drain_jobs=True, reserve_workers=1, continuous=continuous) as pump:
        if pump is not None:
            pump.tick()
        yield pump
        if pump is not None:
            pump.drain(deadline)
