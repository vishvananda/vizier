"""Standalone read-only staging projection, also sent over SSH.

Reads the staging database and the driver, integrator and integrator-worker
status files beside it. Never returns prompts, assignments or local paths.
"""

from contextlib import closing
from datetime import datetime, timezone
import json
import os
from pathlib import Path
import re
import sqlite3
import sys
import time

PATH = re.compile(r'(?:/(?:home|Users|tmp|private|var)/)[^\s\'",:;)]*')
PACKET_LIMIT = 1000
EVENTS_BYTES = 64 * 1024 * 1024
INTEGRATOR_EVENTS = ('integration-requested', 'integration-submitted', 'integration-rejected', 'consolidation-sealed',
                     'consolidation-reopened', 'combined-validation-started', 'combined-validation-passed',
                     'combined-validation-failed', 'publication-completed', 'batch-settled', 'integration-blocked',
                     'integration-unblocked', 'batch-composed', 'integration-path-chosen',
                     'integration-sealed-without-model', 'integration-no-model-fell-back',
                     'integration-sealed-for-retarget', 'integration-request-withdrawn')


def discovered_entries(job):
    """The registry entries a discovered family's foundation packet registers (`registration`)."""
    entries = (job.get('registration') or {}).get('entries') if isinstance(job.get('registration'), dict) else None
    return [entry for entry in entries or [] if isinstance(entry, dict) and isinstance(entry.get('name'), str)]


def clean(value, limit=400):
    """Bounded operator text with local paths removed."""
    return PATH.sub('<path>', str(value or ''))[:limit] or None


MODEL = re.compile(r'[~A-Za-z0-9][A-Za-z0-9._:/-]{0,127}')
COUNTS = ('input_tokens', 'output_tokens', 'estimated_usd')
# card_agent_class_assignment.FIELD. This reader is sent alone over SSH, so it
# cannot import the assignment module and names the field itself.
TEMPLATE = 'template_generation'


def generated(job):
    """Whether the packet's editor generates its files from templates without a model.

    Mirrors card_agent_class_assignment.native: the packet review of a template
    packet keeps its own runner, so only the editor assignment qualifies.
    """
    return TEMPLATE in job and job.get('execution_profile') != 'opus-packet-review'


def count(value):
    return type(value) in (int, float) and 0 <= value < 1e15


THREAD = re.compile(r'[0-9a-f]{8}(?:-[0-9a-f]{4}){3}-[0-9a-f]{12}')
FORK_BYTES = 64 * 1024


def forked(usage):
    """Whether a Codex receipt's rollout is a fork of an earlier session.

    A draft continuation forks its parent's session, and the fork's first
    usage notification reports the parent's whole total. A receipt parsed
    before card_agent_usage knew that charged it to no model, at no price:
    the 80.7 million input tokens the board showed as "Unrecorded model" on
    2026-09-22 were two such forks. The parent's receipt already counts them.
    """
    thread = usage.get('thread_id')
    if usage.get('source') != 'codex-rollout' or not isinstance(thread, str) or not THREAD.fullmatch(thread):
        return False
    sessions = Path(os.environ.get('CODEX_HOME', str(Path.home()/'.codex')))/'sessions'
    try:
        matches = list(sessions.glob(f'*/*/*/*-{thread}.jsonl'))
        if len(matches) != 1 or matches[0].is_symlink():
            return False
        with matches[0].open('rb') as stream:
            meta = json.loads(stream.readline(FORK_BYTES))
    except (OSError, ValueError):
        return False
    payload = meta.get('payload') if isinstance(meta, dict) else None
    return (meta.get('type') == 'session_meta' and isinstance(payload, dict) and payload.get('id') == thread
            and bool(payload.get('forked_from_id')))


def usage_models(usage, model):
    """One attempt's spend by the model that incurred it.

    A usage receipt lists its models (a Claude attempt also carries Claude Code's
    own helper model). An older receipt has totals only: those belong to the
    attempt's recorded model, or to no model when the attempt named none. A
    row that names no model in a forked session's receipt is the parent's
    total the fork inherited, and says so.
    """
    listed = usage.get('models')
    if isinstance(listed, list) and listed:
        rows = [{'model': item['model'] if isinstance(item.get('model'), str) and MODEL.fullmatch(item['model']) else None,
                 **{key: item[key] for key in COUNTS if count(item.get(key))}}
                for item in listed[:16] if isinstance(item, dict)]
        if any(row['model'] is None and row.get('input_tokens') for row in rows) and forked(usage):
            rows = [{**row, 'inherited': True} if row['model'] is None else row for row in rows]
        return rows
    totals = {key: usage[key] for key in COUNTS if count(usage.get(key))}
    return [{'model': model, **totals}] if totals else []


def state(attempt, identity):
    if not attempt or not re.fullmatch(r'[A-Za-z0-9._-]+', identity):
        return {}, 'not recorded'
    path = Path(attempt)/'jobs'/identity/'state.json'
    try:
        if path.is_symlink() or path.stat().st_size > 2 * 1024 * 1024:
            return {}, 'unavailable'
        value = json.loads(path.read_text())
        if not isinstance(value, dict):
            raise ValueError('invalid state')
        result = {key: value[key] for key in ('stage', 'model', 'reasoning_effort', 'profile')
                  if isinstance(value.get(key), str) and MODEL.fullmatch(value[key])}
        # A template editor generates without a model; a foundation packet's review runs only the runner's checks.
        if value.get('generated_without_model') is True or value.get('reviewed_without_model') is True:
            result['no_model'] = True
        usage = value.get('usage')
        if isinstance(usage, dict):
            result['usage'] = {key: usage[key] for key in COUNTS if count(usage.get(key))}
            result['usage_models'] = usage_models(usage, result.get('model'))
        return result, 'recorded'
    except FileNotFoundError:
        return {}, 'not recorded'
    except (OSError, ValueError):
        return {}, 'unavailable'


INDEXED = ('job_id', 'batch', 'successor', 'identity', 'id')
HOST = re.compile(r'[A-Za-z0-9][A-Za-z0-9._-]{0,63}')
# How an editor or review attempt ended, by the history event that closed it.
ENDS = {'candidate-retained': ('editor', False), 'editor-escalated-to-review': ('editor', False),
        'editor-parked': ('editor', True), 'packet-reviewed': ('review', False),
        'packet-review-failed': ('review', True)}


class Events:
    """Every history row's time and identities, read in one pass.

    Each packet asked the history table several questions, and each question
    scanned it and parsed every payload: 726 scans for 125 packets took 6 s on an
    idle host and 14-17 s on a busy one, past the dashboard's 15 s limit, so the
    page showed "Refresh failed (TimeoutExpired)" whenever the host was loaded.
    One pass takes 0.15 s.
    """
    def __init__(self, db):
        fields = ','.join(f"json_extract(payload,'$.{key}')" for key in INDEXED)
        self.by = {}       # (kind, key, value) -> [(id, at)], oldest first
        self.retries = {}  # editor stage-retry identity -> previous attempt directories
        self.starts = {}   # job -> attempt directories of its editor and review starts
        self.editors = {}  # job -> attempt directories of its editor starts only
        self.runs = {}     # job -> (attempt directory, editor or review, start time), oldest first
        self.ends = {}     # job -> (time, editor or review, failed), oldest first
        self.hosts = {}    # job -> the host its latest editor or review start runs on, when not this one
        for row in db.execute(f"SELECT id,at,kind,json_extract(payload,'$.stage'),json_extract(payload,'$.attempt'),"
                              f"json_extract(payload,'$.previous.attempt'),json_extract(payload,'$.mode'),"
                              f"json_extract(payload,'$.host'),{fields} FROM history ORDER BY id"):
            identity, at, kind, stage, attempt, previous, mode, host = row[:8]
            values = dict(zip(INDEXED, row[8:]))
            for key, value in values.items():
                if isinstance(value, str):
                    self.by.setdefault((kind, key, value), []).append((identity, at))
            if kind == 'stage-retry' and stage == 'editor' and isinstance(values['identity'], str):
                self.retries.setdefault(values['identity'], []).append(previous)
            if kind in {'editor-started', 'packet-review-started'} and isinstance(values['job_id'], str):
                self.starts.setdefault(values['job_id'], []).append(attempt)
                self.runs.setdefault(values['job_id'], []).append(
                    (attempt, 'editor' if kind == 'editor-started' else 'review', at))
                if kind == 'editor-started':
                    self.editors.setdefault(values['job_id'], []).append(attempt)
                # A remote start (card_agent_optimistic_remote_editor, the packet reviewers) names its host,
                # which the page shows as the worker; one from before the host was recorded reads as remote.
                self.hosts[values['job_id']] = (
                    (host if isinstance(host, str) and HOST.fullmatch(host) else 'remote') if mode == 'remote'
                    else None)
            if kind in ENDS and isinstance(values['job_id'], str):
                self.ends.setdefault(values['job_id'], []).append((at, *ENDS[kind]))

    def first(self, kind, key, value):
        rows = self.by.get((kind, key, value))
        return rows[0][1] if rows else None

    def last(self, kind, key, value):
        rows = self.by.get((kind, key, value))
        return rows[-1][1] if rows else None

    def first_after(self, kinds, key, value, start):
        rows = sorted(row for kind in kinds for row in self.by.get((kind, key, value), ()) if row[1] >= start)
        return rows[0][1] if rows else None


def elapsed(events, identity, started, finished, key, now, active):
    start = events.last(started, key, identity)
    if start is None:
        return None
    end = now
    if not active:
        end = events.first_after(finished, key, identity, start)
        if end is None:
            return None
    return max(0, end-start)


def resolved(values):
    return {str(Path(value).resolve()) for value in values if isinstance(value,str) and value}


def attempt_usage(events, identity, current, artifact, template=False):
    """Count each retained editor directory once, including failed retries.

    A template packet's editor runs no model, so it has no receipt to read. It
    is counted as costing nothing rather than as missing usage: otherwise every
    template packet showed an unknown cost and its cards looked unpriced. An
    attempt that did leave a receipt is read like any other. A forked
    session's inherited total is set apart: its parent attempt counts it.
    """
    paths = resolved([current, *events.retries.get(identity, ()), *events.starts.get(identity, ())])
    editors = resolved([*events.retries.get(identity, ()), *events.editors.get(identity, ())])
    current_path = str(Path(current).resolve()) if current else None
    starts = {}
    for attempt, role, at in events.runs.get(identity, ()):
        if isinstance(attempt, str) and attempt:
            starts.setdefault(str(Path(attempt).resolve()), (role, at))
    totals, models, runs = {}, {}, []
    recorded = priced = unmodelled = 0
    no_model = False
    for path in sorted(paths):
        value = artifact if path == current_path else state(path,identity)[0]
        usage = value.get('usage',{})
        role, started = starts.get(path, ('editor' if path in editors else 'review', None))
        unmodelled_here = not usage and bool(value.get('no_model') or template and path in editors)
        run = execution(events.ends.get(identity, ()), path, role, started, value,
                        unmodelled_here or bool(value.get('no_model')), identity)
        runs.append(run)
        if usage:
            recorded += 1
            priced += 'estimated_usd' in usage
            for key, amount in usage.items():
                totals[key] = totals.get(key,0) + amount
        elif unmodelled_here or run.get('prepared') is False and run['finished_at']:
            # A no-model lane, or an attempt that ended before its runner prepared it: nothing is missing.
            unmodelled += 1
            no_model = no_model or unmodelled_here and path == current_path
            for key in COUNTS:
                totals.setdefault(key, 0)
        # An editor attempt and the review of its candidate run different models.
        for item in value.get('usage_models', []):
            if item.get('inherited'):
                for key in ('input_tokens', 'output_tokens'):
                    totals[key] = max(0, totals.get(key, 0) - item.get(key, 0))
            group = models.setdefault((item['model'], bool(item.get('inherited'))),
                                      {'model': item['model'], **({'inherited': True} if item.get('inherited') else {})})
            for key in COUNTS:
                if key in item:
                    group[key] = group.get(key,0) + item[key]
    runs.sort(key=lambda run: (run['started_at'] is None, run['started_at'] or ''))
    return {'usage':totals,'usage_models':sorted(models.values(), key=lambda item: (item['model'] or '', 'inherited' in item)),
            'attempts':len(paths),'no_model':no_model,'executions':runs[-32:],'usage_coverage':{
        'recorded_attempts':recorded,'missing_attempts':len(paths)-recorded-unmodelled,'priced_attempts':priced,
        'no_model_attempts':unmodelled}}


def execution(ends, path, role, started, value, no_model, identity):
    """One attempt as it ran: its role, the model its own state records, when it ran and how it ended.

    The runner writes the attempt's state when it prepares it, before any
    model starts. An attempt directory without that state is one whose runner
    failed before it prepared anything: 24 staging attempts from September 13
    to 21 ended that way within seconds, and ran no model. A remote packet
    review ran on another host and left only its transport directory here;
    its name lets that host's dashboard find the attempt.
    """
    end = next(((at, failed) for at, kind, failed in ends
                if kind == role and started is not None and at >= started), (None, None))
    run = {'role': role, 'started_at': iso(started), 'finished_at': iso(end[0]), 'failed': end[1],
           'no_model': no_model, 'recorded': bool(value.get('usage')),
           **{key: value[key] for key in ('profile', 'stage') if key in value},
           **({} if no_model else {key: value[key] for key in ('model', 'reasoning_effort') if key in value}),
           'usage': value.get('usage') or None, 'usage_models': value.get('usage_models', [])}
    name = Path(path).name
    if Path(path).parent.name == 'packet-review-transports' and re.fullmatch(r'[0-9a-f]{32}', name):
        run['transport'] = name
    elif not value and Path(path).is_dir() and not (Path(path)/'jobs'/identity).exists():
        run['prepared'] = False
    return run


def iso(seconds):
    return datetime.fromtimestamp(seconds, timezone.utc).isoformat() if seconds is not None else None


# The cases-only lane's admission bound, card_agent_optimistic.CASES_ONLY_CAPACITY. This reader runs standalone
# over SSH, so it repeats that constant and the lane rule; test_card_agent_dashboard_optimistic holds them equal.
CASES_ONLY_CAPACITY = 192


def packet_lane(identity, job):
    """The integration lane admission counted the packet toward (card_agent_optimistic.lane)."""
    if job.get('job_kind') == 'migration':
        return 'cases-only' if (job.get('migration') or {}).get('kind') == 'template' else 'model'
    if job.get('job_kind') == 'parsed-consumer' and (TEMPLATE in job or '-ev-' in identity):
        return 'cases-only'
    return 'model'


def occupancy(db, cfg):
    """Each lane's retained packets beside its admission bound (card_agent_optimistic.occupancy)."""
    counts = {'model': 0, 'cases-only': 0}
    for row in db.execute("SELECT id,job FROM packets WHERE status!='released'"):
        job = json.loads(row['job'])
        counts[packet_lane(row['id'], job if isinstance(job, dict) else {})] += 1
    return {'model': {'retained': counts['model'], 'capacity': cfg['capacity']},
            'cases-only': {'retained': counts['cases-only'], 'capacity': CASES_ONLY_CAPACITY}}


def packet_kind(identity, job):
    """template, discovery, migration, foundation, harvest or capability: what the pipeline view groups and filters by.

    A template packet generates its cards' cases from a proven foundation without a model. A foundation packet
    builds a shared rule on Sol (a typed foundation, or a pioneer consumer packet the foundation editor takes).
    A harvest packet verifies cards an earlier capability already made compile. The rest are capabilities.
    """
    if TEMPLATE in job:
        return 'template'
    if job.get('job_kind') == 'discovery-repair':
        return 'discovery'   # a fix the PlayerView sweeps found (card_agent_discovery_planner)
    if job.get('job_kind') == 'migration':
        return 'migration'   # a representation change the lane planned (card_agent_migration_planner)
    if job.get('job_kind') == 'typed-foundation' or job.get('execution_profile') == 'sol-foundation-edit':
        return 'foundation'
    return 'harvest' if '-ev-' in identity else 'capability'


def first_at(events, kind, key, identity):
    return events.first(kind, key, identity)


def status_file(path, fields):
    """Only named scalar fields of a status file, with paths removed."""
    try:
        if path.is_symlink() or path.stat().st_size > 1024 * 1024:
            return None
        value = json.loads(path.read_text())
    except (OSError, ValueError):
        return None
    return value if fields is None else {key: value.get(key) for key in fields if key in value}


def scalar(report, keys):
    if not isinstance(report, dict):
        return {}
    return {key: (clean(report[key], 300) if isinstance(report[key], str) else report[key])
            for key in keys if key in report and (report[key] is None or type(report[key]) in (str, int, float, bool))}


def integrator(root):
    """The integrator's last tick; with parallel lanes the cases-only lane's too, under `cases_only_lane`."""
    value = lane_status(root/'integrator'/'integrator.json')
    if value is not None:
        lane = lane_status(root/'integrator'/'integrator-cases-only.json')
        if lane is not None:
            value['cases_only_lane'] = lane
    return value


def lane_status(path):
    value = status_file(path, ('completed_at', 'report'))
    if not value:
        return None
    report = value.get('report') or {}
    return {'completed_at': iso(value['completed_at']) if type(value.get('completed_at')) in (int, float) else None,
            **scalar(report, ('status', 'batch', 'from', 'round', 'ready', 'editing', 'freeze_in_seconds',
                              'reason', 'error', 'next_base', 'stage', 'lane'))}


def batch_lanes(db):
    """Each batch's integration lane: what `batch-composed` recorded for the first batch of its lineage.

    A batch composed before parallel lanes has none, and is the model lane's.
    """
    prior, lanes = {}, {}
    fields = {'consolidation-retargeted': 'reconciliation', 'consolidation-scope-amended': 'amendment',
              'consolidation-packets-dropped': 'drop'}
    for kind, payload in db.execute("SELECT kind,payload FROM history WHERE kind IN "
                                    "('consolidation-retargeted','consolidation-scope-amended',"
                                    "'consolidation-packets-dropped','batch-composed') ORDER BY id"):
        value = json.loads(payload)
        if kind == 'batch-composed':
            lanes[value.get('batch')] = value.get('lane') or 'model'
        else:
            prior.setdefault(value.get('batch'), value.get(fields[kind], {}).get('prior_batch'))

    def lane(batch):
        for _ in range(256):
            if batch not in prior:
                return lanes.get(batch, 'model')
            batch = prior[batch]
        return None
    return lane


def driver(root):
    value = status_file(root/'driver'/'driver.json', ('completed_at', 'operations', 'sequence', 'previous'))
    if not value:
        return None
    # The driver rewrites its status at the start of every tick with no completed_at and no operations and
    # keeps the last complete tick under `previous`; a tick runs most of the interval (2026-10-11), so a
    # reader that shows only the current record shows an empty driver most of the time.
    previous = value.get('previous')
    if value.get('completed_at') is None and isinstance(previous, dict) and previous.get('operations'):
        value = {key: previous.get(key) for key in ('completed_at', 'operations', 'sequence')}
    operations = {}
    for name, operation in (value.get('operations') or {}).items():
        if isinstance(operation, dict):
            result = operation.get('result') or {}
            operations[name] = {'ok': bool(operation.get('ok')), 'error': clean(operation.get('error'), 300),
                                **scalar(result, ('status', 'cohort', 'reason', 'launched_count'))}
    return {'completed_at': iso(value['completed_at']) if type(value.get('completed_at')) in (int, float) else None,
            'operations': operations}


def session_cost(root):
    """Claude integrator spend from its retained stream events, bounded.

    Codex integrator turns are not here: the dashboard reads their rollouts
    on this host separately (card_agent_dashboard_usage.RemoteIntegrationUsage).

    Every integrator worker state directory beside the database counts: the
    retired worker kept one stream per batch, the current one keeps it with the
    batch's threads.
    """
    total, sessions, remaining, partial, models = 0.0, 0, EVENTS_BYTES, False, {}
    streams = [path for pattern in ('integrator-worker*/batches/*/claude-events.jsonl',
                                    'integrator-worker*/batches/*/threads/claude-events.jsonl')
               for path in root.glob(pattern)]
    for path in sorted(streams)[:400]:
        try:
            size = path.stat().st_size
            if path.is_symlink() or size > remaining:
                partial = True
                continue
            remaining -= size
            model = None  # the model the stream's own start event names
            with path.open(errors='replace') as stream:
                for line in stream:
                    if '"result"' not in line and '"init"' not in line:
                        continue
                    try:
                        event = json.loads(line)
                    except ValueError:
                        continue
                    if event.get('type') == 'system' and event.get('subtype') == 'init':
                        named = event.get('model')
                        model = named if isinstance(named, str) and MODEL.fullmatch(named) else model
                        continue
                    cost = event.get('total_cost_usd') if event.get('type') == 'result' else None
                    if type(cost) in (int, float) and 0 <= cost < 1e6:
                        total += cost
                        sessions += 1
                        attribute(models, event.get('modelUsage'), cost, model)
        except OSError:
            partial = True
    if not sessions and not partial:
        return None
    return {'estimated_usd': round(total, 6), 'sessions': sessions, 'partial': partial,
            'models': sorted(models.values(), key=lambda item: item['model'] or '')}


def attribute(models, reported, cost, started=None):
    """Split one result's cost by Claude Code's own per-model report.

    When the report does not account for the cost, all of it belongs to the
    model the session started with, or to no model when it named none.
    """
    rows = [(name, value) for name, value in reported.items()
            if isinstance(name, str) and MODEL.fullmatch(name) and isinstance(value, dict)
            and count(value.get('costUSD'))] if isinstance(reported, dict) else []
    # The per-model costs must account for the result, or none of them is used.
    if not rows or abs(sum(value['costUSD'] for _, value in rows) - cost) > max(.01, cost * .001):
        rows = [(started, {'costUSD': cost})]
    for name, value in rows:
        group = models.setdefault(name, {'model': name, 'estimated_usd': 0.0, 'input_tokens': 0, 'output_tokens': 0})
        group['estimated_usd'] += value['costUSD']
        group['input_tokens'] += sum(value[key] for key in ('inputTokens', 'cacheReadInputTokens', 'cacheCreationInputTokens')
                                     if count(value.get(key)))
        group['output_tokens'] += value['outputTokens'] if count(value.get('outputTokens')) else 0


def card_set(card, job):
    """The set a staging card updates: its own `source.set`, or its packet's for a job that names none."""
    code = (card.get('source') or {}).get('set') if isinstance(card.get('source'), dict) else None
    code = code if isinstance(code, str) else job.get('set_code')
    return code if isinstance(code, str) else None


def read(database):
    now = time.time()
    root = Path(database).resolve().parent
    with closing(sqlite3.connect(Path(database).resolve().as_uri()+'?mode=ro', uri=True, timeout=5)) as db:
        db.row_factory = sqlite3.Row
        db.execute('PRAGMA query_only=ON')
        db.execute('BEGIN')
        cfg = db.execute('SELECT * FROM staging_config').fetchone()
        if not cfg or cfg['policy'] != 'card-optimistic-staging-v1':
            raise ValueError('not an optimistic staging database')
        # Each integration lane's admission bound and what it retains; a full lane is what holds admission.
        capacity = occupancy(db, cfg)
        timeline = Events(db)
        # This is a projection of recorded delivery, not a replacement for the
        # publisher's cryptographic acceptance checks. Never infer delivery from
        # a released packet or a batch status alone.
        delivered = {r[0]: r[1] for r in db.execute(
            "SELECT member.value, h.at FROM history h JOIN batches b "
            "ON b.id=json_extract(h.payload,'$.batch'), json_each(h.payload,'$.packets') member "
            "WHERE h.kind='batch-settled' AND b.status='settled' AND member.type='text'")}
        # A packet an operator landed on main outside staging was delivered when `release-landed` checked its
        # candidate is contained in main and retired it (card_agent_optimistic_release_landed, 2026-10-21).
        for job_id, at in db.execute("SELECT json_extract(payload,'$.job_id'), at FROM history "
                                     "WHERE kind='packet-released-landed'"):
            delivered.setdefault(job_id, at)
        superseded = {r[0] for r in db.execute(
            "SELECT json_extract(payload,'$.predecessor') FROM history WHERE kind='packet-superseded'")}
        manifests = 'manifest' in {r[1] for r in db.execute('PRAGMA table_info(batches)')}
        batch_of = {r[1]: r[0] for r in db.execute(
            "SELECT b.id, json_extract(p.value,'$.job.job_id') FROM batches b, json_each(b.manifest,'$.packets') p "
            "WHERE b.status NOT IN ('scope-superseded','target-superseded','dissolved','drop-superseded')")} if manifests else {}
        # When each packet last changed stage: how long it has waited where it is now.
        moved = {r[0]: r[1] for r in db.execute(
            "SELECT json_extract(payload,'$.job_id'), MAX(at) FROM history WHERE kind IN "
            "('admitted','editor-started','candidate-retained','editor-escalated-to-review','editor-parked',"
            "'packet-review-started','packet-reviewed','packet-review-failed') GROUP BY 1")}
        frozen = {r[0]: r[1] for r in db.execute(
            "SELECT json_extract(payload,'$.id'), at FROM history WHERE kind='batch-frozen'")}
        # A checked retry may send a failed native foundation check to a metered model reviewer; the
        # latest packet-review retry decides (card_agent_optimistic_resources.model_repair).
        model_repair = {r[0] for r in db.execute(
            "SELECT identity FROM (SELECT json_extract(payload,'$.identity') identity, "
            "json_extract(payload,'$.repair_with_model') repair, ROW_NUMBER() OVER (PARTITION BY "
            "json_extract(payload,'$.identity') ORDER BY id DESC) latest FROM history WHERE kind='stage-retry' "
            "AND json_extract(payload,'$.stage')='packet-review') WHERE latest=1 AND repair=1")}
        packets = []
        for row in db.execute('SELECT id,status,job,attempt FROM packets ORDER BY rowid DESC LIMIT ?', (PACKET_LIMIT,)):
            job = json.loads(row['job'])
            if not isinstance(job,dict) or not isinstance(job.get('cards',[]),list):
                raise ValueError('invalid staging assignment')
            artifact, coverage = state(row['attempt'], row['id'])
            recorded = dict(artifact)  # the attempt's own record, before the packet's status renames its stage
            if row['status'] == 'released':
                artifact['stage'] = ('delivered' if row['id'] in delivered else
                                     'superseded' if row['id'] in superseded else 'retired')
            elif row['status'] == 'parked':
                artifact['last_stage'] = artifact.get('stage', 'not-recorded')
                artifact['stage'] = 'parked'
            elif row['status'] == 'review-failed':
                artifact['last_stage'] = artifact.get('stage', 'not-recorded')
                artifact['stage'] = 'review-failed'
            cards = [c for c in job.get('cards', []) if isinstance(c, dict)]
            value = {'id': row['id'], 'status': row['status'],
                'cards': [c['name'] for c in cards if isinstance(c.get('name'), str)],
                'oracle_ids': [c['oracle_id'] for c in cards if isinstance(c.get('oracle_id'), str)],
                'set_code': job.get('set_code') if isinstance(job.get('set_code'), str) else None,
                # Each card's own set: a corpus-wide packet gathers a feature's cards from several.
                'card_sets': [card_set(c, job) for c in cards if isinstance(c.get('oracle_id'), str)],
                # A template packet generates its cards' cases from a proven foundation without a
                # model. A harvest packet verifies cards an earlier capability already made compile.
                'kind': packet_kind(row['id'], job),
                # The families a foundation packet registers and the class templates it adds: the page says
                # what their landing releases.
                'families': sorted(c[len('feature:'):] for c in (job.get('claims') or {}).get('semantic') or []
                                   if isinstance(c, str) and c.startswith('feature:')),
                # A discovered family proposes its template in the entry it registers rather than claiming it.
                'templates': sorted({c[len('template:'):] for c in (job.get('claims') or {}).get('semantic') or []
                                     if isinstance(c, str) and c.startswith('template:')}
                                    | {entry['name'] for entry in discovered_entries(job)
                                       if entry.get('template') in ('keyword', 'shape')}),
                # The families the planner discovered from shared compiler gaps, which this packet registers.
                'discovered': sorted(entry['name'] for entry in discovered_entries(job)),
                'open_grant': bool((job.get('path_grant') or {}).get('roots')),
                # The editing role the packet records: Luna by default, Sol for foundation and pioneer work.
                'editor_profile': (job['execution_profile'] if isinstance(job.get('execution_profile'), str)
                                   and MODEL.fullmatch(job['execution_profile']) else 'luna-edit'),
                'model_repair': row['id'] in model_repair,
                'admitted_at': iso(first_at(timeline, 'admitted', 'job_id', row['id'])
                                   or first_at(timeline, 'packet-superseded', 'successor', row['id'])),
                'delivered_at': iso(delivered.get(row['id'])),
                'status_at': iso(delivered.get(row['id']) or (frozen.get(batch_of.get(row['id']))
                                 if row['status'] == 'consolidating' else None) or moved.get(row['id'])),
                'batch': batch_of.get(row['id']),
                'elapsed_seconds': (elapsed(timeline,row['id'],'packet-review-started',
                    ('packet-reviewed','packet-review-failed'),'job_id',now,row['status']=='reviewing')
                    if row['status'] in {'reviewing','reviewed','review-failed'} else
                    elapsed(timeline,row['id'],'editor-started',
                    ('editor-parked','candidate-retained'),'job_id',now,row['status']=='running')),
                'artifact_status': coverage, **artifact,
                **({'host': timeline.hosts[row['id']]} if timeline.hosts.get(row['id'])
                   and row['status'] in {'running', 'reviewing'} else {}),
                **attempt_usage(timeline,row['id'],row['attempt'],recorded,generated(job))}
            if value['no_model']:
                # The runner records its profile's model before it knows none will run.
                value.pop('model', None)
                value.pop('reasoning_effort', None)
            if row['status'] == 'parked':
                parked = db.execute("SELECT payload FROM history WHERE kind='editor-parked' "
                                    "AND json_extract(payload,'$.job_id')=? ORDER BY id DESC LIMIT 1", (row['id'],)).fetchone()
                value['parked_reason'] = clean(json.loads(parked[0]).get('error')) if parked else None
            if row['status'] == 'review-failed':
                failed = db.execute("SELECT payload FROM history WHERE kind='packet-review-failed' "
                                    "AND json_extract(payload,'$.job_id')=? ORDER BY id DESC LIMIT 1",
                                    (row['id'],)).fetchone()
                value['parked_reason'] = clean(json.loads(failed[0]).get('error')) if failed else None
            if row['status'] in {'running', 'reviewing'}:
                value['started_at'] = iso(now - value['elapsed_seconds']) if value['elapsed_seconds'] is not None else None
            packets.append(value)
        # Detail stops at PACKET_LIMIT but delivery does not: a delivered packet past it still names cards main
        # carries. Without it the ledger lost ~2,700 delivered cards and the progress chart counted them as
        # implemented before the pipeline (2026-10-28). Only what the ledger needs; no attempt state is read,
        # and they stay out of `packets` so the published snapshot does not carry them twice.
        delivered_packets = []
        for row in db.execute("SELECT id,job FROM (SELECT id,status,job FROM packets ORDER BY rowid DESC "
                              "LIMIT -1 OFFSET ?) WHERE status='released'", (PACKET_LIMIT,)):
            if row['id'] not in delivered:
                continue
            job = json.loads(row['job'])
            if not isinstance(job,dict) or not isinstance(job.get('cards',[]),list):
                raise ValueError('invalid staging assignment')
            cards = [c for c in job.get('cards', []) if isinstance(c, dict)]
            delivered_packets.append({'id': row['id'], 'status': 'released', 'stage': 'delivered',
                'cards': [c['name'] for c in cards if isinstance(c.get('name'), str)],
                'oracle_ids': [c['oracle_id'] for c in cards if isinstance(c.get('oracle_id'), str)],
                'set_code': job.get('set_code') if isinstance(job.get('set_code'), str) else None,
                'card_sets': [card_set(c, job) for c in cards if isinstance(c.get('oracle_id'), str)],
                'kind': packet_kind(row['id'], job),
                'admitted_at': iso(first_at(timeline, 'admitted', 'job_id', row['id'])
                                   or first_at(timeline, 'packet-superseded', 'successor', row['id'])),
                'delivered_at': iso(delivered[row['id']]), 'status_at': iso(delivered[row['id']])})
        batches = []
        lane_of = batch_lanes(db)
        for row in db.execute('SELECT id,status FROM batches ORDER BY rowid DESC LIMIT 32'):
            start = 'combined-validation-started'
            ends = ('combined-validation-failed','combined-validation-passed')
            marks = ','.join('?' for _ in INTEGRATOR_EVENTS)
            events = db.execute(f"SELECT kind,at,payload FROM history WHERE kind IN ({marks}) "
                                "AND json_extract(payload,'$.batch')=? ORDER BY id", (*INTEGRATOR_EVENTS, row['id'])).fetchall()
            blocks = [e for e in events if e['kind'] in ('integration-blocked', 'integration-unblocked')]
            blocked = bool(blocks) and blocks[-1]['kind'] == 'integration-blocked'
            composed = [e for e in events if e['kind'] == 'batch-composed']
            frozen = db.execute("SELECT at FROM history WHERE kind='batch-frozen' AND json_extract(payload,'$.id')=?",
                                (row['id'],)).fetchone()
            batches.append({'id': row['id'], 'status': row['status'],
                'packets': [identity for identity, batch in batch_of.items() if batch == row['id']],
                'frozen_at': iso(frozen[0]) if frozen else None,
                'rounds': sum(e['kind'] == 'integration-requested' for e in events),
                'blocked': blocked,
                'blocked_reason': clean(json.loads(blocks[-1]['payload']).get('reason')) if blocked else None,
                'kind': json.loads(composed[-1]['payload']).get('kind') if composed else None,
                'lane': lane_of(row['id']),
                'last_event': events[-1]['kind'] if events else None,
                'last_event_at': iso(events[-1]['at']) if events else None,
                'elapsed_seconds': elapsed(timeline,row['id'],start,ends,'batch',now,row['status']=='validating')})
    return {'read_at': datetime.fromtimestamp(now,timezone.utc).isoformat(), 'paused': bool(cfg['paused']),
            'capacity': capacity, 'packets': packets, 'delivered_packets': delivered_packets, 'batches': batches,
            'integrator': integrator(root), 'driver': driver(root), 'integration_cost': session_cost(root)}


if __name__ == '__main__':
    print(json.dumps(read(Path(sys.argv[1]))))
