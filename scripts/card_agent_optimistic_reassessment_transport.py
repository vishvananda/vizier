"""Durable decision transport, callable only by trusted authenticated orchestration.

Legacy events own attempts/budgets; staging history mirrors them. Both commit
gaps replay exact events. No grant admission or model launcher is provided.
"""

from contextlib import closing, contextmanager
import json
from pathlib import Path
import platform
import re
import sys
from types import ModuleType

import card_agent_fleet_resources as fleet
import card_agent_optimistic as staging
import card_agent_optimistic_reassessment_contract as content
reassessment, receipt = content.REASSESSMENT, content.RECEIPT
import card_agent_store as store
import card_agent_usage as usage

ENTITY = 'optimistic-reassessment'
MIRROR = 'optimistic-reassessment-ledger'


def require_authority(db, expected):
    store.require_lease_authority(db, expected)
    row = db.execute('SELECT lease_authority FROM queue_control WHERE singleton=1').fetchone()
    if row is None or row[0] != expected:
        raise ValueError('decision start/cancellation requires the exact current authority')


@contextmanager
def pair(legacy, database):
    legacy, database = Path(legacy).resolve(), Path(database).resolve()
    if legacy == database or not legacy.is_file() or not database.is_file():
        raise ValueError('decision transport requires existing distinct coordinators')
    with closing(store.connect(legacy)) as owner, closing(staging.connect(database)) as target:
        try:
            owner.execute('BEGIN IMMEDIATE')
            target.execute('BEGIN IMMEDIATE')
            yield owner, target
        finally:
            owner.rollback()
            target.rollback()


def events(db, owner):
    return [{'id': r['id'], 'kind': r['event_type'], 'value': json.loads(r['payload_json'])}
            for r in db.execute('SELECT * FROM events WHERE entity_type=? AND entity_id=? ORDER BY id', (ENTITY, owner))]


def one(rows, kind, attempt=None):
    found = [r['value'] for r in rows if r['kind'] == kind and (attempt is None or r['value'].get('attempt') == attempt)]
    if len(found) > 1:
        raise ValueError('duplicate immutable decision ledger event')
    return found[0] if found else None


def record(db, owner, kind, value):
    old = one(events(db, owner), kind, value.get('attempt'))
    if old is not None:
        if old != value:
            raise ValueError('immutable decision event changed')
    else:
        store.record_event(db, ENTITY, owner, kind, value)


def mirror(target, legacy, owner, rows):
    for row in rows:
        value = {'legacy': str(Path(legacy).resolve()), 'owner': owner, **row}
        existing = target.execute("SELECT payload FROM history WHERE kind=? AND json_extract(payload,'$.legacy')=? "
            "AND json_extract(payload,'$.id')=?", (MIRROR, value['legacy'], row['id'])).fetchall()
        if len(existing) > 1 or existing and json.loads(existing[0][0]) != value:
            raise ValueError('staging decision mirror differs from authoritative event')
        if not existing:
            staging.record(target, MIRROR, value)


def commit(owner_db, target, legacy, owner):
    rows = events(owner_db, owner)
    owner_db.commit()  # Durable budget/start/terminal/release before the mirror.
    sys.modules[__name__].mirror(target, legacy, owner, rows)
    target.commit()


def budget(value, plan):
    required = {'plan_digest', 'authority', 'approved_by', 'reason', 'max_attempts'}
    if (not isinstance(value, dict) or set(value) != required
            or value['plan_digest'] != plan['plan_digest'] or type(value['max_attempts']) is not int
            or not 1 <= value['max_attempts'] <= 3
            or any(not isinstance(value[k], str) or not 1 <= len(value[k].strip()) <= 2000
                   for k in ('authority', 'approved_by', 'reason'))):
        raise ValueError('decision budget requires exact plan, authority and 1–3 attempts')


def require_scope(approved, legacy, database):
    if (approved is None or approved['legacy'] != str(Path(legacy).resolve())
            or approved['database'] != str(Path(database).resolve())):
        raise ValueError('decision approval belongs to another coordinator pair')


def prepare(original, plan, approval, request_id, *, retry_reason=None):
    """Reserve one exact attempt. Replaying request_id never starts another model."""
    content.parse_plan(plan)
    budget(approval, plan)
    if not isinstance(request_id, str) or not re.fullmatch('[0-9a-f]{32}', request_id):
        raise ValueError('decision prepare requires a caller-retained 32-hex request ID')
    legacy, database = original['legacy'], original['destination']['database']
    owner = original['approval']['owner']
    approved = {'legacy': str(Path(legacy).resolve()), 'database': str(Path(database).resolve()),
                'owner': owner, 'budget': approval, 'plan': plan, 'transfer_plan': original}
    with pair(legacy, database) as (db, target):
        rows = events(db, owner)
        old = one(rows, 'approved')
        if old is not None and old != approved:
            raise ValueError('decision approval is immutable; changed scope requires checked owner-authorized supersession (not implemented)')
        require_authority(db, approval['authority'])
        prior = one(rows, 'started', request_id)
        if prior:
            if prior['retry_reason'] != retry_reason:
                raise ValueError('exact decision retry intent changed')
            commit(db, target, legacy, owner)
            return {**prior, 'status': 'already-prepared', 'model_start_authorized': False}
        if any(r['value'].get('attempt') == request_id for r in rows):
            raise ValueError('request identity conflicts with retained decision history')
        if reassessment.plan(original, plan['approval']) != plan:
            raise ValueError('current decision plan changed')
        chosen = set(plan['transfer']['selection']['oracle_ids'])
        for row in db.execute("SELECT entity_id,payload_json FROM events WHERE entity_type=? AND event_type='approved'", (ENTITY,)):
            other = json.loads(row['payload_json'])
            if row['entity_id'] != owner and chosen & set(other['plan']['transfer']['selection']['oracle_ids']):
                raise ValueError('historical Oracle decision budget already retained; checked owner-authorized supersession required (not implemented)')
        starts = [r['value'] for r in rows if r['kind'] == 'started']
        if len(starts) >= approval['max_attempts']:
            raise ValueError('approved decision attempt budget exhausted; spend cannot reset')
        if starts:
            last = starts[-1]
            terminal = one(rows, 'finished', last['attempt'])
            if terminal is None or terminal['status'] != 'transport-failed':
                raise ValueError('prior decision is pending or semantically terminal; no automatic reconsideration')
            if one(rows, 'resource-released', last['attempt']) is None:
                return {'status': 'held', 'reason': 'prior decision process ownership is retained'}
            if not isinstance(retry_reason, str) or not 1 <= len(retry_reason.strip()) <= 2000:
                raise ValueError('new decision retry requires an explicit bounded reason')
        elif retry_reason is not None:
            raise ValueError('initial decision cannot claim a retry')
        if staging.config(target)['paused'] or store.leasing_paused(db):
            return {'status': 'held', 'reason': 'global or optimistic starts paused'}
        if not fleet.available(db, {'model': 1}, authority=approval['authority'], background=True):
            return {'status': 'held', 'reason': 'shared background model capacity occupied'}
        decision_job = receipt.job(plan, request_id)
        token = 'reassessment-' + request_id
        identity = {'stage': f'optimistic-reassessment:{Path(database).resolve()}:{owner}', 'attempt': token,
                    'host': platform.node(), 'executor': plan['workflow_commit']}
        reservation = fleet.reserve(db, token, identity, {'model': 1},
                                    authority=approval['authority'], background=True)
        start = {'attempt': request_id, 'number': len(starts) + 1, 'retry_reason': retry_reason,
                 'job': decision_job, 'job_digest': staging.digest(decision_job), 'reservation': reservation}
        record(db, owner, 'approved', approved)
        record(db, owner, 'started', start)
        commit(db, target, legacy, owner)
        return {**start, 'status': 'prepared', 'model_start_authorized': False,
                'requires': 'register exact trusted executor process before starting the decision'}


def current(db, legacy, database, owner, attempt):
    rows = events(db, owner)
    approved = one(rows, 'approved')
    require_scope(approved, legacy, database)
    start = one(rows, 'started', attempt)
    if start is None or start['job'] != receipt.job(approved['plan'], attempt):
        raise ValueError('decision attempt/job is not the exact retained start')
    if start['job_digest'] != staging.digest(start['job']):
        raise ValueError('decision job digest changed')
    return rows, approved, start


def register(legacy, database, owner, attempt, runner, *, authenticated_host):
    receipt.check_identity(runner)
    with pair(legacy, database) as (db, target):
        rows, approved, start = current(db, legacy, database, owner, attempt)
        if (runner['host'] != authenticated_host or runner['executor'] != approved['plan']['workflow_commit']):
            raise ValueError('runner is not the authenticated executor')
        value = {'attempt': attempt, 'runner': runner}
        if one(rows, 'registered', attempt) is not None:
            record(db, owner, 'registered', value)
            commit(db, target, legacy, owner)
            return {'status': 'already-registered', 'model_start_authorized': False}
        if one(rows, 'finished', attempt) is not None:
            raise ValueError('terminal decision cannot register another runner')
        require_authority(db, approved['budget']['authority'])
        reserved = fleet.records(db).get(start['reservation']['token'])
        if reserved is None or reserved['reservation'] != start['reservation'] or reserved['release'] is not None:
            raise ValueError('decision no longer has its active exact fleet reservation')
        if staging.config(target)['paused'] or store.leasing_paused(db):
            return {'status': 'held', 'reason': 'global or optimistic starts paused'}
        if reassessment.plan(approved['transfer_plan'], approved['plan']['approval']) != approved['plan']:
            raise ValueError('decision source changed before model registration')
        record(db, owner, 'registered', value)
        commit(db, target, legacy, owner)
        return {'status': 'registered', 'model_start_authorized': True, 'job': start['job']}


def release(db, owner, start, proof):
    saved = fleet.records(db).get(start['reservation']['token'])
    if saved is None or saved['reservation'] != start['reservation']:
        raise ValueError('decision fleet owner changed')
    value = fleet.release(db, start['reservation']['token'], start['reservation']['owner'],
                          {'stopped': True, 'evidence': json.dumps(proof, sort_keys=True)})
    record(db, owner, 'resource-released', {'attempt': start['attempt'], 'release': value})


def finish(legacy, database, owner, attempt, payload, proof, *, authenticated_host):
    """Accept a trusted receipt or failure; semantic rejection remains terminal."""
    with pair(legacy, database) as (db, target):
        rows, approved, start = current(db, legacy, database, owner, attempt)
        registered = one(rows, 'registered', attempt)
        if registered is None:
            raise ValueError('decision has no registered trusted runner')
        runner = registered['runner']
        receipt.check_attestation(start, runner, payload, proof, authenticated_host=authenticated_host)
        terminal = one(rows, 'finished', attempt)
        if terminal is not None:
            if terminal['payload'] != payload or terminal['proof'] != proof:
                raise ValueError('terminal decision receipt cannot be replaced')
            commit(db, target, legacy, owner)
            return terminal
        if [r['value']['attempt'] for r in rows if r['kind'] == 'started'][-1] != attempt:
            raise ValueError('receipt belongs to a stale decision attempt')
        if not isinstance(payload, dict) or set(payload) != {'receipt', 'failure', 'usage'}:
            raise ValueError('transport must supply exact receipt/failure/usage fields')
        telemetry = receipt.telemetry(payload['usage'])
        if telemetry and any(r['kind'] == 'finished' and r['value']['usage']
                and r['value']['usage']['thread_id'] == telemetry['thread_id'] for r in rows):
            raise ValueError('decision usage thread already belongs to another retained attempt')
        outcome, error = None, None
        if payload['receipt'] is not None:
            if payload['failure'] is not None or proof['no_child_started']:
                raise ValueError('completed model receipt lacks its observed model process')
            receipt.check_receipt(start, approved['plan'], runner, payload['receipt'])
            try:
                outcome = reassessment.validate(approved['transfer_plan'], approved['plan'], payload['receipt']['result'])
                status = outcome['status']
            except (ValueError, KeyError, TypeError) as caught:
                status, error = 'proposal-rejected', str(caught)[:2000]
        else:
            failure = payload['failure']
            if (not isinstance(failure, dict) or set(failure) != {'kind', 'reason'}
                    or failure['kind'] not in {'transport', 'invalid-result'}
                    or not isinstance(failure['reason'], str) or not 1 <= len(failure['reason'].strip()) <= 2000):
                raise ValueError('failed transport requires an exact bounded failure reason')
            status = 'transport-failed' if failure['kind'] == 'transport' else 'proposal-rejected'
            error = failure['reason']
        terminal = {'attempt': attempt, 'status': status, 'payload': payload, 'proof': proof,
                    'outcome': outcome, 'error': error, 'usage': telemetry, 'admission_authorized': False}
        record(db, owner, 'finished', terminal)
        if proof['stopped']:
            release(db, owner, start, proof)
        commit(db, target, legacy, owner)
        return terminal


def complete_resource(legacy, database, owner, attempt, proof, *, authenticated_host):
    with pair(legacy, database) as (db, target):
        rows, _, start = current(db, legacy, database, owner, attempt)
        terminal, registered = one(rows, 'finished', attempt), one(rows, 'registered', attempt)
        if terminal is None or registered is None:
            raise ValueError('resource completion requires the retained terminal decision')
        receipt.check_attestation(start, registered['runner'], terminal['payload'], proof, authenticated_host=authenticated_host)
        if not proof['stopped']:
            raise ValueError('decision owned process cleanup remains unknown')
        release(db, owner, start, proof)
        commit(db, target, legacy, owner)
        return {'status': 'released', 'attempt': attempt}


def cancel_prepared(legacy, database, owner, attempt, *, authority, reason):
    """Cancel only before any registration/start grant; consume the old attempt."""
    if not isinstance(reason, str) or not 1 <= len(reason.strip()) <= 2000:
        raise ValueError('prepared decision cancellation requires a bounded reason')
    with pair(legacy, database) as (db, target):
        rows, approved, start = current(db, legacy, database, owner, attempt)
        require_authority(db, authority)
        if authority != approved['budget']['authority'] or one(rows, 'registered', attempt) is not None:
            raise ValueError('cannot cancel a registered decision or change its exact authority')
        proof = {'contract': 'card-reassessment-never-registered-v1', 'attempt': attempt,
                 'job_digest': start['job_digest'], 'authority': authority,
                 'stopped': True, 'evidence': 'same locked authoritative ledger has no registration or model-start grant'}
        terminal = {'attempt': attempt, 'status': 'transport-failed',
            'payload': {'receipt': None, 'failure': {'kind': 'transport', 'reason': reason}, 'usage': None},
            'proof': proof, 'outcome': None, 'error': reason, 'usage': None, 'admission_authorized': False}
        record(db, owner, 'finished', terminal)
        release(db, owner, start, proof)
        commit(db, target, legacy, owner)
        return terminal


def status(legacy, owner):
    with closing(reassessment.intake.readonly(Path(legacy))) as db:
        rows = events(db, owner)
        starts = [r['value'] for r in rows if r['kind'] == 'started']
        attempts = [{**s, 'terminal': one(rows, 'finished', s['attempt']),
                     'released': one(rows, 'resource-released', s['attempt']) is not None} for s in starts]
        return {'owner': owner, 'attempts': attempts, 'consumed_attempts': len(starts),
                'usage': usage.totals([a['terminal']['usage'] if a['terminal'] else None for a in attempts]),
                'admission_authorized': False}


def _admission_component():
    policy = ModuleType("card_agent_optimistic_reassessment_admission")
    """Fresh reassessment grants through the existing durable historical transfer.

    Only trusted orchestration may supply the explicit disposition. Model content
    alone is never an admission receipt. No model, claim deletion or budget reset.
    """

    from contextlib import closing
    import json
    from pathlib import Path
    import re

    import card_agent_fleet_resources as fleet
    import card_agent_optimistic as staging
    import card_agent_optimistic_cutover as cutover
    import card_agent_optimistic_intake as intake
    reassessment = content.REASSESSMENT
    receipt = content.RECEIPT
    transport = sys.modules[__name__]
    import card_agent_optimistic_transfer as transfer
    import card_agent_store as store

    CONTRACT = 'card-optimistic-reassessment-admission-v1'
    RELEASED = 'optimistic-reassessment-serialization-released'


    def retained(db, database, owner, attempt):
        legacy = db.execute('PRAGMA database_list').fetchone()[2]
        rows, approved, start = transport.current(db, legacy, database, owner, attempt)
        registered = transport.one(rows, 'registered', attempt)
        terminal = transport.one(rows, 'finished', attempt)
        released = transport.one(rows, 'resource-released', attempt)
        if (registered is None or terminal is None or released is None
                or terminal['status'] != 'proposal-validated' or terminal['error'] is not None
                or terminal['payload']['receipt'] is None or terminal['payload']['failure'] is not None
                or terminal['proof']['no_child_started'] is not False
                or [r['value']['attempt'] for r in rows if r['kind'] == 'started'][-1] != attempt):
            raise ValueError('admission requires the latest authenticated accepted and released decision')
        runner = registered['runner']
        transport.require_authority(db, approved['budget']['authority'])
        if runner['executor'] != approved['plan']['workflow_commit']:
            raise ValueError('reassessment runner differs from its retained approval')
        receipt.check_attestation(start, runner, terminal['payload'], terminal['proof'],
                                  authenticated_host=runner['host'])
        receipt.check_receipt(start, approved['plan'], runner, terminal['payload']['receipt'])
        resource = fleet.records(db).get(start['reservation']['token'])
        if (resource is None or resource['reservation'] != start['reservation']
                or resource['release'] is None or released != {'attempt': attempt, 'release': resource['release']}):
            raise ValueError('reassessment resource release lost exact ownership evidence')
        if (resource['release']['token'] != start['reservation']['token']
                or resource['release']['owner'] != start['reservation']['owner']
                or resource['release']['quiescence']['stopped'] is not True):
            raise ValueError('reassessment resource release changed its exact owner')
        proof = json.loads(resource['release']['quiescence']['evidence'])
        receipt.check_attestation(start, runner, terminal['payload'], proof,
                                  authenticated_host=runner['host'])
        if proof['stopped'] is not True:
            raise ValueError('reassessment owned processes remain live or unknown')
        binding = {'contract': CONTRACT, 'owner': owner, 'attempt': attempt,
            'plan_digest': approved['plan']['plan_digest'],
            'events': {r['kind']: {'id': r['id'], 'digest': staging.digest(r['value'])} for r in rows
                       if r['kind'] == 'approved' or r['value'].get('attempt') == attempt}}
        return approved, terminal, binding


    def exclusive_keys(jobs):
        return sorted({'oracle:' + c['oracle_id'] for j in jobs for c in j['cards']} |
                      {'serialization:' + s for j in jobs for s in j['claims']['serialized_boundaries']})


    def require_available(db, target, jobs, lineage):
        related = set(lineage)
        for job in jobs:
            if job['dependencies']:
                raise ValueError('reassessment prerequisites must already be incorporated')
            for key, _ in store.job_requirement_rows(job):
                row = db.execute('SELECT job_id FROM claims WHERE claim_key=?', (key,)).fetchone()
                if row and row[0] not in related:
                    raise ValueError('reassessment grant overlaps foreign legacy claim: ' + key)
                if db.execute('SELECT 1 FROM owner_reservations WHERE claim_key=?', (key,)).fetchone():
                    raise ValueError('reassessment grant overlaps retained legacy reservation: ' + key)
        for key in exclusive_keys(jobs):
            if target.execute('SELECT 1 FROM reservations WHERE key=?', (key,)).fetchone():
                raise ValueError('reassessment exclusive grant overlaps staging owner: ' + key)


    def prepare(legacy, database, owner, attempt, decision):
        """Read-only manifest, then pass its exact value to transfer.apply()."""
        with closing(intake.readonly(legacy)) as db, closing(intake.readonly(database)) as target:
            db.execute('BEGIN')
            target.execute('BEGIN')
            approved, terminal, binding = retained(db, database, owner, attempt)
            plan = approved['transfer_plan']
            transfer.disposition(decision, plan)
            if decision['authority'] != approved['budget']['authority']:
                raise ValueError('new editor allowance must retain the exact decision authority')
            outcome = reassessment.validate(plan, approved['plan'], terminal['payload']['receipt']['result'])
            if outcome != terminal['outcome'] or not outcome['jobs']:
                raise ValueError('accepted reassessment grants changed before admission')
            jobs = outcome['jobs']
            require_available(db, target, jobs, plan['selection']['lineage_jobs'])
            intake.require_room(target, jobs)
            value = {'contract': transfer.CONTRACT, 'plan': plan, 'disposition': decision,
                'lineage': transfer.source_jobs(db, plan),
                'inputs': {'source_digest': plan['source']['snapshot']['sha256'],
                           'catalog_inputs': approved['plan']['catalog_inputs']},
                'jobs': jobs, 'owner': owner, 'database': str(Path(database).resolve()),
                'legacy': str(Path(legacy).resolve()), 'reassessment': binding}
            return {**value, 'manifest_digest': transfer.manifest_digest(value)}


    def regenerate(value):
        if 'migration' in value:
            return MIGRATION.prepare(value['migration']['plan'], value['migration']['approval'])
        binding = value['reassessment']
        if binding.get('contract') != CONTRACT:
            raise ValueError('unknown reassessment admission contract')
        return prepare(value['legacy'], value['database'], value['owner'], binding['attempt'], value['disposition'])


    def reservation(value):
        """Typed transfer exception; the ordinary card-only canary API stays strict."""
        jobs, owner = value['jobs'], value['owner']
        if not re.fullmatch(r'optimistic-canary-[a-z0-9-]{1,64}', owner) or not 1 <= len(jobs) <= 4:
            raise ValueError('bounded reassessment requires one to four exact packets')
        cards = [c['oracle_id'] for j in jobs for c in j['cards']]
        serialized = [s for j in jobs for s in j['claims']['serialized_boundaries']]
        if len(serialized) != len(set(serialized)):
            raise ValueError('reassessment serialized boundary requires one packet owner')
        for job in jobs:
            staging.contract.parse_job(job)
            if job['job_kind'] not in {'parsed-consumer', 'compiler-cluster', 'typed-foundation'} or job['dependencies']:
                raise ValueError('reassessment requires independently implementable current-base packets')
        if (len(cards) != len(set(cards)) or sorted(cards) != value['plan']['selection']['oracle_ids']
                or len({j['job_id'] for j in jobs}) != len(jobs)
                or any(j['base_ref'] != value['plan']['destination']['config']['base'] for j in jobs)):
            raise ValueError('reassessment fence differs from complete exact-base lineage')
        return {'contract': cutover.CONTRACT, 'database': str(Path(value['legacy']).resolve()), 'owner': owner,
                'base': jobs[0]['base_ref'], 'cards': sorted(cards),
                'jobs': {j['job_id']: staging.digest(j) for j in jobs},
                'exclusive_keys': exclusive_keys(jobs), 'transfer_digest': value['manifest_digest']}


    def require_retained(db, value):
        if 'migration' in value:
            from card_agent_optimistic_reassessment_migration import require_retained as migrated
            migrated(db, value)
        _, terminal, binding = retained(db, value['database'], value['owner'], value['reassessment']['attempt'])
        if binding != value['reassessment'] or terminal['outcome']['jobs'] != value['jobs']:
            raise ValueError('transferred reassessment lost its authenticated exact grants')
        fence = reservation(value)
        for key in fence['exclusive_keys']:
            if key.startswith('serialization:') and released_boundary(db, value, key):
                continue
            row = db.execute('SELECT owner,expires_epoch,reason FROM owner_reservations WHERE claim_key=?', (key,)).fetchone()
            if (not row or row['owner'] != value['owner'] or row['expires_epoch'] is not None
                    or row['reason'] != cutover.CONTRACT + ':' + staging.digest(fence)):
                raise ValueError('reassessment exclusive reservation changed: ' + key)
            actual = db.execute('SELECT * FROM claims WHERE claim_key=?', (key,)).fetchone()
            expected = next((r for r in value['lineage']['claims'] if r['claim_key'] == key), None)
            if (dict(actual) if actual else None) != expected:
                raise ValueError('reassessment retained exclusive claim changed: ' + key)


    def settlement_identity(target, settled):
        """Validate the stored terminal boundary against immutable published evidence."""
        import card_agent_optimistic_publication as publication
        import card_agent_publish as publisher
        import card_agent_reports as reports
        batch = settled['batch']
        rows = target.execute("SELECT payload FROM history WHERE kind='batch-settled' "
            "AND json_extract(payload,'$.batch')=?", (batch,)).fetchall()
        row = target.execute('SELECT status,manifest FROM batches WHERE id=?', (batch,)).fetchone()
        if (len(rows) != 1 or json.loads(rows[0][0]) != settled or row is None or row['status'] != 'settled'
                or [p['job']['job_id'] for p in json.loads(row['manifest'])['packets']] != settled['packets']):
            raise ValueError('serialization release requires exact settled batch membership')
        value = settled['binding']
        database = str(Path(target.execute('PRAGMA database_list').fetchone()[2]).resolve())
        if (value['database'] != database or value['proof']['batch_id'] != batch
                or value['proof']['delivery_commit'] != settled['next_base']
                or [p['job_id'] for p in value['proof']['handoff']['candidate_lineage']] != settled['packets']):
            raise ValueError('serialization release settlement differs from published handoff')
        receipt = publication.verify_bound_receipt(value, settled['ledger'])
        _, path = publisher.paths(Path(settled['ledger']), value)
        if receipt is None or reports.describe(path) != settled['publication']:
            raise ValueError('serialization release requires immutable published evidence')
        return {'batch': batch, 'settlement_digest': staging.digest(settled),
                'publication_digest': settled['publication']['sha256']}


    def released_boundary(db, value, key):
        rows = db.execute("SELECT payload_json FROM events WHERE entity_type='optimistic-canary' "
            "AND entity_id=? AND event_type=?", (value['owner'], RELEASED)).fetchall()
        matching = [json.loads(r[0]) for r in rows if key in json.loads(r[0])['keys']]
        if not matching:
            return False
        if len(matching) != 1:
            raise ValueError('duplicate immutable serialized-boundary release')
        saved = matching[0]
        with closing(intake.readonly(value['database'])) as target:
            row = target.execute("SELECT payload FROM history WHERE kind='batch-settled' "
                "AND json_extract(payload,'$.batch')=?", (saved['batch'],)).fetchone()
            if row is None:
                raise ValueError('serialized release lost its settlement')
            settled = json.loads(row[0])
            expected = release_record(target, value, settled)
            if saved != expected:
                raise ValueError('serialized release differs from exact published settlement')
        return True


    def release_record(target, value, settled):
        reservation(value)  # Single packet owner per serialized key, even across batches.
        selected = [j for j in value['jobs'] if j['job_id'] in settled['packets']]
        keys = sorted(k for k in exclusive_keys(selected) if k.startswith('serialization:'))
        identity = settlement_identity(target, settled)
        transfer.require_admitted(target, value)
        manifest = json.loads(target.execute('SELECT manifest FROM batches WHERE id=?', (settled['batch'],)).fetchone()[0])
        packets = {p['job']['job_id']: p['job'] for p in manifest['packets']}
        if any(packets.get(j['job_id']) != j for j in selected):
            raise ValueError('settled serialization owner differs from its exact admitted assignment')
        return {**identity, 'manifest_digest': value['manifest_digest'], 'keys': keys}


    def release_settled(db, target, settled):
        """Called only within publication settlement's legacy→staging writer locks.

        Legacy event/delete commit together after staging settlement. A crash after
        the staging commit retains the reservation; settlement replay completes it.
        """
        if not db.in_transaction or not target.in_transaction:
            raise ValueError('serialization release requires both settlement writer boundaries')
        for row in db.execute("SELECT payload_json FROM events WHERE entity_type='optimistic-canary' AND event_type=?", (transfer.INTENDED,)):
            value = json.loads(row[0])
            if ('reassessment' not in value or value['database'] != str(Path(target.execute('PRAGMA database_list').fetchone()[2]).resolve())
                    or not set(settled['packets']) & {j['job_id'] for j in value['jobs']}):
                continue
            record = release_record(target, value, settled)
            if not record['keys']:
                continue
            old = [json.loads(r[0]) for r in db.execute("SELECT payload_json FROM events WHERE entity_type='optimistic-canary' "
                "AND entity_id=? AND event_type=?", (value['owner'], RELEASED))]
            same = [r for r in old if r['batch'] == settled['batch']]
            if same:
                if same != [record]:
                    raise ValueError('immutable serialization release changed')
                continue
            require_retained(db, value)
            for key in record['keys']:
                db.execute('DELETE FROM owner_reservations WHERE claim_key=? AND owner=?', (key, value['owner']))
            store.record_event(db, 'optimistic-canary', value['owner'], RELEASED, record)
    namespace = dict(locals())
    namespace.pop("policy")
    policy.__dict__.update(namespace)
    return policy

ADMISSION = _admission_component()

def _migration_component():
    policy = ModuleType("card_agent_optimistic_reassessment_migration")
    """Explicit cross-policy admission of an unchanged authenticated decision.

    Only quiescent older-generation history path claims may overlap. No old claim,
    assignment, provenance, model attempt or cost is changed.
    """
    from contextlib import closing
    import json
    from pathlib import Path

    import card_agent_optimistic as staging
    import card_agent_optimistic_intake as intake
    admission = ADMISSION
    reassessment = content.REASSESSMENT
    import card_agent_optimistic_transfer as transfer
    import card_agent_store as store

    CONTRACT = 'card-optimistic-reassessment-migration-v1'


    def historical(db, key, owner, authority):
        import card_agent_lane_claims as lane_claims
        import card_agent_claim_ready as claim_ready
        row = db.execute('SELECT * FROM jobs WHERE id=?', (owner,)).fetchone()
        member = db.execute('SELECT * FROM lane_jobs WHERE job_id=?', (owner,)).fetchone()
        lane = db.execute('SELECT * FROM pipeline_lanes WHERE id=?', (member['lane_id'],)).fetchone() if member else None
        claim = db.execute('SELECT * FROM claims WHERE claim_key=?', (key,)).fetchone()
        if (not key.startswith('path:') or row is None or member is None or member['role'] != 'history'
                or lane is None or lane['authority'] != authority or member['generation'] >= lane['generation']
                or claim is None or claim['job_id'] != owner or claim['claim_kind'] != 'path'
                or (key, 'path') not in set(store.job_requirement_rows(json.loads(row['job_json'])))):
            raise ValueError('overlap requires exact older-generation history path owner')
        transfer.planning.require_quiescent_jobs(db, [owner])
        if lane_claims.ready(db, row, authority) or claim_ready.ready(db, row, authority):
            raise ValueError('historical overlap owner remains executable')
        return {'key': key, 'owner': owner, 'claim': dict(claim), 'job_digest': staging.digest(dict(row)),
                'membership': dict(member)}


    def source(approved, terminal):
        original = approved['plan']
        current = reassessment.plan(approved['transfer_plan'], original['approval'])
        project = lambda p: {k: v for k, v in p.items() if k not in {'workflow_commit', 'plan_digest'}}
        if project(current) != project(original):
            raise ValueError('retained decision source/base/catalog/authority changed across executors')
        jobs = reassessment.contract.proposals(original, terminal['payload']['receipt']['result'],
            Path(approved['transfer_plan']['destination']['config']['repo']))
        if not jobs or jobs != terminal['outcome']['jobs']:
            raise ValueError('retained decision grants or execution profile changed across executors')
        return jobs, {'original_executor': original['workflow_commit'], 'executor': current['workflow_commit'],
                      'source_digest': staging.digest(project(current)), 'jobs_digest': staging.digest(jobs)}


    def plan(legacy, database, owner, attempt, disposition):
        """Read-only proposal, not admission or a renewed model budget."""
        with closing(intake.readonly(legacy)) as db, closing(intake.readonly(database)) as target:
            db.execute('BEGIN')
            target.execute('BEGIN')
            approved, terminal, receipt = admission.retained(db, database, owner, attempt)
            original = approved['transfer_plan']
            transfer.disposition(disposition, original)
            if disposition['authority'] != approved['budget']['authority']:
                raise ValueError('migration must retain exact decision authority')
            jobs, revalidation = source(approved, terminal)
            related = set(original['selection']['lineage_jobs'])
            overlaps = {}
            for job in jobs:
                if job['dependencies']:
                    raise ValueError('migration requires incorporated prerequisites')
                for key, _ in store.job_requirement_rows(job):
                    if db.execute('SELECT 1 FROM owner_reservations WHERE claim_key=?', (key,)).fetchone():
                        raise ValueError('migration cannot overlap a retained reservation: ' + key)
                    claim = db.execute('SELECT job_id FROM claims WHERE claim_key=?', (key,)).fetchone()
                    if claim and claim[0] not in related:
                        overlaps[key] = historical(db, key, claim[0], disposition['authority'])
            for key in admission.exclusive_keys(jobs):
                if target.execute('SELECT 1 FROM reservations WHERE key=?', (key,)).fetchone():
                    raise ValueError('migration exclusive identity/schema has a staging owner')
            intake.require_room(target, jobs)
            manifest = {'contract': transfer.CONTRACT, 'plan': original, 'disposition': disposition,
                'lineage': transfer.source_jobs(db, original),
                'inputs': {'source_digest': original['source']['snapshot']['sha256'],
                           'catalog_inputs': approved['plan']['catalog_inputs']},
                'jobs': jobs, 'owner': owner, 'database': str(Path(database).resolve()),
                'legacy': str(Path(legacy).resolve()), 'reassessment': receipt}
            value = {'contract': CONTRACT, 'status': 'approval-required', 'manifest': manifest,
                     'revalidation': revalidation, 'overlaps': [overlaps[k] for k in sorted(overlaps)],
                     'permissions': {'admission': False, 'model_start': False, 'claim_release': False}}
            return {**value, 'plan_digest': staging.digest(value)}


    def prepare(value, approval):
        """Bind explicit authority to the checked plan; transfer.apply owns writes."""
        if (value.get('contract') != CONTRACT or value.get('plan_digest') !=
                staging.digest({k: v for k, v in value.items() if k != 'plan_digest'})):
            raise ValueError('migration plan digest changed')
        if (not isinstance(approval, dict) or set(approval) != {'plan_digest', 'authority', 'approved_by', 'reason'}
                or approval['plan_digest'] != value['plan_digest']
                or approval['authority'] != value['manifest']['disposition']['authority']
                or any(not isinstance(approval[k], str) or not 1 <= len(approval[k].strip()) <= 2000
                       for k in ('authority', 'approved_by', 'reason'))):
            raise ValueError('migration requires explicit exact-plan current-authority approval')
        manifest = value['manifest']
        fresh = plan(manifest['legacy'], manifest['database'], manifest['owner'],
                     manifest['reassessment']['attempt'], manifest['disposition'])
        if fresh != value:
            raise ValueError('historical overlap or executor revalidation changed before approval')
        manifest = {**manifest, 'migration': {'plan': value, 'approval': approval}}
        return {**manifest, 'manifest_digest': transfer.manifest_digest(manifest)}


    def require_retained(db, value):
        migration = value['migration']
        plan = migration['plan']
        expected = {**plan['manifest'], 'migration': migration}
        expected['manifest_digest'] = transfer.manifest_digest(expected)
        if value != expected or plan['contract'] != CONTRACT or plan['plan_digest'] != staging.digest(
                {k: v for k, v in plan.items() if k != 'plan_digest'}):
            raise ValueError('migration lost exact immutable admission binding')
        for old in plan['overlaps']:
            if historical(db, old['key'], old['owner'], value['disposition']['authority']) != old:
                raise ValueError('historical overlapping path owner changed')
    namespace = dict(locals())
    namespace.pop("policy")
    policy.__dict__.update(namespace)
    return policy

MIGRATION = _migration_component()
