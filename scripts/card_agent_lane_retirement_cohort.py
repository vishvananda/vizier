"""Spend a fresh cohort reservation after a checked, permanent retirement.

This explicit transition opens no editor and moves no historical membership.
Ordinary intake still reviews fresh sources and acquires their global claims.
"""

from contextlib import closing
import json

import card_agent_lane_continuation as continuation
import card_agent_lane_retirement as retirement
import card_agent_lanes as lanes
import card_agent_store as store
import card_agent_worksets as intake
from card_agent_review import digest
from card_agent_semantic_gate import git
from card_agent_workset_refill import closure_boundary

CONTRACT = "card-lane-retirement-cohort-v1"
OPENED = "lane-retirement-cohort-opened"


def _events(db, lane_id, kind):
    return db.execute("SELECT * FROM events WHERE entity_type='lane' AND entity_id=? AND event_type=? ORDER BY id",
                      (lane_id, kind)).fetchall()


def _source_receipt(db, source_id):
    """DB-only source history comparison after discovery's artifact/Git checks."""
    from card_agent_foundation_intake import records
    return {**intake.supersession.snapshot(db, source_id),
            'attempts': retirement.rows(db, 'SELECT * FROM attempts WHERE job_id=? ORDER BY id', (source_id,)),
            'validations': retirement.rows(db, 'SELECT v.* FROM validations v JOIN candidates c ON c.id=v.candidate_id '
                'WHERE c.job_id=? ORDER BY v.id', (source_id,)),
            'supersessions': retirement.rows(db, 'SELECT * FROM job_supersessions WHERE job_id=?', (source_id,)),
            'foundation_decisions': [row for row in records(db) if row['source_id'] == source_id]}


def _retained_claims(claims, members, audit):
    current = {row['job_id'] for row in members if row['generation'] == audit['generation']}
    expected = [{'claim_key': row['claim_key'], 'job_id': row['owner'], 'claim_kind': 'oracle'}
                for row in audit['claims'] if row['disposition'] == 'retain-oracle']
    return ([row for row in claims if row['job_id'] in current] == expected
            and all(row['claim_kind'] == 'oracle' for row in claims))


def require_reserved_generation(db, lane_id, generation, retired):
    """A fence alone cannot resolve a retirement, including in later descendants."""
    failed = json.loads(retired['payload_json'])
    opened = [row for row in _events(db, lane_id, OPENED)
              if json.loads(row['payload_json']).get('retirement_event_id') == retired['id']]
    if len(opened) != 1:
        raise ValueError('retired lane cannot resume or admit an unreserved fresh cohort')
    value = json.loads(opened[0]['payload_json'])
    saved = lanes.lane(db, lane_id)
    budget = db.execute("SELECT * FROM events WHERE id=? AND entity_type='canary' AND entity_id=? AND event_type=?",
                        (value.get('budget_event_id'), saved['authority'], continuation.BUDGET)).fetchone()
    if (value.get('contract') != CONTRACT or value.get('retirement_digest') != failed['retirement_digest']
            or value.get('authority') != saved['authority'] or value.get('lane_id') != lane_id
            or value.get('previous_generation') != failed['fenced_generation']
            or value.get('generation') != failed['fenced_generation'] + 1
            or generation < value['generation'] or not budget or budget['id'] >= retired['id']):
        raise ValueError('retirement fresh-cohort receipt changed its exact fenced boundary')
    reservations = _events(db, lane_id, continuation.RESERVED)
    previous_base = value['base_commit']
    pins = value['source_digests']
    for current in range(value['generation'], generation + 1):
        matches = [row for row in reservations if json.loads(row['payload_json']).get('generation') == current]
        if len(matches) != 1:
            raise ValueError('retired lane descendant lacks its own cohort reservation')
        row, reservation = matches[0], json.loads(matches[0]['payload_json'])
        if (reservation.get('authority') != saved['authority'] or reservation.get('lane_id') != lane_id
                or reservation.get('budget_event_id') != budget['id']
                or reservation.get('previous_generation') != current - 1):
            raise ValueError('retirement descendant reservation changed its authority or source pins')
        if reservation.get('settled_cohort_contract') is not None:
            from card_agent_lane_settled_admission import CONTRACT as SETTLED, require_transition
            if current == value['generation'] or reservation['settled_cohort_contract'] != SETTLED:
                raise ValueError('retirement opening cannot be replaced by a settled cohort')
            prior = {'id': lane_id, 'authority': saved['authority'], 'generation': current - 1,
                     'base_commit': previous_base, 'source_digests': pins}
            next_scope = {**prior, 'generation': current, 'base_commit': reservation['base_commit'],
                          'source_digests': reservation['source_digests']}
            manifest = require_transition(db, db.execute('PRAGMA database_list').fetchone()[2],
                                          saved['authority'], prior, next_scope, reservation)
            if manifest['boundary']['retirement'] != dict(retired):
                raise ValueError('settled cohort changed its retirement ancestor')
            pins = reservation['source_digests']
        elif reservation.get('terminal_cohort_contract') is not None:
            from card_agent_lane_terminal_cohort import CONTRACT as TERMINAL, require_transition
            if current == value['generation'] or reservation['terminal_cohort_contract'] != TERMINAL:
                raise ValueError('retirement opening cannot be replaced by a terminal packet')
            prior = {'id': lane_id, 'authority': saved['authority'], 'generation': current - 1,
                     'base_commit': previous_base, 'source_digests': pins}
            next_scope = {**prior, 'generation': current, 'base_commit': reservation['base_commit'],
                          'source_digests': reservation['source_digests']}
            require_transition(db, db.execute('PRAGMA database_list').fetchone()[2],
                               saved['authority'], prior, next_scope, reservation)
            if reservation['source_digests'] != pins:
                raise ValueError('terminal cohort changed retirement descendant source pins')
        elif reservation.get('source_digests') != pins:
            raise ValueError('retirement descendant changed its reserved source pins')
        elif current == value['generation']:
            if row['id'] != value.get('reservation_event_id') or reservation != {
                    key: item for key, item in value.items() if key != 'reservation_event_id'}:
                raise ValueError('retirement opening lost its exact cohort reservation')
        else:
            published = db.execute("SELECT p.*,b.epoch_id,b.delivery_commit,b.status AS build_status,e.status AS epoch_status "
                "FROM lane_publications p JOIN epoch_builds b ON b.id=p.build_id JOIN epochs e ON e.id=b.epoch_id "
                "WHERE p.token=?", (reservation.get('publication_token'),)).fetchone()
            event = db.execute('SELECT * FROM events WHERE id=?', (reservation.get('publication_event_id'),)).fetchone()
            if (not published or published['lane_id'] != lane_id or published['generation'] != current - 1
                    or published['status'] != 'published' or published['build_status'] != 'accepted'
                    or published['epoch_status'] != 'completed' or not event
                    or event['entity_type'] != 'lane' or event['entity_id'] != lane_id or event['event_type'] != 'lane-published'
                    or any(reservation.get(key) != published[column] for key, column in (
                        ('receipt_digest', 'receipt_digest'), ('build_id', 'build_id'), ('epoch_id', 'epoch_id'),
                        ('delivery_commit', 'delivery_commit')))
                    or json.loads(event['payload_json']) != {'token': published['token'], 'generation': current - 1,
                        'delivery_commit': published['delivery_commit'], 'receipt_digest': published['receipt_digest']}
                    or reservation.get('previous_base') != previous_base):
                raise ValueError('retired lane descendant requires its own completed publication')
        previous_base = reservation['base_commit']
    if saved['base_commit'] != previous_base or saved['source_digests'] != pins:
        raise ValueError('retirement descendant changed its reserved baseline or source pins')
    return value


def _boundary(db, lane_id, generation, authority, retired, audit):
    saved = lanes.require_lane(db, lane_id, generation, authority, include_paused=True)
    lanes._parent(db, authority)  # A local pause is required; a global pause grants no admission.
    value = json.loads(retired['payload_json'])
    if (generation != value['fenced_generation'] or value['generation'] + 1 != generation
            or audit['lane_id'] != lane_id or audit['authority'] != authority
            or audit['generation'] != value['generation'] or audit['epoch_id'] != value['epoch_id']
            or saved['phase'] != 'parked' or not saved['pause_reason']
            or any(saved[key] is not None for key in ('active_epoch_id', 'ready_build_id', 'ready_proof_json'))):
        raise ValueError('fresh retirement cohort requires its exact empty fenced generation')
    if lanes.live_lane_leases(db, lane_id) or db.execute(
            "SELECT 1 FROM lane_publications WHERE lane_id=? AND status='leased'", (lane_id,)).fetchone():
        raise ValueError('retired lineage still has a live process lease or publisher')
    if db.execute('SELECT 1 FROM lane_jobs WHERE lane_id=? AND generation=? UNION ALL '
                  'SELECT 1 FROM lane_epochs WHERE lane_id=? AND generation=?', (lane_id, generation) * 2).fetchone():
        raise ValueError('retirement fence generation is not empty')
    members = retirement.rows(db, 'SELECT * FROM lane_jobs WHERE lane_id=? ORDER BY job_id', (lane_id,))
    ids = [row['job_id'] for row in members]
    marks = ','.join('?' for _ in ids)
    jobs = retirement.rows(db, f'SELECT * FROM jobs WHERE id IN ({marks}) ORDER BY id', ids)
    if any(row['status'] in {'proposed', 'queued', 'blocked-base', 'candidate-unverified',
                            'verification-failed', 'verified-candidate'} for row in jobs):
        raise ValueError('retirement cannot conceal queued or unsettled historical work')
    source = db.execute('SELECT c.status,ec.disposition,ec.result_json,e.status FROM candidates c '
        'JOIN epoch_candidates ec ON ec.candidate_id=c.id JOIN epochs e ON e.id=ec.epoch_id '
        'WHERE c.id=? AND e.id=?', (audit['selected_candidate_id'], audit['epoch_id'])).fetchone()
    blocked = next((row for row in jobs if row['id'] == audit['blocked_job_id']), None)
    if (not source or tuple(source) != ('retired', 'abandoned',
            store.canonical_json({'retirement_digest': value['retirement_digest']}), 'retired')
            or not blocked or blocked['status'] != 'retired'):
        raise ValueError('retirement lost its terminal candidate, epoch or repair disposition')
    claims = retirement.rows(db, f'SELECT * FROM claims WHERE job_id IN ({marks}) ORDER BY claim_key', ids)
    if not _retained_claims(claims, members, audit):
        raise ValueError('retired lineage changed its retained Oracle tombstones or released ownership')
    abandoned = db.execute("SELECT * FROM events WHERE entity_type='epoch' AND entity_id=? AND event_type=? "
                           'ORDER BY id DESC LIMIT 1', (audit['epoch_id'], retirement.ABANDONED)).fetchone()
    pending = db.execute("SELECT * FROM events WHERE entity_type='epoch' AND entity_id=? AND event_type='epoch-repair-admitted' "
                        'ORDER BY id DESC LIMIT 1', (audit['epoch_id'],)).fetchone()
    if (not abandoned or not pending or pending['id'] != audit['admission_event_id']
            or json.loads(abandoned['payload_json']) != {'contract': retirement.contract.POLICY, 'lane_id': lane_id,
                'generation': audit['generation'], 'admission_event_id': pending['id'],
                'manifest_digest': audit['manifest_digest'], 'retirement_digest': value['retirement_digest']}):
        raise ValueError('retired repair admission was reopened or lost its exact closure')
    builds = retirement.rows(db, 'SELECT * FROM epoch_builds WHERE epoch_id=? ORDER BY id', (audit['epoch_id'],))
    if any(row['status'] != 'failed' or row['delivery_commit'] for row in builds) or db.execute(
            'SELECT 1 FROM lane_publications WHERE lane_id=? AND generation=?', (lane_id, audit['generation'])).fetchone() or db.execute(
            "SELECT 1 FROM events WHERE entity_type='epoch-build' AND event_type LIKE 'publication-%' "
            'AND entity_id IN (SELECT id FROM epoch_builds WHERE epoch_id=?)', (audit['epoch_id'],)).fetchone():
        raise ValueError('retired epoch acquired a build or publication intent')
    return {'lane': saved, 'retirement': dict(retired), 'closure': dict(abandoned), 'admission': dict(pending),
            'jobs': jobs, 'members': members, 'claims': claims, 'builds': builds,
            'attempts': retirement.rows(db, f'SELECT * FROM attempts WHERE job_id IN ({marks}) ORDER BY id', ids)}


def open_fresh(database, lane_id, generation, authority, repo):
    """Open one new reserved cohort; generation names the empty retirement fence."""
    from card_agent_foundation_intake import discover
    from card_agent_workset_batch import card_capacity
    with closing(store.connect(database)) as db:
        db.execute('BEGIN')
        saved = lanes.lane(db, lane_id)
        retired = next((row for row in reversed(_events(db, lane_id, retirement.APPLIED))
                        if json.loads(row['payload_json'])['fenced_generation'] == generation), None)
        if retired is None:
            raise ValueError('fresh cohort requires an applied retirement for this exact generation')
        if saved['authority'] != authority:
            raise ValueError('wrong retirement cohort authority')
        if saved['generation'] != generation:
            lanes._parent(db, authority)
            opened = require_reserved_generation(db, lane_id, saved['generation'], retired)
            return {'status': 'already-opened', **opened}
        failed = json.loads(retired['payload_json'])
        audit = retirement.retained_audit(db, failed['retirement_digest'])
        boundary = _boundary(db, lane_id, generation, authority, retired, audit)
        remaining = continuation.budget(db, authority)
        budget = db.execute('SELECT * FROM events WHERE id=?', (remaining['budget_event_id'],)).fetchone()
        charged = [] if budget is None else json.loads(budget['payload_json'])['generations']
        charged += [json.loads(row['payload_json']) for row in _events(db, lane_id, continuation.RESERVED)]
        if not budget or budget['id'] >= retired['id'] or not any(
                (row['lane_id'], row['generation']) == (lane_id, audit['generation']) for row in charged):
            raise ValueError('retirement requires its original pre-retirement cohort charge')
        if not remaining['remaining_epochs']:
            return {'status': 'target-reserved', **remaining}
        parent = lanes._parent(db, authority)
        config = json.loads(parent['config_json'])
        base = parent['current_base']
        if git(repo, 'rev-parse', 'HEAD') != config.get('workflow_commit'):
            raise ValueError('fresh retirement cohort requires the approved executor pin')
        lanes._accepted_base(db, parent, base)
        lanes.require_published_descendant(db, saved['base_commit'], base)
        lanes._sources(db, saved['source_digests'])
        found = discover(db, base, repo, lane_id=lane_id, generation=generation)
        capacity = card_capacity(db, lane_id=lane_id, generation=generation)
        fresh = [row for row in found if row['status'] in {'reviewable', 'owner-conflict'}
                 and lanes.job_membership(db, row['source_id']) is None
                 and not db.execute('SELECT 1 FROM card_worksets WHERE source_id=? OR implementation_job_id=?',
                                    (row['source_id'], row['source_id'])).fetchone()]
        ready = []
        for row in sorted(fresh, key=lambda item: item['source_id']):
            if row['status'] != 'reviewable' or not 0 < len(row.get('cards', [])) <= capacity:
                continue
            try:
                retirement.repair.require_quiescent_jobs(db, [row['source_id']])
            except ValueError:
                continue
            ready.append(row['source_id'])
            if len(ready) == 4:
                break
        if not ready:
            return {'status': 'waiting-fresh-capacity' if fresh else 'source-pool-exhausted',
                    'lane_id': lane_id, 'generation': generation, **remaining}
        discovery = closure_boundary(db, base, lane_id, generation)
        sources = {source_id: _source_receipt(db, source_id) for source_id in ready}
        db.rollback()
        with db:
            db.execute('BEGIN IMMEDIATE')
            current_parent = lanes._parent(db, authority)
            current = lanes.lane(db, lane_id)
            if current['generation'] != generation:
                opened = require_reserved_generation(db, lane_id, current['generation'], retired)
                return {'status': 'already-opened', **opened}
            current_retired = db.execute('SELECT * FROM events WHERE id=?', (retired['id'],)).fetchone()
            if (current_parent['current_base'] != base or current_parent['config_json'] != parent['config_json']
                    or not current_retired or _boundary(db, lane_id, generation, authority, current_retired, audit) != boundary
                    or closure_boundary(db, base, lane_id, generation) != discovery
                    or any(_source_receipt(db, source_id) != value for source_id, value in sources.items())):
                return {'status': 'waiting-fresh-boundary', 'lane_id': lane_id, 'generation': generation}
            lanes._accepted_base(db, current_parent, base)
            lanes.require_published_descendant(db, saved['base_commit'], base)
            lanes._sources(db, saved['source_digests'])
            remaining = continuation.budget(db, authority)
            if not remaining['remaining_epochs']:
                return {'status': 'target-reserved', **remaining}
            value = {'contract': CONTRACT, 'authority': authority, 'lane_id': lane_id,
                'previous_generation': generation, 'generation': generation + 1,
                'retirement_event_id': retired['id'], 'retirement_digest': failed['retirement_digest'],
                'previous_base': saved['base_commit'], 'base_commit': base,
                'source_digests': saved['source_digests'], 'workflow_commit': config['workflow_commit'],
                'budget_event_id': remaining['budget_event_id'], 'discovered_sources': ready,
                'source_boundary_digest': digest(discovery), 'implementation_authorized': False}
            reservation = store.record_event(db, 'lane', lane_id, continuation.RESERVED, value)
            store.record_event(db, 'lane', lane_id, OPENED, {**value, 'reservation_event_id': reservation})
            db.execute("UPDATE pipeline_lanes SET generation=generation+1,base_commit=?,phase='planning',pause_reason='',updated_at=? "
                       'WHERE id=? AND generation=?', (base, store.now(), lane_id, generation))
            lanes.require_lane(db, lane_id, generation + 1, authority)
            return {'status': 'next-cohort', 'lane': lanes.lane(db, lane_id), **continuation.budget(db, authority)}
