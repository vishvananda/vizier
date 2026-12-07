"""Trusted cross-host transport for one packet editor whose role is placed on another host.

design/card-agent-backends.md, "Moving a lane". The staging host's dispatcher starts only the editors whose role
is placed on it. A host such as alpha (2026-09-30) runs `card-agent-optimistic-editor-remote.py` services that
claim the editors placed there, over SSH, in three steps that each run here on the staging host:

- `prepare` reserves the fleet slot and starts the packet exactly as the dispatcher does
  (`card_agent_optimistic_execution.start_editor`), at an attempt directory under the dispatcher's own
  `driver/workers/<token>/attempt`, and returns the runner's inputs.
- The remote host runs the same runner under its own root, then copies the attempt back to that path, without
  its worktree and base cache. The two files that record the attempt's own path (the draft checkpoint in
  `state.json`, the bundle in `candidate.json`) are translated to it on the way, so every recorded path names
  the staging host's copy.
- `deliver` judges the attempt here with `finish_editor`, the dispatcher's own outcome handling, records
  `remote-editor-completed`, and releases the fleet slot only on the remote host's census that every process
  group it owned has stopped.
"""

import base64
from contextlib import closing
import json
from pathlib import Path
import re
import secrets

import card_agent_contract as contract
import card_agent_fleet_resources as fleet
import card_agent_optimistic as staging
import card_agent_optimistic_dispatch as dispatch
import card_agent_optimistic_execution as execution
import card_agent_optimistic_resources as resources
import card_agent_profiles as profiles
import card_agent_store as store


STOP_CONTRACT = 'card-optimistic-remote-editor-stopped-v1'
COMPLETED = 'remote-editor-completed'
RELEASED = 'remote-editor-resource-released'
EDITOR_ROLES = ('luna-edit', profiles.FOUNDATION_EDIT)


def placed_on(job_text, host):
    """Whether this queued packet's editor is a model editor whose role is placed on `host`."""
    job = json.loads(job_text)
    if resources.editor_is_native(job):
        return False   # a template packet's editor runs no model; the staging host's dispatcher runs it
    return dispatch.lane_profile(job_text, 'implement')[1].placement == host


def slot_class(job_text):
    """The shared bound a remote editor counts against: 'migration', 'foundation' or None."""
    value = json.loads(job_text)
    if resources.editor_is_native(value):
        return None   # no-model work (a class packet, a template conversion) has its own bound, as in dispatch
    if value.get('job_kind') == contract.MIGRATION_KIND:
        return 'migration'
    return 'foundation' if value.get('execution_profile') == profiles.FOUNDATION_EDIT else None


def prepare_next(database, state_root, host):
    """Prepare the oldest queued editor placed on `host`, harvest packets first, within the foundation bound.

    Its fleet reservation draws on the shared `model` pool, which leaves the integrator's own slot alone
    (card_agent_fleet_resources.INTEGRATOR_MODEL). Returns {'status': 'idle'} when nothing is placed there,
    and a hold naming the short resource or 'raced' as the dispatcher would.
    """
    if host not in profiles.PLACEMENTS:
        raise ValueError(f'unknown editor host placement: {host}')
    with closing(staging.connect(database)) as db:
        if staging.config(db)['paused']:
            return {'status': 'held', 'reason': 'staging is paused'}
        queued = dispatch.harvest_first([(row['id'], None, row['job']) for row in db.execute(
            "SELECT id,job FROM packets WHERE status='queued' ORDER BY rowid")])
        # Foundations and migrations each share one bound across every host: the staging host's dispatcher
        # counts only its own. A migration runs on the foundation editor but in its own slot, so it neither
        # counts against the foundations nor waits behind them (design/migration-lane.md "Scheduling").
        running = [slot_class(row[0]) for row in db.execute("SELECT job FROM packets WHERE status='running'")]
    bounds = {'foundation': dispatch.FOUNDATION_SLOTS, 'migration': dispatch.MIGRATION_SLOTS}
    for identity, _, job_text in queued:
        try:
            if not placed_on(job_text, host):
                continue
        except ValueError:
            continue   # a role the bindings do not bind stops only its own packets, as in dispatch
        kind = slot_class(job_text)
        if kind in bounds and running.count(kind) >= bounds[kind]:
            continue
        try:
            return prepare(database, identity, state_root, host)
        except ValueError as error:
            if 'already started or unavailable' in str(error) or 'optimistic stage is already started' in str(error):
                return {'status': 'raced'}
            raise
    return {'status': 'idle'}


def prepare(database, identity, state_root, host):
    """Reserve and start one queued editor for `host`; the runner's inputs and its fleet reservation."""
    database, state_root = Path(database).resolve(), Path(state_root).resolve()
    resource = resources.acquire(database, 'editor', identity)
    if resource and resource.get('status') == 'held':
        return resource
    token = secrets.token_hex(16)
    directory = state_root / token / 'attempt'
    try:
        directory.mkdir(parents=True, exist_ok=False)
        started = execution.start_editor(database, identity, directory,
                                         remote={'host': host, 'token': token}, resource=resource)
    except BaseException as error:
        resources.finish(resource, [], error)
        raise
    if started['status'] == 'held':
        resources.finish(resource, [])
        directory.rmdir()
        directory.parent.rmdir()
        return started
    return {'status': 'prepared', 'job_id': identity, 'token': token, 'host': host,
            'attempt': str(directory), 'attempt_id': started['attempt_id'], 'job': started['job'],
            'guidance': started['guidance'], 'envelope': started['envelope'],
            'seed_patch': base64.b64encode(started['seed_patch']).decode() if started.get('seed_patch') else None,
            'base_commit': started['source_job']['base_ref'], 'repository': started['repository'],
            'fleet_resource': resource}


def _start(db, identity, token):
    """The pending remote start of `identity` with `token`, checked against the packet row."""
    event = db.execute(
        "SELECT id,payload FROM history WHERE kind='editor-started' AND json_extract(payload,'$.job_id')=? "
        "ORDER BY id DESC LIMIT 1", (identity,)).fetchone()
    if not event:
        raise ValueError('packet has no editor start')
    start = json.loads(event['payload'])
    if start.get('mode') != 'remote' or start.get('token') != token:
        raise ValueError('packet has no pending remote editor with this token')
    return event['id'], start


def deliver(database, identity, token, transport):
    """Judge a remote editor's copied-back attempt here, then release its fleet slot on stopped evidence."""
    database = Path(database).resolve()
    with closing(staging.connect(database)) as db:
        start_id, start = _start(db, identity, token)
        row = db.execute('SELECT * FROM packets WHERE id=?', (identity,)).fetchone()
        repository = staging.config(db)['repo']
        done = db.execute(f"SELECT payload FROM history WHERE kind='{COMPLETED}' "
                          "AND json_extract(payload,'$.token')=?", (token,)).fetchone()
    if not isinstance(transport, dict) or transport.get('job_id') != identity or transport.get('token') != token:
        raise ValueError('remote editor transport belongs to another attempt')
    if done:
        result = json.loads(done[0])['result']   # a resend after a lost reply: the verdict stands
    else:
        if not row or row['status'] != 'running' or row['attempt'] != start['attempt']:
            raise ValueError('remote editor packet is no longer running its pending attempt')
        error = ValueError(transport['error']) if transport.get('error') else None
        try:
            result = execution.finish_editor(database, identity, Path(start['attempt']),
                                             json.loads(row['job']), repository, error)
        except Exception as caught:
            result = {'status': 'parked', 'job_id': identity, 'error': str(caught)[:1500]}
        summary = {key: result[key] for key in ('status', 'job_id', 'decision', 'reason', 'error')
                   if isinstance(result, dict) and key in result} if result else {'status': 'candidate'}
        with closing(staging.connect(database)) as db, db:
            staging.record(db, COMPLETED, {'token': token, 'job_id': identity, 'host': start['host'],
                                           'attempt': start['attempt'], 'result': summary})
        result = summary
    stop = transport.get('stopped_evidence')
    released = (complete_resource(database, identity, token, stop)
                if start.get('fleet_resource') and stop and stop.get('stopped') else None)
    return {'status': 'delivered', 'job_id': identity, 'token': token, 'result': result,
            'resource': 'released' if released else 'retained' if start.get('fleet_resource') else 'none'}


def checked_stop(proof, start):
    """The remote host's census for exactly this editor's reservation; its fleet resource."""
    resource = start.get('fleet_resource')
    if not resource:
        raise ValueError('remote editor has no retained resource owner')
    reservation = resource['reservation']
    if (not isinstance(proof, dict)
            or set(proof) != {'contract', 'token', 'owner', 'host', 'executor', 'stopped', 'groups',
                              'no_child_started'}
            or proof.get('contract') != STOP_CONTRACT or proof.get('token') != reservation['token']
            or proof.get('owner') != reservation['owner'] or proof.get('stopped') is not True
            or not isinstance(proof.get('host'), str) or not proof['host'].strip()
            or not re.fullmatch(r'[0-9a-f]{40}', str(proof.get('executor', '')))):
        raise ValueError('stopped evidence differs from the exact remote editor owner')
    groups = proof['groups']
    if (not isinstance(groups, list) or len(groups) > 64 or type(proof['no_child_started']) is not bool
            or proof['no_child_started'] != (not groups)):
        raise ValueError('stopped evidence lacks bounded owned process groups')
    for group in groups:
        if (not isinstance(group, dict) or set(group) != {'pgid', 'stopped', 'evidence'}
                or type(group.get('pgid')) is not int or group['pgid'] <= 0 or group.get('stopped') is not True
                or group.get('evidence') != 'owned process-group census: no live members'):
            raise ValueError('remote editor process cleanup is not independently observed stopped')
    return resource


def complete_resource(database, identity, token, proof):
    """Release the editor's fleet slot after its terminal record and the remote host's stopped census.

    A slot this exact owner already released returns that release; a resend never trusts the staging receipt alone.
    """
    database = Path(database).resolve()
    with closing(staging.connect(database)) as db:
        start_id, start = _start(db, identity, token)
    resource = checked_stop(proof, start)
    reservation = resource['reservation']
    if (resource['database'] != str(database) or resource['identity'] != identity
            or resource['stage'] != 'editor'
            or reservation['owner']['stage'] != f'optimistic-editor:{database}:{identity}'
            or reservation['owner']['attempt'] != reservation['token']):
        raise ValueError('remote editor stop belongs to another reservation')
    with closing(store.connect(Path(resource['legacy_database']))) as owner, owner:
        owner.execute('BEGIN IMMEDIATE')
        with closing(staging.connect(database)) as db, db:
            db.execute('BEGIN IMMEDIATE')
            saved = db.execute('SELECT payload FROM history WHERE id=?', (start_id,)).fetchone()
            if not saved or json.loads(saved[0]) != start:
                raise ValueError('remote editor start changed before resource completion')
            if not db.execute(f"SELECT 1 FROM history WHERE kind='{COMPLETED}' "
                              "AND json_extract(payload,'$.token')=?", (token,)).fetchone():
                raise ValueError('remote editor result must be recorded before resource completion')
            retained = fleet.records(owner).get(reservation['token'])
            if not retained or retained['reservation'] != reservation:
                raise ValueError('remote editor resource differs from its retained fleet owner')
            previous = db.execute(f"SELECT payload FROM history WHERE kind='{RELEASED}' "
                                  "AND json_extract(payload,'$.token')=?", (reservation['token'],)).fetchone()
            recorded = json.loads(previous[0]) if previous else None
            quiescence = {'stopped': True, 'evidence': json.dumps(proof, sort_keys=True)}
            released = retained['release']
            if released is None:
                # The staging receipt commits before the coordinator's release, so a coordinator commit that
                # failed leaves a receipt for a release it never kept. Until 2026-10-18 a resend returned that
                # receipt and the slot stayed held: repeat the receipt's own release instead.
                released = fleet.release(owner, reservation['token'], reservation['owner'],
                                         recorded['quiescence'] if recorded else quiescence)
            elif (released.get('token') != reservation['token'] or released.get('owner') != reservation['owner']
                  or (released.get('quiescence') or {}).get('stopped') is not True):
                raise ValueError('remote editor resource was released under another owner')
            if recorded is None:
                staging.record(db, RELEASED, released)
            elif recorded != released:
                raise ValueError('remote editor release evidence changed')
            return released
