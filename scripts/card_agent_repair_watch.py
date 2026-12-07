"""Persistent Codex or Claude repair dispatcher; no coordinator mutation in the watcher."""

from contextlib import closing
import hashlib
import json
import os
import re
from pathlib import Path
import shlex
import signal
import subprocess
import time

import card_agent_backend as backend
import card_agent_optimistic_dispatch as dispatch
import card_agent_profiles as profiles
import card_agent_repair_watch_store as store
import card_agent_repair_watch_resources as fleet
import card_agent_repair_rate as rate
from card_agent_process import flock

OBJECTIVE_REARM_SECONDS = 6 * 3600


def atomic_json(path, value):
    temporary = path.with_suffix('.tmp')
    temporary.write_text(json.dumps(value, indent=2)+'\n')
    temporary.replace(path)


def probe(config, fleet_intent=None):
    reader = Path(__file__).with_name('card_agent_repair_watch_read.py')
    command = ['python3', '-', config['database'], config['service']]
    if optimistic := optimistic_config(config):
        command.append(json.dumps(optimistic))
        if fleet_config := fleet.configuration(config):
            command.append(json.dumps(fleet_config))
            if fleet_intent is not None:
                command.append(json.dumps(fleet_intent))
    result = subprocess.run(['ssh', '-o', 'BatchMode=yes', '-o', 'ConnectTimeout=5',
                             config['ssh'], shlex.join(command)], input=reader.read_text(),
                            capture_output=True, text=True, timeout=40, check=True)
    return json.loads(result.stdout)


def discovery_setting_ok(value):
    """The driver's optional discovery fix lane setting, mirrored as the driver itself validates it."""
    if value is None:
        return True
    from card_agent_discovery_planner import MAX_FIXES
    return (isinstance(value, dict) and set(value) == {'intake', 'max_fixes'}
            and isinstance(value['intake'], str) and Path(value['intake']).is_absolute()
            and type(value['max_fixes']) is int and 0 <= value['max_fixes'] <= MAX_FIXES)


def migration_setting_ok(value):
    """The driver's optional migration lane setting, mirrored as the driver itself validates it."""
    if value is None:
        return True
    from card_agent_migration_planner import settings_ok
    return settings_ok(value)


def optimistic_config(config):
    value = config.get('optimistic')
    if value is None:
        return None
    required = {'database','worktree','executor_commit','owner'}
    if (not isinstance(value,dict) or not required <= value.keys()
            or value.keys()-required-{'manage_ready','editor_dispatch','driver','integrator'}
            or any(not isinstance(value[k],str) or not value[k] for k in required)
            or not Path(value['database']).is_absolute() or not Path(value['worktree']).is_absolute()
            or not re.fullmatch(r'[0-9a-f]{40}',value['executor_commit'])
            or type(value.get('manage_ready',False)) is not bool
            or type(value.get('editor_dispatch',False)) is not bool
            or type(value.get('integrator',False)) is not bool):
        raise ValueError('optimistic config requires absolute database/worktree, exact executor_commit, owner and optional manage_ready/editor_dispatch/integrator booleans')
    if 'driver' in value:
        driver = value['driver']
        if (not value.get('editor_dispatch') or not isinstance(driver, dict)
                or set(driver) - {'admit_cohorts', 'class_admission', 'discovery', 'migration'} != {'state_dir','legacy','owner_prefix','max_workers','interval_seconds'}
                or not discovery_setting_ok(driver.get('discovery'))
                or not migration_setting_ok(driver.get('migration'))
                or type(driver.get('admit_cohorts', True)) is not bool
                or type(driver.get('class_admission', True)) not in (bool, str)
                or driver.get('class_admission', True) not in (True, False, 'on-change')
                or any(not isinstance(driver[k],str) or not Path(driver[k]).is_absolute() for k in ('state_dir','legacy'))
                or not isinstance(driver['owner_prefix'],str) or not re.fullmatch('optimistic-canary-[a-z0-9-]{1,57}',driver['owner_prefix'])
                or type(driver['max_workers']) is not int or not 1 <= driver['max_workers'] <= dispatch.MAX_WORKERS
                or type(driver['interval_seconds']) is not int or not 5 <= driver['interval_seconds'] <= 60):
            raise ValueError('driver requires exact state/legacy/campaign bounds and editor_dispatch enabled')
    return value


def optimistic_guidance(config):
    value = optimistic_config(config)
    if not value:
        return '\nOptimistic staging is not configured. Do not operate on staging databases.'
    return ('\nAuthorized optimistic staging on SSH host '+config['ssh']+': '+json.dumps(value,sort_keys=True)+
        '\nRead design/card-optimistic-cutover.md. '
        'Use only the pinned workflow checkout and checked card-agent-optimistic.py commands. '
        'Recheck the live executor commit, reservations, active attempts and owner pauses before acting. '
        'Configured owner identifies scope, not permission to bypass a reservation or publication gate. '
        'The optimistic snapshot is evidence, not authority to retire legacy lanes.' +
        ('\nThe deterministic driver owns approved queued intake/editor scheduling. '
         'Inspect driver.json under its configured state_dir for per-operation health. '
         'Do not expand campaign approval or reset its charged intent. Driver restart '
         'must preserve independent worker units; never restart an ambiguous worker or '
         'release ownership from heartbeat age. Use checked dispatch-recovery with exact '
         'retained intent and systemd ownership evidence.' if value.get('driver') else '') +
        ('\nThe staging integrator unit and its workers drive every batch from freeze to settlement '
         '(card-agent-optimistic-integrator.py status shows the active batch). Only a blocked batch is '
         'yours: fix its cause, then unblock it through that CLI.' if value.get('integrator') else ''))


def poll(db, config, state):
    try:
        # Status shows the configured model before its first turn; an invalid
        # binding becomes a poll error, which also blocks dispatch.
        selected, model, effort = binding(config)
        with db:
            store.set_setting(db, 'execution', {'backend': selected, 'model': model, 'reasoning_effort': effort})
        pending = store.setting(db, fleet.PENDING)
        intent = ({'token': pending['token'], 'owner': pending['owner'], 'state': str(state.resolve())}
                  if pending else None)
        snapshot = watch_objective(db, config, probe(config, intent))
        with db:
            supervisor_channel = profiles.credential_channel(selected)
            store.set_setting(db, 'capacity_hold',
                              backend.capacity_hold(supervisor_channel) if supervisor_channel else None)
            store.observe(db, snapshot)
            store.set_setting(db, 'poll_error', None)
        atomic_json(state/'snapshot.json', snapshot)
    except (OSError, ValueError, subprocess.SubprocessError) as error:
        # An unreachable probe cannot prove recovery or justify queue mutations.
        with db:
            store.set_setting(db, 'poll_error', str(error)[:1500])
    atomic_json(state/'inbox.json', store.status(db))


def objective_config(config):
    """A standing operator objective wakes the supervisor when work goes quiet."""
    value = config.get('objective')
    if value is None:
        return None
    if (not isinstance(value, dict) or value.keys() - {'description', 'idle_minutes', 'complete'}
            or not isinstance(value.get('description'), str)
            or not 1 <= len(value['description'].strip()) <= 500
            or type(value.get('idle_minutes', 45)) is not int or not 15 <= value.get('idle_minutes', 45) <= 720
            or type(value.get('complete', False)) is not bool):
        raise ValueError('objective requires a description, idle_minutes 15-720 and a boolean complete')
    return value


INTEGRATED = ('frozen', 'merging', 'conflict', 'review-required', 'validating', 'validation-failed',
              'awaiting-review', 'reviewing', 'review-rejected', 'review-failed', 'validated-handoff')


def in_flight(snapshot):
    """Running work ends in progress or a failure of its own; it is not a stall."""
    staged = snapshot.get('optimistic') or {}
    # The staging integrator drives an unblocked batch through every step itself.
    running = INTEGRATED if staged.get('integrator') else ('validating', 'reviewing')
    return (snapshot.get('active_leases', 0)
            + sum(b.get('status') in running and not b.get('blocked') for b in staged.get('batches', []))
            + sum(d.get('status') == 'running' for d in staged.get('editor_dispatch', [])))


def watch_objective(db, config, snapshot, now=None):
    """Raise one objective incident per stall while the objective is open.

    A stall is no running work, no active incident and no new coordinator,
    staging or delivery marker for idle_minutes. Each stall is a new
    incident, so an old one's attempts never block it. A stall that outlasts
    OBJECTIVE_REARM_SECONDS starts another, so a parked objective is retried
    a few times a day rather than abandoned.
    """
    objective = objective_config(config)
    now = time.time() if now is None else now
    # The supervisor's own credential, so a spent subscription does not park an
    # objective that a different channel could still run.
    own_channel = profiles.credential_channel(binding(config)[0])
    markers = sorted({m for values in snapshot.get('progress', {}).values() for m in values})
    digest = hashlib.sha256(json.dumps(markers).encode()).hexdigest()
    with db:
        if store.setting(db, 'progress_digest') != digest:
            store.set_setting(db, 'progress_digest', digest)
            store.set_setting(db, 'progress_at', now)
    if not objective or objective.get('complete'):
        return snapshot
    since = store.setting(db, 'progress_at', now)
    last_turn = db.execute('SELECT MAX(COALESCE(finished, started)) FROM turns').fetchone()[0] or 0
    # An incident waiting on capacity or another owner's claim is not being
    # worked on, so it cannot hide a stall behind it.
    waiting = snapshot.get('capacity_waits', {})
    busy = [row[0] for row in db.execute("""SELECT scope FROM incidents WHERE scope!='objective'
        AND status IN ('pending','running','verifying')""") if row[0] not in waiting]
    if (busy or in_flight(snapshot)
            or (own_channel and backend.capacity_hold(own_channel, now))
            or now - max(since, last_turn) < objective.get('idle_minutes', 45) * 60):
        return snapshot
    reason = ('standing objective incomplete: ' + objective['description'].strip()
              + '; no pipeline progress since ' + time.strftime('%Y-%m-%dT%H:%M:%SZ', time.gmtime(since)))
    period = int((now - since) // OBJECTIVE_REARM_SECONDS)
    if period:
        reason += f' (quiet period {period + 1})'
    return {**snapshot, 'failures': [*snapshot['failures'], {'scope': 'objective', 'reason': reason}],
            'progress': {**snapshot['progress'], 'objective': markers}}


def binding(config):
    """The operator's supervisor binding is deployment configuration."""
    selected = config.get('backend', 'codex')
    if selected not in profiles.BACKENDS:
        raise ValueError('repair backend must be codex or claude')
    defaults = ('gpt-6-astra', 'low') if selected == 'codex' else ('claude-opus-5-5', 'high')
    model, effort = config.get('model', defaults[0]), config.get('effort', defaults[1])
    if not profiles.valid_model(model) or effort not in profiles.EFFORTS:
        raise ValueError('repair model/effort must be a valid deployment binding')
    return selected, model, effort


def command(config, thread, output):
    selected, model, effort = binding(config)
    # This is an explicitly trusted fleet operator, not an untrusted card editor.
    # Existing checked admission/upgrade tools retain their own proof boundaries.
    if selected == 'claude':
        # Claude refuses to restore bypass mode on --resume unless each launch
        # passes the explicit skip flag, so every turn does.
        args = [config.get('claude') or backend.claude_path(), '-p', '--output-format', 'stream-json',
                '--verbose', '--model', model, '--effort', effort,
                '--dangerously-skip-permissions', '--strict-mcp-config',
                '--disallowedTools', ','.join(backend.SUPERVISOR_DENIED_TOOLS)]
        agents = Path(config['worktree']) / 'AGENTS.md' if config.get('worktree') else None
        if agents is not None and agents.is_file():
            args += ['--append-system-prompt-file', str(agents)]
        # The result event, not Claude, writes the final message to `output`.
        return args + (['--resume', thread] if thread else [])
    args = [config.get('codex', 'codex'), 'exec', '--model', model,
            '--config', f'model_reasoning_effort={effort}', '--config', backend.CODEX_WAIT_CONFIG,
            '--ignore-user-config',
            '--sandbox', 'danger-full-access', '--json', '--output-last-message', str(output)]
    return args + (['resume', thread, '-'] if thread else ['-'])


def environment(config):
    """The operator keeps its SSH agent; Claude loses memory, extra models and
    any API key, so it always runs on the Claude Code subscription."""
    if binding(config)[0] != 'claude':
        return None
    inherited = {k: v for k, v in os.environ.items() if k not in backend.API_BILLING_ENVIRONMENT}
    return {**inherited, **backend.ISOLATED_ENVIRONMENT, **backend.BASH_TIMEOUTS}


def events(path, offset=0):
    if not path.exists():
        return offset, []
    result = []
    with path.open() as stream:
        stream.seek(offset)
        while True:
            start = stream.tell()
            line = stream.readline()
            if not line or not line.endswith('\n'):
                return start, result
            try:
                result.append(json.loads(line))
            except ValueError:
                pass


def capture(db, turn, values, output=None):
    """Codex and Claude event shapes do not overlap, so one reader serves both."""
    usage = None
    for event in values:
        thread = None
        if event.get('type') == 'thread.started':
            thread = event['thread_id']
        elif event.get('type') == 'system' and event.get('subtype') == 'init':
            thread = event.get('session_id')
        if isinstance(thread, str) and thread:
            store.set_setting(db, 'thread', thread)
            db.execute('UPDATE turns SET thread=? WHERE id=?', (thread, turn))
        if event.get('type') == 'turn.completed':
            usage = event.get('usage')
            db.execute('UPDATE turns SET usage=? WHERE id=?', (json.dumps(usage), turn))
        elif event.get('type') == 'result':
            usage = backend.turn_usage(event)
            db.execute('UPDATE turns SET usage=? WHERE id=?', (json.dumps(usage), turn))
            if output is not None and backend.succeeded(event):
                Path(output).write_text(event['result'])
    return usage


def recover(db):
    # The exclusive inherited process lock ensures a previous Codex is gone.
    for row in db.execute("SELECT * FROM turns WHERE status='running'").fetchall():
        _, values = events(Path(row['directory'])/'events.jsonl')
        capture(db, row['id'], values)
        store.finish(db, row['id'], 'dispatcher restarted; retain partial transcript', cooldown=300)


def run_turn(db, config, state, lock_fd):
    # A stopped supervisor's release transport must drain even when every ready
    # incident is capacity-waiting behind that exact retained reservation.
    try:
        fleet.retry_release(db, config)
    except (OSError, ValueError, subprocess.SubprocessError) as failure:
        with db:
            store.set_setting(db, 'fleet_wait', str(failure)[:1500])
            store.set_setting(db, 'rate_wait', None)
        return
    rows = store.pending(db)
    channel = profiles.credential_channel(binding(config)[0])
    if rows and channel and backend.capacity_hold(channel):
        return  # This channel resets later; no turn or try is spent.
    rate_wait = rate.wait(db, config) if rows else None
    with db:
        store.set_setting(db, 'rate_wait', rate_wait)
    if not rows:
        return
    # Independent circuit breaker: changing failure strings cannot buy infinite turns.
    if rate_wait:
        return
    try:
        resource = fleet.acquire(db, config, state)
    except (OSError, ValueError, subprocess.SubprocessError) as failure:
        with db:
            store.set_setting(db, 'fleet_wait', str(failure)[:1500])
        return
    if resource and resource.get('status') == 'held':
        with db:
            store.set_setting(db, 'fleet_wait', resource['reason'])
        return
    directory = Path(resource['directory']) if resource else state/'turns'/str(time.time_ns())
    directory.mkdir(parents=True)
    selected, model, effort = binding(config)
    with db:
        # A thread belongs to the backend that created it; switching starts fresh.
        if store.setting(db, 'thread') and store.setting(db, 'thread_backend', 'codex') != selected:
            store.set_setting(db, 'thread', None)
        store.set_setting(db, 'thread_backend', selected)
        store.set_setting(db, 'execution', {'backend': selected, 'model': model, 'reasoning_effort': effort})
        turn = store.begin(db, rows, directory)
        fleet.started(db, resource)
        store.set_setting(db, 'fleet_wait', None)
    prompt = Path(__file__).with_name('card-agent-repair-supervisor-prompt.txt').read_text()
    prompt += '\nOperator context: '+str(Path(config['context']).resolve())
    prompt += optimistic_guidance(config)
    prompt += '\nLive inbox: '+str(state/'inbox.json')+'\nSnapshot: '+str(state/'snapshot.json')
    prompt += '\nHandoff: '+str(state/'handoff.md')+'\nAssigned incident IDs: '+json.dumps([r['id'] for r in rows])
    if resource:
        prompt += '\nThis supervisor process owns one shared model slot: '+json.dumps(resource)
        prompt += '\nDirect consolidation in this process uses that slot. Every additional model process needs a separate checked shared reservation; do not launch unmetered background models.'
    if selected == 'codex':
        prompt += '\n' + backend.CODEX_WAIT_GUIDANCE
    (directory/'prompt.txt').write_text(prompt)
    atomic_json(state/'inbox.json', store.status(db))
    process = None
    error, usage, offset, limit = None, None, 0, None
    # A quiet-objective check waits a full idle period, not the repair cooldown.
    objective = objective_config(config)
    cooldown = (objective.get('idle_minutes', 45) * 60 if objective and rows
                and all(r['scope'] == 'objective' for r in rows) else 300)
    started = time.monotonic()
    try:
        with (directory/'events.jsonl').open('w') as out, (directory/'stderr.log').open('w') as err:
            process = subprocess.Popen(command(config, store.setting(db, 'thread'), directory/'result.txt'),
                                       cwd=config['worktree'], stdin=subprocess.PIPE, stdout=out, stderr=err,
                                       text=True, start_new_session=True, pass_fds=(lock_fd,),
                                       env=environment(config))
            process.stdin.write(prompt)
            process.stdin.close()
            while process.poll() is None:
                poll(db, config, state)
                offset, values = events(directory/'events.jsonl', offset)
                with db:
                    usage = capture(db, turn, values, directory/'result.txt') or usage
                if time.monotonic()-started > config.get('turn_timeout', 3600):
                    raise TimeoutError('repair turn time limit exceeded')
                time.sleep(config.get('poll_seconds', 20))
            _, values = events(directory/'events.jsonl', offset)
            with db:
                usage = capture(db, turn, values, directory/'result.txt') or usage
            if process.returncode or not (directory/'result.txt').exists() or usage is None:
                limit = backend.capacity(events(directory/'events.jsonl')[1]) if selected == 'claude' else None
                error = (f"{backend.CAPACITY_MARKER} {limit['kind']}: {limit['message']}" if limit else
                         f'{selected.capitalize()} turn failed or lacks completion evidence; inspect retained logs')
    except BaseException as failure:
        error = str(failure) or type(failure).__name__
        if not isinstance(failure, Exception):
            raise
    finally:
        if process and process.poll() is None:
            os.killpg(process.pid, signal.SIGTERM)
            try:
                process.wait(timeout=10)
            except subprocess.TimeoutExpired:
                os.killpg(process.pid, signal.SIGKILL)
                process.wait()
        with db:
            if limit:
                # A provider limit is not a repair attempt: restore it and wait.
                hold = backend.record_capacity_hold(limit, channel or 'anthropic')
                store.capacity_retry(db, turn, error, usage, (hold or {}).get(
                    'until', time.time() + backend.CAPACITY_FALLBACK_SECONDS))
            else:
                store.finish(db, turn, error, usage, cooldown=cooldown)
        if resource:
            from card_agent_process import inspect_group
            observation = inspect_group(process.pid) if process else {
                'stopped': True, 'evidence': 'No supervisor process was started'}
            try:
                fleet.finish(db, config, resource, observation)
            except (OSError, ValueError, subprocess.SubprocessError) as failure:
                with db:
                    store.set_setting(db, 'fleet_wait', 'Retained release: '+str(failure)[:1500])
        poll(db, config, state)


def serve(config, state, once=False, config_path=None):
    state.mkdir(parents=True, exist_ok=True)
    os.chmod(state, 0o700)
    with flock(state/'dispatcher.lock', blocking=False) as lock:
        with closing(store.connect(state/'repair.sqlite')) as db:
            with db:
                recover(db)
            while True:
                # A repair may upgrade an idle remote executor and its pin.
                # Reload only between turns, never change a running turn's scope.
                if config_path is not None:
                    try:
                        fresh = json.loads(Path(config_path).read_text())
                        if not isinstance(fresh, dict):
                            raise ValueError('repair config must be an object')
                        optimistic_config(fresh)
                        fleet.configuration(fresh)
                        rate.limit(fresh)
                        binding(fresh)
                        objective_config(fresh)
                        config = fresh
                    except (OSError, ValueError) as failure:
                        with db:
                            store.set_setting(db, 'poll_error', 'Config reload: '+str(failure)[:1500])
                        atomic_json(state/'inbox.json', store.status(db))
                        if once:
                            return
                        time.sleep(config.get('poll_seconds', 20))
                        continue
                poll(db, config, state)
                with db:
                    if store.setting(db, 'rotate_requested'):
                        store.set_setting(db, 'thread', None)
                        store.set_setting(db, 'rotate_requested', False)
                if store.setting(db, 'enabled') and not store.setting(db, 'poll_error'):
                    run_turn(db, config, state, lock.fileno())
                if once:
                    return
                time.sleep(config.get('poll_seconds', 20))
