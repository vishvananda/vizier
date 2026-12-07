"""Checked park-only disposition of a paused, rejected single-candidate lane.

No runner or claim bypass lives here. The trusted caller supplies process-tree
quiescence at apply; DB leases alone cannot prove a detached child has stopped.
"""

from contextlib import closing
from datetime import datetime, timezone
import json
from pathlib import Path

import card_agent_epoch_repair as repair
import card_agent_lane_retirement_contract as contract
import card_agent_lanes as lanes
import card_agent_store as store
from card_agent_epoch_checkpoint import artifact
from card_agent_publish import retain
from card_agent_review import canonical_bytes, digest
from card_agent_review_evidence import attachment, binding
from card_agent_semantic_gate import git
from card_agent_supervisor import evidence
from card_agent_profiles import trusted_role_execution, trusted_runtime_execution

ENQUEUED = "lane-retirement-enqueued"
APPLIED = "lane-retired"
ABANDONED = "epoch-repair-abandoned"


def rows(db, query, args=()):
    return [dict(row) for row in db.execute(query, args)]


def compact(row):
    return {key: {"sha256": digest(value)} if key.endswith("_json") and value is not None else value
            for key, value in dict(row).items()}


def snapshot(db, lane_id, generation, authority, *, proposal_id=None):
    saved = lanes.require_lane(db, lane_id, generation, authority, include_paused=True)
    if not saved["pause_reason"] or saved["phase"] != "repairing" or not saved["active_epoch_id"]:
        raise ValueError("retirement requires an explicitly paused repairing lane")
    epoch_id = saved["active_epoch_id"]
    lanes.require_lane(db, lane_id, generation, authority, epoch_id=epoch_id, include_paused=True)
    members = rows(db, "SELECT * FROM lane_jobs WHERE lane_id=? AND generation=? AND job_id<>? ORDER BY job_id",
                   (lane_id, generation, proposal_id or ""))
    ids = [row["job_id"] for row in members]
    if not 2 <= len(ids) <= 32:
        raise ValueError("retirement requires a bounded complete lane lineage")
    marks = ','.join('?' for _ in ids)
    jobs = rows(db, f"SELECT * FROM jobs WHERE id IN ({marks}) ORDER BY id", ids)
    repair.require_quiescent_jobs(db, ids)
    if any(row["status"] in {"proposed", "queued", "blocked-base", "candidate-unverified", "verification-failed"} for row in jobs):
        raise ValueError("retirement cannot discard queued or unsettled work")
    epoch = dict(db.execute("SELECT * FROM epochs WHERE id=?", (epoch_id,)).fetchone())
    builds = rows(db, "SELECT * FROM epoch_builds WHERE epoch_id=? ORDER BY build_number", (epoch_id,))
    if (epoch["status"] != "frozen" or epoch["delivery_commit"] or epoch["integration_head"]
            or not builds or any(row["status"] != "failed" or row["delivery_commit"] for row in builds)
            or db.execute("SELECT 1 FROM lane_publications WHERE lane_id=? AND generation=?", (lane_id, generation)).fetchone()
            or db.execute("SELECT 1 FROM events WHERE entity_type='epoch-build' AND entity_id IN "
                "(SELECT id FROM epoch_builds WHERE epoch_id=?) AND event_type LIKE 'publication-%'", (epoch_id,)).fetchone()):
        raise ValueError("retirement cannot discard a build, accepted delivery or publication intent")
    selection = rows(db, "SELECT * FROM epoch_candidates WHERE epoch_id=? ORDER BY position,candidate_id", (epoch_id,))
    selected_ids = [row["candidate_id"] for row in selection if row["disposition"] == "selected"]
    if len(selected_ids) != 1:
        raise ValueError("retirement currently requires one exact selected candidate")
    selected = dict(db.execute("SELECT * FROM candidates WHERE id=?", (selected_ids[0],)).fetchone())
    source = next((row for row in jobs if row["id"] == selected["job_id"]), None)
    if not source or source["status"] != "verified-candidate" or selected["status"] != "verified":
        raise ValueError("retirement requires the retained verified selected candidate")
    admission = repair.pending(db, epoch_id)
    if not admission:
        raise ValueError("retirement requires the exact pending repair")
    payload = json.loads(admission["payload_json"])
    manifest = repair.read_manifest(artifact(db, payload["manifest_digest"]))
    from card_agent_repair_approval import require_retained
    require_retained(db, manifest, payload)
    if payload.get("owner_approval", {}).get("approval_kind") != "card-foundation-authority-v2":
        raise ValueError("retirement requires retained delegated Astra v2 authority")
    if len(manifest["replacements"]) != 1:
        raise ValueError("retirement currently requires one candidate-free pending replacement")
    replacement = manifest["replacements"][0]
    blocked = next((row for row in jobs if row["id"] == replacement["job"]["job_id"]), None)
    if (not blocked or blocked["status"] not in {"needs_review", "needs_foundation", "refused", "failed"}
            or db.execute("SELECT 1 FROM candidates WHERE job_id=?", (blocked["id"],)).fetchone()
            or replacement["candidate_id"] != selected["id"] or replacement["commit"] != selected["commit_hash"]
            or json.loads(blocked["job_json"]) != replacement["job"]
            or manifest["failed_build_id"] != builds[-1]["id"]):
        raise ValueError("retirement no longer matches its blocked candidate-free repair")
    if any(row["kind"] in {"parsed-consumer", "compiler-cluster", "typed-foundation"} and
           row["id"] not in {blocked["id"], source["id"]} and row["status"] not in {"superseded", "absorbed", "retired"}
           for row in jobs):
        raise ValueError("retirement cannot silently abandon another admitted implementation")
    if db.execute(f"SELECT 1 FROM dependencies WHERE dependency_id IN ({marks}) AND job_id NOT IN ({marks})", ids + ids).fetchone():
        raise ValueError("retirement has incoming executable dependencies")
    candidates = rows(db, f"SELECT * FROM candidates WHERE job_id IN ({marks}) ORDER BY id", ids)
    candidate_ids = [row["id"] for row in candidates]
    cm = ','.join('?' for _ in candidate_ids)
    if db.execute(f"SELECT 1 FROM epoch_candidates ec JOIN epochs e ON e.id=ec.epoch_id WHERE ec.candidate_id IN ({cm}) "
                  "AND e.id<>? AND e.status='frozen' AND ec.disposition='selected'", candidate_ids + [epoch_id]).fetchone():
        raise ValueError("retirement candidate is selected by another epoch")
    attempts = rows(db, f"SELECT * FROM attempts WHERE job_id IN ({marks}) ORDER BY id", ids)
    if not any(row["job_id"] == blocked["id"] and row["finished_at"] for row in attempts):
        raise ValueError("retirement needs retained terminal repair execution")
    refreshes = rows(db, f"SELECT * FROM refresh_requests WHERE job_id IN ({marks}) ORDER BY id", ids)
    if any(row["status"] in {"pending", "queued", "leased"} for row in refreshes):
        raise ValueError("retirement has unresolved candidate refresh work")
    validations = rows(db, f"SELECT * FROM validations WHERE candidate_id IN ({cm}) ORDER BY id", candidate_ids)
    claims = rows(db, f"SELECT * FROM claims WHERE job_id IN ({marks}) ORDER BY claim_key", ids)
    if not 1 <= len(claims) <= 256 or any(row["job_id"] != blocked["id"] for row in claims):
        raise ValueError("retirement must account for all claims of the full failed lineage")
    if {(row['claim_key'], row['claim_kind']) for row in claims} != set(store.job_requirement_rows(replacement['job'])):
        raise ValueError('retirement claim ownership is stale or incomplete for the exact pending assignment')
    oracles = {"oracle:" + card["oracle_id"] for card in json.loads(source["job_json"])["cards"]}
    if {row["claim_key"] for row in claims if row["claim_kind"] == "oracle"} != oracles:
        raise ValueError("retirement lost its exact Oracle tombstones")
    events = rows(db, f"SELECT * FROM events WHERE (entity_type='job' AND entity_id IN ({marks})) OR "
                  "(entity_type='epoch' AND entity_id=?) OR (entity_type='lane' AND entity_id=? AND event_type<>?) ORDER BY id",
                  ids + [epoch_id, lane_id, ENQUEUED])
    for row in [*candidates, *builds, *validations]:
        for key in ("bundle_digest", "report_digest"):
            if row.get(key):
                artifact(db, row[key])
    review_row = next((row for row in jobs if row["id"] == manifest["review_id"]), None)
    if not review_row or review_row["status"] != "needs_review":
        raise ValueError("retirement requires its completed rejecting semantic review")
    review = json.loads(review_row["result_json"])
    parent = lanes._parent(db, authority, include_paused=True)
    config = json.loads(parent["config_json"])
    return {"lane": saved, "epoch": epoch, "memberships": members,
        "epoch_membership": lanes.epoch_membership(db, epoch_id), "selection": selection, "selected": compact(selected),
        "jobs": [compact(row) for row in jobs], "attempts": [compact(row) for row in attempts],
        "candidates": [compact(row) for row in candidates], "validations": [compact(row) for row in validations],
        "refreshes": [compact(row) for row in refreshes], "builds": builds, "claims": claims,
        "history_digest": digest(events), "history_event_ids": [row["id"] for row in events],
        "worksets": rows(db, f"SELECT * FROM card_worksets WHERE source_id IN ({marks}) OR implementation_job_id IN ({marks}) ORDER BY source_id", ids + ids),
        "candidate_lifecycle": rows(db, f"SELECT * FROM candidate_lifecycle WHERE candidate_id IN ({cm}) ORDER BY candidate_id", candidate_ids),
        "workflow_commit": config.get("workflow_commit"), "target_epochs": parent["target_epochs"],
        "cohort_reservations": rows(db, "SELECT * FROM events WHERE (entity_type='canary' AND entity_id=? "
            "AND event_type='lane-cohort-budget-started') OR (entity_type='lane' AND entity_id=? "
            "AND event_type='lane-cohort-reserved' AND json_extract(payload_json,'$.generation')=?) ORDER BY id",
            (authority, lane_id, generation)),
        "admission": {"id": admission["id"], "payload": payload}, "manifest": manifest,
        "original_assignment": json.loads(source["job_json"]), "blocked_result": json.loads(blocked["result_json"] or 'null'),
        "review": review, "blocked_job_id": blocked["id"]}


def packet(saved, repo):
    tree_binding = binding(repo, saved["lane"]["base_commit"], saved["review"]["commit"])
    if git(repo, 'rev-parse', 'HEAD') != saved["workflow_commit"] or tree_binding["target_tree"] != saved["review"]["tree"]:
        raise ValueError("retirement requires the exact approved executor and retained review tree")
    header = {"policy": contract.POLICY, "lane_id": saved["lane"]["id"], "generation": saved["lane"]["generation"],
        "authority": saved["lane"]["authority"], "epoch_id": saved["epoch"]["id"], "snapshot_digest": digest(saved),
        "source_job_ids": [saved["selected"]["job_id"]], "candidate_ids": [saved["selected"]["id"]],
        "workflow_commit": saved["workflow_commit"], "tree_binding": tree_binding, "guidance": contract.GUIDANCE}
    return contract.parse_job({"contract": contract.CONTRACT, "job_id": "lane-retire-" + digest(saved)[:32],
        "base_ref": saved["review"]["commit"], "execution_profile": "astra-supervise", "job_kind": "supervisor",
        "subject": "Permanently park failed lane " + saved["lane"]["id"],
        "scope": saved["original_assignment"]["path_grant"]["exact"][:32],
        "questions": ["Follow retirement-context.guidance; do not implement or authorize another attempt."],
        "evidence": [evidence("retirement-context", header), attachment("retirement-snapshot", "retirement-snapshot.json",
            store.canonical_json(saved).encode(), tree_binding)],
        "lineage_id": "retire-" + digest([saved["lane"]["id"], saved["lane"]["generation"]])[:32],
        "failure_fingerprint": digest(saved)})


def immutable(directory, name, value):
    directory = Path(directory)
    directory.mkdir(parents=True, exist_ok=True)
    # Match the review digest's bytes and preserve older UTF-8 staging files.
    original = directory / name
    path = original.with_name(original.stem + '-canonical' + original.suffix)
    data = canonical_bytes(value)
    try:
        retain(path, data)
    except FileExistsError:
        if path.is_symlink() or path.read_bytes() != data:
            raise ValueError("retained retirement artifact changed")
    return path


def prepare(database, lane_id, generation, authority, repo, directory):
    with closing(store.connect(database)) as db:
        db.execute('BEGIN')
        saved = snapshot(db, lane_id, generation, authority)
        plan = packet(saved, repo)
    path = immutable(directory, digest(saved) + '-retirement.json', saved)
    return {"job": plan, "snapshot_path": str(path), "snapshot_digest": digest(saved)}


def enqueue(database, lane_id, generation, authority, repo, directory):
    with closing(store.connect(database)) as db, db:
        db.execute('BEGIN IMMEDIATE')
        old = db.execute("SELECT payload_json FROM events WHERE entity_type='lane' AND entity_id=? AND event_type=? "
                         "AND json_extract(payload_json,'$.generation')=?", (lane_id, ENQUEUED, generation)).fetchone()
        if old:
            plan_id = json.loads(old[0])["job_id"]
            return retained_packet(db, plan_id, repo, authority, lane_id, generation)[0]
        saved = snapshot(db, lane_id, generation, authority)
        plan = packet(saved, repo)
        path = immutable(directory, digest(saved) + '-retirement.json', saved)
        if store.register_artifact(db, path, 'application/json') != digest(saved):
            raise ValueError("retirement snapshot changed while retaining")
        stamp = store.now()
        wave = db.execute('SELECT wave_id FROM jobs WHERE id=?', (saved['blocked_job_id'],)).fetchone()[0]
        db.execute("INSERT INTO jobs(id,wave_id,kind,route,priority,status,job_json,created_at,updated_at) "
                   "VALUES(?,?,'supervisor','D',4,'queued',?,?,?)", (plan['job_id'], wave, store.canonical_json(plan), stamp, stamp))
        # The lane remains paused. Ordinary selectors cannot execute this review;
        # the caller must use its separately checked read-only maintenance path.
        db.execute("INSERT INTO lane_jobs(job_id,lane_id,generation,role,created_at) VALUES(?,?,?,'review',?)",
                   (plan['job_id'], lane_id, generation, stamp))
        store.record_event(db, 'lane', lane_id, ENQUEUED, {'generation': generation, 'job_id': plan['job_id'],
            'job_digest': digest(plan), 'snapshot_digest': digest(saved), 'policy': contract.POLICY})
        return plan


def retained_packet(db, plan_id, repo, authority, lane_id, generation):
    row = db.execute('SELECT * FROM jobs WHERE id=?', (plan_id,)).fetchone()
    if not row or row['kind'] != 'supervisor':
        raise ValueError('unknown retirement proposal')
    plan = contract.parse_job(json.loads(row['job_json']))
    header, saved = contract.context(plan)
    if (header['authority'], header['lane_id'], header['generation']) != (authority, lane_id, generation):
        raise ValueError('wrong retirement authority, lane or generation')
    lanes.require_job_membership(db, plan_id, lane_id, generation, authority, include_paused=True)
    if lanes.job_membership(db, plan_id)['role'] != 'review':
        raise ValueError('retirement proposal lost its exact read-only membership')
    event = db.execute("SELECT payload_json FROM events WHERE entity_type='lane' AND entity_id=? AND event_type=? "
                       "AND json_extract(payload_json,'$.generation')=?", (lane_id, ENQUEUED, generation)).fetchone()
    expected = {'generation': generation, 'job_id': plan_id, 'job_digest': digest(plan),
                'snapshot_digest': digest(saved), 'policy': contract.POLICY}
    if (not event or json.loads(event[0]) != expected or json.loads(artifact(db, digest(saved)).read_text()) != saved
            or snapshot(db, lane_id, generation, authority, proposal_id=plan_id) != saved or packet(saved, repo) != plan):
        raise ValueError('retirement snapshot is stale or lacks its retained receipt')
    return plan, row


def authorized_result(db, plan_id, repo, authority, lane_id, generation):
    plan, row = retained_packet(db, plan_id, repo, authority, lane_id, generation)
    header, _ = contract.context(plan)
    if row['status'] != 'investigated':
        raise ValueError('retirement requires a completed fresh Astra decision')
    attempts = rows(db, 'SELECT * FROM attempts WHERE job_id=? ORDER BY attempt_number', (plan_id,))
    if len(attempts) != 1 or attempts[0]['stage'] != 'investigated' or not attempts[0]['finished_at']:
        raise ValueError('retirement requires exactly one terminal recorded model execution')
    state = json.loads(attempts[0]['state_json'])
    receipt = json.loads(row['result_json'])
    finished = db.execute("SELECT payload_json FROM events WHERE entity_type='job' AND entity_id=? "
                         "AND event_type='supervisor-finished' ORDER BY id DESC LIMIT 1", (plan_id,)).fetchone()
    checksum = json.loads(finished[0]).get('artifact_digest') if finished else None
    if (not checksum or json.loads(artifact(db, checksum).read_text()) != receipt
            or receipt.get('policy') != contract.POLICY or receipt.get('job_digest') != digest(plan)
            or receipt.get('commit') != plan['base_ref'] or receipt.get('tree') != header['tree_binding']['target_tree']
            or receipt.get('workflow_commit') != header['workflow_commit']
            or not trusted_runtime_execution(plan['execution_profile'], state)
            or not trusted_role_execution(plan['execution_profile'], receipt.get('execution', {}))
            or attempts[0]['base_commit'] != plan['base_ref']):
        raise ValueError('retirement receipt changed its exact snapshot, runtime, tree or lane contract')
    return plan, contract.parse_result(receipt['result'], plan), checksum


def collect(database, plan_id, repo, *, authority, lane_id, generation):
    with closing(store.connect(database)) as db:
        plan, row = retained_packet(db, plan_id, repo, authority, lane_id, generation)
        if row['status'] in {'queued', 'leased'}:
            return {'status': 'waiting', 'job_id': plan_id, 'implementation_authorized': False}
        if row['status'] != 'investigated':
            return {'status': 'blocked', 'job_id': plan_id, 'implementation_authorized': False}
        _, result, checksum = authorized_result(db, plan_id, repo, authority, lane_id, generation)
        return {'status': 'ready' if result['decision'] == 'park' else 'refused', 'job_id': plan_id,
                'receipt_digest': checksum, 'result': result, 'implementation_authorized': False}


def stopped_proof(proof, header):
    if (not isinstance(proof, dict) or set(proof) != {'lane_id', 'generation', 'snapshot_digest', 'checked_at', 'owner', 'active_processes'}
            or any(proof[key] != header[key] for key in ('lane_id', 'generation', 'snapshot_digest'))
            or proof['active_processes'] != [] or not isinstance(proof['owner'], str) or not proof['owner'].strip()):
        raise ValueError('retirement needs an exact trusted stopped-process proof')
    try:
        age = (datetime.now(timezone.utc) - datetime.fromisoformat(proof['checked_at'])).total_seconds()
    except (TypeError, ValueError) as error:
        raise ValueError('retirement process proof has no checked timestamp') from error
    if not 0 <= age <= 60:
        raise ValueError('retirement process proof is stale')


def require_not_retired(db, lane_id, generation):
    retired = db.execute("SELECT * FROM events WHERE entity_type='lane' AND entity_id=? AND event_type=? "
        "AND json_extract(payload_json,'$.fenced_generation')<=? ORDER BY id DESC LIMIT 1",
        (lane_id, APPLIED, generation)).fetchone()
    if retired:
        from card_agent_lane_retirement_cohort import require_reserved_generation
        require_reserved_generation(db, lane_id, generation, retired)


def existing(db, plan_id, authority, lane_id, generation):
    lanes._parent(db, authority, include_paused=True)
    old = db.execute("SELECT payload_json FROM events WHERE entity_type='lane' AND entity_id=? AND event_type=? "
                     "AND json_extract(payload_json,'$.generation')=?", (lane_id, APPLIED, generation)).fetchone()
    if old:
        value = json.loads(old[0])
        if value['job_id'] != plan_id or value['authority'] != authority:
            raise ValueError('lane has a different retained retirement')
        audit = retained_audit(db, value['retirement_digest'])
        if any(audit[key] != value[key] for key in ('authority', 'generation', 'job_id', 'epoch_id')) or audit['lane_id'] != lane_id:
            raise ValueError('retirement completion event differs from its audit receipt')
        return {'status': 'already-retired', **value}
    return None


def apply(database, plan_id, repo, directory, *, authority, lane_id, generation, process_guard):
    # External host checks may need remote probes or joining process groups.
    # Never run them while holding the shared queue's writer lock.
    with closing(store.connect(database)) as db:
        prior = existing(db, plan_id, authority, lane_id, generation)
        if prior:
            return prior
        plan, result, before_receipt = authorized_result(db, plan_id, repo, authority, lane_id, generation)
        if result['decision'] != 'park':
            raise ValueError('Astra did not authorize retirement')
        header, _ = contract.context(plan)
    proof = process_guard(dict(header))
    stopped_proof(proof, header)
    with closing(store.connect(database)) as db, db:
        db.execute('BEGIN IMMEDIATE')
        prior = existing(db, plan_id, authority, lane_id, generation)
        if prior:
            return prior
        plan, result, checksum = authorized_result(db, plan_id, repo, authority, lane_id, generation)
        if result['decision'] != 'park' or checksum != before_receipt:
            raise ValueError('Astra retirement decision changed during process checks')
        header, saved = contract.context(plan)
        if lanes.live_lane_leases(db, lane_id):
            raise ValueError('retirement still has a live lane execution')
        stopped_proof(proof, header)
        value = {'contract': contract.POLICY, 'authority': authority, 'lane_id': lane_id, 'generation': generation,
            'epoch_id': header['epoch_id'], 'job_id': plan_id, 'snapshot_digest': header['snapshot_digest'],
            'supervisor_receipt_digest': checksum, 'decision': 'park', 'process_proof': proof,
            'admission_event_id': saved['admission']['id'], 'manifest_digest': saved['admission']['payload']['manifest_digest'],
            'selected_candidate_id': saved['selected']['id'], 'blocked_job_id': saved['blocked_job_id'],
            'claims': result['claims'], 'retry_authorized': False, 'publication_authorized': False}
        path = immutable(directory, digest(value) + '-retirement-applied.json', value)
        checksum = store.register_artifact(db, path, 'application/json')
        if checksum != digest(value):
            raise ValueError('retirement audit artifact changed')
        stamp = store.now()
        for claim in result['claims']:
            if claim['disposition'] == 'release':
                changed = db.execute('DELETE FROM claims WHERE claim_key=? AND job_id=?', (claim['claim_key'], claim['owner'])).rowcount
                if changed != 1:
                    raise ValueError('retirement claim owner changed')
        db.execute("UPDATE jobs SET status='retired',updated_at=? WHERE id IN (?,?)",
                   (stamp, saved['selected']['job_id'], saved['blocked_job_id']))
        db.execute("UPDATE candidates SET status='retired',updated_at=? WHERE id=?", (stamp, saved['selected']['id']))
        db.execute("UPDATE epoch_candidates SET disposition='abandoned',result_json=? WHERE epoch_id=? AND candidate_id=?",
                   (store.canonical_json({'retirement_digest': checksum}), header['epoch_id'], saved['selected']['id']))
        db.execute("UPDATE epochs SET status='retired',updated_at=? WHERE id=?", (stamp, header['epoch_id']))
        fenced = lanes.fence_lane(db, lane_id, generation, result['summary'], authority)
        event = {'authority': authority, 'generation': generation, 'job_id': plan_id, 'retirement_digest': checksum,
                 'epoch_id': header['epoch_id'], 'fenced_generation': fenced['generation']}
        store.record_event(db, 'lane', lane_id, APPLIED, event)
        store.record_event(db, 'epoch', header['epoch_id'], ABANDONED, {'contract': contract.POLICY,
            'lane_id': lane_id, 'generation': generation, 'admission_event_id': saved['admission']['id'],
            'manifest_digest': value['manifest_digest'], 'retirement_digest': checksum})
        return {'status': 'retired', **event}


def retained_audit(db, checksum):
    value = json.loads(artifact(db, checksum).read_text())
    plan_row = db.execute('SELECT job_json,result_json FROM jobs WHERE id=?', (value['job_id'],)).fetchone()
    if not plan_row:
        raise ValueError('retirement lost its model decision')
    plan = contract.parse_job(json.loads(plan_row['job_json']))
    header, saved = contract.context(plan)
    receipt = json.loads(artifact(db, value['supervisor_receipt_digest']).read_text())
    result = contract.parse_result(receipt['result'], plan)
    if (value.get('contract') != contract.POLICY or value.get('decision') != 'park' or result['decision'] != 'park'
            or value.get('retry_authorized') is not False or value.get('publication_authorized') is not False
            or any(value[key] != header[key] for key in ('lane_id', 'generation', 'authority', 'epoch_id', 'snapshot_digest'))
            or json.loads(artifact(db, header['snapshot_digest']).read_text()) != saved
            or value['admission_event_id'] != saved['admission']['id']
            or value['manifest_digest'] != saved['admission']['payload']['manifest_digest']
            or value['selected_candidate_id'] != saved['selected']['id'] or value['blocked_job_id'] != saved['blocked_job_id']
            or receipt != json.loads(plan_row['result_json']) or receipt.get('policy') != contract.POLICY
            or receipt.get('job_digest') != digest(plan) or receipt.get('commit') != plan['base_ref']
            or receipt.get('tree') != header['tree_binding']['target_tree'] or receipt.get('workflow_commit') != header['workflow_commit']
            or not trusted_role_execution(plan['execution_profile'], receipt.get('execution'))
            or value['claims'] != result['claims'] or value['process_proof'].get('active_processes') != []):
        raise ValueError('retirement audit receipt differs from its exact checked decision')
    return value


def closes_admission(db, epoch_id, admitted, abandoned):
    """Only a committed, artifact-backed park decision closes its exact intake."""
    if not abandoned or abandoned['id'] <= admitted['id']:
        return False
    value = json.loads(abandoned['payload_json'])
    if value.get('contract') != contract.POLICY or value.get('admission_event_id') != admitted['id']:
        return False
    saved = retained_audit(db, value['retirement_digest'])
    event = db.execute("SELECT payload_json FROM events WHERE entity_type='lane' AND entity_id=? AND event_type=? "
                       "AND json_extract(payload_json,'$.retirement_digest')=?", (value['lane_id'], APPLIED, value['retirement_digest'])).fetchone()
    epoch = db.execute('SELECT status FROM epochs WHERE id=?', (epoch_id,)).fetchone()
    selected = db.execute('SELECT c.status,ec.disposition FROM candidates c JOIN epoch_candidates ec ON ec.candidate_id=c.id '
                          'WHERE c.id=? AND ec.epoch_id=?', (saved['selected_candidate_id'], epoch_id)).fetchone()
    blocked = db.execute('SELECT status FROM jobs WHERE id=?', (saved['blocked_job_id'],)).fetchone()
    return bool(event and epoch and epoch[0] == 'retired' and selected and tuple(selected) == ('retired', 'abandoned')
        and blocked and blocked[0] == 'retired' and saved.get('contract') == contract.POLICY
        and saved.get('decision') == 'park' and saved.get('epoch_id') == epoch_id
        and saved.get('admission_event_id') == admitted['id']
        and saved.get('manifest_digest') == value.get('manifest_digest') == json.loads(admitted['payload_json'])['manifest_digest']
        and saved.get('lane_id') == value['lane_id'] and saved.get('generation') == value['generation'])
