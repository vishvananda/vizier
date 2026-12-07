"""Checked, card-only canary fence shared with the legacy admission policy."""

from contextlib import closing
import json
from pathlib import Path
import re

import card_agent_contract as contract
import card_agent_foundation_family as foundation_family
import card_agent_legacy_release as release
import card_agent_optimistic as staging
import card_agent_serialized_admission as serialized
import card_agent_store as store

CONTRACT = 'card-optimistic-canary-reservation-v1'


def reservation(database, jobs, owner, *, admissions=()):
    """The fence's value for `jobs`; `admissions` are staging's unspent operator approvals of serialized
    boundary claims (`card_agent_serialized_admission.approvals`), or None to re-derive an admitted fence."""
    if not re.fullmatch(r'optimistic-canary-[a-z0-9-]{1,64}', owner):
        raise ValueError('use a distinct optimistic-canary owner')
    if not 1 <= len(jobs) <= 4:
        raise ValueError('reserve one to four implementation packets')
    for job in jobs:
        contract.parse_job(job)
        # A family foundation is card work with an open grant; a reviewed Route B/C contract is not.
        if job['job_kind'] not in {'parsed-consumer', 'compiler-cluster'} and not foundation_family.applies(job):
            raise ValueError('first canary excludes foundation/schema work')
        if job['dependencies']:
            raise ValueError('canary prerequisites must already be in the base')
        # A serialized boundary claim enters under a large-model foundation profile by policy, or under an
        # operator approval; a Luna packet's claim is refused (design/serialized-boundary-admission.md).
        if admissions is not None:
            serialized.require_admission(job, admissions)
    cards = [c['oracle_id'] for j in jobs for c in j['cards']]
    if (len(cards) != len(set(cards)) or len({j['job_id'] for j in jobs}) != len(jobs)
            or len({j['base_ref'] for j in jobs}) != 1):
        raise ValueError('canary requires disjoint identities on one exact base')
    return {'contract': CONTRACT, 'database': str(Path(database).resolve()), 'owner': owner,
            'base': jobs[0]['base_ref'], 'cards': sorted(cards),
            'jobs': {j['job_id']: staging.digest(j) for j in jobs}}


def reserve(database, jobs, owner, *, admissions=()):
    """Fence before staging admission. Never transfer or overwrite ownership."""
    reservation(database, jobs, owner, admissions=admissions)
    # Do not initialize a missing legacy DB or change its schema.
    if not Path(database).is_file():
        raise ValueError('legacy coordinator must already exist')
    with closing(store.connect(Path(database))) as db, db:
        db.execute('BEGIN IMMEDIATE')
        return reserve_in_transaction(db, database, jobs, owner, admissions=admissions)


def reserve_in_transaction(db, database, jobs, owner, *, admissions=()):
    """Reuse the exact fence under a caller's durable admission intent boundary."""
    if not db.in_transaction:
        raise ValueError('canary reservation requires a writer transaction')
    main = next(row[2] for row in db.execute('PRAGMA database_list') if row[1] == 'main')
    if not main or Path(main).resolve() != Path(database).resolve():
        raise ValueError('canary reservation transaction belongs to another database')
    value = reservation(database, jobs, owner, admissions=admissions)
    prior = db.execute("SELECT payload_json FROM events WHERE entity_type='optimistic-canary' "
                       "AND entity_id=? AND event_type='canary-reserved'", (owner,)).fetchone()
    if prior:
        if json.loads(prior[0]) != value:
            raise ValueError('canary owner is already bound to different assignments')
        require(db, value)
        return value
    for oracle in value['cards']:
        card = db.execute('SELECT implementation_status FROM card_identities WHERE oracle_id=?', (oracle,)).fetchone()
        if not card or card[0] == 'verified':
            raise ValueError('canary needs a known unimplemented identity: ' + oracle)
        # Deliberately conservative: even terminal/planned assignments need
        # an explicit migration, not this new-cohort-only reservation path.
        # card_agent_legacy_release is that migration: a job it released owns nothing.
        kept, released = release.unreleased(db, 'job_id')
        if db.execute('SELECT 1 FROM job_cards WHERE oracle_id=?' + kept, (oracle, *released)).fetchone():
            raise ValueError('card already has legacy assignment history: ' + oracle)
        key = 'oracle:' + oracle
        if (db.execute('SELECT 1 FROM claims WHERE claim_key=?' + kept, (key, *released)).fetchone()
                or db.execute('SELECT 1 FROM owner_reservations WHERE claim_key=?', (key,)).fetchone()):
            raise ValueError('card already has an owner: ' + oracle)
    stamp = store.now()
    for oracle in value['cards']:
        db.execute('INSERT INTO owner_reservations(claim_key,owner,reason,expires_epoch,created_at,updated_at) '
                   'VALUES(?,?,?,NULL,?,?)', ('oracle:' + oracle, owner,
                   CONTRACT + ':' + staging.digest(value), stamp, stamp))
    store.record_event(db, 'optimistic-canary', owner, 'canary-reserved', value)
    return value


def require(db, value):
    if value.get('discovery') is True or value.get('cardless') is True:
        # A discovery fix or a migration assigns no card, so no canary reservation exists to check: its fence
        # only binds the packet to this resource coordinator (card_agent_discovery_planner.fence,
        # card_agent_migration_planner.fence).
        if value.get('cards') != [] or not isinstance(value.get('jobs'), dict) or len(value['jobs']) != 1:
            raise ValueError('a card-less fence must bind exactly one card-less packet')
        return
    original = value.get('reservation', value)
    if effective_fence(db, original) != value:
        raise ValueError('canary fence was superseded; stop stale assignment starts')
    if 'transfer_digest' in original:
        from card_agent_optimistic_transfer import require_fence
        require_fence(db, original)
    kept, released = release.unreleased(db, 'job_id')
    # A released packet's cards left the fence (card_agent_optimistic_release); the rest keep the original reason.
    for oracle in value['cards']:
        row = db.execute('SELECT owner,expires_epoch,reason FROM owner_reservations WHERE claim_key=?',
                         ('oracle:' + oracle,)).fetchone()
        if (not row or row['owner'] != value['owner'] or row['expires_epoch'] is not None
                or row['reason'] != CONTRACT + ':' + staging.digest(original)):
            raise ValueError('canary reservation changed; stop new starts')
        if ('transfer_digest' not in original and
                db.execute('SELECT 1 FROM claims WHERE claim_key=?' + kept, ('oracle:' + oracle, *released)).fetchone()):
            raise ValueError('legacy claim overlaps the canary')


def effective_fence(db, original):
    saved = db.execute("SELECT payload_json FROM events WHERE entity_type='optimistic-canary' "
                       "AND entity_id=? AND event_type='canary-reserved'", (original['owner'],)).fetchone()
    if not saved or json.loads(saved[0]) != original:
        raise ValueError('canary original reservation evidence changed')
    current = original
    corrected, rebases = set(), set()
    for row in db.execute("SELECT event_type,payload_json FROM events WHERE entity_type='optimistic-canary' "
                          "AND entity_id=? AND event_type IN ('canary-superseded','canary-released') ORDER BY id",
                          (original['owner'],)):
        event = json.loads(row[1])
        if event['previous_digest'] != staging.digest(current):
            raise ValueError('canary successor chain differs from its original fence')
        if row[0] == 'canary-released':
            current = released_fence(original, current, event)
            continue
        change = event['supersession']
        # A rebase (card_agent_optimistic_rebase) moves the same assignment to a new base; it is not the
        # lineage's one assignment correction, so a corrected packet may still be rebased, and a rebased one
        # corrected, but neither twice.
        rebased = change.get('rebase')
        if change['predecessor'] in (rebases if rebased else corrected):
            raise ValueError('canary lineage has already used its one assignment correction'
                             if not rebased else 'canary lineage has already been rebased once')
        (rebases if rebased else corrected).add(change['successor'])
        if change['predecessor'] in corrected:
            rebases.add(change['successor'])   # the correction's successor keeps the lineage's rebase right
        elif change['predecessor'] in rebases:
            corrected.add(change['successor'])
        old = json.loads(change['previous']['job'])
        staging.successor_job(old, change['job'], review_base=change.get('review_base'), rebase=rebased)
        jobs = dict(current['jobs'])
        if (jobs.get(change['predecessor']) != staging.digest(old)
                or change['successor'] in jobs or change['successor'] != change['job']['job_id']
                or change['successor_digest'] != staging.digest(change['job'])):
            raise ValueError('canary successor assignment evidence changed')
        jobs.pop(change['predecessor'])
        jobs[change['successor']] = change['successor_digest']
        expected = {**original, 'jobs': jobs, 'cards': current['cards'], 'reservation': original}
        if event['fence'] != expected:
            raise ValueError('canary successor changed its reserved cohort')
        current = expected
    return current


def released_fence(original, current, event):
    """The fence after an owner released one queued packet of the cohort, and with it that packet's cards."""
    value = event.get('release')
    jobs = dict(current['jobs'])
    if (not isinstance(value, dict) or jobs.pop(value.get('job_id'), None) != value.get('job_digest')
            or not isinstance(value.get('cards'), list) or not set(value['cards']) <= set(current['cards'])):
        raise ValueError('canary release names a packet or cards its fence does not hold')
    expected = {**original, 'jobs': jobs, 'cards': sorted(set(current['cards']) - set(value['cards'])),
                'reservation': original}
    if event.get('fence') != expected:
        raise ValueError('canary release changed its reserved cohort')
    return expected


def supersede(database, predecessor, successor, reason, *, candidate=None, review_base=None, rebase=None):
    """Keep legacy ownership fixed while appending a checked assignment revision."""
    with closing(staging.connect(database)) as target:
        fences = [json.loads(r[0]) for r in target.execute(
            "SELECT payload FROM history WHERE kind='legacy-canary-fence' ORDER BY id DESC")]
    if not fences:
        return staging.supersede(
            database, predecessor, successor, reason,
            candidate=candidate, review_base=review_base, rebase=rebase)
    value = next((f for f in fences if predecessor in f['jobs']), None)
    if value is None:
        raise ValueError('predecessor lacks a retained live canary fence')
    if 'transfer_digest' in value:
        raise ValueError('transferred assignment correction needs a new checked allowance; cannot reset its editor budget')
    legacy = Path(value['database'])
    if not legacy.is_file():
        raise ValueError('legacy coordinator unavailable for assignment correction')
    with closing(store.connect(legacy)) as db, db:
        db.execute('BEGIN IMMEDIATE')
        require(db, value)
        with closing(staging.connect(database)) as target, target:
            target.execute('BEGIN IMMEDIATE')
            row = target.execute('SELECT digest FROM packets WHERE id=?', (predecessor,)).fetchone()
            if not row or row[0] != value['jobs'][predecessor]:
                raise ValueError('predecessor differs from its exact live fence')
            result = staging.supersede_in_transaction(
                target, predecessor, successor, reason,
                candidate=candidate, review_base=review_base, rebase=rebase)
            jobs = dict(value['jobs'])
            jobs.pop(predecessor)
            jobs[successor['job_id']] = staging.digest(successor)
            original = value.get('reservation', value)
            updated = {**original, 'jobs': jobs, 'cards': value['cards'], 'reservation': original}
            store.record_event(db, 'optimistic-canary', value['owner'], 'canary-superseded',
                               {'previous_digest': staging.digest(value), 'fence': updated,
                                'supersession': result, 'staging_database': str(Path(database).resolve())})
            staging.record(target, 'legacy-canary-fence', updated)
        # SQLite files remain separate. If the legacy commit fails after the
        # staging commit, check_start rejects the uncommitted successor fence.
    return result


def admit(database, legacy, owner, job):
    if not Path(legacy).is_file():
        raise ValueError('legacy coordinator must already exist')
    with closing(store.connect(Path(legacy))) as db, db:
        db.execute('BEGIN IMMEDIATE')
        saved = db.execute("SELECT payload_json FROM events WHERE entity_type='optimistic-canary' "
                           "AND entity_id=? AND event_type='canary-reserved'", (owner,)).fetchone()
        if not saved:
            raise ValueError('reserve the exact canary before admission')
        value = effective_fence(db, json.loads(saved[0]))
        if value['jobs'].get(job['job_id']) != staging.digest(job):
            raise ValueError('assignment differs from the reserved canary')
        require(db, value)
        identity = staging.admit(database, job)
        with closing(staging.connect(database)) as target, target:
            staging.record(target, 'legacy-canary-fence', value)
        return identity


def check_start(database, identity):
    """Recheck a recorded live fence; plain staging remains an offline test API."""
    with closing(staging.connect(database)) as db:
        row = db.execute('SELECT digest FROM packets WHERE id=?', (identity,)).fetchone()
        fences = [json.loads(r[0]) for r in db.execute(
            "SELECT payload FROM history WHERE kind='legacy-canary-fence' ORDER BY id DESC")]
    relevant = next((f for f in fences if identity in f['jobs']), None)
    if relevant is None:
        if fences:
            raise ValueError('live canary packet lacks a reservation')
        return
    if not row or row[0] != relevant['jobs'][identity]:
        raise ValueError('live canary assignment changed')
    legacy = Path(relevant['database'])
    if not legacy.is_file():
        raise ValueError('legacy coordinator unavailable; do not start')
    with closing(store.connect(legacy)) as db:
        require(db, relevant)
