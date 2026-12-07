"""Drive staging batches from retained candidates to main.

This trusted unit runs next to the staging database and never starts a model.
It freezes reviewed packets, prepares batches, seals integrator proposals,
runs combined validation, returns failures to the integrator and publishes
validated handoffs. A local worker runs the integrator, asks `next` for
work, fetches the refs published here, and returns commits and reports through
`submit`.
Deterministic failures go back to the same integrator session, never to an
editor.
"""

from contextlib import ExitStack, closing, contextmanager
import errno
import json
import os
from pathlib import Path
import re
import subprocess
import threading
import time
import uuid

import card_agent_baseline as baseline
import card_agent_optimistic as staging
import card_agent_optimistic_execution as execution
import card_agent_publish as publisher
from card_agent_process import acquire_flock, flock, release_flock

CONTRACT = 'card-optimistic-integrator-v1'
REF = 'refs/vizier/integration'
ACTIVE = ('frozen', 'merging', 'conflict', 'review-required', 'validating',
          'validation-failed', 'validated-handoff')
REQUESTED, SUBMITTED, REJECTED = 'integration-requested', 'integration-submitted', 'integration-rejected'
BLOCKED, UNBLOCKED, FAILED = 'integration-blocked', 'integration-unblocked', 'integration-step-failed'
# A round withdrawn by a retarget before anyone started it (card_agent_optimistic_retarget.WITHDRAWN).
WITHDRAWN = 'integration-request-withdrawn'
REQUIRED = ('database', 'legacy_database', 'repo', 'ledger', 'state_dir')
# One integration cycle costs hours, so a batch is worth filling: wait for
# four candidates, or for editing to stop, before freezing. A batch is composed
# by kind (`compose`): `min_cases_only_batch` reviewed cases-only packets make a
# batch of their own, up to `cases_only_batch_size`, integrated without a model
# turn; otherwise the model batch holds `batch_size` packets. Neither kind waits
# behind the other for more than `max_kind_wait_seconds`. `parallel_lanes` runs a cases-only
# batch beside the model batch (card_agent_integrator_lanes).
DEFAULTS = {'remote': 'origin', 'batch_size': 4, 'max_foundations': 2, 'min_wait_seconds': 5400, 'max_rounds': 8,
            'max_step_failures': 3, 'interval_seconds': 60,
            'min_cases_only_batch': 2, 'cases_only_batch_size': 12, 'max_kind_wait_seconds': 3 * 3600,
            'require_preflight': False, 'workflow_receipt': None, 'adopt_preflight': False,
            'parallel_lanes': False}
# A model turn consolidates at most this many packets: since 2026-10-21 everything reviewed when it starts, up to
# what the manifest holds (staging.MAX_BATCH_PACKETS). It was eight, with `max_foundations` keeping typed
# foundations to two a batch; the owner chose whole-backlog batches with a 12-hour turn whose integrator may fix
# anything, renumber colliding allocations and drop a packet it cannot integrate (card_agent_integrator_drop).
MAX_MODEL_PACKETS = staging.MAX_BATCH_PACKETS
FEEDBACK_BYTES = 12000
TAIL_BYTES = 6000
# A request this unit answers itself, for a batch that only adds cases; the model worker leaves it alone.
COORDINATOR = 'coordinator'
# The two kinds of batch `compose` freezes, and the history row that says which it chose and why.
CASES_ONLY, MODEL = 'cases-only', 'model'
COMPOSED = 'batch-composed'
SHA = re.compile(r'[0-9a-f]{40}')
# Operational failures a code change cannot fix go to the repair supervisor.
INFRASTRUCTURE = re.compile(r'No space left|free-space guard|database is locked|Killed|'
                            r'Connection (?:refused|reset|timed out)|Resource temporarily unavailable', re.I)


def configuration(value):
    if not isinstance(value, dict) or set(value) - set(REQUIRED) - set(DEFAULTS) or not set(REQUIRED) <= set(value):
        raise ValueError('integrator config needs exactly ' + ', '.join(REQUIRED) + ' plus optional limits')
    config = {**DEFAULTS, **value}
    if type(config['adopt_preflight']) is not bool or (config['adopt_preflight'] and not config['require_preflight']):
        raise ValueError('preflight adoption requires the tested mandatory-preflight policy')
    if type(config['require_preflight']) is not bool or (config['workflow_receipt'] is not None
            and (not isinstance(config['workflow_receipt'], str) or not Path(config['workflow_receipt']).is_absolute())):
        raise ValueError('integrator preflight policy needs a boolean and an absolute workflow receipt path')
    if config['require_preflight'] and not config['workflow_receipt']:
        raise ValueError('required preflight needs the deployed workflow test receipt')
    for key in REQUIRED:
        if not isinstance(config[key], str) or not Path(config[key]).is_absolute():
            raise ValueError(f'integrator {key} must be an absolute path')
    if not isinstance(config['remote'], str) or not re.fullmatch(r'[A-Za-z][A-Za-z0-9_.-]{0,63}', config['remote']):
        raise ValueError('integrator remote must be a named remote')
    limits = {'batch_size': (1, MAX_MODEL_PACKETS), 'max_foundations': (1, MAX_MODEL_PACKETS), 'min_wait_seconds': (0, 86400), 'max_rounds': (1, 32),
              'max_step_failures': (1, 20), 'interval_seconds': (5, 3600),
              'min_cases_only_batch': (1, staging.MAX_BATCH_PACKETS),
              'cases_only_batch_size': (1, staging.MAX_BATCH_PACKETS), 'max_kind_wait_seconds': (0, 7 * 86400)}
    for key, (low, high) in limits.items():
        if type(config[key]) is not int or not low <= config[key] <= high:
            raise ValueError(f'integrator {key} must be an integer in [{low}, {high}]')
    if config['min_cases_only_batch'] > config['cases_only_batch_size']:
        raise ValueError('integrator min_cases_only_batch must not exceed cases_only_batch_size')
    # Each lane's coordinator round seals with a signed preflight, and a retargeted model batch is revalidated
    # through one, so the lanes need the adopted-preflight policy.
    if type(config['parallel_lanes']) is not bool or (config['parallel_lanes'] and not config['adopt_preflight']):
        raise ValueError('integrator parallel_lanes must be a boolean and requires the adopted-preflight policy')
    return config


def require_repository(config, db):
    if Path(staging.config(db)['repo']).resolve() != Path(config['repo']).resolve():
        raise ValueError('integrator repo differs from the staging repository')


def tested_tooling(config):
    from workflow_test_lane import binding, require_receipt
    if config.get('workflow_receipt'):
        require_receipt(config['workflow_receipt'])
    return binding()['input_digest']


def payloads(db, kind, batch):
    rows = db.execute("SELECT id,payload FROM history WHERE kind=? AND json_extract(payload,'$.batch')=? "
                      'ORDER BY id', (kind, batch)).fetchall()
    return [(row[0], json.loads(row[1])) for row in rows]


def latest(db, kind, batch):
    found = payloads(db, kind, batch)
    return found[-1] if found else (None, None)


def active(db):
    marks = ','.join('?' for _ in ACTIVE)
    rows = db.execute(f'SELECT * FROM batches WHERE status IN ({marks}) ORDER BY rowid', ACTIVE).fetchall()
    if len(rows) > 1:
        raise ValueError('integrator found more than one active batch: ' + ', '.join(r['id'] for r in rows))
    return rows[0] if rows else None


def active_row(db, config, batch):
    """The active batch a request names: the only one, or with `parallel_lanes` the one with that id."""
    if not config.get('parallel_lanes'):
        return active(db)
    marks = ','.join('?' for _ in ACTIVE)
    return db.execute(f'SELECT * FROM batches WHERE id=? AND status IN ({marks})', (batch, *ACTIVE)).fetchone()


def blocked(db, batch):
    block, _ = latest(db, BLOCKED, batch)
    clear, _ = latest(db, UNBLOCKED, batch)
    return block is not None and (clear is None or clear < block)


def open_request(db, batch):
    """The batch's newest integration request while it is open: neither submitted nor withdrawn by a retarget."""
    number, request = latest(db, REQUESTED, batch)
    if request is None:
        return None
    for kind in (SUBMITTED, WITHDRAWN):
        for _, value in payloads(db, kind, batch):
            if value['round'] == request['round']:
                return None
    return request


def candidates(db):
    rows = db.execute("SELECT p.id,p.job,p.candidate,h.at FROM packets p JOIN history h "
                      "ON h.kind='packet-reviewed' AND json_extract(h.payload,'$.job_id')=p.id "
                      "WHERE p.status='reviewed' ORDER BY h.id").fetchall()
    seen, values = set(), []
    for row in rows:
        if row['id'] not in seen:
            seen.add(row['id'])
            values.append({'id': row['id'], 'job': json.loads(row['job']),
                           'candidate': json.loads(row['candidate']), 'retained_at': row['at']})
    return values


# The operation lock this thread holds, so a lane's long checks can release it (`operation_released`).
_HELD = threading.local()


@contextmanager
def operation_lock(config, *, wait_seconds=0):
    """Serialize state changes between the unit's tick and a worker's submit."""
    state = Path(config['state_dir'])
    state.mkdir(parents=True, exist_ok=True)
    try:
        with flock(state / 'operation.lock', timeout=wait_seconds, poll_seconds=1) as handle:
            previous, _HELD.handle = getattr(_HELD, 'handle', None), handle
            try:
                yield
            finally:
                _HELD.handle = previous
    except OSError as error:
        if error.errno not in (errno.EAGAIN, errno.EACCES):
            raise
        raise ValueError('integrator is busy with another operation') from error


@contextmanager
def operation_released(config):
    """With `parallel_lanes`, let the other lane and the worker change state while this thread runs checks.

    A coordinator round holds the lock for every state change and releases it
    only for its narrow, full and final checks, 40 minutes a round; its lane
    lock still keeps a second tick of the same lane out. Serial ticks keep it.
    """
    handle = getattr(_HELD, 'handle', None)
    if handle is None or not config.get('parallel_lanes'):
        yield
        return
    release_flock(handle)
    _HELD.handle = None
    try:
        yield
    finally:
        acquire_flock(handle, timeout=None, poll_seconds=1)
        _HELD.handle = handle


@contextmanager
def operation_view(config, wait_seconds=120):
    """With `parallel_lanes`, read main and publication history between two operations, never inside one.

    A lane that publishes holds the lock from its push until the publication is
    recorded, so a read under it never sees main moved by a publication not yet
    recorded. The read goes on unlocked when the lock stays busy.
    """
    with ExitStack() as stack:
        if config.get('parallel_lanes') and getattr(_HELD, 'handle', None) is None:
            try:
                stack.enter_context(operation_lock(config, wait_seconds=wait_seconds))
            except ValueError as error:
                if 'busy' not in str(error):
                    raise
        yield


def remote_main(config):
    repo = config['repo']
    target = publisher.remote_head(repo, config['remote'])
    staging.git(repo, 'fetch', '--quiet', config['remote'], 'refs/heads/main')
    staging.commit(repo, target)
    return target


def publish_refs(config, batch):
    """Name every commit the worker must fetch; the repository keeps them alive."""
    with closing(staging.connect(config['database'])) as db:
        row = db.execute('SELECT * FROM batches WHERE id=?', (batch,)).fetchone()
    manifest = json.loads(row['manifest'])
    refs = {'head': staging.git(row['worktree'], 'rev-parse', 'HEAD'), 'target': manifest['target']}
    for index, packet in enumerate(manifest['packets']):
        refs[f'candidate-{index}'] = packet['candidate']['commit']
    if row['receipt']:
        refs['review'] = json.loads(row['receipt'])['commit']
    for name, commit in refs.items():
        staging.git(config['repo'], 'update-ref', f'{REF}/{batch}/{name}', commit)
    return refs


def bounded(text, limit=FEEDBACK_BYTES):
    data = str(text).encode()
    return data.decode(errors='replace') if len(data) <= limit else data[-limit:].decode(errors='replace')


def tail(path, limit=TAIL_BYTES):
    try:
        with open(path, 'rb') as stream:
            stream.seek(0, os.SEEK_END)
            size = stream.tell()
            stream.seek(max(0, size - limit))
            return stream.read().decode(errors='replace')
    except OSError:
        return ''


def request(config, batch, cause, feedback=None, evidence=None, *, executor=None):
    """Ask the worker for the next integrator round, or block when the budget is spent.

    `executor=COORDINATOR` opens a round this unit runs itself (a cases-only
    batch); the worker's `next` skips it. A request without the key is the
    worker's, as every request before the key existed was.
    """
    refs = publish_refs(config, batch)
    with closing(staging.connect(config['database'])) as db, db:
        db.execute('BEGIN IMMEDIATE')
        # An operator who unblocks a batch grants it a fresh allowance, the same
        # way reopen() counts: the rounds before their unblock belong to the
        # failure they just cleared. Without this an unblock cannot help, because
        # the very next request re-blocks on the count it could not reset. The
        # round a receipt carries still counts every round the batch ever ran,
        # so its history stays readable across an unblock.
        requested = payloads(db, REQUESTED, batch)
        cleared, _ = latest(db, UNBLOCKED, batch)
        rounds = sum(1 for number, _ in requested if cleared is None or number > cleared)
        if rounds >= config['max_rounds']:
            value = {'batch': batch, 'reason': f'integrator round budget of {config["max_rounds"]} is spent',
                     'last_feedback': bounded(feedback or '', 2000)}
            staging.record(db, BLOCKED, value)
            return {'status': 'blocked', **value}
        value = {'contract': CONTRACT, 'batch': batch, 'round': len(requested) + 1, 'cause': cause,
                 'head': refs['head'], 'refs': refs, 'feedback': bounded(feedback) if feedback else None,
                 'evidence': evidence or {}, **({'executor': executor} if executor else {})}
        staging.record(db, REQUESTED, value)
    return {'status': 'requested', **value}


def block(config, batch, reason):
    with closing(staging.connect(config['database'])) as db, db:
        staging.record(db, BLOCKED, {'batch': batch, 'reason': bounded(reason, 4000)})
    return {'status': 'blocked', 'batch': batch, 'reason': bounded(reason, 4000)}


def unblock(config, batch, reason):
    config = configuration(config)
    if not isinstance(reason, str) or not reason.strip():
        raise ValueError('unblock requires a reason')
    with closing(staging.connect(config['database'])) as db, db:
        if not blocked(db, batch):
            raise ValueError('batch is not blocked')
        staging.record(db, UNBLOCKED, {'batch': batch, 'reason': bounded(reason, 4000)})
        # A cleared block starts a fresh step-failure count.
        staging.record(db, 'integration-progress', {'batch': batch, 'status': 'unblocked'})
    return {'status': 'unblocked', 'batch': batch}


def step_failure(config, batch, status, error):
    """Retry a failed step a few times, then leave the batch to the supervisor."""
    with closing(staging.connect(config['database'])) as db, db:
        rows = db.execute("SELECT kind FROM history WHERE json_extract(payload,'$.batch')=? "
                          'ORDER BY id DESC LIMIT 64', (batch,)).fetchall()
        failures = 0
        for row in rows:
            if row[0] != FAILED:
                break
            failures += 1
        staging.record(db, FAILED, {'batch': batch, 'status': status, 'error': bounded(error, 2000)})
    if failures + 1 >= config['max_step_failures']:
        return block(config, batch, f'{status} step failed {failures + 1} times: {error}')
    return {'status': 'step-failed', 'batch': batch, 'error': bounded(error, 2000)}


def progress(config, batch, status):
    with closing(staging.connect(config['database'])) as db, db:
        staging.record(db, 'integration-progress', {'batch': batch, 'status': status})


# The oldest reviewed discovery fix leads each model batch (owner, 2026-10-06). A fix is small and engine-local,
# its class can fail most sweep games until it publishes, and the sweep worker can only settle it from main; in
# first-reviewed order the first fix waited behind 32 packets, about a day and a half. One a batch keeps the card
# backlog moving; the other packets keep their order behind it.
DISCOVERY_PER_BATCH = 1
# The oldest reviewed model migration (a template unit, text form or definition fold) joins each model batch the same
# way. Admission gives migrations their own slots so they neither starve card work nor wait behind it (owner,
# 2026-10-15), but integration took the oldest reviewed packets first, and the first text-form and template-unit
# packets (reviewed 2026-10-16) waited behind about fifty older foundations, three model batches passing them by in a
# day. A no-model template conversion is a cases-only packet and rides along anyway.
MIGRATION_PER_BATCH = 1


def discovery_first(ready):
    """`ready` with its oldest DISCOVERY_PER_BATCH discovery fixes, then its oldest MIGRATION_PER_BATCH model
    migrations, moved to the front; the rest in order."""
    fixes = [value for value in ready if value['job'].get('job_kind') == 'discovery-repair'][:DISCOVERY_PER_BATCH]
    migrations = [value for value in ready if value['job'].get('job_kind') == 'migration'
                  and not value.get('cases_only', False)][:MIGRATION_PER_BATCH]
    first = fixes + migrations
    return first + [value for value in ready if not any(value is item for item in first)]


def batch_members(ready, batch_size, max_foundations=None):
    """The oldest reviewed packets, where a harvest packet does not take a capability packet's place.

    A harvest packet adds only new case files and the executor merges it before
    the integrator's first call, so it costs the batch almost nothing. It rides
    along beyond `batch_size`, up to what a model turn may hold; it never waits
    behind capability packets either, because the oldest packets are still
    taken first. A reviewed cases-only packet rides along the same way when
    `compose` freezes a model batch.

    The oldest reviewed discovery fix is taken first (`discovery_first`), one a batch, then the oldest
    reviewed model migration, one a batch.

    At most `max_foundations` typed foundations join one batch: a foundation
    changes shared owners (tags, registries, renderers) that another foundation
    in the same batch collides with, and the four-foundation batches of
    2026-10-03/04 took five to eight hours where two-foundation batches took
    one to two. A foundation past the cap waits for the next batch; the cards
    behind it are still taken.
    """
    from card_agent_optimistic_capability import is_harvest
    chosen, heavy, foundations = [], 0, 0
    for value in discovery_first(ready):
        light = is_harvest(value['job']) or value.get('cases_only', False)
        foundation = value['job'].get('job_kind') == 'typed-foundation'
        if len(chosen) >= MAX_MODEL_PACKETS or (not light and heavy >= batch_size):
            continue
        if foundation and max_foundations is not None and foundations >= max_foundations:
            continue
        chosen.append(value)
        heavy += not light
        foundations += foundation
    return chosen


def waiting_longest(ready, now, passed_over):
    """Per kind, the oldest reviewed packet: its age and how many batches froze without it."""
    found = {}
    for kind in (CASES_ONLY, MODEL):
        oldest = next((value for value in ready if bool(value.get('cases_only')) == (kind == CASES_ONLY)), None)
        found[kind] = None if oldest is None else {
            'job_id': oldest['id'], 'wait_seconds': int(now - oldest['retained_at']),
            'passed_over': int(passed_over.get(kind, 0))}
    return found


def compose(ready, config, now, passed_over=None):
    """Which packets the next batch holds, by kind, and why.

    A batch whose every packet only adds cases is integrated without a model
    turn (card_agent_integrator_cases_only), about a third of a model batch's
    time, so the two kinds are frozen apart: at least `min_cases_only_batch`
    reviewed cases-only packets make a batch of the oldest of them alone, up to
    `cases_only_batch_size`; otherwise the model batch takes the oldest packets
    as `batch_members` always did, cases-only ones riding along. Neither kind
    starves the other. A kind whose oldest packet has waited longer than
    `max_kind_wait_seconds` and has been passed over by a batch since it was
    reviewed gets the next batch, the older of the two when both have; a
    packet that waited that long without a batch freezing was waiting on the
    integrator, not on the other kind. Each `ready` item carries `cases_only`,
    the verdict of card_agent_integrator_cases_only.classify on its diff;
    `passed_over` maps a kind to the batches frozen since its oldest packet
    was reviewed.
    """
    waiting = waiting_longest(ready, now, passed_over or {})
    light = [value for value in ready if value.get('cases_only')]
    limit = config['max_kind_wait_seconds']
    starved = [kind for kind, oldest in waiting.items()
               if oldest and oldest['wait_seconds'] > limit and oldest['passed_over'] > 0]
    if starved:
        kind = max(starved, key=lambda name: waiting[name]['wait_seconds'])
        oldest = waiting[kind]
        reason = (f"{kind} packet {oldest['job_id']} has waited {oldest['wait_seconds']} s, over "
                  f"max_kind_wait_seconds {limit}, while {oldest['passed_over']} batch(es) froze without it")
    elif len(light) >= config['min_cases_only_batch']:
        kind = CASES_ONLY
        reason = f"{len(light)} cases-only packets are reviewed, at least min_cases_only_batch {config['min_cases_only_batch']}"
    else:
        kind = MODEL
        reason = f"{len(light)} cases-only packets are reviewed, fewer than min_cases_only_batch {config['min_cases_only_batch']}"
    if kind == CASES_ONLY:
        chosen = light[:config['cases_only_batch_size']]
    else:
        chosen = batch_members(ready, config['batch_size'], config.get('max_foundations', DEFAULTS['max_foundations']))
    return {'kind': kind, 'reason': reason, 'packets': chosen, 'waiting': waiting,
            'cases_only_ready': len(light), 'model_ready': len(ready) - len(light),
            'cases_only_chosen': sum(bool(value.get('cases_only')) for value in chosen),
            'limits': {key: config.get(key, DEFAULTS.get(key)) for key in ('batch_size', 'max_foundations', 'min_cases_only_batch',
                                                                       'cases_only_batch_size', 'max_kind_wait_seconds')}}


def passed_over(db, ready):
    """Per kind, how many batches were composed after its oldest reviewed packet was reviewed.

    Composed batches, not `batch-frozen` rows: a retarget or scope successor
    records that row too, and it is the same batch again, not one that passed
    a waiting packet over.
    """
    counts = {}
    for kind in (CASES_ONLY, MODEL):
        ages = [value['retained_at'] for value in ready if bool(value.get('cases_only')) == (kind == CASES_ONLY)]
        counts[kind] = (db.execute('SELECT COUNT(*) FROM history WHERE kind=? AND at>?',
                                   (COMPOSED, min(ages))).fetchone()[0] if ages else 0)
    return counts


def start(config, now, *, lane=None):
    """Freeze the next batch; with `parallel_lanes`, the next batch of `lane`."""
    from card_agent_integrator_cases_only import is_cases_only
    if lane is not None:
        import card_agent_integrator_lanes as lanes
        with closing(staging.connect(config['database'])) as db:
            model = lanes.rows(db)[lanes.MODEL] if lane == lanes.CASES_ONLY else None
            if lanes.past_seal(db, model):
                return {'status': 'waiting-for-model-lane', 'batch': model['id'],
                        'reason': 'the model lane publishes first; a batch frozen now would be retargeted'}
    with closing(staging.connect(config['database'])) as db:
        cfg = staging.config(db)
        ready = candidates(db)
        waiting = db.execute("SELECT COUNT(*) FROM packets WHERE status IN ('queued','running')").fetchone()[0]
        for value in ready:
            value['cases_only'] = is_cases_only(config['repo'], value['candidate'])
        if lane is not None:
            # A packet whose cases-only lane batch fell back is model work until a new review or candidate.
            from card_agent_integrator_needs_model import classify
            classify(db, ready)
        frozen_since = passed_over(db, ready)
    if cfg['paused']:
        return {'status': 'paused'}
    if not ready:
        return {'status': 'idle', 'editing': waiting}
    if lane is None:
        composed = compose(ready, config, now, frozen_since)
    else:
        composed = lanes.compose(ready, config, now, frozen_since, lane)
        if composed['kind'] is None:
            return {'status': 'idle', 'editing': waiting, 'reason': composed['reason'],
                    'cases_only_ready': composed['cases_only_ready'], 'model_ready': composed['model_ready']}
    chosen = composed['packets']
    # The oldest packet the batch would hold: `batch_members` puts a discovery fix and a migration first, which
    # need not be the oldest, and a whole-backlog `batch_size` waits on this age while editors still run.
    age = now - min(value['retained_at'] for value in (ready if lane is None else chosen))
    # A cases-only batch is cheap enough to freeze as soon as the rule chooses it.
    if (composed['kind'] == MODEL and len(chosen) < config['batch_size'] and waiting
            and age < config['min_wait_seconds']):
        return {'status': 'collecting', 'ready': len(chosen), 'editing': waiting,
                'cases_only_ready': composed['cases_only_ready'],
                'freeze_in_seconds': int(config['min_wait_seconds'] - age)}
    target = remote_main(config)
    # A conversion the target's generator no longer derives is released here, before a batch holds it
    # (card_agent_conversion_drift): frozen, it could neither keep its bytes nor regenerate them in a round.
    import card_agent_conversion_drift as conversion_drift
    chosen, drifted = conversion_drift.screen(config, target, chosen)
    if not chosen:
        return {'status': 'released-drifted', 'released': [value['job_id'] for value in drifted],
                'target': target, 'editing': waiting}
    worktree = Path(config['state_dir']) / 'worktrees' / uuid.uuid4().hex
    worktree.parent.mkdir(parents=True, exist_ok=True)
    batch = staging.freeze(config['database'], [value['id'] for value in chosen], target, worktree)
    with closing(staging.connect(config['database'])) as db, db:
        staging.record(db, COMPOSED, {'batch': batch, **{key: value for key, value in composed.items() if key != 'packets'},
                                      'packets': [value['id'] for value in chosen],
                                      **({'released_drifted': [value['job_id'] for value in drifted]} if drifted else {})})
    staging.prepare(config['database'], batch)
    return {**step_integrate(config, batch), 'frozen': [value['id'] for value in chosen], 'kind': composed['kind']}


def merge_error(db, batch):
    _, value = latest(db, 'merge-prepared', batch)
    return (value or {}).get('error') or ''


def recovered(db, batch):
    """Carry retained failure and operator guidance into the next model turn."""
    submitted, _ = latest(db, SUBMITTED, batch)
    rejected_at, rejected = latest(db, REJECTED, batch)
    reopened_at, reopened = latest(db, 'consolidation-reopened', batch)
    found = []
    if rejected:
        found.append((rejected_at, 'submission', 'The executor rejected your submission: ' + rejected['error'], None))
    if reopened:
        evidence = reopened.get('evidence') or {}
        found.append((reopened_at, evidence.get('kind', 'validation'),
                      reopened['reason'] + '\n' + json.dumps(evidence, indent=1), evidence))
    found = [item for item in found if submitted is None or item[0] > submitted]
    failure = max(found)[1:] if found else None
    cleared, recovery = latest(db, UNBLOCKED, batch)
    if recovery and (submitted is None or cleared > submitted):
        feedback = (failure[1] + '\n\n' if failure else '')
        feedback += 'Operator recovery guidance:\n' + recovery['reason']
        evidence = {'kind': 'operator', 'recovery': recovery}
        if failure:
            evidence['prior_failure'] = failure[2]
        return 'operator', feedback, evidence
    return failure


def merging(root):
    return subprocess.run(('git', 'rev-parse', '-q', '--verify', 'MERGE_HEAD'), cwd=root,
                          stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL).returncode == 0


def step_prepare(config, batch):
    staging.prepare(config['database'], batch)
    return step_integrate(config, batch)


def step_integrate(config, batch):
    with closing(staging.connect(config['database'])) as db:
        row = db.execute('SELECT * FROM batches WHERE id=?', (batch,)).fetchone()
        pending = open_request(db, batch)
        requests = payloads(db, REQUESTED, batch)
        lost = recovered(db, batch) if requests else None
        conflict = merge_error(db, batch)
        import card_agent_integrator_checkpoint as checkpoint
        retained = checkpoint.retained(db, batch)
    if retained:
        return checkpoint.advance(config, row, retained)
    if pending is not None:
        if pending.get('executor') == COORDINATOR:
            from card_agent_integrator_cases_only import resume
            return resume(config, batch, pending)
        # A request the worker has not claimed is retargeted when main moved, instead of running on a stale target.
        from card_agent_integrator_pending_retarget import unstarted
        if (moved_on := unstarted(config, batch, pending)) is not None:
            return moved_on
        publish_refs(config, batch)
        return {'status': 'waiting-for-integrator', 'batch': batch, 'round': pending['round']}
    if lost is not None:
        kind, feedback, evidence = lost
        return request(config, batch, kind, feedback, evidence)
    manifest = json.loads(row['manifest'])
    if not requests:
        # A batch re-scoped without the packets its integrator dropped continues that turn.
        from card_agent_integrator_drop import continuation
        if (continued := continuation(config, batch, manifest)) is not None:
            return continued
        # A batch whose packets only add cases needs no model: the unit merges,
        # checks and seals it itself, and asks the model only when that fails.
        from card_agent_integrator_cases_only import integrate
        result = integrate(config, batch)
        if result is not None:
            return result
    if not requests and row['status'] == 'merging' and 'target_reconciliation' in manifest:
        import card_agent_optimistic_retarget as retarget
        if retarget.REQUEST in manifest[retarget.KEY]:
            # The predecessor's round was withdrawn before it started: it is asked again on this tree.
            from card_agent_integrator_pending_retarget import reissue
            return reissue(config, batch, manifest)
        sealed = auto_seal(config, batch)
        if sealed['status'] == 'sealed':
            return sealed
        return request(config, batch, 'merge', sealed['error'])
    if row['status'] == 'conflict':
        return request(config, batch, 'merge', 'The executor stopped at this merge conflict; finish it and '
                       'every candidate after it:\n' + conflict)
    return request(config, batch, 'merge')


def auto_seal(config, batch):
    """A clean forward merge onto a newer main keeps the prior reviewed report."""
    import card_agent_optimistic_retarget as retarget
    with closing(staging.connect(config['database'])) as db:
        row = db.execute('SELECT * FROM batches WHERE id=?', (batch,)).fetchone()
        manifest = json.loads(row['manifest'])
        if 'prior_checkpoint_digest' in manifest[retarget.KEY]:
            return {'status': 'unsealed', 'error': 'Main advanced after an unverified local checkpoint. '
                    'Resume the retained work and complete the full preflight on this target.'}
        prior = db.execute('SELECT receipt FROM batches WHERE id=?',
                           (manifest[retarget.KEY]['prior_batch'],)).fetchone()
    report = dict(json.loads(prior[0])['review'])
    # The prior pass belongs to the old tree. A clean retarget still runs the
    # complete engine gate; it must not claim the predecessor's preflight.
    report.pop('preflight', None)
    report.update(target=staging.git(row['worktree'], 'rev-parse', 'HEAD'),
                  manifest_digest=staging.digest(manifest))
    try:
        receipt = staging.seal(config['database'], batch, report)
    except ValueError as error:
        return {'status': 'unsealed', 'error': 'Main moved and the clean forward merge could not keep the '
                f'prior report: {error}. Review the merged tree and seal it.'}
    return {'status': 'sealed', 'batch': batch, 'receipt_digest': staging.digest(receipt), 'automatic': True}


def moved(config, batch):
    with closing(staging.connect(config['database'])) as db:
        row = db.execute('SELECT * FROM batches WHERE id=?', (batch,)).fetchone()
    manifest = json.loads(row['manifest'])
    main = remote_main(config)
    return (main if main != manifest['target'] else None), row, manifest


def advance(config, batch, main, row):
    import card_agent_optimistic_retarget as retarget
    # A conversion member the new main no longer derives dissolves the batch instead: a retarget successor is
    # prepared from the retained proposal, which carries its bytes (card_agent_conversion_drift).
    import card_agent_conversion_drift as conversion_drift
    dissolved = conversion_drift.before_retarget(config, batch, main)
    if dissolved is not None:
        return dissolved
    receipt = json.loads(row['receipt'])
    manifest = json.loads(row['manifest'])
    reason = f'main moved from {manifest["target"]} to {main} before publication'
    if config['parallel_lanes']:
        from card_agent_integrator_lanes import siblings
        if moved_by := siblings(config, batch, manifest['target'], main):
            reason += ', published by the other lane (batches ' + ', '.join(moved_by) + ')'
    value = {'expected_receipt_digest': staging.digest(receipt), 'expected_main': main,
             'approved_by': 'staging-integrator', 'reason': reason}
    worktree = Path(config['state_dir']) / 'worktrees' / uuid.uuid4().hex
    result = retarget.retarget(config['database'], batch, value, worktree, config['remote'])
    successor = result['batch']
    staging.prepare(config['database'], successor)
    return {**step_integrate(config, successor), 'retargeted_from': batch}


def step_validate(config, batch):
    main, row, _ = moved(config, batch)
    if main:
        return advance(config, batch, main, row)
    try:
        # A clean forward merge (auto_seal) keeps the prior report without its preflight, which belonged to the old
        # tree: it has no signed preflight to adopt and takes the complete combined validation instead.
        if config.get('adopt_preflight') and 'preflight' in json.loads(row['receipt'])['review']:
            from card_agent_preflight_adoption import adopt
            result = adopt(config, batch)
        else:
            result = execution.validate(config['database'], batch)
    except Exception:
        with closing(staging.connect(config['database'])) as db:
            status = db.execute('SELECT status FROM batches WHERE id=?', (batch,)).fetchone()[0]
        if status == 'validation-failed':
            return {'status': 'validation-failed', 'batch': batch}
        raise
    if isinstance(result, dict) and result.get('status') == 'held':
        return {'status': 'held', 'batch': batch, 'reason': result.get('reason')}
    publish_refs(config, batch)
    return {'status': 'validated', 'batch': batch}


def validation_evidence(config, batch):
    with closing(staging.connect(config['database'])) as db:
        _, failure = latest(db, 'combined-validation-failed', batch)
    failure = failure or {}
    directory = failure.get('evidence')
    logs = []
    if directory and Path(directory).is_dir():
        logs = sorted(Path(directory).glob('*.log'), key=lambda path: path.stat().st_mtime)
    log = str(logs[-1]) if logs else None
    return {'kind': 'validation', 'error': bounded(failure.get('error') or '', 2000),
            'directory': directory, 'log': log, 'tail': tail(log) if log else ''}


def step_reopen_validation(config, batch):
    evidence = validation_evidence(config, batch)
    if INFRASTRUCTURE.search(evidence['error'] + evidence['tail']):
        return block(config, batch, 'combined validation failed for an operational reason: ' + evidence['error'])
    execution.reopen(config['database'], batch, 'combined validation failed', evidence)
    feedback = ("The executor's combined validation failed on your commit. Error: " + evidence['error']
                + (f'\nLog: {evidence["log"]}\nLast lines:\n{evidence["tail"]}' if evidence['log'] else ''))
    return request(config, batch, 'validation', feedback, evidence)


def step_review(config, batch):
    main, row, _ = moved(config, batch)
    if main:
        return advance(config, batch, main, row)
    publish_refs(config, batch)
    return {'status': 'waiting-for-review', 'batch': batch}


def step_reopen_review(config, batch):
    with closing(staging.connect(config['database'])) as db:
        _, failure = latest(db, 'independent-review-failed', batch)
    failure = failure or {}
    # Both review paths record the whole receipt under 'result'; the verdict the
    # worker has to answer is nested one level further in. Reading the envelope
    # handed it "Fix every blocking finding yourself" with decision null and no
    # findings, so a real repair verdict with two findings arrived empty and
    # every futile round still cost the batch one of its eight.
    receipt = failure.get('result')
    result = receipt.get('result') if isinstance(receipt, dict) else None
    result = result if isinstance(result, dict) else {}
    evidence = {'kind': 'review', 'error': bounded(failure.get('error') or '', 2000),
                'decision': result.get('decision'),
                'summary': bounded(result.get('summary') or '', 2000),
                'findings': result.get('findings') or []}
    execution.reopen(config['database'], batch, 'independent review rejected the proposal', evidence)
    feedback = ('The independent reviewer rejected your commit. Fix every blocking finding yourself.\n'
                + json.dumps({k: evidence[k] for k in ('decision', 'summary', 'findings', 'error')}, indent=1))
    return request(config, batch, 'review', feedback, evidence)


def step_retry_review(config, batch):
    try:
        return execution.retry(config['database'], 'review', batch, 'review transport failed; retry the same tree')
    except ValueError as error:
        if 'budget' not in str(error):
            raise
        return block(config, batch, 'review transport retry budget exhausted: ' + str(error))


def step_publish(config, batch):
    import card_agent_optimistic_handoff as handoff
    import card_agent_optimistic_publication as publication
    with closing(staging.connect(config['database'])) as db:
        row = db.execute('SELECT * FROM batches WHERE id=?', (batch,)).fetchone()
        published = db.execute("SELECT 1 FROM history WHERE kind='publication-completed' "
                               "AND json_extract(payload,'$.batch')=?", (batch,)).fetchone()
    manifest = json.loads(row['manifest'])
    arguments = (config['database'], batch, config['legacy_database'], config['repo'], config['ledger'])
    options = {'expected_main': manifest['target'], 'remote': config['remote']}
    if not published and config['parallel_lanes']:
        from card_agent_integrator_lanes import publication_hold
        if hold := publication_hold(config, batch):
            return {'status': 'held', 'batch': batch, 'reason': hold}
    if not published:
        main = remote_main(config)
        if main != manifest['target']:
            return advance(config, batch, main, row)
        try:
            accepted = handoff.proof(config['database'], batch, config['repo'], main)
        except handoff.ProposalRefused as error:
            return reopen_handoff(config, batch, str(error))
        # A frozen candidate reviewed before the serialized-boundary rule ships its boundary changes; say so.
        handoff.record_grandfathered(config['database'], accepted)
        # And a batch that moved a version says which, from which value, with which migration record.
        import card_agent_serialized_admission as serialized
        serialized.record_published(config['database'], accepted)
        publication.publish(*arguments, **options)
    settled = publication.settle(*arguments, **options)
    from card_agent_settled_cache_cleanup import release
    return {'status': 'settled', 'batch': batch, 'next_base': settled['next_base'],
            'released_caches': release(config, batch)}


def reopen_handoff(config, batch, error):
    """Return a proposal the handoff refused for a reason its tree can repair, as a new integrator round.

    Batch edd316af (2026-09-25) failed the handoff three times after a passing turn, full preflight and
    validation, and each failure became a block an operator had to clear. A refusal of the proposal or its
    report is the integrator's to repair, so it becomes that round's feedback. A refusal of a frozen
    candidate, of retained evidence or of history still blocks: no tree change repairs it.
    """
    evidence = {'kind': 'handoff', 'error': bounded(error, 2000)}
    execution.reopen(config['database'], batch, 'the handoff refused the validated proposal', evidence)
    feedback = ('After validation the handoff refused your proposal: ' + evidence['error']
                + '\nRepair it in this tree, commit, rerun --checks full and --checks final, and submit again.')
    return request(config, batch, 'handoff', feedback, evidence)


def step_interrupted(config, batch):
    return block(config, batch, 'combined validation was interrupted; recover its fleet resource and '
                 'retry validation (card-agent-optimistic.py retry validation) before unblocking')


def step_wait_review(config, batch):
    return {'status': 'waiting-for-review', 'batch': batch}


STEPS = {'frozen': step_prepare, 'merging': step_integrate, 'conflict': step_integrate,
         'review-required': step_validate, 'validating': step_interrupted,
         'validation-failed': step_reopen_validation, 'validated-handoff': step_publish}
QUIET = {'waiting-for-integrator', 'waiting-for-review', 'held', 'collecting', 'idle', 'paused', 'blocked',
         'waiting-for-model-lane'}


def tick(config, *, now=None, lane=None):
    """Advance at most one active batch by one step; with `parallel_lanes`, one per lane (or `lane`'s)."""
    config = configuration(config)
    now = time.time() if now is None else now
    if config['parallel_lanes']:
        from card_agent_integrator_lanes import tick as lane_tick
        return lane_tick(config, now, lane)
    if lane is not None:
        raise ValueError('integration lanes need parallel_lanes')
    with operation_lock(config):
        with closing(staging.connect(config['database'])) as db:
            require_repository(config, db)
            row = active(db)
            if row is not None and blocked(db, row['id']):
                return {'status': 'blocked', 'batch': row['id']}
        if row is None:
            return start(config, now)
        return step(config, row)


def step(config, row):
    """One step of an unblocked active batch, under the caller's operation lock."""
    batch, status = row['id'], row['status']
    try:
        result = STEPS[status](config, batch)
    except Exception as error:  # Each step is a bounded retry; persistent failure blocks.
        from card_agent_optimistic_retarget import RetargetHeld
        from card_agent_optimistic_publication import PublicationHeld
        if isinstance(error, (RetargetHeld, PublicationHeld)):
            # A wait on live state another owner holds: retry the step, never spend its failure budget.
            return {'status': 'held', 'batch': batch, 'reason': str(error)}
        return step_failure(config, batch, status, f'{type(error).__name__}: {error}')
    if result.get('status') not in QUIET:
        progress(config, batch, result.get('status'))
    return {'batch': batch, 'from': status, **result}


RETIRED_STATUSES = ('settled', 'target-superseded', 'scope-superseded', 'dissolved', 'drop-superseded')
RETAINED_SETTLED = 2


def retired_batches(db, keep=RETAINED_SETTLED, bound=64):
    """Batches whose worktrees the worker may remove: settled or superseded, except the newest `keep` settled.

    Every batch builds in its own copy-on-write tree, so a finished batch's tree keeps its whole build
    as exclusive data; on 2026-09-23 sixty-two such trees held 46 GB of the 100 GB volume. The newest
    settled batches stay for a retarget or an adoption that reads them.
    """
    rows = db.execute(f"SELECT id,status FROM batches WHERE status IN ({','.join('?' * len(RETIRED_STATUSES))}) "
                      "ORDER BY rowid DESC", RETIRED_STATUSES).fetchall()
    retired, settled = [], 0
    for identity, status in rows:
        if status == 'settled' and settled < keep:
            settled += 1
            continue
        retired.append(identity)
    return retired[:bound]


def next_request(config):
    """Read-only: what the model worker should do now, and which batch worktrees it may retire."""
    config = configuration(config)
    with closing(staging.connect(config['database'])) as db:
        retired = retired_batches(db)
    return {**_next_request(config), 'retired': retired}


def _next_request(config):
    if config['parallel_lanes']:
        from card_agent_integrator_lanes import next_request as lane_request
        return lane_request(config)
    with closing(staging.connect(config['database'])) as db:
        row = active(db)
        if row is None:
            return {'kind': 'idle'}
        batch, status = row['id'], row['status']
        if blocked(db, batch):
            return {'kind': 'idle', 'batch': batch, 'status': 'blocked'}
        if status in ('merging', 'conflict'):
            from card_agent_integrator_checkpoint import retained
            if retained(db, batch):
                return {'kind': 'idle', 'batch': batch, 'status': 'checkpoint-retained'}
            pending = open_request(db, batch)
            if pending is None:
                return {'kind': 'idle', 'batch': batch, 'status': status}
            if pending.get('executor') == COORDINATOR:
                return {'kind': 'idle', 'batch': batch, 'status': 'integrating-without-model',
                        'round': pending['round']}
            return worker_request(config, db, row, pending)
        return {'kind': 'idle', 'batch': batch, 'status': status}


def worker_request(config, db, row, pending):
    """The model worker's task for an open worker request of `row`."""
    manifest = json.loads(row['manifest'])
    from card_agent_optimistic_retarget import require_history
    continuation = require_history(db, manifest)[1:]
    return {**pending, 'kind': 'integrate', 'status': row['status'], 'target': manifest['target'],
            'preflight_adoption': config['adopt_preflight'],
            'candidates': [p['candidate']['commit'] for p in manifest['packets']],
            'manifest_digest': staging.digest(manifest), 'manifest': manifest,
            'continuation_batches': continuation, 'ref_prefix': f"{REF}/{row['id']}"}


def submit(config, batch, number, commit, report):
    """Verify a worker's commit, move the batch worktree to it and seal it."""
    config = configuration(config)
    if not isinstance(commit, str) or not SHA.fullmatch(commit) or not isinstance(report, dict):
        raise ValueError('submission needs an exact commit and a report object')
    if 'blocked' in report and (set(report) != {'blocked'} or not isinstance(report['blocked'], str)
                                or not report['blocked'].strip()):
        raise ValueError('a blocked report carries only its reason')
    with operation_lock(config, wait_seconds=120):
        return accept(config, batch, number, commit, report)


def accept(config, batch, number, commit, report, *, recorded=None):
    """`submit` under the caller's operation lock; the unit's own cases-only round enters here from its tick.

    `recorded(db, receipt)` runs inside the seal transaction after the
    submission is recorded, for a caller that must name how the seal was made.
    """
    import card_agent_integrator_submission as submission
    submission_identity = submission.identity(batch, number, commit, report)
    with closing(staging.connect(config['database'])) as db:
        require_repository(config, db)
        if previous := submission.prior(db, submission_identity):
            return previous
        from card_agent_integrator_checkpoint import retained
        if retained(db, batch):
            raise ValueError('checkpoint already retained; wait for the successor integration request')
        row = db.execute('SELECT * FROM batches WHERE id=?', (batch,)).fetchone()
        pending = open_request(db, batch) if row else None
    if recovered := submission.rejected(config, submission_identity):
        return recovered
    if not row or row['status'] not in ('merging', 'conflict') or pending is None or pending['round'] != number:
        raise ValueError('batch has no open integrator request for this round')
    if blocked_report := report.get('blocked'):
        if set(report) != {'blocked'} or not isinstance(blocked_report, str) or not blocked_report.strip():
            raise ValueError('a blocked report carries only its reason')
        reason = bounded('integrator reported the batch blocked: ' + blocked_report, 4000)
        result = {'status': 'blocked', 'batch': batch, 'reason': reason}
        with closing(staging.connect(config['database'])) as db, db:
            db.execute('BEGIN IMMEDIATE')
            staging.record(db, SUBMITTED, {**submission_identity, 'blocked': True})
            staging.record(db, BLOCKED, {'batch': batch, 'reason': reason})
            submission.save(db, submission_identity, result)
        return result
    if 'dropped' in report:
        # The batch is re-scoped without the named packets and the turn continues on the rest
        # (card_agent_integrator_drop); a refusal is this round's rejection, as a seal's is.
        from card_agent_integrator_drop import accept as drop
        try:
            return drop(config, row, pending, number, commit, report, submission_identity)
        except (ValueError, OSError, subprocess.SubprocessError) as failure:
            return reject(config, batch, number, submission_identity, str(failure))
    manifest = json.loads(row['manifest'])
    repo, root = config['repo'], Path(row['worktree'])
    if config['require_preflight'] or 'preflight' in report:
        from card_agent_integrator_attestation import require
        request_binding = {'batch': batch, 'round': number, 'head': pending['head'],
                           'target': manifest['target'], 'manifest_digest': staging.digest(manifest)}
        # Refuse before recording a submission or consuming a batch round.
        # The model can run this same contract through --checks final.
        from card_agent_optimistic_vocabulary_admission import resolve
        from card_agent_optimistic_vocabulary_refresh import expected
        vocabulary = resolve(config['database'], batch)
        require(report.get('preflight'), request_binding, repo, commit, report,
                tooling_digest=tested_tooling(config),
                vocabulary_refresh=expected(vocabulary)[1] if vocabulary else None)
        if config['adopt_preflight']:
            from card_agent_preflight_adoption import require_submission
            require_submission(config, {**request_binding, 'manifest': manifest}, report)
    error = None
    try:
        staging.commit(repo, commit)
        for ancestor in [pending['head'], manifest['target']] + [p['candidate']['commit'] for p in manifest['packets']]:
            try:
                baseline.ancestor(repo, ancestor, commit)
            except Exception as missing:
                raise ValueError(f'submitted commit does not contain {ancestor}') from missing
        if report.get('target') != commit:
            raise ValueError('report target must be the submitted commit')
    except (ValueError, OSError) as failure:
        error = str(failure)
    if error is None:
        if merging(root):
            staging.git(root, 'merge', '--abort')
        staging.git(root, 'checkout', '--quiet', '--force', '--detach', commit)
        staging.git(root, 'clean', '-fdq')
        try:
            def sealed(db, receipt):
                staging.record(db, SUBMITTED, submission_identity)
                submission.save(db, submission_identity, {'status': 'sealed', 'batch': batch,
                    'round': number, 'receipt_digest': staging.digest(receipt)})
                if recorded is not None:
                    recorded(db, receipt)
            receipt = staging.seal(config['database'], batch, report, on_sealed=sealed)
        except ValueError as failure:
            error = str(failure)
        else:
            progress(config, batch, 'sealed')
            return {'status': 'sealed', 'batch': batch, 'round': number,
                    'receipt_digest': staging.digest(receipt)}
    return reject(config, batch, number, submission_identity, error)


def reject(config, batch, number, submission_identity, error):
    """Close round `number` as rejected with `error` and ask the worker for the next round with it as feedback."""
    import card_agent_integrator_submission as submission
    error = bounded(error, 4000)
    with closing(staging.connect(config['database'])) as db, db:
        db.execute('BEGIN IMMEDIATE')
        staging.record(db, SUBMITTED, submission_identity)
        staging.record(db, REJECTED, {'batch': batch, 'round': number, 'error': error})
    follow = request(config, batch, 'submission', 'The executor rejected your submission: ' + error)
    result = {'status': 'rejected', 'batch': batch, 'round': number, 'error': bounded(error, 4000), 'next': follow}
    with closing(staging.connect(config['database'])) as db, db:
        submission.save(db, submission_identity, result)
    return result


def status(config):
    config = configuration(config)
    if config['parallel_lanes']:
        return lane_status(config)
    with closing(staging.connect(config['database'])) as db:
        row = active(db)
        value = {'contract': CONTRACT, 'active': None, 'candidates': len(candidates(db)),
                 'editing': db.execute("SELECT COUNT(*) FROM packets WHERE status IN ('queued','running')").fetchone()[0]}
        if row is not None:
            value['active'] = {'batch': row['id'], 'status': row['status'], 'blocked': blocked(db, row['id']),
                               'rounds': len(payloads(db, REQUESTED, row['id'])),
                               'open_request': open_request(db, row['id']) is not None}
    path = Path(config['state_dir']) / 'integrator.json'
    if path.is_file():
        value['last_tick'] = json.loads(path.read_text())
    return value


def lane_status(config):
    """Each lane's active batch and last tick; `active` stays the model lane's for older readers."""
    import card_agent_integrator_lanes as lanes
    with closing(staging.connect(config['database'])) as db:
        found = {lane: {'active': lanes.summary(db, row)} for lane, row in lanes.rows(db).items()}
        value = {'contract': CONTRACT, 'parallel_lanes': True, 'candidates': len(candidates(db)),
                 'editing': db.execute("SELECT COUNT(*) FROM packets WHERE status IN ('queued','running')").fetchone()[0]}
    for lane, entry in found.items():
        path = lanes.status_path(config, lane)
        if path.is_file():
            entry['last_tick'] = json.loads(path.read_text())
    return {**value, 'active': found[lanes.MODEL]['active'], 'lanes': found}


def write_status(config, report, lane=None):
    """The service's last tick, per lane with `parallel_lanes` (a lane's thread names its own)."""
    if config.get('parallel_lanes'):
        from card_agent_integrator_lanes import CURRENT, status_path
        path = status_path(config, lane or CURRENT.get())
    else:
        path = Path(config['state_dir']) / 'integrator.json'
    temporary = path.with_name(path.name + '.tmp')
    temporary.write_text(json.dumps(report, sort_keys=True, default=str))
    temporary.replace(path)


def run(config, *, once=False, sleep=time.sleep):
    config = configuration(config)
    state = Path(config['state_dir'])
    state.mkdir(parents=True, exist_ok=True)
    with flock(state / 'run.lock', blocking=False):
        if not config['parallel_lanes']:
            return loop(config, None, once=once, sleep=sleep)
        from card_agent_integrator_lanes import LANES
        if once:
            return {'lanes': {lane: loop(config, lane, once=True, sleep=sleep) for lane in LANES}}
        return run_lanes(config, LANES, sleep)


def run_lanes(config, lanes, sleep):
    """One service loop per lane, each on its own thread; the first loop to end ends the service."""
    ended, failures = threading.Event(), []

    def serve(lane):
        try:
            loop(config, lane, sleep=sleep)
        except BaseException as error:  # the unit restarts the whole service
            failures.append((lane, error))
        finally:
            ended.set()
    threads = [threading.Thread(target=serve, args=(lane,), name=f'integrator-{lane}', daemon=True)
               for lane in lanes]
    for thread in threads:
        thread.start()
    ended.wait()
    lane, error = failures[0] if failures else (None, None)
    raise RuntimeError(f'integrator {lane} lane loop ended: {type(error).__name__}: {error}') from error


def loop(config, lane, *, once=False, sleep=time.sleep):
    previous_ready = None
    while True:
        started = time.time()
        try:
            report = tick(config) if lane is None else tick(config, lane=lane)
        except Exception as error:
            report = {'status': 'tick-failed', 'error': f'{type(error).__name__}: {error}'[:2000]}
        write_status(config, {'contract': CONTRACT, 'started_at': started, 'completed_at': time.time(),
                              'report': report}, lane)
        if once:
            return report
        # These completed transitions have another coordinator step ready.
        # Waiting states and errors retain their normal polling/backoff;
        # an unexpectedly repeated transition must not create a busy loop.
        ready = ((report.get('batch'), report.get('from'), report['status'])
                 if report.get('status') in {'sealed', 'validated', 'settled', 'sealed-for-retarget'} else None)
        if ready is None or ready == previous_ready:
            sleep(config['interval_seconds'])
        previous_ready = ready
