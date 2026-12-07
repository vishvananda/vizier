"""Opt-in host editor pump. Unknown launches are retained, never restarted."""

from contextlib import closing
import json
import os
from pathlib import Path
import platform
import re
import sqlite3
import subprocess
import sys
import time
import uuid

import card_agent_backend as backend
import card_agent_contract as contract
import card_agent_fleet_resources as fleet
import card_agent_optimistic as staging
import card_agent_optimistic_execution as execution
import card_agent_optimistic_cutover as cutover
import card_agent_optimistic_intake as intake
import card_agent_optimistic_resources as resources
import card_agent_optimistic_systemd as systemd
import card_agent_profiles as profiles
from card_agent_process import journal_groups
from card_agent_paths import ROOT
from card_agent_process import flock

PREFIX = 'editor-dispatch-'
WORKER_ENVIRONMENT = (
    'PATH', 'VIZIER_SRT_PATH', 'VIZIER_CLAUDE_PATH', 'VIZIER_CLAUDE_CAPACITY_HOLD',
    'VIZIER_CARD_AGENT_BINDINGS',
    'VIZIER_CARD_AGENT_HOST', 'VIZIER_CARD_BUILD_JOBS',
    'CARGO_HOME', 'RUSTUP_HOME', 'TMPDIR', 'LANG',
)


DEEP_REVIEW_BACKLOG = 6  # packets waiting for or in review
# Review never holds more than this many slots, so a worker added beyond four is an editor. Three reviewers
# matched a six-packet integrator on 2026-09-20; editing, on the one slot left, became the narrow lane.
MAX_REVIEWERS = 4
# Sol foundation editors at once. They used to count as reviewers ("its large-model editor takes a review
# slot"), so two foundation packets in editing held both review slots for hours and every candidate waited:
# on 2026-09-24 two Luna candidates sat unreviewed while the freed slots all went to more editors. Foundations
# and reviews are both Sol work, but the reviewer's slots are the pipeline's throughput; foundations get their
# own bound inside the editor pool instead.
FOUNDATION_SLOTS = 3
# A migration packet runs on the foundation editor but in its own slot (design/migration-lane.md "Scheduling"):
# behind queued foundations it would wait for both foundation slots, the starvation the lane's slots exist to avoid.
# One per model kind (owner, 2026-10-15: one packet in flight per kind): a Sol template unit, a Luna text form and,
# since the definition kind landed (2026-10-16), a Sol definition fold each run beside the others. A conversion runs
# no model and takes the class bound instead.
MIGRATION_SLOTS = 3
MAX_WORKERS = 6
# The workloads that hold a fleet `model` slot. The worker count is the fleet's model budget (the authority's
# `workers`, 6 beside a driver's `max_workers` 6), and the integrator's turn owns one of those slots
# (fleet.INTEGRATOR_MODEL), so model work here takes at most fleet.shared_model_slots(max_workers): five of six.
# On 2026-10-17 five editors and a review held all six and the integrator's turn waited seventeen minutes.
MODEL_WORKLOADS = ('review', 'implement', 'foundation', 'migration')


def harvest_first(queued):
    """Queued harvest packets ahead of the rest, each group in admission order.

    A harvest packet is eight verified cards for one short edit, and it was
    admitted behind whatever blocked packets were already waiting.
    """
    return sorted(queued, key=lambda item: '-ev-' not in item[0])


def review_slots(model_slots, review_backlog, *, held=False):
    """How many of the model slots packet review may hold; implementation gets the rest.

    `model_slots` is what the integrator's own slot leaves of the worker count (class_limits' `model`).
    """
    if held:
        # A Claude subscription reset is shared host capacity. Keep every
        # candidate untouched and give idle slots to implementation until
        # the recorded reset instead of manufacturing packet failures.
        return 0
    if model_slots == 1:
        return 1 if review_backlog else 0
    # One slot is always reserved for review and two drain an ordinary backlog. A deep
    # backlog takes every slot but one, because a waiting candidate ages: main moves
    # under it and its review starts with a merge across all of that. With two reviewers
    # and editors still producing, 24 candidates waited on 2026-09-19 and the one reviewed
    # that evening was 241 commits behind main and conflicted in ten files. Three reviewers
    # still fell behind on 2026-09-21 (eight candidates waiting), so a deep backlog now
    # takes four of the five slots; the backlog falling back under its threshold returns
    # those slots to the editors that fill it.
    wanted = 1 if review_backlog < 2 else 2 if review_backlog < DEEP_REVIEW_BACKLOG else MAX_REVIEWERS
    return min(model_slots - 1, wanted)

def worker_environment():
    """The bounded, non-secret tool environment inherited by transient units."""
    value = {key: os.environ[key] for key in WORKER_ENVIRONMENT if key in os.environ}
    if (not value.get('PATH') or any('\0' in item for item in value.values())
            or len(json.dumps(value, sort_keys=True).encode()) > 65536):
        raise ValueError('bounded worker tool environment with PATH required')
    return value


def systemd_identity(intent, pid):
    """Bind the actual worker to an independently managed, retained unit."""
    properties = ['Id', 'LoadState', 'MainPID', 'InvocationID', 'ControlGroup',
                  'ExecStart', 'KillMode', 'Delegate', 'Type', 'Restart']
    result = subprocess.run(['systemctl', '--user', 'show', intent['unit'],
                             '--property='+','.join(properties)], capture_output=True,
                            text=True, check=True, timeout=10)
    value = dict(line.split('=', 1) for line in result.stdout.splitlines() if '=' in line)
    command = Path(f'/proc/{pid}/cmdline').read_bytes().rstrip(b'\0').decode().split('\0')
    if (value.get('Id') != intent['unit'] or value.get('LoadState') != 'loaded'
            or value.get('MainPID') != str(pid) or command != intent['argv']
            or not re.fullmatch('[0-9a-f]{32}', value.get('InvocationID', ''))
            or not value.get('ControlGroup', '').startswith('/') or value['ControlGroup'] == '/'
            or not value.get('ExecStart') or value.get('KillMode') != 'control-group'
            or value.get('Delegate') != 'no' or value.get('Type') != 'exec' or value.get('Restart') != 'no'):
        raise ValueError('worker lacks exact independently managed systemd ownership')
    executable = systemd.stable_exec_start(intent['unit'])
    if executable != {'path':intent['argv'][0], 'argv':intent['argv']}:
        raise ValueError('systemd executable differs from exact worker intent')
    return {'unit':value['Id'], 'invocation_id':value['InvocationID'],
            'control_group':value['ControlGroup'], 'exec_start':value['ExecStart'], 'executable':executable}


def record(database, kind, value):
    with closing(staging.connect(database)) as db, db:
        staging.record(db, PREFIX + kind, value)


def record_completion(database, value):
    """Persist terminal dispatch state across a short competing SQLite write.

    Stage completion is already durable before this lifecycle record. A single
    lock failure here used to strand a successful launch as unknown forever,
    despite its packet and fleet release both being complete. Keep the worker's
    independently managed unit alive for three bounded writes; checked recovery
    remains the fail-closed path if all three lose the race.
    """
    for attempt in range(3):
        try:
            record(database, 'completed', value)
            return
        except sqlite3.OperationalError as error:
            if 'locked' not in str(error).lower() or attempt == 2:
                raise
            time.sleep(1)


def process_identity(pid):
    """Host boot/process-start identity, not a reusable PID or elapsed lease."""
    proc = Path('/proc')
    if (proc / 'sys/kernel/random/boot_id').is_file():
        boot = (proc / 'sys/kernel/random/boot_id').read_text().strip()
        fields = (proc / str(pid) / 'stat').read_text().rsplit(')', 1)[1].split()
        if fields[0] == 'Z':
            raise ProcessLookupError('dispatch worker is a zombie')
        started = fields[19]
    else:
        state = subprocess.check_output(
            ['ps', '-p', str(pid), '-o', 'stat='], text=True, timeout=2).strip()
        if not state or state.startswith('Z'):
            raise ProcessLookupError('dispatch worker is absent or a zombie')
        started = subprocess.check_output(
            ['ps', '-p', str(pid), '-o', 'lstart='], text=True, timeout=2).strip()
        boot = subprocess.check_output(
            ['sysctl', '-n', 'kern.boottime'], text=True, timeout=2).strip()
    return {'pid': pid, 'boot': boot, 'start': started, 'host': platform.node()}


def approved(db, identity, role='implement'):
    if role not in {'implement', 'review'}:
        raise ValueError('dispatch role must be implement or review')
    row = db.execute('SELECT * FROM packets WHERE id=?', (identity,)).fetchone()
    expected = 'queued' if role == 'implement' else 'candidate'
    if not row or row['status'] != expected:
        raise ValueError(f'dispatch requires a {expected} packet')
    job = json.loads(row['job'])
    if staging.digest(job) != row['digest']:
        raise ValueError('queued assignment digest changed')
    from card_agent_optimistic_transfer import approved as transferred
    if completion := transferred(db,identity,job,row['digest']):
        retry_stage = 'editor' if role == 'implement' else 'packet-review'
        retry=db.execute("SELECT id FROM history WHERE kind='stage-retry' AND "
            "json_extract(payload,'$.stage')=? AND json_extract(payload,'$.identity')=? ORDER BY id DESC LIMIT 1",
            (retry_stage, identity)).fetchone()
        return {'job_id':identity,'digest':row['digest'],'approval':completion['manifest_digest'],
                'retry_event':retry[0] if retry else None, 'role': role,
                **({'candidate_digest': staging.digest(json.loads(row['candidate']))}
                   if role == 'review' else {})}
    if job.get('job_kind') in contract.CARDLESS_KINDS:
        # A discovery fix or a migration assigns no card, so no cohort intake fenced it: its planner's admission
        # record, bound to the frozen intake batch or manifest it reserved, is its approval
        # (card_agent_discovery_planner.approval, card_agent_migration_planner.approval).
        if job['job_kind'] == contract.MIGRATION_KIND:
            from card_agent_migration_planner import approval as cardless_approval
        else:
            from card_agent_discovery_planner import approval as cardless_approval
        approval = cardless_approval(db, identity, job, row['digest'])
        retry_stage = 'editor' if role == 'implement' else 'packet-review'
        retry = db.execute("SELECT id FROM history WHERE kind='stage-retry' AND "
                           "json_extract(payload,'$.stage')=? AND json_extract(payload,'$.identity')=? "
                           "ORDER BY id DESC LIMIT 1", (retry_stage, identity)).fetchone()
        return {'job_id': identity, 'digest': row['digest'], 'approval': approval['manifest_digest'],
                'retry_event': retry[0] if retry else None, 'role': role,
                **({'candidate_digest': staging.digest(json.loads(row['candidate']))}
                   if role == 'review' else {})}
    completions = [json.loads(r[0]) for r in db.execute('SELECT payload FROM history WHERE kind=?',
                                                    (intake.COMPLETED,))]
    # A corrected assignment inherits its predecessor's intake approval.
    admitted, digest, original = identity, row['digest'], job
    while not (matches := [v for v in completions if v.get('jobs', {}).get(admitted) == digest]):
        event = db.execute("SELECT payload FROM history WHERE kind='packet-superseded' "
                           "AND json_extract(payload,'$.successor')=?", (admitted,)).fetchone()
        if not event or json.loads(event[0])['successor_digest'] != digest:
            break
        event = json.loads(event[0])
        predecessor = db.execute('SELECT job,digest FROM packets WHERE id=?', (event['predecessor'],)).fetchone()
        if not predecessor or predecessor['digest'] != event['predecessor_digest']:
            raise ValueError('superseded assignment lost its predecessor')
        admitted, digest, original = event['predecessor'], predecessor['digest'], json.loads(predecessor['job'])
    if len(matches) != 1:
        raise ValueError('packet lacks unique completed intake approval')
    completion = matches[0]
    _, fences = resources.scope(db, 'editor' if role == 'implement' else 'packet-review', identity)
    if not fences:
        raise ValueError('automatic dispatch requires live fenced intake')
    with closing(intake.readonly(fences[0]['database'])) as legacy:
        for fence in fences:
            cutover.require(legacy, fence)
        intent = intake.prior(legacy, completion['owner'], intake.INTENDED)
        done = intake.prior(legacy, completion['owner'], intake.COMPLETED)
    if (done != completion or not intent or staging.digest(intent['manifest']) != completion['manifest_digest']
            or intent['manifest_digest'] != completion['manifest_digest']
            or intent['manifest']['database'] != str(Path(db.execute('PRAGMA database_list').fetchone()[2]).resolve())
            or original not in intent['manifest']['inputs']['jobs']):
        raise ValueError('intake approval changed or is incomplete')
    retry_stage = 'editor' if role == 'implement' else 'packet-review'
    retry = db.execute("SELECT id FROM history WHERE kind='stage-retry' AND "
                       "json_extract(payload,'$.stage')=? AND json_extract(payload,'$.identity')=? "
                       "ORDER BY id DESC LIMIT 1", (retry_stage, identity)).fetchone()
    return {'job_id': identity, 'digest': row['digest'], 'approval': completion['manifest_digest'],
            'retry_event': retry[0] if retry else None, 'role': role,
            **({'candidate_digest': staging.digest(json.loads(row['candidate']))}
               if role == 'review' else {})}


def launches(db):
    values = {}
    for row in db.execute('SELECT kind,payload FROM history WHERE kind LIKE ? ORDER BY id', (PREFIX+'%',)):
        event = json.loads(row['payload'])
        token = event['token']
        if row['kind'] == PREFIX+'intended':
            if token in values:
                raise ValueError('duplicate dispatch intent')
            values[token] = {'intent': event}
        elif token in values:
            key = row['kind'][len(PREFIX):]
            if key in values[token]:
                raise ValueError('duplicate dispatch lifecycle event')
            values[token][key] = event
        else:
            raise ValueError('dispatch lifecycle lost its original intent')
    return values


def status(database):
    with closing(staging.connect(database)) as db:
        values = launches(db)
    result = []
    for token, value in values.items():
        phase = 'complete' if 'completed' in value else 'unknown-launch'
        worker = value.get('started', {}).get('process')
        if phase != 'complete' and worker and 'failed' not in value:
            try:
                if process_identity(worker['pid']) == worker:
                    phase = 'running'
            except (OSError, ValueError, IndexError):
                pass
        result.append({'token': token, 'job_id': value['intent']['job_id'],
                       'role': value['intent'].get('role', 'implement'), 'status': phase,
                       'intent_digest': staging.digest(value['intent']),
                       'directory': value['intent']['directory'],
                       'repair_required': phase == 'unknown-launch'})
    return result


def lane_name(job, role):
    return 'opus-packet-review' if role == 'review' else json.loads(job).get('execution_profile', 'luna-edit')


def lane_profile(job, role):
    name = lane_name(job, role)
    return name, profiles.resolve(name)


def workload_class(job, role, *, model_repair=False):
    """Reserve review throughput independently of its configured model.

    A template packet's review is native: seconds of Git reads with no model,
    so it takes no reviewer slot, ignores the reviewer's placement and credential
    hold, and is bounded only by the worker count. A foundation packet's review
    runs no model either (card_agent_foundation_review), only the runner's
    checks, so it is native too. Its large-model editor takes a review slot.
    A class packet's editor runs no model either (resources.editor_is_native):
    it generates its cards' cases from templates and runs the checks, so it is
    `class` work with its own bound, fleet.CLASS_EDITORS, outside the editor
    slots that the model's `workers` limit sizes. Until 2026-09-24 three class
    packets in editing held three of the six model slots and a fourth waited
    on "shared fleet capacity is occupied". Classifying reads no binding: a
    role the deployment has not bound fails at its own launch, not every
    packet's.
    """
    value = json.loads(job)
    if role == 'review' and execution.native_review(value) and not model_repair:
        return 'native'
    if role == 'review':
        return 'review'
    if resources.editor_is_native(value):
        return 'class'
    if value.get('job_kind') == contract.MIGRATION_KIND:
        return 'migration'
    return 'implement' if lane_name(job, role) == 'luna-edit' else 'foundation'


def class_limits(max_workers, review_limit):
    """How many workers each class may hold.

    Model work (MODEL_WORKLOADS) shares `model`, the worker count less the integrator's own slot
    (fleet.shared_model_slots): reviews hold theirs, foundations at most FOUNDATION_SLOTS of the rest,
    migrations at most MIGRATION_SLOTS beside them, Luna editors the rest. A native review is bounded by the
    worker count alone, and no-model class editors by their own build bound, which the fleet's `class`
    resource mirrors.
    """
    model = fleet.shared_model_slots(max_workers)
    editors = max(0, model - review_limit)
    return {'model': model, 'review': review_limit, 'foundation': min(FOUNDATION_SLOTS, editors),
            'implement': editors, 'native': max_workers, 'class': fleet.CLASS_EDITORS,
            'migration': min(MIGRATION_SLOTS, editors)}


def tick(database, state_dir, max_workers=4, *, launch_mode='direct'):
    """Launch what the queue allows: `max_workers` launches in all, of which at most class_limits' `model`
    (the worker count less the integrator's own slot) hold a model."""
    database, state = Path(database).resolve(), Path(state_dir).resolve()
    if not database.is_file() or not 1 <= max_workers <= MAX_WORKERS or launch_mode not in {'direct','systemd-user'}:
        raise ValueError(f'existing staging database and one to {MAX_WORKERS} workers required')
    process_identity(os.getpid())
    state.mkdir(parents=True, exist_ok=True)
    with flock(state/'dispatcher.lock', blocking=False):
        current = status(database)
        occupied = [v for v in current if v['status'] != 'complete']
        with closing(staging.connect(database)) as db:
            if staging.config(db)['paused']:
                return {'status': 'paused', 'launches': current}
            queued = [(r['id'], workload_class(r['job'], 'implement'), r['job']) for r in db.execute(
                "SELECT id,job FROM packets WHERE status='queued' ORDER BY rowid")]
            queued = harvest_first(queued)
            reviewable = [(r['id'], workload_class(r['job'], 'review', model_repair=resources.model_repair(db,r['id'])), r['job']) for r in db.execute(
                "SELECT id,job FROM packets WHERE status='candidate' ORDER BY rowid")]
            occupied_classes = {'review': 0, 'implement': 0, 'native': 0, 'foundation': 0, 'class': 0,
                                'migration': 0}
            for item in occupied:
                row = db.execute('SELECT job FROM packets WHERE id=?', (item['job_id'],)).fetchone()
                if row is None:
                    raise ValueError('active dispatch lost its packet')
                occupied_classes[workload_class(row['job'], item.get('role', 'implement'),
                    model_repair=resources.model_repair(db,item['job_id']))] += 1
        review_backlog = (sum(kind == 'review' for _, kind, _ in reviewable)
                          + sum(kind == 'review' for _, kind, _ in queued)
                          + occupied_classes['review'])
        review_profile = profiles.resolve('opus-packet-review')
        review_channel = profiles.credential_channel(review_profile.backend)
        review_hold = backend.capacity_hold(review_channel) if review_channel else None
        review_limit = review_slots(fleet.shared_model_slots(max_workers), review_backlog,
                                    held=review_hold is not None)
        limits = class_limits(max_workers, review_limit)
        work = [('review', identity, kind, job) for identity, kind, job in reviewable]
        work += [('implement', identity, kind, job) for identity, kind, job in queued]
        launched, unlaunchable = [], []
        launched_classes = {'review': 0, 'implement': 0, 'native': 0, 'foundation': 0, 'class': 0,
                            'migration': 0}
        for role, identity, workload, job in work:
            if len(occupied)+len(launched) >= max_workers:
                break
            # No-model work (a template packet's editor, a native review) runs here on the staging host whatever
            # its model role's placement: the runner exempts it (card-agent-runner.prepare). Model work runs where
            # its role is placed; a role placed on another host is claimed by that host's services
            # (card_agent_optimistic_remote_editor, the packet reviewers).
            try:
                profile = review_profile if role == 'review' else lane_profile(job, role)[1]
                if role == 'review' and workload == 'native' and lane_name(job, 'implement') == profiles.FOUNDATION_EDIT:
                    # A foundation's no-model review runs the runner under its editor's role: an unbound role
                    # would fail it there, so it stops here as unlaunchable instead.
                    lane_profile(job, 'implement')
            except ValueError as error:
                # A role the bindings file does not bind (see profiles.BOUND_ROLES) stops only its own packets.
                unlaunchable.append({'job_id': identity, 'role': role, 'error': str(error)[:500]})
                continue
            if workload not in {'native', 'class'} and profile.placement != profiles.logical_host():
                continue
            # Neither no-model class holds a model credential, so neither waits on its capacity.
            channel = None if workload in {'native', 'class'} else profiles.credential_channel(profile.backend)
            if channel and backend.capacity_hold(channel) is not None:
                continue
            if occupied_classes[workload] + launched_classes[workload] >= limits[workload]:
                continue
            # Model work leaves the integrator's slot alone, whatever the per-class split allows.
            if workload in MODEL_WORKLOADS and sum(occupied_classes[kind] + launched_classes[kind]
                                                   for kind in MODEL_WORKLOADS) >= limits['model']:
                continue
            # Foundations and migrations share the editor pool with Luna: together they stay within its slots.
            if workload in {'foundation', 'migration'} and sum(
                    occupied_classes[kind] + launched_classes[kind]
                    for kind in ('implement', 'foundation', 'migration')) >= limits['implement']:
                continue
            if any(v['job_id'] == identity for v in occupied):
                continue
            with closing(staging.connect(database)) as db, db:
                db.execute('BEGIN IMMEDIATE')
                try:
                    binding = approved(db, identity, role)
                except ValueError as error:
                    # An unapproved packet stops only itself: the rest of the queue still launches.
                    unlaunchable.append({'job_id': identity, 'role': role, 'error': str(error)[:500]})
                    continue
                # Cross-state-directory controllers also share this durable fence.
                retained = [v for v in launches(db).values() if 'completed' not in v]
                if len(retained) >= max_workers:
                    break
                if any(v['intent']['job_id'] == identity for v in retained):
                    continue
                token = uuid.uuid4().hex
                directory = state/token
                directory.mkdir(exist_ok=False)
                intent = {**binding, 'token': token, 'directory': str(directory),
                          'database': str(database), 'executor': staging.git(ROOT, 'rev-parse', 'HEAD')}
                argv = [sys.executable, str(ROOT/'scripts/card-agent-optimistic-dispatch.py'),
                        '--database', str(database), 'worker', token]
                if launch_mode == 'systemd-user':
                    intent.update(launch_mode=launch_mode,
                                  unit=f'vizier-optimistic-{role}-'+token+'.service', argv=argv,
                                  environment=worker_environment())
                staging.record(db, PREFIX+'intended', intent)
            # Spawn ambiguity deliberately leaves the intent unresolved.
            if launch_mode == 'systemd-user':
                subprocess.run(['systemd-run', '--user', '--unit='+intent['unit'],
                    '--property=Type=exec', '--property=KillMode=control-group', '--property=Delegate=no', '--property=Restart=no',
                    '--property=CollectMode=inactive', '--working-directory='+str(ROOT),
                    '--property=StandardOutput=append:'+str(directory/'worker.log'),
                    '--property=StandardError=inherit',
                    *(f'--setenv={key}={value}' for key,value in sorted(intent['environment'].items())),
                    '--', *argv],
                    capture_output=True, text=True, check=True, timeout=15)
                launched.append({'token':token, 'job_id':identity, 'role':role, 'unit':intent['unit']})
                launched_classes[workload] += 1
                continue
            with (directory/'worker.log').open('ab') as log:
                child = subprocess.Popen([sys.executable, str(ROOT/'scripts/card-agent-optimistic-dispatch.py'),
                    '--database', str(database), 'worker', token], cwd=ROOT, stdin=subprocess.DEVNULL,
                    stdout=log, stderr=subprocess.STDOUT, start_new_session=True)
            launched.append({'token': token, 'job_id': identity, 'role':role, 'pid': child.pid})
            launched_classes[workload] += 1
        return {'status': 'repair-required' if any(v['repair_required'] for v in current) else 'ticked',
                'launched': launched, 'launches': current,
                **({'unlaunchable': unlaunchable, 'reason': unlaunchable[0]['error']} if unlaunchable else
                   {'reason': 'review lane held until its configured Claude capacity resets'}
                   if review_hold is not None else {}),
                **({'review_capacity_hold': review_hold} if review_hold is not None else {})}


def close_unstarted(database, token, intent, refused):
    """Close a dispatch whose worker never registered, so its slot is not lost.

    Best effort by construction: the caller holds the token's exclusive worker
    lock and has proven nothing started, but the close writes to the same
    database that may have just refused it. A failure here leaves exactly the
    old behaviour, so it must never replace the reason the worker stopped.
    """
    try:
        result = {'token': token, 'refused': refused, 'job_id': intent['job_id'],
                  'process': process_identity(os.getpid())}
        record(database, 'recovered', result)
        record(database, 'completed', {'token': token, 'result': result})
        return result
    except Exception as error:
        print(f'unstarted dispatch {token} left open: {error}', file=sys.stderr)
        return None


def close_unregistered(database, token, intent):
    """Close a launch whose worker never registered, proving nothing is alive.

    `binding()` refuses a pre-registration launch on purpose: recovery is built
    from a registration, and there is none. A worker now closes its own crash,
    but a launch stranded before that fix -- or by a crash that could not reach
    the database -- is unreachable by every checked path while still counting
    against max_workers and holding the whole lane at repair-required.

    Two independent facts prove nothing is running under the token: its
    transient unit is not active, and its exclusive worker lock is free. The
    lock is also the interlock, because a worker takes it before its
    registration transaction, so the state is re-read while holding it.
    """
    unit = intent.get('unit')
    if intent.get('launch_mode') != 'systemd-user' or not unit:
        return None
    state = systemd.properties(unit)
    if state['ActiveState'] not in {'failed', 'inactive'}:
        return None
    try:
        with flock(Path(intent['directory'])/'worker.lock', blocking=False):
            with closing(staging.connect(database)) as db:
                current = launches(db).get(token)
            if not current or set(current) != {'intent'} or current['intent'] != intent:
                return None
            return close_unstarted(
                database, token, intent,
                f"worker never registered; unit {state['ActiveState']}/{state['SubState']}")
    except BlockingIOError:
        return None


def worker(database, token):
    database = Path(database).resolve()
    with closing(staging.connect(database)) as db:
        saved = launches(db).get(token)
    if not saved or set(saved) != {'intent'}:
        raise ValueError('exact unstarted dispatch intent required')
    intent = saved['intent']
    directory = Path(intent['directory'])
    with flock(directory/'worker.lock', blocking=False):
        refused = None
        try:
            with closing(staging.connect(database)) as db, db:
                db.execute('BEGIN IMMEDIATE')
                if (launches(db).get(token) != saved or intent['database'] != str(database)
                        or intent['executor'] != staging.git(ROOT, 'rev-parse', 'HEAD')
                        or (intent.get('launch_mode') == 'systemd-user'
                            and intent.get('environment') != worker_environment())
                        or approved(db, intent['job_id'], intent.get('role', 'implement')) != {
                            key: intent[key] for key in ('job_id', 'digest', 'approval', 'retry_event',
                                                         'role', 'candidate_digest') if key in intent}):
                    refused = 'dispatch intent changed before worker start'
                else:
                    registration = {'token':token, 'process':process_identity(os.getpid())}
                    if intent.get('launch_mode') == 'systemd-user':
                        registration['systemd'] = systemd_identity(intent, os.getpid())
                    staging.record(db, PREFIX+'started', registration)
        except BaseException as error:
            # A crash here owns the same proof an explicit refusal does, and it
            # is the only thing that ever will: this worker holds the token's
            # exclusive lock and never reached registration, so nothing started
            # and nothing was reserved. Only the refusal below used to close the
            # dispatch, so any other failure -- `database is locked` is the one
            # seen in production -- stranded the intent where no checked
            # recovery can reach it, because recovery requires a registration.
            # Closing can fail against the same database; then the launch is no
            # worse off than before and the original error is still the story.
            close_unstarted(database, token, intent, f'{type(error).__name__}: {error}'[:1500])
            raise
        if refused:
            # Close the dispatch here, outside that transaction so the record
            # survives the raise. A worker refusing before it registers owns the
            # proof the checked recovery demands and cannot reconstruct later: it
            # holds this token's exclusive lock and saw only the intent, so
            # nothing started and nothing was reserved. Left open, the intent is
            # unresolvable — `status` calls it unknown-launch forever and `tick`
            # counts it against max_workers, so one refusal costs a worker slot
            # for the life of the state directory.
            close_unstarted(database, token, intent, refused)
            raise ValueError(refused)
        def journal(value):
            with (directory/'process-groups.jsonl').open('a') as stream:
                stream.write(json.dumps({'token':token, **value}, sort_keys=True)+'\n')
                stream.flush()
                os.fsync(stream.fileno())
        try:
            with journal_groups(journal):
                runner = (execution.run_packet_review if intent.get('role') == 'review'
                          else execution.run_packet)
                result = runner(database, intent['job_id'], directory/'attempt', dispatch_token=token)
        except BaseException as error:
            record(database, 'failed', {'token':token, 'error':str(error)[:1500], 'repair_required':True})
            raise
        record_completion(database, {'token':token, 'result':result})
        return result
