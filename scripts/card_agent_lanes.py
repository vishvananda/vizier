"""Durable lane membership and publication ownership in the shared queue.

These are state boundaries, not another scheduler or executor. The trusted
coordinator still validates job contracts and receipts and grants global model
and build resources. Call the lane guards in the same transaction as a lease
or delivery. No API rewrites job envelopes, attempts, or existing receipts.
"""

from contextlib import contextmanager
import json
import re
import uuid

import card_agent_store as store


DEFAULT_LANES = 2
MAX_LANES = 3
MAX_INFLIGHT_CARDS = 24
PHASES = frozenset({"planning", "admitting", "editing", "validating", "repairing",
                    "ready", "publishing", "published", "parked"})
TERMINAL_JOBS = frozenset({"promoted", "investigated", "failed", "refused", "split",
                           "superseded", "needs_foundation", "needs_review", "retired"})


def migrate(db):
    """Add empty, idempotent tables without committing the caller's transaction.

    Legacy membership is an explicit paused cutover via adopt_legacy; merely
    opening a queue must never migrate active executions into a lane.
    """
    statements = (
        """CREATE TABLE IF NOT EXISTS pipeline_lane_policy(
          authority TEXT PRIMARY KEY REFERENCES canary_runs(id),
          lane_limit INTEGER NOT NULL CHECK(lane_limit BETWEEN 1 AND 3))""",
        """CREATE TABLE IF NOT EXISTS pipeline_lanes(
          id TEXT PRIMARY KEY,
          authority TEXT NOT NULL REFERENCES canary_runs(id),
          base_commit TEXT NOT NULL,
          source_digests_json TEXT NOT NULL,
          generation INTEGER NOT NULL CHECK(generation >= 1),
          phase TEXT NOT NULL,
          pause_reason TEXT NOT NULL DEFAULT '',
          active_epoch_id TEXT REFERENCES epochs(id),
          ready_build_id TEXT REFERENCES epoch_builds(id),
          ready_proof_json TEXT,
          created_at TEXT NOT NULL,
          updated_at TEXT NOT NULL)""",
        """CREATE TABLE IF NOT EXISTS lane_jobs(
          job_id TEXT PRIMARY KEY REFERENCES jobs(id),
          lane_id TEXT NOT NULL REFERENCES pipeline_lanes(id),
          generation INTEGER NOT NULL CHECK(generation >= 1),
          role TEXT NOT NULL CHECK(role IN ('work','source','review','history')),
          created_at TEXT NOT NULL)""",
        """CREATE TABLE IF NOT EXISTS lane_epochs(
          epoch_id TEXT PRIMARY KEY REFERENCES epochs(id),
          lane_id TEXT NOT NULL REFERENCES pipeline_lanes(id),
          generation INTEGER NOT NULL CHECK(generation >= 1),
          created_at TEXT NOT NULL)""",
        """CREATE TABLE IF NOT EXISTS lane_publications(
          token TEXT PRIMARY KEY,
          lane_id TEXT NOT NULL REFERENCES pipeline_lanes(id),
          generation INTEGER NOT NULL,
          build_id TEXT NOT NULL REFERENCES epoch_builds(id),
          owner TEXT NOT NULL,
          expected_main TEXT NOT NULL,
          status TEXT NOT NULL,
          lease_expires_at TEXT NOT NULL,
          receipt_digest TEXT REFERENCES artifacts(digest),
          reason TEXT NOT NULL DEFAULT '',
          created_at TEXT NOT NULL,
          updated_at TEXT NOT NULL)""",
        "CREATE INDEX IF NOT EXISTS lane_jobs_scope ON lane_jobs(lane_id,generation,role)",
        "CREATE INDEX IF NOT EXISTS lane_epochs_scope ON lane_epochs(lane_id,generation)",
        "CREATE UNIQUE INDEX IF NOT EXISTS lane_one_publisher "
        "ON lane_publications((1)) WHERE status='leased'",
    )
    for statement in statements:
        db.execute(statement)
    store.ensure_column(db, "pipeline_lanes", "ready_proof_json", "TEXT")


@contextmanager
def _transaction(db):
    nested = db.in_transaction
    savepoint = "lane_" + uuid.uuid4().hex
    db.execute(f"SAVEPOINT {savepoint}" if nested else "BEGIN IMMEDIATE")
    try:
        yield
        db.execute(f"RELEASE {savepoint}") if nested else db.commit()
    except Exception:
        if nested:
            db.execute(f"ROLLBACK TO {savepoint}")
            db.execute(f"RELEASE {savepoint}")
        else:
            db.rollback()
        raise


def _parent(db, authority, *, include_paused=False):
    owner = db.execute("SELECT lease_authority,leasing_paused FROM queue_control WHERE singleton=1").fetchone()
    parent = db.execute("SELECT * FROM canary_runs WHERE id=? AND status='running'", (authority,)).fetchone()
    if not authority or not owner or owner["lease_authority"] != authority or not parent:
        raise ValueError("lane requires the running parent canary lease authority")
    if owner["leasing_paused"] and not include_paused:
        raise ValueError("global emergency pause is active")
    return parent


def lane(db, lane_id):
    row = db.execute("SELECT * FROM pipeline_lanes WHERE id=?", (lane_id,)).fetchone()
    if not row:
        raise ValueError("unknown lane")
    result = dict(row)
    result["source_digests"] = json.loads(result["source_digests_json"])
    return result


def list_lanes(db, authority=None):
    rows = db.execute("SELECT id FROM pipeline_lanes WHERE (? IS NULL OR authority=?) ORDER BY id",
                      (authority, authority)).fetchall()
    return [lane(db, row[0]) for row in rows]


def job_membership(db, job_id):
    row = db.execute("SELECT * FROM lane_jobs WHERE job_id=?", (job_id,)).fetchone()
    return dict(row) if row else None


def epoch_membership(db, epoch_id):
    row = db.execute("SELECT * FROM lane_epochs WHERE epoch_id=?", (epoch_id,)).fetchone()
    return dict(row) if row else None


def require_lane(db, lane_id, generation, authority, *, epoch_id=None,
                 base_commit=None, include_paused=False):
    _parent(db, authority, include_paused=include_paused)
    saved = lane(db, lane_id)
    if type(generation) is not int or saved["authority"] != authority or saved["generation"] != generation:
        raise ValueError("wrong lane authority or stale lane generation")
    from card_agent_lane_drain import require_generation
    require_generation(db,lane_id,generation,authority)
    if not include_paused:
        from card_agent_lane_retirement import require_not_retired
        require_not_retired(db, lane_id, generation)
    if not include_paused and (saved["pause_reason"] or saved["phase"] == "parked"):
        raise ValueError("lane is paused or parked")
    if base_commit is not None and saved["base_commit"] != base_commit:
        raise ValueError("lane baseline differs from the pinned base")
    if epoch_id is not None:
        member = epoch_membership(db, epoch_id)
        if (not member or member["lane_id"] != lane_id or member["generation"] != generation
                or saved["active_epoch_id"] != epoch_id):
            raise ValueError("epoch does not belong to the active lane generation")
    return saved


def require_job_membership(db, job_id, lane_id, generation, authority, *, include_paused=False):
    """Inspect retained source/history receipts without granting worker access."""
    saved = require_lane(db, lane_id, generation, authority, include_paused=include_paused)
    member = job_membership(db, job_id)
    if not member or member["lane_id"] != lane_id or member["generation"] != generation:
        raise ValueError("job does not belong to this lane generation")
    return saved


def require_job_lane(db, job_id, lane_id, generation, authority, *, include_paused=False):
    saved = require_job_membership(db, job_id, lane_id, generation, authority, include_paused=include_paused)
    if job_membership(db, job_id)["role"] not in {"work", "review"}:
        raise ValueError("job does not belong to this executable lane generation")
    return saved


def _accepted_base(db, parent, base):
    if not isinstance(base, str) or not re.fullmatch(r"[0-9a-f]{40}", base):
        raise ValueError("lane baseline requires an exact commit SHA")
    require_published_descendant(db, parent["initial_base"], base)
    green_wave = db.execute("SELECT 1 FROM waves WHERE base_commit=? AND green_base=1", (base,)).fetchone()
    green_delivery = db.execute("SELECT 1 FROM epochs e JOIN epoch_builds b ON b.epoch_id=e.id "
        "AND b.delivery_commit=e.delivery_commit WHERE e.status='completed' AND b.status='accepted' "
        "AND e.delivery_commit=?", (base,)).fetchone()
    from card_agent_catalog_publication import published_edges
    green_catalog = any(edge[2] == base for edge in published_edges(db))
    if not green_wave and not green_delivery and not green_catalog:
        raise ValueError("lane baseline has no accepted green proof")


def _sources(db, sources):
    if not isinstance(sources, dict) or not sources:
        raise ValueError("lane admission requires scoped source digests")
    for set_code, checksum in sources.items():
        if not isinstance(set_code, str) or not isinstance(checksum, str) or not db.execute(
                "SELECT 1 FROM set_inventory i JOIN sources s ON s.id=i.source_id "
                "WHERE i.set_code=? AND s.digest=?", (set_code, checksum)).fetchone():
            raise ValueError("lane source is not the registered scoped inventory")
    return store.canonical_json(sources)


def create_lane(db, lane_id, authority, base_commit, source_digests=None, *, lane_limit=DEFAULT_LANES):
    if not isinstance(lane_id, str) or not re.fullmatch(r"[A-Za-z0-9._:-]{1,100}", lane_id):
        raise ValueError("invalid lane identifier")
    if type(lane_limit) is not int or not 1 <= lane_limit <= MAX_LANES:
        raise ValueError("lane limit must be between one and three")
    with _transaction(db):
        parent = _parent(db, authority, include_paused=True)
        old = db.execute("SELECT id FROM pipeline_lanes WHERE id=?", (lane_id,)).fetchone()
        if old:
            saved = lane(db, lane_id)
            if saved["authority"] != authority or saved["base_commit"] != base_commit:
                raise ValueError("existing lane authority or pinned base differs")
            if source_digests is not None and saved["source_digests"] != source_digests:
                raise ValueError("existing lane source pins differ")
            return saved
        _accepted_base(db, parent, base_commit)
        pins = _sources(db, source_digests) if source_digests else "{}"
        db.execute("INSERT OR IGNORE INTO pipeline_lane_policy(authority,lane_limit) VALUES(?,?)",
                   (authority, lane_limit))
        policy = db.execute("SELECT lane_limit FROM pipeline_lane_policy WHERE authority=?", (authority,)).fetchone()[0]
        if policy != lane_limit:
            raise ValueError("lane cannot change the parent's configured lane budget")
        count = db.execute("SELECT COUNT(*) FROM pipeline_lanes WHERE authority=?", (authority,)).fetchone()[0]
        if count >= policy:
            raise ValueError("parent lane limit is exhausted")
        stamp = store.now()
        db.execute("INSERT INTO pipeline_lanes(id,authority,base_commit,source_digests_json,generation,phase,"
                   "created_at,updated_at) VALUES(?,?,?,?,1,'planning',?,?)",
                   (lane_id, authority, base_commit, pins, stamp, stamp))
        store.record_event(db, "lane", lane_id, "lane-created", {"authority": authority,
            "base_commit": base_commit, "source_digests": source_digests or {}, "generation": 1})
        return lane(db, lane_id)


def pin_sources(db, lane_id, generation, source_digests, authority):
    with _transaction(db):
        saved = require_lane(db, lane_id, generation, authority)
        pins = _sources(db, source_digests)
        if saved["source_digests"] == source_digests:
            return saved
        if saved["source_digests"] or db.execute(
                "SELECT 1 FROM lane_jobs WHERE lane_id=? AND generation=? AND role='work'",
                (lane_id, generation)).fetchone():
            raise ValueError("source pins are immutable within an admitted generation")
        db.execute("UPDATE pipeline_lanes SET source_digests_json=?,updated_at=? WHERE id=?",
                   (pins, store.now(), lane_id))
        store.record_event(db, "lane", lane_id, "lane-sources-pinned", {"generation": generation,
            "source_digests": source_digests})
        return lane(db, lane_id)


def _job_scope(db, saved, row):
    job = json.loads(row["job_json"])
    if job.get("base_ref") != saved["base_commit"]:
        raise ValueError("job baseline differs from the lane pin")
    wave = db.execute("SELECT * FROM waves WHERE id=?", (row["wave_id"],)).fetchone()
    if not wave or not wave["green_base"] or wave["base_commit"] != saved["base_commit"]:
        raise ValueError("lane job needs a green wave on its exact baseline")
    sets = {r[0] for r in db.execute("SELECT set_code FROM job_sets WHERE job_id=?", (row["id"],))}
    if job.get("set_code"):
        sets.add(job["set_code"])
    if not sets or not sets <= saved["source_digests"].keys():
        raise ValueError("job source is outside the lane's scoped source pins")
    # Inventory may advance while another lane retains this admitted snapshot.
    # Its original set/digest association was checked when the pin was recorded.
    if any(not db.execute("SELECT 1 FROM sources WHERE digest=?", (saved["source_digests"][code],)).fetchone()
           for code in sets):
        raise ValueError("lane's pinned source snapshot is no longer registered")
    return job


def _card_horizon(db, job_ids):
    active = {row["job_id"] for row in db.execute("SELECT m.job_id,j.status FROM lane_jobs m "
        "JOIN jobs j ON j.id=m.job_id WHERE m.role='work'") if row["status"] not in TERMINAL_JOBS}
    active.update(job_ids)
    active.update(row[0] for row in db.execute("SELECT id FROM jobs WHERE status IN "
        "('leased','validating','candidate-unverified','verified-candidate','verification-failed')"))
    cards = set()
    for job_id in active:
        job = json.loads(db.execute("SELECT job_json FROM jobs WHERE id=?", (job_id,)).fetchone()[0])
        cards.update(card["oracle_id"] for card in job.get("cards", []))
    if len(cards) > MAX_INFLIGHT_CARDS:
        raise ValueError("shared 24-card in-flight horizon is exhausted")


def bind_jobs(db, lane_id, generation, job_ids, authority, *, role="work"):
    """Associate jobs after their existing trusted authorizer has validated them.

    Work still requires a green pinned source/base and the shared card horizon.
    Retained source jobs and read-only review contracts keep their own historic
    or integration-tree base. This helper does not grant execution or claims.
    """
    if role not in {"work", "source", "review"} or not job_ids or len(set(job_ids)) != len(job_ids):
        raise ValueError("binding requires unique jobs and a known lane role")
    with _transaction(db):
        saved = require_lane(db, lane_id, generation, authority)
        for job_id in job_ids:
            row = db.execute("SELECT * FROM jobs WHERE id=?", (job_id,)).fetchone()
            if not row:
                raise ValueError("lane binding requires an existing job")
            member = job_membership(db, job_id)
            if member:
                if (member["lane_id"], member["generation"], member["role"]) != (lane_id, generation, role):
                    raise ValueError("job already belongs to another lane, generation or role")
                continue
            if row["status"] in store.LIVE_JOB_STATES or any(r[0] in store.LIVE_ATTEMPT_STATES for r in db.execute(
                    "SELECT stage FROM attempts WHERE job_id=?", (job_id,))) or db.execute(
                    "SELECT 1 FROM validations v JOIN candidates c ON c.id=v.candidate_id "
                    "WHERE c.job_id=? AND v.status='leased' UNION ALL "
                    "SELECT 1 FROM refresh_requests WHERE job_id=? AND status='leased' LIMIT 1",
                    (job_id, job_id)).fetchone():
                raise ValueError("cannot adopt a live execution into a lane")
            if role == "work":
                _job_scope(db, saved, row)
            elif role == "source" and row["status"] not in TERMINAL_JOBS:
                raise ValueError("retained lane source must be terminal")
            elif role == "review" and row["kind"] not in {"supervisor", "semantic-review"}:
                raise ValueError("lane review membership requires a read-only review job")
        if role == "work":
            _card_horizon(db, job_ids)
        for job_id in job_ids:
            if job_membership(db, job_id):
                continue
            db.execute("INSERT INTO lane_jobs(job_id,lane_id,generation,role,created_at) VALUES(?,?,?,?,?)",
                       (job_id, lane_id, generation, role, store.now()))
            store.record_event(db, "lane", lane_id, "lane-job-bound", {
                "generation": generation, "job_id": job_id, "role": role})
        return [job_membership(db, job_id) for job_id in job_ids]


def require_completed_dependency(db, dependency, base_commit):
    """Accept investigation evidence or an implementation published in this base."""
    dep = db.execute("SELECT status,kind FROM jobs WHERE id=?", (dependency,)).fetchone()
    if not dep or dep[0] not in {"promoted", "investigated"}:
        raise ValueError("unpublished cross-lane dependency")
    if dep[0] == "investigated":
        if dep["kind"] != "investigation":
            raise ValueError("only an investigation can satisfy an investigated dependency")
        return
    delivered = db.execute("SELECT e.delivery_commit FROM epochs e JOIN epoch_candidates ec ON ec.epoch_id=e.id "
        "JOIN candidates c ON c.id=ec.candidate_id JOIN epoch_builds b ON b.epoch_id=e.id "
        "AND b.delivery_commit=e.delivery_commit WHERE c.job_id=? AND e.status='completed' "
        "AND b.status='accepted' AND ec.disposition='selected' "
        "AND (NOT EXISTS (SELECT 1 FROM lane_jobs WHERE job_id=c.job_id) OR EXISTS ("
        "SELECT 1 FROM lane_publications p JOIN artifacts a ON a.digest=p.receipt_digest "
        "JOIN lane_epochs m ON m.epoch_id=b.epoch_id WHERE p.build_id=b.id AND p.status='published' "
        "AND p.lane_id=m.lane_id AND p.generation=m.generation))", (dependency,)).fetchall()
    for row in delivered:
        try:
            require_published_descendant(db, row[0], base_commit)
            return
        except ValueError:
            pass
    raise ValueError("published dependency is absent from the pinned lane base")


def require_dependencies(db, lane_id, generation, job):
    """Unpublished prerequisites must be in this cohort; published ones in its base."""
    dependencies = {r[0] for r in db.execute("SELECT dependency_id FROM dependencies WHERE job_id=?", (job["job_id"],))}
    if dependencies != set(job.get("dependencies", [])):
        raise ValueError("lane job dependency receipts differ from its immutable envelope")
    for dependency in dependencies:
        member = job_membership(db, dependency)
        same_lane = member and (member["lane_id"], member["generation"]) == (lane_id, generation)
        if same_lane and member["role"] == "work":
            continue
        require_completed_dependency(db, dependency, job["base_ref"])


def require_published_descendant(db, original, base):
    """Retain legacy accepted history; lane edges require actual publication."""
    edges = db.execute("SELECT e.base_commit,b.publication_base,e.delivery_commit FROM epochs e "
        "JOIN epoch_builds b ON b.epoch_id=e.id AND b.delivery_commit=e.delivery_commit "
        "LEFT JOIN lane_epochs m ON m.epoch_id=e.id WHERE e.status='completed' AND b.status='accepted' "
        "AND (m.epoch_id IS NULL OR EXISTS (SELECT 1 FROM lane_publications p "
        "JOIN artifacts a ON a.digest=p.receipt_digest WHERE p.build_id=b.id AND p.status='published' "
        "AND p.lane_id=m.lane_id AND p.generation=m.generation))").fetchall()
    from card_agent_catalog_publication import published_edges
    edges = [*edges, *published_edges(db)]
    reachable = {original}
    for _ in edges:
        reachable.update(row[2] for row in edges if row[0] in reachable or row[1] in reachable)
    if base not in reachable:
        raise ValueError("source needs an accepted base chain with published lane receipts")


def assign_jobs(db, lane_id, generation, job_ids, authority):
    """Atomically admit a cohort under global claims; no live owner is displaced."""
    with _transaction(db):
        saved = require_lane(db, lane_id, generation, authority)
        bindings = bind_jobs(db, lane_id, generation, job_ids, authority)
        for job_id in job_ids:
            row = db.execute("SELECT * FROM jobs WHERE id=?", (job_id,)).fetchone()
            job = _job_scope(db, saved, row)
            require_dependencies(db, lane_id, generation, job)
            for key, kind in store.job_requirement_rows(job):
                claimed = db.execute("SELECT job_id FROM claims WHERE claim_key=?", (key,)).fetchone()
                reserved = db.execute("SELECT owner FROM owner_reservations WHERE claim_key=? "
                    "AND (expires_epoch IS NULL OR expires_epoch>=(SELECT COALESCE(MAX(epoch_number),0) FROM epochs))",
                    (key,)).fetchone()
                if (claimed and claimed[0] != job_id) or (reserved and reserved[0] != job_id):
                    raise ValueError("lane assignment conflicts with global ownership: " + key)
                db.execute("INSERT OR IGNORE INTO claims(claim_key,job_id,claim_kind) VALUES(?,?,?)", (key, job_id, kind))
        return bindings


def attach_epoch(db, lane_id, generation, epoch_id, authority):
    with _transaction(db):
        saved = require_lane(db, lane_id, generation, authority)
        epoch = db.execute("SELECT * FROM epochs WHERE id=?", (epoch_id,)).fetchone()
        if not epoch or epoch["base_commit"] != saved["base_commit"]:
            raise ValueError("epoch baseline differs from the lane pin")
        pins = json.loads(epoch["source_digests_json"])
        if not saved["source_digests"] or any(pins.get(k) != v for k, v in saved["source_digests"].items()):
            raise ValueError("epoch source digests differ from the lane pins")
        member = epoch_membership(db, epoch_id)
        if member and (member["lane_id"], member["generation"]) != (lane_id, generation):
            raise ValueError("epoch already belongs to another lane or generation")
        if saved["active_epoch_id"] not in {None, epoch_id}:
            raise ValueError("lane already has its bounded active cohort")
        for row in db.execute("SELECT c.job_id FROM epoch_candidates ec JOIN candidates c ON c.id=ec.candidate_id "
                              "WHERE ec.epoch_id=? AND ec.disposition='selected'", (epoch_id,)):
            require_job_lane(db, row[0], lane_id, generation, authority)
        if not member:
            db.execute("INSERT INTO lane_epochs(epoch_id,lane_id,generation,created_at) VALUES(?,?,?,?)",
                       (epoch_id, lane_id, generation, store.now()))
            db.execute("UPDATE pipeline_lanes SET active_epoch_id=?,updated_at=? WHERE id=?",
                       (epoch_id, store.now(), lane_id))
            store.record_event(db, "lane", lane_id, "lane-epoch-attached", {"generation": generation, "epoch_id": epoch_id})
        return lane(db, lane_id)


def set_phase(db, lane_id, generation, phase, authority):
    if phase not in PHASES or phase in {"ready", "publishing", "published"}:
        raise ValueError("unknown or publication-controlled lane phase")
    with _transaction(db):
        saved = require_lane(db, lane_id, generation, authority)
        if saved["phase"] in {"ready", "publishing", "published"}:
            raise ValueError("publication phase requires its explicit transition")
        if saved["phase"] != phase:
            db.execute("UPDATE pipeline_lanes SET phase=?,updated_at=? WHERE id=?", (phase, store.now(), lane_id))
            store.record_event(db, "lane", lane_id, "lane-phase-changed", {"generation": generation,
                "previous_phase": saved["phase"], "phase": phase})
        return lane(db, lane_id)


def pause_lane(db, lane_id, generation, reason, authority):
    """Stop new work while draining owned leases and preserving their receipts."""
    if not isinstance(reason, str) or not 1 <= len(reason.strip()) <= 2000:
        raise ValueError("lane pause requires a bounded reason")
    with _transaction(db):
        saved = require_lane(db, lane_id, generation, authority, include_paused=True)
        if saved["pause_reason"] != reason.strip():
            db.execute("UPDATE pipeline_lanes SET pause_reason=?,updated_at=? WHERE id=?",
                       (reason.strip(), store.now(), lane_id))
            store.record_event(db, "lane", lane_id, "lane-paused", {"generation": generation, "reason": reason.strip()})
        return lane(db, lane_id)


def resume_lane(db, lane_id, generation, authority):
    with _transaction(db):
        saved = require_lane(db, lane_id, generation, authority, include_paused=True)
        from card_agent_lane_retirement import require_not_retired
        require_not_retired(db, lane_id, generation)
        if not saved["pause_reason"] and saved["phase"] != "parked":
            return saved
        db.execute("UPDATE pipeline_lanes SET pause_reason='',phase=?,updated_at=? WHERE id=?",
                   ("planning" if saved["phase"] == "parked" else saved["phase"], store.now(), lane_id))
        store.record_event(db, "lane", lane_id, "lane-resumed", {"generation": generation})
        return lane(db, lane_id)


def live_lane_leases(db, lane_id):
    """Count only this lane's jobs, attempts, validators, refreshes and builds."""
    live = len([row for row in db.execute("SELECT j.status FROM jobs j JOIN lane_jobs m ON m.job_id=j.id "
        "WHERE m.lane_id=?", (lane_id,)) if row[0] in store.LIVE_JOB_STATES])
    live += len([row for row in db.execute("SELECT a.stage FROM attempts a JOIN lane_jobs m ON m.job_id=a.job_id "
        "WHERE m.lane_id=?", (lane_id,)) if row[0] in store.LIVE_ATTEMPT_STATES])
    for table in ("validations", "refresh_requests"):
        live += db.execute(f"SELECT COUNT(*) FROM {table} r JOIN candidates c ON c.id=r.candidate_id "
            "JOIN lane_jobs m ON m.job_id=c.job_id WHERE m.lane_id=? AND r.status='leased'", (lane_id,)).fetchone()[0]
    live += db.execute("SELECT COUNT(*) FROM epoch_builds b JOIN lane_epochs m ON m.epoch_id=b.epoch_id "
                       "WHERE m.lane_id=? AND b.status='building'", (lane_id,)).fetchone()[0]
    return live


def fence_lane(db, lane_id, generation, reason, authority):
    """Fence an explicitly stopped, drained lane; no attempt is cancelled/reset."""
    with _transaction(db):
        saved = require_lane(db, lane_id, generation, authority, include_paused=True)
        if not saved["pause_reason"] or not reason or live_lane_leases(db, lane_id):
            raise ValueError("generation fencing requires a paused, drained lane and reason")
        if db.execute("SELECT 1 FROM lane_publications WHERE lane_id=? AND status='leased'", (lane_id,)).fetchone():
            raise ValueError("cannot fence an owned publication")
        db.execute("UPDATE pipeline_lanes SET generation=generation+1,active_epoch_id=NULL,ready_build_id=NULL,ready_proof_json=NULL,"
                   "phase='parked',updated_at=? WHERE id=?", (store.now(), lane_id))
        store.record_event(db, "lane", lane_id, "lane-generation-fenced", {"previous_generation": generation,
            "generation": generation + 1, "reason": reason})
        return lane(db, lane_id)


def adopt_legacy(db, lane_id, generation, job_ids, epoch_ids, authority):
    """Attach an explicit, quiescent history selection without rewriting it."""
    with _transaction(db):
        require_lane(db, lane_id, generation, authority, include_paused=True)
        if (not store.leasing_paused(db) or store.live_lease_count(db)
                or db.execute("SELECT 1 FROM lane_publications WHERE status='leased'").fetchone()
                or db.execute("SELECT 1 FROM epoch_builds WHERE status='building'").fetchone()):
            raise ValueError("legacy lane cutover requires a globally paused, quiescent queue")
        changed = False
        for job_id in job_ids:
            member = job_membership(db, job_id)
            if member and (member["lane_id"], member["generation"]) != (lane_id, generation):
                raise ValueError("legacy job already belongs to another lane")
            db.execute("INSERT OR IGNORE INTO lane_jobs(job_id,lane_id,generation,role,created_at) VALUES(?,?,?,'history',?)",
                       (job_id, lane_id, generation, store.now()))
            changed |= member is None
        for epoch_id in epoch_ids:
            member = epoch_membership(db, epoch_id)
            if member and (member["lane_id"], member["generation"]) != (lane_id, generation):
                raise ValueError("legacy epoch already belongs to another lane")
            for row in db.execute("SELECT c.job_id FROM epoch_candidates ec JOIN candidates c ON c.id=ec.candidate_id "
                                  "WHERE ec.epoch_id=?", (epoch_id,)):
                candidate_job = job_membership(db, row[0])
                if not candidate_job or (candidate_job["lane_id"], candidate_job["generation"]) != (lane_id, generation):
                    raise ValueError("legacy epoch requires its jobs in the same lane")
            db.execute("INSERT OR IGNORE INTO lane_epochs(epoch_id,lane_id,generation,created_at) VALUES(?,?,?,?)",
                       (epoch_id, lane_id, generation, store.now()))
            from card_agent_lane_publication import adopt_published_history
            adopt_published_history(db, lane_id, generation, epoch_id)
            changed |= member is None
        if changed:
            store.record_event(db, "lane", lane_id, "lane-legacy-history-adopted", {
                "generation": generation, "job_ids": job_ids, "epoch_ids": epoch_ids})
