"""Bounded serial-cohort approval and exact replay; never dispatch model work.

Campaign intent charges actual cards and one cohort before intake.apply. An
interrupted intent must replay unchanged, even if it can no longer be admitted.
All source/grant/fence admission remains owned by optimistic_intake.

Each campaign event is validated when it is appended and folded into a ledger
row in the same transaction, so a tick reads that row, not the history. Events
written past the ledger are folded with the same checks; `replay` validates
the whole history and backs the audit.
"""

from contextlib import closing
import hashlib
import json
from pathlib import Path
import re
import sqlite3

import card_agent_optimistic as staging
import card_agent_optimistic_campaign_schema as schema
import card_agent_optimistic_intake as intake
import card_agent_optimistic_publication as publication
import card_agent_store as store

CONTRACT = 'card-optimistic-campaign-v1'
ENTITY = 'optimistic-campaign'
APPROVED = 'campaign-approved'
INTENDED = 'campaign-cohort-intended'
COMPLETED = 'campaign-cohort-completed'
# An intent whose intake never reserved anything and can no longer apply. On 2026-09-20 cohort 10 was planned
# harvest-only by a runtime whose apply() recomputed it as an ordinary selection; it failed before reserving, the
# staging base then moved, and the campaign retried that immutable intent on every tick and admitted nothing else.
WITHDRAWN = 'campaign-cohort-withdrawn'


ROLLING_KEYS = {'planner', 'in_flight_packets'}
MAX_TOTAL_CARDS, MAX_COHORTS = 64000, 8000


def approval(value):
    required = {'sets', 'max_total_cards', 'max_cohorts', 'owner_prefix', 'approved_by', 'reason'}
    if not isinstance(value, dict) or not required <= set(value) or set(value) - required - ROLLING_KEYS:
        raise ValueError('campaign requires exact sets, total card/cohort bounds, owner prefix, approver and reason')
    # A rolling campaign admits the next cohort while earlier ones are still in
    # flight, up to a packet bound, instead of waiting for each to settle.
    if 'planner' in value and value['planner'] not in intake.PLANNERS[1:]:
        raise ValueError('campaign planner is unknown')
    if 'in_flight_packets' in value and (type(value['in_flight_packets']) is not int
                                         or not 1 <= value['in_flight_packets'] <= 64):
        raise ValueError('rolling campaign requires a bounded in-flight packet count')
    intake.packets._approval({'sets': value['sets'], 'max_cards': 16,
                             'approved_by': value['approved_by'], 'reason': value['reason']})
    # Sanity bounds, not a budget: one campaign may cover the whole corpus,
    # about 32,000 cards. They were 16,000 and 1,000 while each tick replayed
    # every retained manifest; the ledger keeps tick cost flat.
    if (type(value['max_total_cards']) is not int or not 2 <= value['max_total_cards'] <= MAX_TOTAL_CARDS or
            type(value['max_cohorts']) is not int or not 1 <= value['max_cohorts'] <= MAX_COHORTS or
            not isinstance(value['owner_prefix'], str) or
            not re.fullmatch('optimistic-canary-[a-z0-9-]{1,57}', value['owner_prefix'])):
        raise ValueError('campaign requires bounded cards/cohorts and a fresh optimistic-canary owner prefix')


def history(db, prefix, after=0, limit=-1):
    rows = db.execute('SELECT id,event_type,payload_json FROM events WHERE entity_type=? AND entity_id=? AND id>? '
                      'ORDER BY id LIMIT ?', (ENTITY, prefix, after, limit)).fetchall()
    return [(event_id, kind, json.loads(payload)) for event_id, kind, payload in rows]  # parsed after the read


def pages(db, prefix, size=64):
    """The whole history a page at a time, so no read holds the coordinator for all of it."""
    after = 0
    while rows := history(db, prefix, after, size):
        yield from rows
        after = rows[-1][0]


def require_binding(value, database):
    approval(value['approval'])
    if value['contract'] != CONTRACT or value['database'] != str(Path(database).resolve()):
        raise ValueError('campaign staging binding changed')


def check_intent(value, approval_digest, prefix, event, number, charged):
    manifest = event['manifest']
    cards = [c['oracle_id'] for j in manifest['inputs']['jobs'] for c in j['cards']]
    expected_approval = {'sets': value['approval']['sets'], 'max_cards': min(16, value['approval']['max_total_cards']-charged),
                         'approved_by': value['approval']['approved_by'], 'reason': value['approval']['reason']}
    if (event['number'] != number or event['approval_digest'] != approval_digest
            or event['manifest_digest'] != staging.digest(manifest) or event['cards'] != sorted(cards)
            or not 1 <= len(cards) <= expected_approval['max_cards'] or len(cards) != len(set(cards))
            or manifest['contract'] != intake.CONTRACT or not 1 <= len(manifest['inputs']['jobs']) <= 4
            or manifest.get('planner') != value['approval'].get('planner')
            or manifest['owner'] != prefix+f'-{number:06d}' or manifest['approval'] != expected_approval
            or any(manifest[key] != value[key] for key in ('database', 'legacy', 'repo', 'snapshot'))
            or manifest['inputs']['source_digest'] != value['snapshot_sha256']):
        raise ValueError('campaign intent differs from immutable approval or charged budget')


def summary(intent):
    """What closing a validated intent needs, without its manifest."""
    manifest = intent['manifest']
    return {'manifest_digest': intent['manifest_digest'], 'cards': len(intent['cards']),
            'receipt': {'manifest_digest': intent['manifest_digest'], 'owner': manifest['owner'],
                        'jobs': {job['job_id']: staging.digest(job) for job in manifest['inputs']['jobs']},
                        'base': manifest['base'], 'source_digest': manifest['inputs']['source_digest']}}


def check_completion(event, intent):
    if event['manifest_digest'] != intent['manifest_digest']:
        raise ValueError('campaign completion differs from retained intent')
    if event['intake'] != intent['receipt']:
        raise ValueError('campaign completion lost its exact intake receipt')


def check_withdrawal(event, intent):
    if (event.get('manifest_digest') != intent['manifest_digest']
            or any(not isinstance(event.get(key), str) or not 1 <= len(event[key].strip()) <= 2000
                   for key in ('approved_by', 'reason'))):
        raise ValueError('campaign withdrawal differs from its retained intent')


def replay(db, database, prefix):
    """Validate the whole history, as every tick once did; returns the approval and its ledger row.

    Only the audit and a campaign's first ledger build run this. Its cost
    grows with every retained manifest, which is why tick reads the ledger.
    """
    approvals = [(row[0], json.loads(row[1])) for row in db.execute(
        'SELECT id,payload_json FROM events WHERE entity_type=? AND entity_id=? AND event_type=? ORDER BY id',
        (ENTITY, prefix, APPROVED)).fetchall()]
    if len(approvals) != 1:
        raise ValueError('campaign requires one retained explicit approval')
    approval_event, value = approvals[0]
    require_binding(value, database)
    approval_digest = staging.digest(value)
    intents, ids, completed, charged, last = [], [], {}, 0, None
    for event_id, kind, event in pages(db, prefix):
        last = event_id
        if kind == INTENDED:
            check_intent(value, approval_digest, prefix, event, len(intents)+1, charged)
            charged += len(event['cards'])
            intents.append(summary(event))
            ids.append(event_id)
        elif kind == COMPLETED:
            number = event['number']
            if number in completed or not 1 <= number <= len(intents):
                raise ValueError('campaign completion differs from retained intent')
            check_completion(event, intents[number-1])
            completed[number] = event
        elif kind == WITHDRAWN:
            number = event.get('number')
            if not intents or number != len(intents) or number in completed:
                raise ValueError('campaign withdrawal differs from its retained intent')
            check_withdrawal(event, intents[number-1])
            charged -= intents[number-1]['cards']  # nothing was admitted, so nothing is spent
            completed[number] = event
    if charged > value['approval']['max_total_cards'] or len(intents) > value['approval']['max_cohorts']:
        raise ValueError('campaign exceeded retained approval')
    if any(number not in completed for number in range(1, len(intents))):
        raise ValueError('campaign skipped an interrupted cohort intent')
    return value, {'prefix': prefix, 'approval_event': approval_event, 'approval_digest': approval_digest,
                   'cards_charged': charged, 'cohorts': len(intents), 'latest_intent': ids[-1] if ids else None,
                   'open_number': len(intents) if intents and len(intents) not in completed else None,
                   'last_event': last}


# The ledger: one row per campaign holding what its validated events fold to.
# Every campaign write validates its event against the row and updates it in
# the same transaction, so a tick reads one row instead of the history.
FIELDS = ('approval_event', 'approval_digest', 'cards_charged', 'cohorts', 'latest_intent', 'open_number', 'last_event')


def load(db, event_id, prefix, kind):
    row = db.execute('SELECT entity_type,entity_id,event_type,payload_json FROM events WHERE id=?',
                     (event_id,)).fetchone()
    if row is None or tuple(row)[:3] != (ENTITY, prefix, kind):
        raise ValueError('campaign ledger names an event its history lacks')
    return json.loads(row[3])


def latest(db, prefix):
    return db.execute('SELECT max(id) FROM events WHERE entity_type=? AND entity_id=?', (ENTITY, prefix)).fetchone()[0]


def stored(db, prefix):
    try:
        row = db.execute(f'SELECT prefix,{",".join(FIELDS)} FROM {schema.LEDGER} WHERE prefix=?', (prefix,)).fetchone()
    except sqlite3.OperationalError as error:
        if 'no such table' not in str(error):
            raise
        return None  # a coordinator no campaign write has touched since the ledger arrived
    return dict(zip(('prefix', *FIELDS), row)) if row else None


def fold(db, value, state, rows):
    """Validate events past the ledger exactly as replay would, and return the state they reach.

    Only an intent whose closing arrives here is loaded; nothing earlier is read.
    """
    state = dict(state)
    opened = {state['open_number']: state['latest_intent']} if state['open_number'] else {}
    intents = {}

    def intent(number):
        if opened[number] not in intents:
            intents[opened[number]] = summary(load(db, opened[number], state['prefix'], INTENDED))
        return intents[opened[number]]

    for event_id, kind, event in rows:
        if kind == APPROVED:
            raise ValueError('campaign requires one retained explicit approval')
        if kind == INTENDED:
            number = state['cohorts']+1
            check_intent(value, state['approval_digest'], state['prefix'], event, number, state['cards_charged'])
            state.update(cards_charged=state['cards_charged']+len(event['cards']), cohorts=number,
                         latest_intent=event_id)
            opened[number], intents[event_id] = event_id, summary(event)
        elif kind == COMPLETED:
            number = event['number']
            if number not in opened:  # already closed, or never intended
                raise ValueError('campaign completion differs from retained intent')
            check_completion(event, intent(number))
            del opened[number]
        elif kind == WITHDRAWN:
            number = event.get('number')
            if number != state['cohorts'] or number not in opened:
                raise ValueError('campaign withdrawal differs from its retained intent')
            check_withdrawal(event, intent(number))
            state['cards_charged'] -= intent(number)['cards']  # nothing was admitted, so nothing is spent
            del opened[number]
        state['last_event'] = event_id
    if (state['cards_charged'] > value['approval']['max_total_cards']
            or state['cohorts'] > value['approval']['max_cohorts']):
        raise ValueError('campaign exceeded retained approval')
    if set(opened) - {state['cohorts']}:
        raise ValueError('campaign skipped an interrupted cohort intent')
    state['open_number'] = state['cohorts'] if opened else None
    return state


def view(db, database, prefix):
    """The approval and current state: the ledger, plus any events written past it, validated.

    Writes nothing, so a read-only connection serves. A campaign without a
    ledger row is replayed in full.
    """
    state = stored(db, prefix)
    if state is None:
        return replay(db, database, prefix)
    value = load(db, state['approval_event'], prefix, APPROVED)
    if staging.digest(value) != state['approval_digest']:
        raise ValueError('campaign ledger approval changed')
    require_binding(value, database)
    top = latest(db, prefix)
    if top != state['last_event']:
        if top is None or top < state['last_event']:
            raise ValueError('campaign ledger is ahead of its history')
        state = fold(db, value, state, history(db, prefix, state['last_event']))
    return value, state


def current(db, database, prefix, snapshot=None):
    """Bring the ledger up to date inside the caller's write transaction.

    `snapshot` is a view validated before the lock was taken. Events never
    change, so only events written since it need folding under the lock.
    """
    schema.migrate(db)
    row = stored(db, prefix)
    if snapshot is not None and (row is None or row['last_event'] < snapshot[1]['last_event']):
        value, state = snapshot
        if latest(db, prefix) != state['last_event']:
            state = fold(db, value, state, history(db, prefix, state['last_event']))
    else:
        value, state = view(db, database, prefix)
    if state != row:
        save(db, state)
    return value, state


def save(db, state):
    db.execute(f'INSERT OR REPLACE INTO {schema.LEDGER}(prefix,{",".join(FIELDS)},updated_at) '
               f'VALUES(?,{",".join("?" for _ in FIELDS)},?)',
               (state['prefix'], *(state[key] for key in FIELDS), store.now()))


def append(db, value, state, kind, payload):
    """Record a campaign event only if the current ledger accepts it; fold it in the same transaction."""
    event = json.loads(store.canonical_json(payload))  # validate exactly what a reader will load
    folded = fold(db, value, state, [(None, kind, event)])
    event_id = store.record_event(db, ENTITY, state['prefix'], kind, payload)
    folded['last_event'] = event_id
    if kind == INTENDED:
        folded['latest_intent'] = event_id
    save(db, folded)
    return event_id, folded


def closing_event(db, prefix, intent_id, number):
    """The completion or withdrawal of one intent, read from the events after it."""
    for row in db.execute('SELECT payload_json FROM events WHERE entity_type=? AND entity_id=? AND id>? '
                          'AND event_type IN (?,?) ORDER BY id', (ENTITY, prefix, intent_id, COMPLETED, WITHDRAWN)):
        event = json.loads(row[0])
        if event.get('number') == number:
            return event
    return None


def synced(database, legacy, prefix):
    """Write the ledger when it is missing or behind; tick then reads one current row.

    A campaign from before the ledger is replayed once, from a read-only
    snapshot, so the writer lock is held only to fold what arrived since.
    """
    with closing(intake.readonly(legacy)) as db:
        top, row = latest(db, prefix), stored(db, prefix)
        if schema.ready(db) and (top is None or row is not None and row['last_event'] == top):
            return
        snapshot = None if top is None else view(db, database, prefix)
    with closing(store.connect(legacy)) as db, db:
        db.execute('BEGIN IMMEDIATE')
        schema.migrate(db)
        if snapshot is not None:
            current(db, database, prefix, snapshot)


def audit(database, legacy, prefix):
    """Replay the whole history and compare it with the ledger state a tick would read.

    Tick trusts the ledger row for everything before its last folded event,
    so this is what catches a row edited or written wrongly.
    """
    database, legacy = Path(database).resolve(), Path(legacy).resolve()
    with closing(intake.readonly(legacy)) as db:
        try:
            _, expected = replay(db, database, prefix)
        except ValueError as error:
            return {'status': 'invalid-history', 'error': str(error)}
        row = stored(db, prefix)
        if row is None:
            return {'status': 'missing', 'replay': expected}
        try:
            _, folded = view(db, database, prefix)
        except ValueError as error:
            return {'status': 'mismatch', 'error': str(error), 'ledger': row, 'replay': expected}
    differences = {key: {'ledger': folded[key], 'replay': expected[key]} for key in FIELDS if folded[key] != expected[key]}
    return {'status': 'mismatch' if differences else 'match', 'differences': differences,
            'unfolded_events': row['last_event'] != expected['last_event'], 'ledger': row, 'replay': expected}


def approve(database, legacy, repo, snapshot, value):
    approval(value)
    database, legacy, repo, snapshot = [Path(path).resolve() for path in (database, legacy, repo, snapshot)]
    if not database.is_file() or not legacy.is_file() or database == legacy:
        raise ValueError('campaign requires distinct existing coordinators')
    with snapshot.open('rb') as stream:
        checksum = hashlib.file_digest(stream, 'sha256').hexdigest()
    with closing(store.connect(legacy)) as db, db:
        db.execute('BEGIN IMMEDIATE')
        schema.migrate(db)
        with closing(intake.readonly(database)) as target:
            cfg = staging.config(target)
            if cfg['repo'] != str(repo):
                raise ValueError('campaign repository differs from staging')
            retained = {'contract': CONTRACT, 'database': str(database), 'legacy': str(legacy),
                        'repo': str(repo), 'snapshot': str(snapshot), 'snapshot_sha256': checksum,
                        'initial_base': cfg['base'], 'approval': value}
        prior = [json.loads(row[0]) for row in db.execute(
            'SELECT payload_json FROM events WHERE entity_type=? AND entity_id=? AND event_type=? ORDER BY id',
            (ENTITY, value['owner_prefix'], APPROVED))]
        if prior:
            if len(prior) != 1 or {k: v for k, v in prior[0].items() if k != 'initial_base'} != {
                    k: v for k, v in retained.items() if k != 'initial_base'}:
                raise ValueError('campaign approval is immutable; cannot reset or expand spend')
            return prior[0]
        store.record_event(db, ENTITY, value['owner_prefix'], APPROVED, retained)
        current(db, database, value['owner_prefix'])  # the ledger opens with the approval
        return retained


def settled(target, value):
    """Require settlement evidence for every leaf, not merely released status."""
    rows = {row['id']: dict(row) for row in target.execute('SELECT * FROM packets')}
    active = [key for key, row in rows.items() if row['status'] != 'released']
    if active:
        return {'status': 'held', 'reason': 'prior staging cohort is not settled', 'packets': sorted(active)}
    covered = set()
    last_base = value['initial_base']
    for raw in target.execute("SELECT payload FROM history WHERE kind='batch-settled' ORDER BY id"):
        receipt = json.loads(raw[0])
        batch = target.execute('SELECT status,manifest FROM batches WHERE id=?', (receipt['batch'],)).fetchone()
        binding = receipt['binding']
        identities = [p['job']['job_id'] for p in json.loads(batch['manifest'])['packets']] if batch else []
        if (not batch or batch['status'] != 'settled' or receipt['packets'] != identities
                or not set(identities) <= rows.keys() or binding['database'] != value['database']
                or binding['legacy_database'] != value['legacy']
                or binding['proof']['batch_id'] != receipt['batch']
                or binding['proof']['delivery_commit'] != receipt['next_base']):
            raise ValueError('prior cohort settlement binding changed')
        verified = publication.verify_bound_receipt(binding, Path(receipt['ledger']))
        if verified is None or verified['binding'] != binding:
            raise ValueError('prior cohort lacks verified retained publication')
        _, path = publication.publisher.paths(Path(receipt['ledger']), binding)
        if publication.reports.describe(path) != receipt['publication']:
            raise ValueError('prior cohort settlement publication artifact changed')
        covered.update(identities)
        last_base = receipt['next_base']
    successors = []
    for raw in target.execute("SELECT payload FROM history WHERE kind='packet-superseded' ORDER BY id"):
        event = json.loads(raw[0])
        old, new = rows[event['predecessor']], rows[event['successor']]
        if old['digest'] != event['predecessor_digest'] or new['digest'] != event['successor_digest']:
            raise ValueError('prior packet successor binding changed')
        staging.successor_job(json.loads(old['job']), json.loads(new['job']))
        successors.append((old['id'], new['id']))
    for _ in successors:
        covered.update(old for old, new in successors if new in covered)
    if set(rows) != covered:
        raise ValueError('released packets lack settled leaf lineage')
    if staging.config(target)['base'] != last_base:
        raise ValueError('staging base lacks the latest retained settlement boundary')
    return None


def room(target, value):
    """Rolling campaigns bound packets still being edited; lockstep ones wait to settle.

    A candidate waiting for integration no longer needs an editor, so it doesn't
    count; staging capacity still bounds everything retained."""
    limit = value['approval'].get('in_flight_packets')
    if limit is None:
        return settled(target, value)
    rows = [row[0] for row in target.execute("SELECT id FROM packets WHERE status IN ('queued','running')")]
    return bound(rows, limit, value['approval'].get('planner'))


def bound(editing, limit, planner):
    """What a rolling campaign may admit given the packets being edited: room, or nothing.

    A capability campaign reserves `COMPILED_IN_FLIGHT` of its bound for compiled-card consumer packets
    (`-ev-`) and gives the rest to foundation and other capability packets. Its room names both shares; the
    planner takes each kind up to its share and lends a share the other kind cannot use. This replaces a
    two-packet harvest allowance beyond the bound, which could not stop foundations filling the bound.
    """
    from card_agent_optimistic_capability import COMPILED_IN_FLIGHT
    free = limit - len(editing)
    if free <= 0:
        return {'status': 'held', 'reason': 'rolling campaign is at its in-flight packet bound',
                'in_flight': len(editing), 'limit': limit}
    if planner != 'capability':
        return None
    compiled = sum('-ev-' in identity for identity in editing)
    reserved = min(COMPILED_IN_FLIGHT, limit)
    return {'status': 'room', 'in_flight': len(editing), 'limit': limit,
            'slots': {'compiled': min(free, max(0, reserved - compiled)),
                      'other': min(free, max(0, limit - reserved - (len(editing) - compiled))), 'free': free}}


def withdraw(database, legacy, prefix, number, approved_by, reason):
    """Retire the pending cohort intent, by owner approval, when its intake never reserved anything.

    It rewrites nothing: the intent stays in the record and a withdrawal is
    recorded after it. An intake that reserved or admitted is refused, because
    its reservation is real and `tick` must finish it instead.
    """
    database, legacy = Path(database).resolve(), Path(legacy).resolve()
    with closing(store.connect(legacy)) as db, db:
        db.execute('BEGIN IMMEDIATE')
        value, state = current(db, database, prefix)
        if state['open_number'] is None or number != state['open_number']:
            raise ValueError('only the pending cohort intent can be withdrawn')
        intent = load(db, state['latest_intent'], prefix, INTENDED)
        owner = intent['manifest']['owner']
        if db.execute("SELECT 1 FROM events WHERE entity_type='optimistic-canary' AND entity_id=?", (owner,)).fetchone():
            raise ValueError('this intent reserved or admitted work; let the campaign finish it')
        event = {'number': number, 'manifest_digest': intent['manifest_digest'],
                 'approved_by': approved_by, 'reason': reason}
        if any(not isinstance(event[key], str) or not 1 <= len(event[key].strip()) <= 2000
               for key in ('approved_by', 'reason')):
            raise ValueError('a withdrawal needs an approver and a reason')
        append(db, value, state, WITHDRAWN, event)
    return {'status': 'withdrawn', 'cohort': number, 'owner': owner, 'cards_refunded': len(intent['cards'])}


def open_intents(database, legacy):
    """Every campaign's cohort intent that is opened and not yet closed, for `staging.advance_base`."""
    with closing(intake.readonly(legacy)) as db:
        prefixes = [row[0] for row in db.execute(
            'SELECT DISTINCT entity_id FROM events WHERE entity_type=? AND event_type=?', (ENTITY, APPROVED))]
        found = []
        for prefix in prefixes:
            _, state = view(db, database, prefix)
            if state['open_number'] is not None:
                found.append({'prefix': prefix, 'cohort': state['open_number']})
        return found


def status(database, legacy, prefix):
    with closing(intake.readonly(legacy)) as db:
        value, state = view(db, database, prefix)
        if value['legacy'] != str(Path(legacy).resolve()):
            raise ValueError('campaign legacy coordinator changed')
        pending = state['open_number']
        return {'approval': value, 'cards_charged': state['cards_charged'], 'cohorts_charged': state['cohorts'],
                'remaining_cards': value['approval']['max_total_cards']-state['cards_charged'],
                'remaining_cohorts': value['approval']['max_cohorts']-state['cohorts'],
                'pending_intent': load(db, state['latest_intent'], prefix, INTENDED) if pending else None,
                'completed_cohorts': [number for number in range(1, state['cohorts']+1) if number != pending]}


def tick(database, legacy, prefix, *, class_admission=True):
    """Admit the campaign's next cohort. The driver may turn class admission off, or on only on change.

    With `on-change`, the report names the class-input digest the campaign last swept and how many cards
    that sweep proved and admitted, so the operator can see a re-promotion start and finish.
    """
    result = _tick(database, legacy, prefix, class_admission=class_admission)
    if class_admission == 'on-change':
        from card_agent_capability_preparation import last_sweep
        sweep = last_sweep()
        if sweep is not None:
            result = {**result, 'class_sweep': sweep}
    return result


def _tick(database, legacy, prefix, *, class_admission=True):
    database, legacy = Path(database).resolve(), Path(legacy).resolve()
    if not database.is_file() or not legacy.is_file() or database == legacy:
        raise ValueError('campaign requires distinct existing coordinators')
    synced(database, legacy, prefix)
    # Decide and plan from read-only snapshots. Planning reads whole catalogs,
    # and the lanes parent fails if the legacy write lock is held that long.
    manifest = None
    with closing(intake.readonly(legacy)) as db:
        value, state = view(db, database, prefix)
        if value['legacy'] != str(legacy):
            raise ValueError('campaign legacy coordinator changed')
        with closing(intake.readonly(database)) as target:
            if store.leasing_paused(db) or staging.config(target)['paused']:
                return {'status': 'held', 'reason': 'global or staging intake paused'}
            if state['open_number'] is not None:
                intent_id = state['latest_intent']
                intent = load(db, intent_id, prefix, INTENDED)
            else:
                pending = schema.pending_intent(db, database)
                if pending:
                    return {'status': 'held', 'reason': 'an exact prior intake intent needs recovery', 'owner': pending}
                held = room(target, value)
                slots = held['slots'] if held and held['status'] == 'room' else None
                if held and slots is None:
                    return held
                remaining = value['approval']['max_total_cards']-state['cards_charged']
                if state['cohorts'] >= value['approval']['max_cohorts'] or remaining < 1:
                    return {'status': 'budget-exhausted', 'cards_charged': state['cards_charged'],
                            'cohorts_charged': state['cohorts']}
                number = state['cohorts']+1
                try:
                    manifest = intake.plan(database, legacy, Path(value['repo']), Path(value['snapshot']),
                        base=staging.config(target)['base'], owner=prefix+f'-{number:06d}',
                        approval={'sets': value['approval']['sets'], 'max_cards': min(16, remaining),
                                  'approved_by': value['approval']['approved_by'], 'reason': value['approval']['reason']},
                        planner=value['approval'].get('planner'), slots=slots,
                        retain_denials=True, class_admission=class_admission)
                except intake.packets.Held as waiting:
                    return waiting.report
                if manifest['inputs']['source_digest'] != value['snapshot_sha256']:
                    raise ValueError('campaign snapshot differs from retained approval')
    if manifest is not None:
        with closing(store.connect(legacy)) as db, db:
            db.execute('BEGIN IMMEDIATE')
            value, now = current(db, database, prefix)
            if now['cohorts'] != state['cohorts']:
                return {'status': 'held', 'reason': 'campaign intents changed while planning'}
            intent = {'number': number, 'approval_digest': staging.digest(value),
                      'manifest': manifest, 'manifest_digest': staging.digest(manifest),
                      'cards': sorted(c['oracle_id'] for j in manifest['inputs']['jobs'] for c in j['cards'])}
            intent_id, _ = append(db, value, now, INTENDED, intent)
    # Charge commits before intake takes its own legacy-then-staging writers.
    # The campaign plans every tick, so it retains proof denials (see card_agent_capability_preparation).
    # Apply reads the same denials, so the plan and its apply agree on which cards were denied.
    result = intake.apply(database, intent['manifest'], retain_denials=True)
    completion = {'number': intent['number'], 'manifest_digest': intent['manifest_digest'],
                  'intake': {k: v for k, v in result.items() if k != 'status'}}
    with closing(store.connect(legacy)) as db, db:
        db.execute('BEGIN IMMEDIATE')
        value, now = current(db, database, prefix)
        number = intent['number']
        if number > now['cohorts'] or number == now['cohorts'] and now['latest_intent'] != intent_id:
            raise ValueError('campaign intent changed before completion')
        previous = None if now['open_number'] == number else closing_event(db, prefix, intent_id, number)
        if previous is None and now['open_number'] != number:
            raise ValueError('campaign intent changed before completion')
        if previous is not None and previous != completion:
            raise ValueError('campaign intake completion changed')
        if previous is None:
            append(db, value, now, COMPLETED, completion)
    return {'status': result['status'], 'cohort': intent['number'], 'owner': intent['manifest']['owner'],
            'manifest_digest': intent['manifest_digest']}
