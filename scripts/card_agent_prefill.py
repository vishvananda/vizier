"""Exact, already-admitted initial mixed cohort under the ordinary canary."""

from contextlib import closing
import hashlib
import json

import card_agent_store as store
from card_agent_store import canonical_digest as digest
from card_agent_resources import ASTRA_SLOTS, MIXED_LUNA_SLOTS, MODEL_SLOTS


KINDS = {"parsed-consumer", "compiler-cluster", "typed-foundation"}
ACTIVE = {"queued", "leased", "candidate-unverified", "validating"}
TERMINAL = {"verified-candidate", "verification-failed", "needs_foundation", "needs_review", "refused", "failed", "promoted"}


def jobs(db, scope):
    result = []
    for job_id, expected in scope["jobs"].items():
        row = db.execute("SELECT * FROM jobs WHERE id=?", (job_id,)).fetchone()
        if row is None or store.canonical_digest(json.loads(row["job_json"])) != expected:
            raise ValueError(f"initial prefill job changed: {job_id}")
        job = json.loads(row["job_json"])
        if (job.get("execution_profile") == "astra-implement" and row["automatic_edit_retries"] < 1
                and not fresh_identity(db, job)):
            raise ValueError(f"initial Astra prefill requires an admitted one-dispatch retry floor: {job_id}")
        if (row["status"] == "queued" and json.loads(row["job_json"]).get("execution_profile") == "astra-implement"
                and db.execute("SELECT 1 FROM attempts WHERE job_id=?", (job_id,)).fetchone()):
            raise ValueError(f"initial Astra prefill cannot redispatch a started job: {job_id}")
        result.append(row)
    return result


def fresh_identity(db, job):
    """An initial implementation is not a replacement with an unspent counter."""
    identities = [card["oracle_id"] for card in job["cards"]]
    return db.execute(
        "SELECT 1 FROM jobs j, json_each(j.job_json,'$.cards') card WHERE j.id!=? "
        "AND j.kind IN ('parsed-consumer','compiler-cluster','typed-foundation') "
        "AND json_extract(card.value,'$.oracle_id') IN (" + ",".join("?" for _ in identities) + ") LIMIT 1",
        (job["job_id"], *identities),
    ).fetchone() is None


def prepare(database, plan, base, max_cards, *, workers=MIXED_LUNA_SLOTS):
    """Retain an activated planner selection, never filter or activate a plan."""
    with closing(store.connect(database)) as db:
        run = db.execute("SELECT * FROM planner_runs WHERE id=?", (plan.get("run_id"),)).fetchone()
        if (plan.get("contract") != "card-edit-global-plan-v1" or plan.get("schema_version") != 1
                or run is None or run["status"] != "activated" or json.loads(run["selection_json"]) != plan
                or plan.get("base_commit") != base):
            raise ValueError("initial prefill requires the exact activated plan on its reviewed base")
        if not 1 <= workers <= MIXED_LUNA_SLOTS:
            raise ValueError(f"mixed prefill reserves {ASTRA_SLOTS} of the {MODEL_SLOTS} model slots for local Astra")
        selected = [item["job_id"] for item in plan["selected"]]
        if not 1 <= len(selected) <= 32 or len(set(selected)) != len(selected):
            raise ValueError("initial prefill requires 1–32 distinct selected jobs")
        scope = {"plan_id": plan["run_id"], "plan_digest": store.canonical_digest(plan), "base_commit": base, "jobs": {}}
        cards = set()
        for job_id in selected:
            row = db.execute("SELECT * FROM jobs WHERE id=?", (job_id,)).fetchone()
            if row is None:
                raise ValueError(f"initial prefill job disappeared: {job_id}")
            job = json.loads(row["job_json"])
            profile = job.get("execution_profile", "luna-edit")
            if job["job_kind"] not in KINDS or profile not in {"luna-edit", "astra-implement"} or job["base_ref"] != base:
                raise ValueError(f"initial prefill has unsupported assignment: {job_id}")
            # Fresh identity admission spends no invented retry. Existing
            # assignments keep their reviewed floor; neither path redispatches
            # a queued job with any prior attempt (checked at claim time).
            if profile == "astra-implement" and row["automatic_edit_retries"] < 1 and not fresh_identity(db, job):
                raise ValueError(f"initial Astra prefill requires an admitted one-dispatch retry floor: {job_id}")
            if any(not db.execute("SELECT 1 FROM jobs WHERE id=? AND status IN ('promoted','investigated')",
                                  (dependency,)).fetchone() for dependency in job["dependencies"]):
                raise ValueError(f"initial prefill dependency is not integrated: {job_id}")
            scope["jobs"][job_id] = store.canonical_digest(job)
            cards.update(card["oracle_id"] for card in job["cards"])
        if len(cards) > 2 * max_cards:
            raise ValueError("initial prefill exceeds the two-epoch card horizon")
        for prior in db.execute("SELECT config_json FROM canary_runs WHERE initial_base=?", (base,)):
            retained = json.loads(prior[0]).get("initial_prefill")
            if retained and retained["plan_id"] == scope["plan_id"] and retained != scope:
                raise ValueError("initial prefill differs from its retained restart scope")
        return scope


def claim_scope(db, authority):
    """None preserves nonrolling authority; rolling implementation is fail-closed."""
    row = db.execute("SELECT * FROM canary_runs WHERE id=? AND status='running'", (authority,)).fetchone()
    if row is None:
        return None
    config = json.loads(row["config_json"])
    if not config.get("rolling_publication"):
        return None
    scope = config.get("initial_prefill")
    started = db.execute("SELECT 1 FROM events WHERE entity_type='canary' AND entity_id=? "
                         "AND event_type='initial-prefill-started'", (authority,)).fetchone()
    closed = db.execute("SELECT 1 FROM events WHERE entity_type='canary' AND entity_id=? "
                        "AND event_type='initial-prefill-finished'", (authority,)).fetchone()
    if scope and started and not closed and row["current_base"] == scope["base_commit"]:
        jobs(db, scope)
        return list(scope["jobs"]), scope["base_commit"]
    return [], row["current_base"]


def repair_scope(db):
    """Existing reviewed retained repairs are not ordinary prefill admission."""
    from card_agent_epoch_checkpoint import artifact
    from card_agent_epoch_repair import pending, read_manifest
    for epoch in db.execute("SELECT id,base_commit FROM epochs WHERE status='frozen'"):
        event = pending(db, epoch["id"])
        if event:
            manifest = read_manifest(artifact(db, json.loads(event["payload_json"])["manifest_digest"]))
            return [item["job"]["job_id"] for item in manifest["replacements"]], epoch["base_commit"]
    return None


def observe(database, scope, authority):
    """Poll durable terminal results; the single existing validator owns all slots."""
    with closing(store.connect(database)) as db:
        store.require_lease_authority(db, authority)
        owner = db.execute("SELECT config_json,current_base FROM canary_runs WHERE id=? AND status='running'", (authority,)).fetchone()
        if (owner is None or json.loads(owner["config_json"]).get("initial_prefill") != scope
                or owner["current_base"] != scope["base_commit"]):
            raise ValueError("initial prefill no longer matches its running canary")
        if store.leasing_paused(db):
            raise ValueError("initial prefill paused; retain unfinished attempts")
        rows = jobs(db, scope)
        # No old work may leak into the otherwise unscoped validator launcher.
        for row in db.execute("SELECT id FROM jobs WHERE kind IN ('parsed-consumer','compiler-cluster','typed-foundation') "
                              "AND status IN ('queued','leased','candidate-unverified','validating')"):
            if row["id"] not in scope["jobs"]:
                raise ValueError(f"work outside the initial prefill scope: {row['id']}")
        for row in rows:
            if row["status"] not in ACTIVE | TERMINAL:
                raise ValueError(f"initial prefill needs admission: {row['id']}: {row['status']}")
            if (row["status"] == "failed" and json.loads(row["job_json"]).get("execution_profile") == "astra-implement"):
                raise ValueError(f"initial Astra prefill failed operationally: {row['id']}: {row['failure_reason']}")
            if row["candidate_json"] and json.loads(row["candidate_json"])["base_commit"] != scope["base_commit"]:
                raise ValueError(f"initial prefill candidate has another source base: {row['id']}")
        return rows


def start(database, scope, authority):
    observe(database, scope, authority)
    with closing(store.connect(database)) as db, db:
        store.require_lease_authority(db, authority)
        store.record_event(db, "canary", authority, "initial-prefill-started", {"scope_digest": store.canonical_digest(scope)})


def finish(database, scope, authority):
    rows = observe(database, scope, authority)
    if any(row["status"] in ACTIVE for row in rows):
        raise ValueError("initial prefill still has unfinished editors or validation")
    report = {"plan_id": scope["plan_id"], "scope_digest": store.canonical_digest(scope), "base_commit": scope["base_commit"],
              "jobs": [{"job_id": row["id"], "status": row["status"],
                        "result": json.loads(row["result_json"]) if row["result_json"] else None,
                        "failure_reason": row["failure_reason"]} for row in rows]}
    with closing(store.connect(database)) as db, db:
        store.require_lease_authority(db, authority)
        if store.live_lease_count(db):
            raise ValueError("initial prefill requires joined attempts before its terminal receipt")
        store.record_event(db, "canary", authority, "initial-prefill-finished", report)
    return report
