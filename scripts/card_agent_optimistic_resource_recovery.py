"""Recover exact stopped optimistic stage resources without changing stage results.

Only the original host may inspect retained groups. Missing identities or remote
review evidence require the appropriate trusted transport, never a timeout waiver.
Legacy release commits first; a retry repairs a missing staging receipt.
"""

from contextlib import closing
import json
from pathlib import Path
import platform
import re
import subprocess

import card_agent_class_review as class_review
import card_agent_foundation_review as foundation_review
import card_agent_draft as draft
import card_agent_fleet_resources as fleet
import card_agent_model_group_proof as model_proof
import card_agent_optimistic as staging
import card_agent_optimistic_resources as resources
import card_agent_store as store
from card_agent_process import inspect_group

STARTS = {'editor': 'editor-started', 'validation': 'combined-validation-started',
          'packet-review': 'packet-review-started',
          'review': 'independent-review-started', 'diagnostic': 'vocabulary-diagnostic-started'}


def events(db):
    return [(row[0], row[1], json.loads(row[2])) for row in db.execute(
        'SELECT id,kind,payload FROM history ORDER BY id')]


def reservation(db, database, token, owner):
    rows = [(number, value) for number, kind, value in events(db)
            if kind == 'fleet-resource-reserved' and value.get('reservation', {}).get('token') == token]
    if len(rows) != 1:
        raise ValueError('exact unique retained resource token required')
    number, value = rows[0]
    saved = value['reservation']
    if (saved['owner'] != owner or value['database'] != str(database) or value['stage'] not in STARTS
            or owner['attempt'] != token
            or owner['stage'] != f"optimistic-{value['stage']}:{database}:{value['identity']}"):
        raise ValueError('retained resource owner or staging binding changed')
    return number, value


def unit_state(unit):
    """A launch unit's (LoadState, ActiveState), read from the user manager."""
    result = subprocess.run(['systemctl', '--user', 'show', unit, '--property=LoadState,ActiveState'],
                            capture_output=True, text=True, check=True, timeout=10)
    values = dict(line.split('=', 1) for line in result.stdout.splitlines() if '=' in line)
    if set(values) != {'LoadState', 'ActiveState'}:
        raise ValueError('launch unit state unavailable')
    return values['LoadState'], values['ActiveState']


def native_no_model(history, value, started, attempt, job, path):
    """Proof that a native editor started no model, for a journal holding only its header.

    A native editor (a class packet or a template conversion) runs no model. Before 4e025e3c3c a conversion
    returned without the journal's no-model record, so its release census read the bare header as an unfinished
    invocation and retained the slot (fc0a1e73, 2026-10-15). Only the stage's own record that it generated
    without a model, the native job, the bare complete header and the exited launch unit together stand for that
    record; the caller still requires every recorded runner group to be empty. Anything else stays refused.
    """
    if value['stage'] != 'editor' or not resources.editor_is_native(job):
        raise ValueError('trusted model invocation identities unavailable')
    if not model_proof.header_only(path, job, started['attempt_id']):
        raise ValueError('trusted model invocation identities unavailable')
    state = json.loads(draft.read_bounded(attempt/'jobs'/value['identity']/'state.json'))
    if state.get('generated_without_model') is not True:
        raise ValueError('a no-model journal needs the stage to record that it generated without a model')
    token = started.get('dispatch_token')
    launches = [event for _, kind, event in history
                if kind == 'editor-dispatch-started' and event.get('token') == token]
    unit = (launches[0].get('systemd') or {}).get('unit') if token and len(launches) == 1 else None
    if not isinstance(unit, str) or not re.fullmatch(
            r'vizier-optimistic-(?:implement|editor)-' + re.escape(token) + r'\.service', unit):
        raise ValueError('a no-model journal needs its exact registered launch unit')
    load, active = unit_state(unit)
    if load != 'not-found' and active not in {'inactive', 'failed'}:
        raise ValueError('the no-model editor launch unit is still active')
    return {'unit': unit, 'load_state': load, 'active_state': active, 'journal': 'header-only',
            'generated_without_model': True}


def proof(db, number, value):
    if value['reservation']['owner']['host'] != platform.node():
        raise ValueError('inspect resource groups only on their original host')
    history = events(db)
    starts = [(n, event) for n, kind, event in history if n > number
              and kind == STARTS[value['stage']] and event.get('fleet_resource') == value]
    retained = [(n, event) for n, kind, event in history if n > number
                and kind == 'fleet-resource-retained'
                and event.get('reservation', {}).get('token') == value['reservation']['token']]
    if len(starts) != 1 or not retained:
        raise ValueError('resource needs exact stage-start and retained cleanup evidence')
    started_at, started = starts[0]
    retained_at, retained = retained[-1]
    if (retained_at <= started_at or {k: retained.get(k) for k in value} != value
            or started.get('mode') == 'remote'):
        raise ValueError('resource cleanup does not bind this local stage')
    details = json.loads(retained['quiescence']['evidence'])
    groups = details.get('groups')
    no_model = None
    if not isinstance(groups, list) or not groups:
        raise ValueError('original owned group identities unavailable')
    if value['stage'] in {'editor', 'packet-review'}:
        attempt = Path(started['attempt'])
        if not attempt.is_absolute() or attempt.resolve() != attempt:
            raise ValueError('retained editor attempt path changed')
        job = json.loads(draft.read_bounded(attempt/'assignment.json'))
        row = db.execute('SELECT job FROM packets WHERE id=?', (value['identity'],)).fetchone()
        if not row:
            raise ValueError('retained editor assignment disappeared')
        expected = json.loads(row[0])
        if value['stage'] == 'packet-review':
            expected = class_review.review_assignment(expected)
            pinned = staging.recorded_review_base(db, value['identity'])
            if foundation_review.native(expected) and pinned is not None:
                expected['base_ref'] = pinned
        if job['job_id'] != value['identity'] or job != expected:
            raise ValueError('retained editor assignment changed')
        path = attempt/'model-groups.jsonl'
        model_groups = model_proof.observations(path, job, started['attempt_id'], require_finished=False)
        if any(type(g.get('pgid')) is not int for g in model_groups):
            no_model = native_no_model(history, value, started, attempt, job, path)
            model_groups = []
        recorded_models = [g for g in groups if isinstance(g, dict) and g.get('artifact') == str(path)]
        for recorded in recorded_models:
            if 'pgid' in recorded and not any(
                    current['pgid'] == recorded['pgid'] and
                    ('invocation' not in recorded or current['invocation'] == recorded['invocation'])
                    for current in model_groups):
                raise ValueError('retained model invocation changed in runner journal')
        # A partial model completion descriptor may lack pgid, but its exact
        # journal start still binds it. Unknown outer runner groups cannot.
        groups = [g for g in groups if g.get('artifact') != str(path)] + model_groups
        if no_model is not None and not groups:
            raise ValueError('a no-model editor needs its recorded runner groups')
    identifiers = set()
    for group in groups:
        if not isinstance(group, dict) or type(group.get('pgid')) is not int or group['pgid'] <= 0:
            raise ValueError('original owned group identity unavailable')
        identifiers.add(group['pgid'])
    checked = [inspect_group(group) for group in sorted(identifiers)]
    if any(item.get('stopped') is not True for item in checked):
        raise ValueError('owned group remains live or its cleanup is unknown')
    return {'stopped': True, 'evidence': json.dumps({
        'contract': 'optimistic-resource-recovery-v1', 'token': value['reservation']['token'],
        'stage_start_event': started_at, 'retained_event': retained_at,
        'host': platform.node(), 'groups': checked,
        **({'no_model': no_model} if no_model else {})},
        sort_keys=True)}


def recover(database, token, owner):
    database = Path(database).resolve()
    if not database.is_file():
        raise ValueError('existing optimistic staging database required')
    with closing(staging.connect(database)) as db:
        _, initial = reservation(db, database, token, owner)
    legacy = Path(initial['legacy_database'])
    if not legacy.is_file() or legacy.resolve() == database:
        raise ValueError('exact existing legacy resource coordinator required')
    with closing(store.connect(legacy)) as ledger, closing(staging.connect(database)) as db:
        ledger.execute('BEGIN IMMEDIATE')
        db.execute('BEGIN IMMEDIATE')
        try:
            number, value = reservation(db, database, token, owner)
            if value != initial:
                raise ValueError('resource binding changed during recovery')
            record = fleet.records(ledger).get(token)
            if not record or record['reservation'] != value['reservation']:
                raise ValueError('legacy resource token or owner differs')
            released = record['release']
            if released is None:
                quiescence = proof(db, number, value)
                released = fleet.release(ledger, token, owner, quiescence)
            elif (released.get('token') != token or released.get('owner') != owner
                  or released.get('quiescence', {}).get('stopped') is not True):
                raise ValueError('retained legacy release proof changed')
            result = {**value, 'quiescence': released['quiescence']}
            previous = [event for _, kind, event in events(db) if kind == 'fleet-resource-released'
                        and event.get('reservation', {}).get('token') == token]
            if previous:
                if len(previous) != 1 or previous[0] != result:
                    raise ValueError('staging release receipt differs from legacy release')
            else:
                staging.record(db, 'fleet-resource-released', result)
            ledger.commit()
            db.commit()
            return result
        except BaseException:
            ledger.rollback()
            db.rollback()
            raise

def recover_retained(database, token, reason):
    """Release a retained reservation whose stage finished, from the checked CLI.

    A finished stage keeps its reservation when one owned group is still exiting
    at its release census. A failed dispatch launch is recovered with its unit
    proof, but a launch that completed normally has nothing left to recover and
    its transient unit is unloaded, so that path cannot reach it. The fresh
    census in `proof()` is the evidence here. A launch that has not completed
    still belongs to its worker or to dispatch-recovery.
    """
    if not isinstance(reason, str) or not reason.strip() or len(reason) > 500:
        raise ValueError('retained resource recovery requires a bounded reason')
    database = Path(database).resolve()
    if not database.is_file():
        raise ValueError('existing optimistic staging database required')
    with closing(staging.connect(database)) as db:
        history = events(db)
        reserved = [value for _, kind, value in history if kind == 'fleet-resource-reserved'
                    and value.get('reservation', {}).get('token') == token]
        if len(reserved) != 1:
            raise ValueError('exact unique retained resource token required')
        value = reserved[0]
        starts = [event for _, kind, event in history if kind == STARTS.get(value.get('stage'))
                  and event.get('fleet_resource') == value]
        if len(starts) != 1:
            raise ValueError('resource needs exact stage-start and retained cleanup evidence')
        launch = starts[0].get('dispatch_token')
        if launch is not None and not any(kind == 'editor-dispatch-completed' and event.get('token') == launch
                                          for _, kind, event in history):
            raise ValueError('dispatch launch has not completed; use dispatch-recovery')
        if not any(kind == 'fleet-resource-released'
                   and event.get('reservation', {}).get('token') == token for _, kind, event in history):
            with db:
                staging.record(db, 'retained-resource-recovery-requested',
                               {'token': token, 'reason': reason.strip()})
    return recover(database, token, value['reservation']['owner'])

STRANDED_CONTRACT = 'optimistic-stranded-resource-recovery-v1'


def stranded_starts(db, token):
    """Every packet-review start that bound this exact reservation."""
    return [(number, event) for number, kind, event in events(db)
            if kind == 'packet-review-started' and event.get('mode') == 'remote'
            and (event.get('fleet_resource') or {}).get('reservation', {}).get('token') == token]


def stranded_binding(database, token):
    """The exact failed or abandoned remote start that owns this token.

    Derived only from the staging history, so the host that takes the census
    cannot choose which reservation its evidence answers for.
    """
    database = Path(database).resolve()
    if not database.is_file():
        raise ValueError('existing optimistic staging database required')
    with closing(staging.connect(database)) as db:
        starts = stranded_starts(db, token)
        if len(starts) != 1:
            raise ValueError('stranded recovery requires exactly one bound remote start')
        number, start = starts[0]
        resource = start.get('fleet_resource') or {}
        reservation = resource.get('reservation') or {}
        if (reservation.get('token') != token
                or resource.get('database') != str(database)
                or resource.get('stage') != 'packet-review'
                or not Path(resource.get('legacy_database', '/nonexistent')).is_file()):
            raise ValueError('stranded reservation binding changed')
        if (not isinstance(start.get('attempt_id'), str) or not start['attempt_id'].strip()
                or not isinstance(resource.get('identity'), str) or not resource['identity']):
            raise ValueError('stranded start has no exact attempt identity')
        row = db.execute('SELECT status FROM packets WHERE id=?', (resource['identity'],)).fetchone()
        if row is None:
            raise ValueError('stranded reservation packet disappeared')
        # A live or successful attempt is not stranded; leave it to its owner.
        if row['status'] not in {'review-failed', 'reviewing'}:
            raise ValueError('only a failed or abandoned remote review is stranded')
        if any(kind == 'fleet-resource-released'
               and value.get('reservation', {}).get('token') == token
               for _, kind, value in events(db)):
            raise ValueError('stranded reservation already released')
    return number, start, resource


def stranded_request(database, token):
    """The census the owning host must take for this stranded token.

    The census has to come from the host that owned the process groups, and for
    a remote packet review that is not the host holding the reservation. This is
    the binding half of the transport: it names the exact start, attempt and
    owner the answer must describe, and it is derived from trusted history.
    """
    number, start, resource = stranded_binding(database, token)
    return {'contract': STRANDED_CONTRACT, 'token': token, 'start_event': number,
            'attempt_id': start['attempt_id'], 'job_id': resource['identity'],
            'owner_host': resource['reservation']['owner']['host']}


def attempt_directory(state_dir, job_id, attempt_id):
    """Where the owning host named one reviewer attempt's working directory.

    The wrapper derives it from the job and the attempt's own suffix, so the
    census finds the attempt without searching the whole state root.
    """
    if (not isinstance(job_id, str) or not job_id.strip()
            or not isinstance(attempt_id, str) or len(attempt_id) < 12):
        raise ValueError('stranded request names no reviewer attempt')
    return Path(state_dir).resolve() / (job_id + '-' + attempt_id[-12:])


def census_observation(request, state_dirs):
    """Answer one stranded request with a fresh census from the owning host.

    The recorded group identities come from the wrapper's own attempt directory
    and the census is taken now, so a group that came back live after the
    failure is still refused. This returns evidence only; the release decision
    belongs to the host that holds the reservation.
    """
    if (not isinstance(request, dict)
            or set(request) != {'contract', 'token', 'start_event', 'attempt_id',
                                'job_id', 'owner_host'}
            or request.get('contract') != STRANDED_CONTRACT
            or not isinstance(request.get('token'), str) or not request['token'].strip()
            or type(request.get('start_event')) is not int or request['start_event'] <= 0
            or not isinstance(request.get('owner_host'), str) or not request['owner_host'].strip()):
        raise ValueError('stranded census request is malformed')
    directories = [attempt_directory(state_dir, request.get('job_id'), request.get('attempt_id'))
                   for state_dir in state_dirs]
    found = [directory for directory in directories if directory.is_dir()]
    if len(found) != 1:
        raise ValueError('stranded attempt directory is not on this host')
    recorded = json.loads((found[0] / 'transport.json').read_text())
    stopped = recorded.get('stopped_evidence') or {}
    if recorded.get('job_id') != request['job_id'] or stopped.get('token') != request['token']:
        raise ValueError('stranded attempt directory belongs to another reservation')
    groups = stopped.get('groups')
    if not isinstance(groups, list) or not groups:
        raise ValueError('stranded attempt recorded no owned group identities')
    identifiers = set()
    for group in groups:
        if not isinstance(group, dict) or type(group.get('pgid')) is not int or group['pgid'] <= 0:
            raise ValueError('stranded attempt recorded an unusable group identity')
        identifiers.add(group['pgid'])
    return {'contract': STRANDED_CONTRACT, 'token': request['token'],
            'start_event': request['start_event'], 'attempt_id': request['attempt_id'],
            'host': platform.node(),
            'census': [inspect_group(pgid) for pgid in sorted(identifiers)]}


def checked_census(proof, start_event, start, resource):
    """Accept only the owning host's fresh quiescent census of this exact start."""
    token = resource['reservation']['token']
    if (not isinstance(proof, dict)
            or set(proof) != {'contract', 'token', 'start_event', 'attempt_id', 'host', 'census'}
            or proof.get('contract') != STRANDED_CONTRACT
            or proof.get('token') != token
            or proof.get('start_event') != start_event
            or proof.get('attempt_id') != start.get('attempt_id')
            or not isinstance(proof.get('host'), str) or not proof['host'].strip()):
        raise ValueError('stranded census does not bind this reservation')
    census = proof.get('census')
    if not isinstance(census, list) or not census or len(census) > 32:
        raise ValueError('stranded census has no owned group identities')
    for item in census:
        if (not isinstance(item, dict) or set(item) != {'pgid', 'stopped', 'evidence'}
                or type(item.get('pgid')) is not int or item['pgid'] <= 0
                or item.get('stopped') is not True
                or item.get('evidence') != 'owned process-group census: no live members'):
            raise ValueError('a stranded owned group is live or its cleanup is unknown')
    return {'stopped': True, 'evidence': json.dumps(proof, sort_keys=True)}


def recover_stranded(database, token, proof):
    """Release a remote reservation whose reviewer died on capacity.

    The remote path reported `stopped: false` whenever the model died on a
    usage limit, because the aggregate flag also asserts that no budget error
    occurred. That is the right call for a *clean* release, but it left every
    capacity death holding a fleet slot that nothing could reclaim: a
    `fleet-resource-retained` event is required by `proof()`, and this path
    never wrote one because the failure happened before the wrapper could
    report it.

    The group census is the evidence that does exist, and it is the evidence
    that matters: it is a fresh read of the owned process groups, so it proves
    quiescence regardless of why the run ended. Only that census is accepted,
    and only for a reservation whose attempt is finished.

    The census must be taken on the host that owned the groups, which for a
    remote packet review is not the host holding the reservation. `proof` is
    therefore the checked answer to `stranded_request`, and everything that can
    be verified without owning the groups is re-verified here.
    """
    number, start, resource = stranded_binding(database, token)
    receipt = checked_census(proof, number, start, resource)
    legacy = Path(resource['legacy_database'])
    owner = resource['reservation']['owner']
    with closing(store.connect(legacy)) as ledger, closing(staging.connect(database)) as db:
        db.execute('BEGIN IMMEDIATE')
        ledger.execute('BEGIN IMMEDIATE')
        try:
            record = fleet.records(ledger).get(token)
            if not record or record['reservation'] != resource['reservation']:
                raise ValueError('legacy stranded reservation changed')
            released = record['release']
            if released is None:
                released = fleet.release(ledger, token, owner, receipt)
            elif (released.get('token') != token or released.get('owner') != owner
                  or released.get('quiescence', {}).get('stopped') is not True):
                raise ValueError('retained legacy stranded release proof changed')
            staging.record(db, 'fleet-resource-released', {
                **resource, 'quiescence': released['quiescence'],
                'stranded_recovery': {'contract': STRANDED_CONTRACT, 'start_event': number}})
            db.commit()
            ledger.commit()
            return {**resource, 'quiescence': released['quiescence']}
        except BaseException:
            db.rollback()
            ledger.rollback()
            raise
