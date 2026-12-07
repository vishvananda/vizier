"""Release the cards the retired route abandoned, so staging may admit them.

While both routes ran, any card an old job named belonged to the old route:
staging intake excluded it, its claims blocked a packet for it, and the legacy
fence refused to reserve it ("even terminal/planned assignments need an explicit
migration"). This is that migration. It deletes and rewrites nothing. One owner
approved event names the exact jobs that no longer own their cards, and the
guards read it. A job is releasable only where the old route could never finish
it; a delivered, reviewed or leased job is refused, and so is a verified card.
"""
from contextlib import closing
import hashlib
import json
from pathlib import Path
import re

import card_agent_contract as contract
import card_agent_store as store

CONTRACT = 'card-legacy-release-v1'
ENTITY = 'legacy-release'
RELEASED = 'assignments-released'
# Where the retired route left a job it would never finish. None delivered a card.
ABANDONED = frozenset({'investigated', 'needs_review', 'needs_foundation', 'superseded', 'failed', 'retired',
                       'split', 'queued', 'verified-candidate'})
MAX_JOBS = 900  # each guard names every released job in one SQL statement


def released_jobs(db) -> set[str]:
    """Every job an owner has released. Guards treat these as owning nothing."""
    jobs = set()
    for (payload,) in db.execute('SELECT payload_json FROM events WHERE entity_type=? AND event_type=? ORDER BY id',
                                 (ENTITY, RELEASED)):
        value = json.loads(payload)
        if value.get('contract') != CONTRACT or not isinstance(value.get('jobs'), list):
            raise ValueError('legacy release record is malformed')
        jobs.update(value['jobs'])
    return jobs


def unreleased(db, column: str = 'id') -> tuple[str, tuple]:
    """SQL fragment and arguments that keep only rows whose job still owns its cards."""
    jobs = sorted(released_jobs(db))
    if not jobs:
        return '', ()
    return f" AND {column} NOT IN ({','.join('?' for _ in jobs)})", tuple(jobs)


def approval(value):
    if (not isinstance(value, dict) or set(value) != {'sets', 'approved_by', 'reason', 'owner'}
            or not isinstance(value['sets'], list) or not value['sets'] or sorted(set(value['sets'])) != value['sets']
            or any(not isinstance(code, str) or contract.SET_CODE.fullmatch(code) is None for code in value['sets'])
            or any(not isinstance(value[key], str) or not 1 <= len(value[key].strip()) <= 2000
                   for key in ('approved_by', 'reason'))
            or not isinstance(value['owner'], str) or not re.fullmatch(r'legacy-release-[a-z0-9-]{1,57}', value['owner'])):
        raise ValueError('legacy release needs sorted set codes, an approver, a reason and a fresh legacy-release owner')


def plan(db, sets) -> dict:
    """What a release of `sets` would cover, and what it must leave alone."""
    marks = ','.join('?' for _ in sets)
    already = released_jobs(db)
    # The guards name a job's cards two ways (its assignment rows and its job document); cover both.
    rows = db.execute(
        'SELECT DISTINCT j.id, j.status, c.oracle_id, i.name, i.implementation_status FROM jobs j JOIN ('
        "SELECT job_id, oracle_id FROM job_cards UNION SELECT j2.id, json_extract(v.value,'$.oracle_id') "
        "FROM jobs j2, json_each(j2.job_json,'$.cards') v) c ON c.job_id=j.id "
        'JOIN card_identities i ON i.oracle_id=c.oracle_id '
        f'JOIN card_sets s ON s.oracle_id=c.oracle_id WHERE s.set_code IN ({marks}) ORDER BY j.id, c.oracle_id',
        tuple(sets)).fetchall()
    held = {}  # a card one live or delivered job names stays with the old route entirely
    for job, status, oracle, name, identity in rows:
        if identity != 'verified' and status not in ABANDONED:
            held[oracle] = f'{name}: job {job} is {status}'
    jobs, cards = set(), {}
    for job, status, oracle, name, identity in rows:
        if identity == 'verified' or oracle in held or job in already:
            continue
        jobs.add(job)
        cards[oracle] = name
    if len(jobs) > MAX_JOBS:
        raise ValueError('legacy release exceeds its bound')
    return {'jobs': sorted(jobs), 'cards': dict(sorted(cards.items(), key=lambda item: item[1])),
            'held': sorted(held.values()), 'already_released': len(already)}


def apply(legacy, value) -> dict:
    approval(value)
    if not Path(legacy).is_file():
        raise ValueError('legacy coordinator must already exist')
    with closing(store.connect(Path(legacy))) as db, db:
        db.execute('BEGIN IMMEDIATE')
        if db.execute('SELECT 1 FROM events WHERE entity_type=? AND entity_id=?', (ENTITY, value['owner'])).fetchone():
            raise ValueError('legacy release owner was already used')
        # Nothing may be working on the old route while its assignments are released.
        active = db.execute("SELECT id FROM jobs WHERE status IN ('leased','validating','running') LIMIT 1").fetchone()
        if active:
            raise ValueError('the old route still has live work: ' + active[0])
        planned = plan(db, value['sets'])
        if not planned['jobs']:
            raise ValueError('no abandoned assignment is left to release in these sets')
        record = {'contract': CONTRACT, 'approval': value, 'jobs': planned['jobs'],
                  'cards': sorted(planned['cards']),
                  'digest': hashlib.sha256(json.dumps([planned['jobs'], sorted(planned['cards'])],
                                                      separators=(',', ':')).encode()).hexdigest()}
        store.record_event(db, ENTITY, value['owner'], RELEASED, record)
        return {'status': 'released', 'jobs': len(record['jobs']), 'cards': len(record['cards']),
                'held': planned['held'], 'digest': record['digest']}
