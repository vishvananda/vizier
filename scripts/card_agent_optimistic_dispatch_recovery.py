"""Checked systemd dispatch recovery; missing ownership never proves cleanup."""

from contextlib import closing
import hashlib
import json
import os
from pathlib import Path, PurePosixPath
import platform
import re
import time

import card_agent_class_review as class_review
import card_agent_draft as draft
import card_agent_fleet_resources as fleet
import card_agent_optimistic as staging
import card_agent_optimistic_dispatch as dispatch
import card_agent_optimistic_resource_recovery as resources
import card_agent_optimistic_resources as metering
import card_agent_store as store
from card_agent_process import flock

CONTRACT = 'optimistic-systemd-dispatch-recovery-v1'


def worker_stopped(owner):
    if (owner.get('host') != platform.node() or
            owner.get('boot') != Path('/proc/sys/kernel/random/boot_id').read_text().strip()
            or type(owner.get('pid')) is not int or owner['pid'] <= 0):
        raise ValueError('recovery requires original host and boot identity')
    try:
        fields = Path(f"/proc/{owner['pid']}/stat").read_text().rsplit(')', 1)[1].split()
    except FileNotFoundError:
        return {'worker': owner, 'stopped': True, 'evidence': 'original PID absent on original boot'}
    if fields[19] != owner.get('start'):
        raise ValueError('worker PID was recycled; ownership is ambiguous')
    if fields[0] != 'Z':
        raise ValueError('registered dispatch worker remains live')
    return {'worker': owner, 'stopped': True, 'evidence': 'exact original process is a zombie'}


def cgroup_mount():
    mounts = []
    for line in Path('/proc/self/mountinfo').read_text().splitlines():
        left, right = line.split(' - ', 1)
        if right.split()[0] == 'cgroup2':
            fields = left.split()
            if fields[3] != '/':
                raise ValueError('cgroup namespace does not expose the full unified hierarchy')
            path = Path(re.sub(r'\\([0-7]{3})', lambda m: chr(int(m[1], 8)), fields[4]))
            if not path.is_absolute() or path.resolve() != path:
                raise ValueError('untrusted cgroup mount path')
            mounts.append(path)
    if len(mounts) != 1:
        raise ValueError('one verified cgroup-v2 mount required')
    return mounts[0]


def proc_membership(group, proc=Path('/proc')):
    """Inspect every visible task; denied/unknown reads are not empty evidence."""
    identifiers = sorted(p.name for p in proc.iterdir() if p.name.isdecimal())
    if len(identifiers) > 65536:
        raise ValueError('process census exceeds bounded recovery capacity')
    deadline = time.monotonic()+10
    checked = []
    for pid in identifiers:
        try:
            tasks = list((proc/pid/'task').iterdir())
        except FileNotFoundError:
            continue  # The process exited before its task census.
        for task in tasks:
            if len(checked) >= 100000 or time.monotonic() > deadline:
                raise ValueError('complete process census exceeded its recovery bound')
            if not task.name.isdecimal():
                raise ValueError('unexpected task census entry')
            try:
                lines = (task/'cgroup').read_text().splitlines()
            except FileNotFoundError:
                continue
            unified = [line[3:] for line in lines if line.startswith('0::')]
            if len(unified) != 1 or not unified[0].startswith('/'):
                raise ValueError('task unified cgroup membership unavailable')
            if unified[0] == group or unified[0].startswith(group+'/'):
                raise ValueError('original cgroup still has a live task')
            checked.append([pid, task.name])
    if '1' not in identifiers or not checked:
        raise ValueError('empty or inaccessible process census')
    return {'tasks_checked': len(checked), 'census_digest': staging.digest(checked)}


def empty_cgroup(group):
    if (not isinstance(group, str) or group == '/' or not group.startswith('/')
            or str(PurePosixPath(group)) != group or '..' in PurePosixPath(group).parts):
        raise ValueError('exact non-root cgroup path required')
    mount = cgroup_mount()
    path = mount/group.lstrip('/')
    if path.resolve() != path or not path.parent.is_dir():
        raise ValueError('original cgroup parent is missing or changed')
    list(path.parent.iterdir())  # A permission failure is never absence proof.
    def census_tree():
        try:
            path.stat()
        except FileNotFoundError:
            return 'removed'
        for current, directories, _ in os.walk(path, onerror=lambda error: (_ for _ in ()).throw(error)):
            current = Path(current)
            if any((current/name).is_symlink() for name in directories):
                raise ValueError('unexpected cgroup subtree symlink')
            for name in ('cgroup.procs', 'cgroup.threads'):
                if (current/name).read_text().strip():
                    raise ValueError('original cgroup subtree remains populated')
        events = dict(line.split() for line in (path/'cgroup.events').read_text().splitlines())
        if events.get('populated') != '0':
            raise ValueError('cgroup population is unknown or live')
        return 'empty'
    before = census_tree()
    census = proc_membership(group)
    after = census_tree()
    if before != after:
        raise ValueError('cgroup changed during recovery census')
    return {'mount': str(mount), 'group': group, 'state': after, **census}


def binding(db, database, token, expected_intent_digest, resource_token):
    saved = dispatch.launches(db).get(token)
    if not saved or 'started' not in saved:
        raise ValueError('pre-registration launches cannot be recovered automatically')
    intent, started = saved['intent'], saved['started']
    if (staging.digest(intent) != expected_intent_digest or intent['database'] != str(database)
            or intent.get('launch_mode') != 'systemd-user' or not started.get('systemd')):
        raise ValueError('exact registered systemd dispatch intent required')
    row = db.execute('SELECT * FROM packets WHERE id=?', (intent['job_id'],)).fetchone()
    if not row or row['digest'] != intent['digest'] or staging.digest(json.loads(row['job'])) != row['digest']:
        raise ValueError('dispatch assignment changed')
    role = intent.get('role', 'implement')
    if role not in {'implement', 'review'}:
        raise ValueError('dispatch role changed')
    candidate = json.loads(row['candidate']) if row['candidate'] else None
    # A completed review's packet may already be in a batch: consolidation keeps its job and candidate (dispatch
    # 01e2416b, 2026-10-25, failed on a locked write releasing its resource 30 s after the review, and the batch
    # composed 3 s later). The exact terminal event and digests below still bind it.
    completed_review = role == 'review' and row['status'] in ('reviewed', 'consolidating')
    if ((role == 'review' and not completed_review
         and intent.get('candidate_digest') != staging.digest(candidate))
            or (role == 'implement' and 'candidate_digest' in intent)):
        raise ValueError('dispatch candidate binding changed')
    stage = 'packet-review' if role == 'review' else 'editor'
    start_kind = 'packet-review-started' if role == 'review' else 'editor-started'
    starts = [(n, value) for n, kind, value in resources.events(db)
              if kind == start_kind and value.get('dispatch_token') == token]
    if len(starts) != 1:
        raise ValueError(f'exact {start_kind} event required; pre-stage reservation is ambiguous')
    event_id, editor = starts[0]
    completed_result = None
    if completed_review:
        reviews = [(number, event) for number, kind, event in resources.events(db)
                   if number > event_id and kind == 'packet-reviewed'
                   and event.get('job_id') == intent['job_id']]
        if len(reviews) != 1:
            raise ValueError('completed review requires one exact terminal event')
        _, reviewed = reviews[0]
        receipt = reviewed.get('review')
        if (reviewed.get('implementation_digest') != intent.get('candidate_digest')
                or reviewed.get('reviewed_digest') != staging.digest(candidate)
                or not isinstance(receipt, dict)
                or receipt.get('contract') != 'card-packet-review-v1'
                or receipt.get('job_id') != intent['job_id']
                or receipt.get('implementation_digest') != intent.get('candidate_digest')
                or receipt.get('reviewed_digest') != staging.digest(candidate)
                or receipt.get('result', {}).get('decision') != 'completed'):
            raise ValueError('completed review event differs from the retained dispatch')
        completed_result = {'status': 'reviewed', 'job_id': intent['job_id'],
                            'candidate': candidate, 'review': receipt}
    elif role == 'implement' and row['status'] == 'candidate' and candidate is not None:
        # The editor finished and its candidate was retained, then the worker failed releasing its fleet
        # reservation (a transient legacy lock, 2026-09-25, dispatch ff5d9cfa). Only the exact retention
        # after this launch's start counts as its completed result; the reservation still needs recovery.
        # An editor that ran out of room hands its reviewable draft to the packet reviewer instead
        # (`editor-escalated-to-review`, with the candidate's digest); that is its completed result too
        # (dispatch 64b75eb5, 2026-09-28, the same locked write after the escalation).
        retained = [number for number, kind, event in resources.events(db)
                    if number > event_id and event.get('job_id') == intent['job_id']
                    and event.get('verification') == 'unverified'
                    and ((kind == 'candidate-retained' and event.get('digest') == staging.digest(candidate))
                         or (kind == 'editor-escalated-to-review'
                             and event.get('candidate_digest') == staging.digest(candidate)))]
        if len(retained) != 1:
            raise ValueError('completed editor requires one exact candidate retention')
        completed_result = {'status': 'candidate', 'job_id': intent['job_id'], 'candidate': candidate}
    resource = editor.get('fleet_resource')
    if (not resource or resource['reservation']['token'] != resource_token
            or resource['stage'] != stage or resource['identity'] != intent['job_id']
            or editor['job_id'] != intent['job_id']
            or editor['attempt'] != str(Path(intent['directory'])/'attempt')
            or row['attempt'] != editor['attempt']
            or resource['reservation']['owner']['host'] != started['process']['host']
            or resource['reservation']['owner']['executor'] != intent['executor']):
        raise ValueError('dispatch attempt or exact resource binding changed')
    number, original = resources.reservation(db, database, resource_token, resource['reservation']['owner'])
    if original != resource or number >= event_id:
        raise ValueError('editor resource history changed')
    registration = [n for n,kind,event in resources.events(db)
                    if kind == 'editor-dispatch-started' and event.get('token') == token]
    if len(registration) != 1 or registration[0] >= number:
        raise ValueError('resource was not acquired after exact worker registration')
    retries = [n for n,kind,event in resources.events(db) if kind == 'stage-retry'
               and event.get('stage') == stage and event.get('identity') == intent['job_id']]
    latest, superseded = (retries[-1] if retries else None), None
    if latest != intent.get('retry_event'):
        # A checked retry issued after this launch failed may already have
        # re-queued its packet. The failed launch still needs its stop proven
        # and its capacity released, but must not park the new assignment.
        failed = [n for n,kind,event in resources.events(db)
                  if kind == dispatch.PREFIX+'failed' and event.get('token') == token]
        ready = 'candidate' if role == 'review' else 'queued'
        if (not failed or latest is None or latest < failed[-1] or row['status'] != ready
                or (intent.get('retry_event') is not None and intent['retry_event'] not in retries)):
            raise ValueError('editor retry authority changed after dispatch')
        superseded = latest
    attempt = Path(editor['attempt'])
    if not attempt.is_absolute() or attempt.resolve() != attempt:
        raise ValueError('retained attempt path changed')
    assignment = json.loads(draft.read_bounded(attempt/'assignment.json'))
    expected_assignment = json.loads(row['job'])
    if role == 'review':
        # Rebuild what run_packet_review actually wrote, pin included. A review
        # is pinned to the staging base of its first start, so a packet admitted
        # before the base advanced holds an assignment whose base_ref is that
        # pin. Rebuilding from the packet row alone made every such launch
        # unrecoverable, and one unrecoverable launch holds a worker slot and
        # blocks all dispatch for the life of the state directory.
        # A template packet's native review keeps the packet's own assignment.
        expected_assignment = class_review.review_assignment(expected_assignment)
        pinned = staging.recorded_review_base(db, intent['job_id'])
        if pinned is not None:
            expected_assignment['base_ref'] = pinned
    if assignment != expected_assignment:
        raise ValueError('retained assignment artifact changed')
    draft.identifier(editor['attempt_id'])
    artifacts = []
    for path in (Path(intent['directory'])/'process-groups.jsonl', attempt/'model-groups.jsonl'):
        try:
            data = draft.read_bounded(path)
        except FileNotFoundError:
            artifacts.append({'path':str(path), 'absent':True})
        else:
            artifacts.append({'path':str(path), 'sha256':hashlib.sha256(data).hexdigest()})
    return {'intent': intent, 'started': started, 'editor': editor, 'resource': resource,
            'editor_event': event_id, 'artifacts': artifacts, 'status': row['status'],
            **({'completed_result': completed_result} if completed_result is not None else {}),
            **({'superseded_by': superseded} if superseded is not None else {})}


def pre_stage_binding(db, database, token, expected_intent_digest):
    """Bind a registered launch that failed atomically before resource acquisition."""
    saved = dispatch.launches(db).get(token)
    if not saved or 'started' not in saved:
        raise ValueError('pre-registration launches require their separate checked close')
    intent, started = saved['intent'], saved['started']
    failure = saved.get('failed')
    if (staging.digest(intent) != expected_intent_digest or intent['database'] != str(database)
            or intent.get('launch_mode') != 'systemd-user' or not started.get('systemd')
            or not isinstance(failure, dict) or failure.get('repair_required') is not True):
        raise ValueError('exact failed registered systemd dispatch intent required')
    row = db.execute('SELECT * FROM packets WHERE id=?', (intent['job_id'],)).fetchone()
    if not row or row['digest'] != intent['digest'] or staging.digest(json.loads(row['job'])) != row['digest']:
        raise ValueError('dispatch assignment changed')
    role = intent.get('role', 'implement')
    if role not in {'implement', 'review'}:
        raise ValueError('dispatch role changed')
    stage = 'packet-review' if role == 'review' else 'editor'
    ready = 'candidate' if role == 'review' else 'queued'
    candidate = json.loads(row['candidate']) if row['candidate'] else None
    if (row['status'] != ready
            or (role == 'review' and intent.get('candidate_digest') != staging.digest(candidate))
            or (role == 'implement' and 'candidate_digest' in intent)):
        raise ValueError('pre-stage packet binding changed')
    events = resources.events(db)
    registrations = [n for n, kind, event in events
                     if kind == 'editor-dispatch-started' and event.get('token') == token]
    if len(registrations) != 1:
        raise ValueError('exact registered dispatch event required')
    registration = registrations[0]
    start_kind = 'packet-review-started' if role == 'review' else 'editor-started'
    if any(kind == start_kind and event.get('dispatch_token') == token
           for _, kind, event in events):
        raise ValueError('stage started; resource-backed recovery required')
    if any(number > registration and kind == 'fleet-resource-reserved'
           and event.get('stage') == stage and event.get('identity') == intent['job_id']
           for number, kind, event in events):
        raise ValueError('stage resource was recorded; resource-backed recovery required')
    retries = [n for n, kind, event in events if kind == 'stage-retry'
               and event.get('stage') == stage and event.get('identity') == intent['job_id']]
    if (retries[-1] if retries else None) != intent.get('retry_event'):
        raise ValueError('stage retry authority changed after dispatch')
    directory = Path(intent['directory'])
    if (not directory.is_absolute() or directory.resolve() != directory
            or (directory/'attempt').exists()):
        raise ValueError('pre-stage launch has attempt artifacts')
    _, fences = metering.scope(db, stage, intent['job_id'])
    legacy = {str(Path(fence['database']).resolve()) for fence in fences}
    if len(legacy) != 1:
        raise ValueError('exact distinct legacy resource ledger required')
    artifacts = []
    for path in (directory/'process-groups.jsonl', directory/'worker.log'):
        try:
            data = draft.read_bounded(path)
        except FileNotFoundError:
            artifacts.append({'path': str(path), 'absent': True})
        else:
            artifacts.append({'path': str(path), 'sha256': hashlib.sha256(data).hexdigest()})
    return {'intent': intent, 'started': started, 'status': row['status'], 'stage': stage,
            'legacy_database': legacy.pop(), 'owner_stage': f'optimistic-{stage}:{database}:{intent["job_id"]}',
            'registration_event': registration, 'artifacts': artifacts}


def unit_quiescence(intent, started):
    """Read-only kernel/unit proof, usable without any staging/legacy database."""
    # The systemd adapter supplies stable executable/argv identity; raw show
    # timestamps and exit status are audit data, not equality constraints.
    import card_agent_optimistic_systemd as systemd
    owned = started['systemd']
    if PurePosixPath(owned['control_group']).name != owned['unit']:
        raise ValueError('registered cgroup does not name the exact worker unit')
    worker = worker_stopped(started['process'])
    before = systemd.recovery_identity(intent, owned)
    census = empty_cgroup(owned['control_group'])
    after = systemd.recovery_identity(intent, owned)
    if before != after:
        raise ValueError('retained systemd unit changed during census')
    return {'worker': worker, 'systemd': after, 'cgroup': census}


def stopped_proof(value):
    return unit_quiescence(value['intent'], value['started'])


def recover_without_resource(database, token, *, expected_intent_digest, reason):
    """Complete an exact stopped launch that provably never acquired capacity."""
    database = Path(database).resolve()
    with closing(staging.connect(database)) as db:
        initial = pre_stage_binding(db, database, token, expected_intent_digest)
    legacy = Path(initial['legacy_database'])
    if not legacy.is_file() or legacy.resolve() == database:
        raise ValueError('exact distinct legacy ledger required')
    with flock(Path(initial['intent']['directory'])/'worker.lock', blocking=False):
        with closing(store.connect(legacy)) as ledger, closing(staging.connect(database)) as db:
            ledger.execute('BEGIN IMMEDIATE')
            db.execute('BEGIN IMMEDIATE')
            try:
                value = pre_stage_binding(db, database, token, expected_intent_digest)
                if value != initial:
                    raise ValueError('pre-stage dispatch binding changed during recovery')
                if any(item['owner']['stage'] == value['owner_stage'] for item in fleet.active(ledger)):
                    raise ValueError('exact stage resource ownership remains active')
                identity = {
                    'contract': CONTRACT,
                    'mode': 'pre-stage-no-resource',
                    'dispatch_token': token,
                    'intent_digest': expected_intent_digest,
                    'resource_token': None,
                    'registration_event': value['registration_event'],
                    'job_id': value['intent']['job_id'],
                    'reason': reason,
                    'binding_digest': staging.digest(value),
                    'artifacts': value['artifacts'],
                }
                previous = dispatch.launches(db)[token]
                if 'completed' in previous:
                    result = previous['completed'].get('result')
                    evidence = result.get('recovery') if isinstance(result, dict) else None
                    if (not isinstance(evidence, dict)
                            or {key: evidence.get(key) for key in identity} != identity
                            or not evidence.get('proof')
                            or result.get('status') != 'not-started'):
                        raise ValueError('dispatch completion differs from pre-stage recovery')
                else:
                    evidence = {**identity, 'proof': stopped_proof(value)}
                    result = {'token': token, 'status': 'not-started',
                              'job_id': value['intent']['job_id'], 'recovery': evidence}
                    staging.record(db, 'editor-dispatch-recovered', result)
                    staging.record(db, 'editor-dispatch-completed', {'token': token, 'result': result})
                ledger.commit()
                db.commit()
                return result
            except BaseException:
                ledger.rollback()
                db.rollback()
                raise


def stage_started(db, token):
    """Whether a registered launch's stage recorded its start; None when the launch is not registered."""
    saved = dispatch.launches(db).get(token)
    if not saved or 'started' not in saved:
        return None
    start_kind = 'packet-review-started' if saved['intent'].get('role', 'implement') == 'review' else 'editor-started'
    return any(kind == start_kind and event.get('dispatch_token') == token
               for _, kind, event in resources.events(db))


def released_pre_stage_binding(db, database, token, expected_intent_digest, resource_token):
    """Bind a registered launch that reserved its stage resource, refused before its stage started and released
    that reservation itself as it failed.

    An owner pause that lands between the reservation and the stage's own pause check does this: the review of
    corpus-fnd-71d6f122 (2026-10-24) reserved at 14:30:03, the pause was recorded in the same second, and the
    review refused, released and failed. Resource-backed recovery needs a stage start and no-resource recovery
    refuses a recorded reservation, so the launch held repair-required with nothing left to stop."""
    saved = dispatch.launches(db).get(token)
    if not saved or 'started' not in saved:
        raise ValueError('pre-registration launches cannot be recovered automatically')
    intent, started, failure = saved['intent'], saved['started'], saved.get('failed')
    role = intent.get('role', 'implement')
    start_kind = 'packet-review-started' if role == 'review' else 'editor-started'
    if (staging.digest(intent) != expected_intent_digest or intent['database'] != str(database)
            or intent.get('launch_mode') != 'systemd-user' or not started.get('systemd')
            or not isinstance(failure, dict) or failure.get('repair_required') is not True):
        raise ValueError(f'exact {start_kind} event required; a pre-stage reservation recovers only after '
                         'its failed launch released it')
    if role not in {'implement', 'review'}:
        raise ValueError('dispatch role changed')
    row = db.execute('SELECT * FROM packets WHERE id=?', (intent['job_id'],)).fetchone()
    if not row or row['digest'] != intent['digest'] or staging.digest(json.loads(row['job'])) != row['digest']:
        raise ValueError('dispatch assignment changed')
    stage = 'packet-review' if role == 'review' else 'editor'
    ready = 'candidate' if role == 'review' else 'queued'
    candidate = json.loads(row['candidate']) if row['candidate'] else None
    if (row['status'] != ready
            or (role == 'review' and intent.get('candidate_digest') != staging.digest(candidate))
            or (role == 'implement' and 'candidate_digest' in intent)):
        raise ValueError('pre-stage packet binding changed')
    events = resources.events(db)
    if any(kind == start_kind and event.get('dispatch_token') == token for _, kind, event in events):
        raise ValueError('stage started; resource-backed recovery required')
    registrations = [n for n, kind, event in events
                     if kind == 'editor-dispatch-started' and event.get('token') == token]
    failures = [n for n, kind, event in events if kind == dispatch.PREFIX+'failed' and event.get('token') == token]
    if len(registrations) != 1 or len(failures) != 1 or failures[0] <= registrations[0]:
        raise ValueError('exact registered and failed dispatch events required')
    registration, failed = registrations[0], failures[0]
    reserved = [(n, event) for n, kind, event in events
                if registration < n < failed and kind == 'fleet-resource-reserved'
                and event.get('stage') == stage and event.get('identity') == intent['job_id']]
    if len(reserved) != 1 or reserved[0][1]['reservation']['token'] != resource_token:
        raise ValueError('exact single stage reservation between registration and failure required')
    number, resource = reserved[0]
    owner = resource['reservation']['owner']
    if (resources.reservation(db, database, resource_token, owner) != (number, resource)
            or owner['host'] != started['process']['host'] or owner['executor'] != intent['executor']):
        raise ValueError('pre-stage reservation owner or binding changed')
    outcomes = [(n, kind, event) for n, kind, event in events
                if kind in {'fleet-resource-released', 'fleet-resource-retained'}
                and event.get('reservation', {}).get('token') == resource_token]
    if (len(outcomes) != 1 or outcomes[0][1] != 'fleet-resource-released' or not number < outcomes[0][0] < failed
            or outcomes[0][2].get('reservation') != resource['reservation']
            or outcomes[0][2].get('quiescence', {}).get('stopped') is not True):
        raise ValueError('the failed launch did not release its exact reservation before failing')
    retries = [n for n, kind, event in events if kind == 'stage-retry'
               and event.get('stage') == stage and event.get('identity') == intent['job_id']]
    if (retries[-1] if retries else None) != intent.get('retry_event'):
        raise ValueError('stage retry authority changed after dispatch')
    directory = Path(intent['directory'])
    attempt = directory/'attempt'
    # Each review path creates its attempt directory before the pause check and writes nothing into it.
    if (not directory.is_absolute() or directory.resolve() != directory or attempt.is_symlink()
            or (attempt.exists() and (not attempt.is_dir() or any(attempt.iterdir())))):
        raise ValueError('pre-stage launch has attempt artifacts')
    artifacts = []
    for path in (directory/'process-groups.jsonl', directory/'worker.log'):
        try:
            data = draft.read_bounded(path)
        except FileNotFoundError:
            artifacts.append({'path': str(path), 'absent': True})
        else:
            artifacts.append({'path': str(path), 'sha256': hashlib.sha256(data).hexdigest()})
    return {'intent': intent, 'started': started, 'status': row['status'], 'stage': stage,
            'resource': resource, 'release': outcomes[0][2]['quiescence'], 'registration_event': registration,
            'failure_event': failed, 'artifacts': artifacts}


def recover_released_pre_stage(database, token, *, expected_intent_digest, resource_token, reason):
    """Complete an exact stopped launch whose stage never started and whose reservation is already released."""
    with closing(staging.connect(database)) as db:
        initial = released_pre_stage_binding(db, database, token, expected_intent_digest, resource_token)
    legacy = Path(initial['resource']['legacy_database'])
    if not legacy.is_file() or legacy.resolve() == database:
        raise ValueError('exact distinct legacy ledger required')
    with flock(Path(initial['intent']['directory'])/'worker.lock', blocking=False):
        with closing(store.connect(legacy)) as ledger, closing(staging.connect(database)) as db:
            ledger.execute('BEGIN IMMEDIATE')
            db.execute('BEGIN IMMEDIATE')
            try:
                value = released_pre_stage_binding(db, database, token, expected_intent_digest, resource_token)
                if value != initial:
                    raise ValueError('pre-stage dispatch binding changed during recovery')
                reservation = value['resource']['reservation']
                retained = fleet.records(ledger).get(resource_token)
                if (not retained or retained['reservation'] != reservation or retained['release'] is None
                        or retained['release']['owner'] != reservation['owner']
                        or retained['release']['quiescence'] != value['release']):
                    raise ValueError('legacy ledger does not hold the exact stopped release')
                if any(item['owner']['stage'] == reservation['owner']['stage'] for item in fleet.active(ledger)):
                    raise ValueError('exact stage resource ownership remains active')
                identity = {
                    'contract': CONTRACT,
                    'mode': 'pre-stage-released-resource',
                    'dispatch_token': token,
                    'intent_digest': expected_intent_digest,
                    'resource_token': resource_token,
                    'registration_event': value['registration_event'],
                    'job_id': value['intent']['job_id'],
                    'reason': reason,
                    'binding_digest': staging.digest(value),
                    'artifacts': value['artifacts'],
                }
                previous = dispatch.launches(db)[token]
                if 'completed' in previous:
                    result = previous['completed'].get('result')
                    evidence = result.get('recovery') if isinstance(result, dict) else None
                    if (not isinstance(evidence, dict)
                            or {key: evidence.get(key) for key in identity} != identity
                            or not evidence.get('proof')
                            or result.get('status') != 'not-started'):
                        raise ValueError('dispatch completion differs from pre-stage recovery')
                else:
                    evidence = {**identity, 'proof': stopped_proof(value)}
                    result = {'token': token, 'status': 'not-started',
                              'job_id': value['intent']['job_id'], 'recovery': evidence}
                    staging.record(db, 'editor-dispatch-recovered', result)
                    staging.record(db, 'editor-dispatch-completed', {'token': token, 'result': result})
                ledger.commit()
                db.commit()
                return result
            except BaseException:
                ledger.rollback()
                db.rollback()
                raise


def recover(database, token, *, expected_intent_digest, expected_resource_token=None,
            expect_no_resource=False, reason):
    database = Path(database).resolve()
    if not database.is_file() or not isinstance(reason, str) or not reason.strip() or len(reason) > 500:
        raise ValueError('existing database and bounded recovery reason required')
    if expect_no_resource:
        if expected_resource_token is not None:
            raise ValueError('no-resource recovery cannot name a resource token')
        return recover_without_resource(database, token,
                                        expected_intent_digest=expected_intent_digest,
                                        reason=reason)
    if not isinstance(expected_resource_token, str) or not expected_resource_token:
        raise ValueError('resource-backed recovery requires the exact resource token')
    with closing(staging.connect(database)) as db:
        started_stage = stage_started(db, token)
    if started_stage is False:
        return recover_released_pre_stage(database, token, expected_intent_digest=expected_intent_digest,
                                          resource_token=expected_resource_token, reason=reason)
    with closing(staging.connect(database)) as db:
        initial = binding(db, database, token, expected_intent_digest, expected_resource_token)
    legacy = Path(initial['resource']['legacy_database'])
    if not legacy.is_file() or legacy.resolve() == database:
        raise ValueError('exact distinct legacy ledger required')
    with flock(Path(initial['intent']['directory'])/'worker.lock', blocking=False):
        with closing(store.connect(legacy)) as ledger, closing(staging.connect(database)) as db:
            ledger.execute('BEGIN IMMEDIATE')
            db.execute('BEGIN IMMEDIATE')
            try:
                value = binding(db, database, token, expected_intent_digest, expected_resource_token)
                active = {'reviewing', 'review-failed'} if value['intent'].get('role') == 'review' else {'running', 'parked'}
                if (value != initial or (value['status'] not in active
                                         and 'superseded_by' not in value
                                         and 'completed_result' not in value)):
                    raise ValueError('only the unchanged retained active or failed attempt may recover')
                reservation = value['resource']['reservation']
                retained = fleet.records(ledger).get(expected_resource_token)
                if not retained or retained['reservation'] != reservation:
                    raise ValueError('legacy fleet reservation changed')
                identity = {'contract': CONTRACT, 'dispatch_token': token, 'intent_digest': expected_intent_digest,
                            'resource_token': expected_resource_token, 'editor_event': value['editor_event'],
                            'attempt': value['editor']['attempt'], 'reason': reason,
                            'binding_digest':staging.digest({k:v for k,v in value.items() if k != 'status'}),
                            'artifacts':value['artifacts']}
                release = retained['release']
                if release is None:
                    evidence = {**identity, 'proof': stopped_proof(value)}
                    release = fleet.release(ledger, expected_resource_token, reservation['owner'],
                                            {'stopped': True, 'evidence': json.dumps(evidence, sort_keys=True)})
                else:
                    retained_evidence = json.loads(release['quiescence']['evidence'])
                    if release['owner'] != reservation['owner'] or release['quiescence']['stopped'] is not True:
                        raise ValueError('prior release is not this exact dispatch recovery')
                    if retained_evidence.get('contract') == CONTRACT or retained_evidence.get('proof'):
                        # A recovery already released this token, so it must be
                        # exactly this one; re-running is idempotent, adopting
                        # somebody else's recovery is not.
                        evidence = retained_evidence
                        if {k:evidence.get(k) for k in identity} != identity or not evidence.get('proof'):
                            raise ValueError('prior release is not this exact dispatch recovery')
                    else:
                        # The worker released its own reservation as it failed.
                        # That release is real and stopped, but it carries the
                        # worker's error rather than a recovery identity, so the
                        # launch could never be completed and dispatch stayed in
                        # repair-required forever. Adopt it, and keep this
                        # recovery's own stopped proof as the authorization -
                        # the retained release is never rewritten.
                        evidence = {**identity, 'proof': stopped_proof(value),
                                    'adopted_release': retained_evidence}
                failure_status = 'review-failed' if value['intent'].get('role') == 'review' else 'parked'
                terminal = value.get('completed_result') or {
                    'token': token,
                    'status': 'superseded' if 'superseded_by' in value else failure_status,
                }
                result = {**terminal, 'token': token, 'recovery': evidence}
                previous = dispatch.launches(db)[token]
                if 'completed' in previous:
                    if previous['completed'] != {'token': token, 'result': result}:
                        raise ValueError('dispatch completion differs from recovery')
                else:
                    if value['status'] in {'running', 'reviewing'}:
                        db.execute("UPDATE packets SET status=? WHERE id=?",
                                   (failure_status, value['intent']['job_id']))
                        failure_kind = ('packet-review-failed'
                                        if value['intent'].get('role') == 'review' else 'editor-parked')
                        staging.record(db, failure_kind, {'job_id':value['intent']['job_id'],
                            'attempt':value['editor']['attempt'],
                            'error':'checked stopped systemd dispatch recovery'})
                    staging.record(db, 'fleet-resource-released', {**value['resource'], 'quiescence':release['quiescence']})
                    staging.record(db, 'editor-dispatch-recovered', result)
                    staging.record(db, 'editor-dispatch-completed', {'token':token, 'result':result})
                ledger.commit()  # Durable exact release supports interruption before staging commit.
                db.commit()
                return result
            except BaseException:
                ledger.rollback()
                db.rollback()
                raise
