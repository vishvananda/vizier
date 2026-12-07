"""Trusted receipt transport for a review on another configured host."""

from contextlib import closing
import json
import re
import secrets
from pathlib import Path

import card_agent_optimistic as staging
import card_agent_optimistic_execution as execution
import card_agent_review as review
import card_agent_optimistic_resources as resources
import card_agent_fleet_resources as fleet
import card_agent_store as store

STOP_CONTRACT = 'card-optimistic-remote-review-stopped-v1'


def pending(db, batch):
    row = db.execute('SELECT * FROM batches WHERE id=?', (batch,)).fetchone()
    if not row or row['status'] != 'reviewing':
        raise ValueError('batch has no pending review')
    event = db.execute("SELECT payload FROM history WHERE kind='independent-review-started' "
                       "AND json_extract(payload,'$.batch')=? ORDER BY id DESC LIMIT 1", (batch,)).fetchone()
    start = json.loads(event[0]) if event else {}
    if start.get('mode') != 'remote':
        raise ValueError('batch has no pending remote review')
    receipt = json.loads(row['receipt'])
    if staging.digest(receipt) != staging.digest(start['receipt']):
        raise ValueError('pending review proposal changed')
    checked_start(start)
    return receipt, start


def checked_start(start):
    job = execution.review_job(start['receipt'])
    if not re.fullmatch(re.escape(job['job_id']) + r'-remote-[0-9a-f]{12}', start['job']['job_id']):
        raise ValueError('pending review attempt identity changed')
    job['job_id'] = start['job']['job_id']
    if review.digest(job) != start['job_digest'] or job != start['job']:
        raise ValueError('pending review job changed')
    return job


def prepare_review(database, batch):
    # Build and bound the evidence before taking a model reservation. A refused
    # job has no model to stop and must not strand a fleet slot.
    with closing(staging.connect(database)) as db:
        row = db.execute('SELECT * FROM batches WHERE id=?', (batch,)).fetchone()
        if not row or row['status'] != 'awaiting-review':
            raise ValueError('combined validation must pass before remote review')
        receipt = json.loads(row['receipt'])
        job = execution.review_job(receipt)
        job['job_id'] += '-remote-' + secrets.token_hex(6)
        review.parse_job(job)
    resource = resources.acquire(database, 'review', batch)
    if resource and resource.get('status') == 'held':
        return resource
    try:
        with closing(staging.connect(database)) as db, db:
            db.execute('BEGIN IMMEDIATE')
            current = db.execute('SELECT * FROM batches WHERE id=?', (batch,)).fetchone()
            if (not current or current['status'] != 'awaiting-review'
                    or current['receipt'] != row['receipt']):
                raise ValueError('review proposal changed before its reservation was recorded')
            start = {'batch': batch, 'mode': 'remote', 'directory': None,
                     'receipt': receipt, 'job': job, 'job_digest': review.digest(job)}
            if resource:
                start['fleet_resource'] = resource
            db.execute("UPDATE batches SET status='reviewing' WHERE id=?", (batch,))
            staging.record(db, 'independent-review-started', start)
    except BaseException as error:
        resources.finish(resource, [], error)
        raise
    return {'job': job, 'job_digest': start['job_digest'],
            'commit': receipt['commit'], 'tree': receipt['tree'], 'fleet_resource': resource}


def operational_review_failure(job, result, commit, tree):
    """Did the reviewer judge this tree, or did its verdict never arrive intact?

    review.gate raises for both, and the difference is expensive. A rejection
    needs a new proposal, so it costs the batch one of six reopens; an
    operational failure is retryable through `retry review` at no cost. Batch
    e604ed6b spent reopens on two unparseable results and two overlong
    summaries, was never rejected on its merits, and the exhausted budget then
    blocked it.

    Only unusable output is reclassified. A receipt bound to the wrong tree,
    commit, policy or job stays a durable rejection: that is not a verdict
    either, but retrying the same receipt must not paper it over.
    """
    result = result or {}
    if (result.get('policy') != review.POLICY or result.get('job_digest') != review.digest(job)
            or result.get('commit') != commit or job.get('base_ref') != commit
            or result.get('tree') != tree):
        return False
    try:
        review.parse_result(result.get('result'), job)
    except (ValueError, TypeError, KeyError, AttributeError):
        return True
    return False


def accept_review(database, batch, result, *, stopped_evidence=None):
    try:
        return _accept_review(database, batch, result)
    finally:
        if stopped_evidence is not None:
            complete_review_resource(database, batch, stopped_evidence)


def _accept_review(database, batch, result):
    rejected = None
    with closing(staging.connect(database)) as db, db:
        db.execute('BEGIN IMMEDIATE')
        row = db.execute('SELECT * FROM batches WHERE id=?', (batch,)).fetchone()
        if row and row['status'] == 'validated-handoff':
            receipt = json.loads(row['receipt'])
            accepted = receipt.get('independent_review', {})
            event = db.execute("SELECT payload FROM history WHERE kind='independent-review-started' "
                "AND json_extract(payload,'$.batch')=? ORDER BY id DESC LIMIT 1", (batch,)).fetchone()
            start = json.loads(event[0]) if event else {}
            if (start.get('mode') != 'remote' or start.get('job') != accepted.get('job')
                    or start.get('job_digest') != review.digest(accepted.get('job'))):
                raise ValueError('handoff has no matching remote review start')
            if accepted.get('receipt') != result:
                raise ValueError('review handoff already accepted a different receipt')
            review.gate(accepted['job'], result, receipt['commit'], receipt['tree'])
            return receipt
        receipt, start = pending(db, batch)
        job = start['job']
        try:
            review.gate(job, result, receipt['commit'], receipt['tree'])
        except (ValueError, TypeError, KeyError, AttributeError) as error:
            rejected = ValueError(str(error))
            status = ('review-failed'
                      if operational_review_failure(job, result, receipt['commit'], receipt['tree'])
                      else 'review-rejected')
            db.execute("UPDATE batches SET status=? WHERE id=?", (status, batch))
            staging.record(db, 'independent-review-failed', {'batch': batch, 'mode': 'remote',
                'status': status, 'error': str(error)[:1500], 'directory': None,
                'job': job, 'result': result, 'receipt': receipt})
        else:
            receipt['independent_review'] = {'job': job, 'receipt': result}
            receipt['status'] = 'validated-consolidation'
            receipt['publishable'] = False
            db.execute("UPDATE batches SET status='validated-handoff',receipt=? WHERE id=?",
                       (json.dumps(receipt), batch))
            staging.record(db, 'independent-review-passed', {'batch': batch,
                'receipt_digest': staging.digest(receipt), 'mode': 'remote'})
    if rejected:
        raise rejected
    return receipt


def fail_review(database, batch, reason, *, job_digest, stopped_evidence=None, output_failure=None):
    """Record a transport failure only for the caller's still-pending attempt."""
    if not isinstance(reason, str) or not reason.strip():
        raise ValueError('remote review failure requires a reason')
    status = 'review-failed'
    if output_failure is not None:
        if (not isinstance(output_failure,dict) or set(output_failure) != {'contract','kind','job_digest','reason'}
                or output_failure['contract'] != 'card-review-failure-v1' or output_failure['kind'] != 'invalid-result'
                or output_failure['job_digest'] != job_digest or not isinstance(output_failure['reason'],str)
                or output_failure['reason'][:1500] != reason[:1500]):
            raise ValueError('invalid model-output failure receipt')
        status = 'review-rejected'
    with closing(staging.connect(database)) as db, db:
        db.execute('BEGIN IMMEDIATE')
        old = db.execute("SELECT payload FROM history WHERE kind='independent-review-failed' "
                         "AND json_extract(payload,'$.batch')=? ORDER BY id DESC LIMIT 1", (batch,)).fetchone()
        row = db.execute('SELECT status FROM batches WHERE id=?',(batch,)).fetchone()
        if old and row and row[0] == status:
            value = json.loads(old[0])
            if (value.get('job_digest') != job_digest or value.get('error') != reason[:1500]
                    or value.get('output_failure') != output_failure):
                raise ValueError('transport failure belongs to a different recorded attempt')
            receipt, start = value['receipt'], {'job':value['job'],'job_digest':job_digest}
        else:
            receipt, start = pending(db, batch)
            if job_digest != start['job_digest']:
                raise ValueError('transport failure belongs to a stale review attempt')
            db.execute('UPDATE batches SET status=? WHERE id=?', (status,batch))
            staging.record(db, 'independent-review-failed', {'batch': batch, 'mode': 'remote',
                'status': status, 'error': reason[:1500], 'directory': None,
                'job': start['job'], 'job_digest': job_digest, 'result': None, 'receipt': receipt,
                **({'output_failure':output_failure} if output_failure else {})})
    if stopped_evidence is not None:
        complete_review_resource(database, batch, stopped_evidence)


def checked_stop(proof, start):
    """Validate trusted transport evidence; this is not remote OS attestation.

    The caller must be our authenticated local wrapper, never model output.
    It observes owned groups locally; the coordinator checks exact attribution.
    """
    resource = start.get('fleet_resource')
    if not resource:
        raise ValueError('remote review has no retained resource owner')
    reservation = resource['reservation']
    if (not isinstance(proof,dict) or set(proof) != {'contract','job_digest','token','owner','host',
            'executor','stopped','groups','no_child_started'} or proof['contract'] != STOP_CONTRACT
            or proof['job_digest'] != start['job_digest'] or proof['token'] != reservation['token']
            or proof['owner'] != reservation['owner'] or proof['stopped'] is not True
            or not isinstance(proof['host'],str) or not proof['host'].strip()
            or not isinstance(proof['executor'],str) or not re.fullmatch(r'[0-9a-f]{40}',proof['executor'])):
        raise ValueError('stopped evidence differs from the exact trusted review owner')
    groups = proof['groups']
    if (not isinstance(groups,list) or len(groups)>32 or type(proof['no_child_started']) is not bool
            or proof['no_child_started'] != (not groups)):
        raise ValueError('stopped evidence lacks bounded owned process groups')
    for group in groups:
        if (not isinstance(group,dict) or set(group) != {'pgid','stopped','evidence'}
                or type(group.get('pgid')) is not int or group['pgid']<=0 or group.get('stopped') is not True
                or group.get('evidence') != 'owned process-group census: no live members'):
            raise ValueError('review process cleanup is not independently observed stopped')
    return resource


def complete_review_resource(database, batch, proof):
    """Consume a trusted wrapper stop receipt; results and TTL never release."""
    with closing(staging.connect(database)) as db:
        row = db.execute("SELECT id,payload FROM history WHERE kind='independent-review-started' "
                         "AND json_extract(payload,'$.batch')=? AND json_extract(payload,'$.job_digest')=?",
                         (batch,proof.get('job_digest') if isinstance(proof,dict) else None)).fetchone()
        if not row:
            raise ValueError('stop receipt has no exact remote review attempt')
        start, start_id = json.loads(row['payload']), row['id']
    checked_start(start)
    resource = checked_stop(proof,start)
    reservation = resource['reservation']
    if (resource['database'] != str(Path(database).resolve()) or resource['identity'] != batch
            or resource['stage'] != 'review' or start.get('mode') != 'remote'
            or reservation['resources'] != {'model':1,'astra':1}
            or reservation['owner']['stage'] != f'optimistic-review:{Path(database).resolve()}:{batch}'
            or reservation['owner']['attempt'] != reservation['token']):
        raise ValueError('stop receipt belongs to another review reservation')
    legacy = Path(resource['legacy_database'])
    if not legacy.is_file() or legacy.resolve() == Path(database).resolve():
        raise ValueError('remote review resource coordinator is unavailable')
    with closing(store.connect(legacy)) as owner, owner:
        owner.execute('BEGIN IMMEDIATE')
        with closing(staging.connect(database)) as db, db:
            db.execute('BEGIN IMMEDIATE')
            saved = db.execute('SELECT payload FROM history WHERE id=?',(start_id,)).fetchone()
            if not saved or json.loads(saved[0]) != start:
                raise ValueError('review start changed before resource completion')
            next_start = db.execute("SELECT MIN(id) FROM history WHERE kind='independent-review-started' "
                "AND json_extract(payload,'$.batch')=? AND id>?",(batch,start_id)).fetchone()[0]
            terminal = db.execute("SELECT 1 FROM history WHERE kind IN ('independent-review-passed','independent-review-failed') "
                "AND json_extract(payload,'$.batch')=? AND id>? AND (? IS NULL OR id<?)",
                (batch,start_id,next_start,next_start)).fetchone()
            if not terminal:
                raise ValueError('review result or transport failure must be recorded before resource completion')
            reservation = resource['reservation']
            retained = fleet.records(owner).get(reservation['token'])
            if not retained or retained['reservation'] != reservation:
                raise ValueError('remote review resource differs from its retained fleet owner')
            quiescence = {'stopped':True,'evidence':json.dumps(proof,sort_keys=True)}
            released = fleet.release(owner,reservation['token'],reservation['owner'],quiescence)
            previous = db.execute("SELECT payload FROM history WHERE kind='remote-review-resource-released' "
                "AND json_extract(payload,'$.token')=?",(reservation['token'],)).fetchone()
            if previous and json.loads(previous[0]) != released:
                raise ValueError('review resource completion evidence changed')
            if not previous:
                staging.record(db,'remote-review-resource-released',released)
            return released
