"""Bounded read-only remote probe, executable through SSH stdin."""

import json
from collections import defaultdict
from contextlib import closing
from datetime import datetime, timezone
from pathlib import Path
import sqlite3
import subprocess
import sys
import time
import importlib.util
import re
import hashlib
import platform


RETIRED_BATCH_STATUSES = frozenset({'dissolved', 'target-superseded', 'scope-superseded', 'drop-superseded', 'settled'})

def dispatch_worker_live(owner):
    """Linux local identity check, independent of PID reuse and elapsed time."""
    try:
        if (type(owner.get('pid')) is not int or owner['pid'] <= 0
                or owner.get('host') != platform.node()):
            return False
        fields=Path(f"/proc/{owner['pid']}/stat").read_text().rsplit(')',1)[1].split()
        return (fields[0] != 'Z' and owner.get('start') == fields[19]
                and owner.get('boot') == Path('/proc/sys/kernel/random/boot_id').read_text().strip())
    except (OSError,ValueError,IndexError):
        return False


def launched_on_pin(executor, config):
    """An editor launched before a drained hotfix still runs pinned history."""
    if executor == config['executor_commit']:
        return True
    if not isinstance(executor, str) or not re.fullmatch(r'[0-9a-f]{40}', executor):
        return False
    return subprocess.run(['git','-C',config['worktree'],'merge-base','--is-ancestor',executor,config['executor_commit']],
                          capture_output=True,timeout=10).returncode == 0


# The driver records its intent, starts the unit, and the unit registers its process: three history rows
# about a second apart. A probe that reads between them saw an intent with no worker and woke the supervisor
# for a launch that was merely starting (2026-09-19 03:17:48, one Opus turn for a healthy editor). An intent
# this young with no recorded start or failure is still the driver's.
LAUNCH_GRACE_SECONDS = 90
RECENT_COMPLETIONS = 4096


EVENT_PAYLOAD_LIMIT = 8192


def recent_events(db, limit=40):
    """The last legacy events, with any payload over EVENT_PAYLOAD_LIMIT bytes replaced by its size.

    Campaign and intake intents carry whole cohort manifests: on 2026-10-06 forty of them were 116 MB, the probe
    took 45 s against its 40 s ssh timeout, and the supervisor went blind again. Nothing here reads a payload
    that large; the dashboard skips the same payloads (card_agent_dashboard_read.COLUMN_EXPRESSIONS)."""
    rows = db.execute("SELECT id,entity_type,entity_id,event_type,created_at,length(payload_json) AS payload_bytes,"
                      " CASE WHEN length(payload_json)>? THEN NULL ELSE payload_json END AS payload_json"
                      " FROM events ORDER BY id DESC LIMIT ?", (EVENT_PAYLOAD_LIMIT, limit))
    events = []
    for row in rows:
        value = dict(row)
        if value['payload_json'] is not None:
            value.pop('payload_bytes')
        events.append(value)
    return events


def dispatch_snapshot(db, config, now=None):
    """Only exact registered live workers suppress queued ready-work incidents."""
    now = time.time() if now is None else now
    has_candidate = any(row[1] == 'candidate' for row in db.execute('PRAGMA table_info(packets)'))
    launches={}
    # A completed launch is terminal and only resolves its own scope's incident, so launches that completed before
    # the most recent RECENT_COMPLETIONS stay out of the projection. Bounding every launch ever made instead stopped
    # this read on 2026-10-03 16:00, when dispatch history passed 16,384 rows, and blinded the supervisor.
    completions=db.execute("SELECT json_extract(payload,'$.token') FROM history "
                           "WHERE kind='editor-dispatch-completed' ORDER BY id DESC").fetchall()
    retired={row[0] for row in completions[RECENT_COMPLETIONS:]}
    rows=[row for row in db.execute("SELECT id,at,kind,payload,json_extract(payload,'$.token') AS token FROM history "
                                    "WHERE kind LIKE 'editor-dispatch-%' ORDER BY id")
          if row['token'] not in retired]
    if len(rows)>16384:
        raise ValueError('dispatch history exceeds bounded projection')
    for row in rows:
        value=json.loads(row['payload'])
        token=value['token']
        if row['kind']=='editor-dispatch-intended':
            if token in launches:
                raise ValueError('duplicate dispatcher launch intent')
            launches[token]={'intent':value,'intended_at':row['at']}
        elif token in launches:
            key=row['kind'].removeprefix('editor-dispatch-')
            if key in launches[token]:
                raise ValueError('duplicate dispatcher lifecycle event')
            launches[token][key]=value
            if row['kind']=='editor-dispatch-completed':
                launches[token]['completion_event']=row['id']
        else:
            raise ValueError('dispatcher lifecycle lost its launch intent')
    result=[]
    for token,value in launches.items():
        if 'completed' in value:
            result.append({'token':token,'job_id':value['intent']['job_id'],'status':'complete',
                           'role':value['intent'].get('role','implement'),
                           'completion_event':value['completion_event']})
            continue
        intent=value['intent']
        packet=db.execute(('SELECT digest,candidate FROM packets WHERE id=?' if has_candidate
                           else 'SELECT digest,NULL AS candidate FROM packets WHERE id=?'),
                          (intent['job_id'],)).fetchone()
        candidate = (hashlib.sha256(json.dumps(json.loads(packet[1]), sort_keys=True,
                     separators=(',', ':')).encode()).hexdigest()
                     if packet and packet[1] else None)
        role = intent.get('role','implement')
        binding = (intent.get('candidate_digest') == candidate if role == 'review'
                   else 'candidate_digest' not in intent)
        live=(packet is not None and packet[0]==intent['digest'] and binding and 'failed' not in value
              and launched_on_pin(intent.get('executor'),config)
              and intent.get('database')==str(Path(config['database']).resolve())
              and dispatch_worker_live(value.get('started',{}).get('process',{})))
        starting = (not live and 'started' not in value and 'failed' not in value
                    and 0 <= now - value['intended_at'] < LAUNCH_GRACE_SECONDS)
        result.append({'token':token,'job_id':intent['job_id'],
                       'status':'running' if live else 'starting' if starting else 'unknown-launch',
                       'role':role,
                       # The driver recovers exactly the launches whose own
                       # worker recorded a failure and released the token; a
                       # launch that went quiet without one is nobody's but the
                       # supervisor's, and no automatic path will claim it.
                       'self_reported_failure':'failed' in value})
    return completed_after_read(config, result)


def completed_after_read(config, result):
    """Re-read, outside the snapshot, launches whose worker exited after it.

    The snapshot is one read transaction, and worker liveness is checked after
    it. A worker records its completion and then exits, so a launch that
    finished between the two looked started, uncompleted and dead: two false
    unknown-launch incidents on 2026-09-25 (b003c770 at 21:11, ed1e5340 at
    22:00, both complete one poll later). The worker was seen dead before this
    fresh read, so a completion it wrote is visible here; an absent one is a
    real unknown launch.
    """
    tokens = {entry['token'] for entry in result if entry['status'] == 'unknown-launch'
              and not entry['self_reported_failure']}
    if not tokens:
        return result
    with closing(sqlite3.connect(Path(config['database']).resolve().as_uri()+'?mode=ro',
                                 uri=True, timeout=5)) as db:
        rows = db.execute("SELECT id,payload FROM history WHERE kind='editor-dispatch-completed' "
                          "ORDER BY id DESC LIMIT 256").fetchall()
    completed = {}
    for number, payload in rows:
        token = json.loads(payload).get('token')
        if token in tokens:
            completed.setdefault(token, number)
    return [{key: value for key, value in entry.items() if key != 'self_reported_failure'}
            | {'status': 'complete', 'completion_event': completed[entry['token']]}
            if entry['token'] in completed else entry for entry in result]


def recovering(launch, driver):
    """Is the driver about to recover this launch by itself?

    Since e406ae477 the driver runs the checked dispatch recovery on a launch
    whose worker recorded its own failure and released its token, and it does so
    inside one tick. The watch had no grace for that, so three supervisor turns
    in a row opened an `optimistic:dispatch:` incident that the driver closed
    16 to 28 seconds later, each time alongside the parked packet that was the
    real work.

    Suppression is narrow. The worker must have recorded the failure itself, the
    driver must be healthy, and its last tick must have held no recovery: a
    driver that cannot prove a launch stopped reports `held_count`, and then the
    launch is the supervisor's after all. A launch that went quiet without
    recording anything is never suppressed, because nothing will claim it.
    """
    if not launch.get('self_reported_failure') or not driver or driver['status'] != 'healthy':
        return False
    operation = driver.get('operations', {}).get('dispatch', {})
    result = operation.get('result', {})
    return (operation.get('ok') is True and result.get('status') == 'ticked'
            and type(result.get('held_count')) is int and result['held_count'] == 0)


# Settings that bound what the driver schedules rather than naming which driver reported. The driver
# re-validates them every tick and nothing here reads them, so drift in one — or an operator setting one on
# the driver alone — must not read as a dead or mismatched driver. `max_workers` set that way on
# 2026-09-21 and blinded this scope for hours.
DRIVER_SCHEDULING_KNOBS = ('max_workers', 'admit_cohorts', 'class_admission', 'discovery', 'migration')
DRIVER_SCHEDULING_DEFAULTS = {'admit_cohorts': True, 'class_admission': True, 'discovery': None, 'migration': None}


def driver_identity_matches(reported, expected):
    """Whether a report describes the configured driver at all.

    Every field but `max_workers` names which driver produced the report: its
    database, checkout, executor pin, state directory, owner prefix, legacy
    queue, and the tick interval this read measures staleness against. A report
    from a different one is not evidence about ours, so those still have to
    match exactly.

    `max_workers` only bounds how much that same driver schedules, and the
    driver's own tick re-validates it. Nothing here reads it beyond this
    comparison, so a stale supervisor copy of it says nothing about whether the
    driver is alive, fresh or degraded. Reporting that drift as "dead, stale,
    mismatched, in progress or degraded" parked this scope repeatedly and left
    it unable to report a real driver failure, which is the opposite of what
    the check is for.
    """
    knobs = set(DRIVER_SCHEDULING_KNOBS)
    if not isinstance(reported, dict) or set(reported) - knobs != set(expected) - knobs:
        return False
    return all(reported[key] == expected[key]
               for key in expected if key not in knobs)


def driver_config_drift(reported, expected):
    """Scheduling knobs the operator changed without updating this config."""
    if not isinstance(reported, dict):
        return {}
    # Optional knobs may be absent from either copy. Compare their effective
    # defaults without turning a driver-only setting into a failed health probe.
    drift = {}
    for key in DRIVER_SCHEDULING_KNOBS:
        default = DRIVER_SCHEDULING_DEFAULTS.get(key)
        expected_value = expected.get(key, default)
        reported_value = reported.get(key, default)
        if reported_value != expected_value:
            drift[key] = {'expected': expected_value, 'driver': reported_value}
    return drift


def driver_snapshot(db, config):
    """Fresh exact driver coverage is scheduling evidence, never stop proof."""
    if 'driver' not in config:
        return None
    expected = {**config['driver'], **{k:config[k] for k in ('database','worktree','executor_commit')}}
    try:
        path = Path(expected['state_dir'])/'driver.json'
        if path.stat().st_size > 1048576:
            raise ValueError('driver status exceeds bounded projection')
        report = json.loads(path.read_text())
        if report.get('completed_at') is None:
            previous = report.get('previous')
            healthy = all(v.get('ok') is True for v in report.get('operations',{}).values())
            if (previous is not None and healthy and report.get('config') == previous.get('config')
                    and report.get('process') == previous.get('process')):
                report = previous
            elif (healthy and report.get('contract') == 'card-optimistic-driver-v1'
                    and driver_identity_matches(report.get('config'), expected)
                    and dispatch_worker_live(report.get('process') or {})
                    and isinstance(report.get('started_at'),(int,float))
                    and 0 <= time.time()-report['started_at'] <= 3*expected['interval_seconds']+60):
                # A restart attaches the *previous* process's completed report to
                # its first in-progress tick, so the identities differ by
                # construction and this read once failed every restart. The window
                # is a start, not a degradation, and the old process's success is
                # not evidence about the new one, so neither is reported. It lasts
                # at most one staleness window: an in-progress tick that never
                # completes falls through to the ordinary stale check below.
                return {'status':'starting','managed':[],'started_at':report['started_at'],
                        'process':report['process'],'sequence':report.get('sequence'),
                        **({'config_drift':drift} if (drift := driver_config_drift(
                            report.get('config'), expected)) else {})}
            elif previous is not None:
                raise ValueError('in-progress driver lost its healthy prior identity')
        if (report['contract'] != 'card-optimistic-driver-v1'
                or not driver_identity_matches(report['config'], expected)
                or not dispatch_worker_live(report['process'])
                or not isinstance(report['completed_at'],(int,float))
                or not 0 <= time.time()-report['completed_at'] <= 3*expected['interval_seconds']+60
                or set(report['operations']) - {'discovery', 'migration'} != {'campaign','dispatch'}
                or not all(v.get('ok') is True for v in report['operations'].values())
                or report['operations']['dispatch']['result']['status'] not in {'ticked','paused'}):
            raise ValueError('driver is dead, stale, mismatched, in progress or degraded')
        managed = []
        if len(report['managed']) > 4096:
            raise ValueError('driver coverage exceeds bounded projection')
        for item in report['managed']:
            role = item.get('role', 'implement')
            if role not in {'implement', 'review'}:
                raise ValueError('driver managed an unknown packet role')
            row = db.execute('SELECT digest,status,candidate FROM packets WHERE id=?',(item['job_id'],)).fetchone()
            retry_stage = 'editor' if role == 'implement' else 'packet-review'
            retry = db.execute("SELECT id FROM history WHERE kind='stage-retry' AND "
                "json_extract(payload,'$.stage')=? AND json_extract(payload,'$.identity')=? "
                "ORDER BY id DESC LIMIT 1",(retry_stage,item['job_id'])).fetchone()
            expected_status = 'queued' if role == 'implement' else 'candidate'
            candidate = (hashlib.sha256(json.dumps(json.loads(row['candidate']), sort_keys=True,
                         separators=(',', ':')).encode()).hexdigest()
                         if row and row['candidate'] else None)
            if (row and row['status']==expected_status and row['digest']==item['digest']
                    and item['retry_event']==(retry[0] if retry else None)
                    and (item.get('candidate_digest') == candidate if role == 'review'
                         else 'candidate_digest' not in item)):
                managed.append(item['job_id'])
        return {'status':'healthy','managed':managed,'sequence':report['sequence'],
                'completed_at':report['completed_at'], 'process':report['process'],
                'operations':report['operations'],
                **({'config_drift':drift} if (drift := driver_config_drift(
                    report['config'], expected)) else {})}
    except (OSError,ValueError,KeyError,TypeError) as error:
        return {'status':'repair-required','managed':[], 'reason':str(error)[:1500]}


def batch_successors(db):
    """Read exact immediate scope/target links without exporting assignments."""
    def digest(value):
        return hashlib.sha256(json.dumps(value,sort_keys=True,separators=(',',':')).encode()).hexdigest()
    rows=db.execute('SELECT id,status,manifest FROM batches LIMIT 4097').fetchall()
    if len(rows)>4096:
        raise ValueError('optimistic batch lineage exceeds bounded projection capacity')
    batches={r['id']:{'status':r['status'],'manifest':json.loads(r['manifest'])} for r in rows}
    links=[]
    for row in db.execute("SELECT id,kind,payload FROM history WHERE kind IN "
                          "('consolidation-scope-amended','consolidation-retargeted') ORDER BY id"):
        event=json.loads(row['payload'])
        target=row['kind']=='consolidation-retargeted'
        key='target_reconciliation' if target else 'scope_amendment'
        field='reconciliation' if target else 'amendment'
        amendment=event.get(field,{})
        successor,predecessor=event.get('batch'),amendment.get('prior_batch')
        if successor not in batches or predecessor not in batches:
            raise ValueError('optimistic batch successor lost its retained membership')
        original,manifest=batches[predecessor]['manifest'],batches[successor]['manifest']
        if batches[successor]['status']=='dissolved':
            # `dissolve-batch` records the dissolution in the batch's manifest. The frozen lineage is the manifest
            # without it: dissolving retarget successor 8da0711d (2026-10-07) otherwise failed every poll here.
            manifest={k:v for k,v in manifest.items() if k!='dissolution'}
        expected={**original,key:amendment}
        if target:
            expected['target']=amendment.get('target')
        if (batches[predecessor]['status'] != ('target-superseded' if target else 'scope-superseded')
                or event != {'batch':successor,field:amendment} or manifest != expected
                or manifest.get(key) != amendment or digest(manifest)[:24] != successor
                or digest(original)[:24] != predecessor or digest(original) != amendment.get('prior_manifest_digest')
                or not original.get('packets') or original['packets'] != manifest.get('packets')
                or (not target and key in original)
                or (target and (amendment.get('previous_target') != original.get('target')
                                or amendment.get('target') == original.get('target')))):
            raise ValueError('optimistic batch successor changed frozen lineage or membership')
        frozen=db.execute("SELECT id,payload FROM history WHERE kind='batch-frozen' "
                          "AND json_extract(payload,'$.id')=? AND id>? ORDER BY id LIMIT 1",
                          (successor,row['id'])).fetchone()
        if not frozen or json.loads(frozen['payload']) != {'id':successor,'manifest_digest':digest(manifest)}:
            raise ValueError('optimistic batch successor lacks exact frozen creation evidence')
        if any(link['predecessor']==predecessor or link['successor']==successor for link in links):
            raise ValueError('ambiguous optimistic batch successor lineage')
        links.append({'predecessor':predecessor,'successor':successor,'after':frozen['id']})
    linked={link['predecessor'] for link in links}
    if any(r['status'] in {'scope-superseded','target-superseded'} and i not in linked for i,r in batches.items()):
        raise ValueError('superseded optimistic batch has no exact successor evidence')
    return links


def fleet_snapshot(database, config, pending=None):
    """Read the fixed resource module only from the exact approved executor."""
    if (not isinstance(config, dict) or set(config) != {'worktree', 'executor_commit'} or
            not isinstance(config['worktree'], str) or not Path(config['worktree']).is_absolute() or
            not isinstance(config['executor_commit'], str) or not re.fullmatch('[0-9a-f]{40}', config['executor_commit'])):
        raise ValueError('capacity probe requires exact fleet executor configuration')
    repo, pin = Path(config['worktree']).resolve(), config['executor_commit']
    head = subprocess.check_output(['git', '-C', str(repo), 'rev-parse', 'HEAD'], text=True, timeout=10).strip()
    if head != pin:
        raise ValueError('capacity executor differs from configured pin')
    # Do not import an uncommitted replacement or a symlinked module. Only these
    # fixed filenames are executable inputs; config cannot supply Python code.
    for name in ('card_agent_store.py', 'card_agent_fleet_resources.py'):
        path = repo/'scripts'/name
        expected = subprocess.check_output(['git', '-C', str(repo), 'show', pin+':scripts/'+name], timeout=10)
        if path.resolve() != path or path.read_bytes() != expected:
            raise ValueError('capacity module differs from exact executor pin')
    previous = sys.path[:]
    try:
        sys.path.insert(0, str(repo/'scripts'))
        existing = sys.modules.get('card_agent_store')
        if existing is not None and Path(existing.__file__).resolve() != repo/'scripts/card_agent_store.py':
            raise ValueError('capacity store imported from a different executor')
        spec = importlib.util.spec_from_file_location('_repair_fleet_projection', repo/'scripts/card_agent_fleet_resources.py')
        module = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(module)
        with closing(sqlite3.connect(Path(database).resolve().as_uri()+'?mode=ro', uri=True, timeout=5)) as db:
            db.execute('PRAGMA query_only=ON')
            db.execute('BEGIN')
            control = db.execute('SELECT leasing_paused FROM queue_control WHERE singleton=1').fetchone()
            active = module.active(db)
            owned = False
            if pending is not None:
                if (not isinstance(pending, dict) or set(pending) != {'token', 'owner', 'state'} or
                        not isinstance(pending['state'], str) or not Path(pending['state']).is_absolute() or
                        not isinstance(pending['owner'], dict) or
                        set(pending['owner']) != {'stage', 'attempt', 'executor', 'host'} or
                        pending['owner'].get('stage') != 'repair-supervisor:'+pending['state'] or
                        pending['owner'].get('attempt') != pending['token']):
                    raise ValueError('pending capacity intent must identify this exact local supervisor')
                matches = [item for item in active if item['token'] == pending['token']]
                if matches and (len(matches) != 1 or matches[0]['owner'] != pending['owner'] or
                                matches[0]['resources'] not in ({'supervisor': 1}, {'model': 1, 'astra': 1})):
                    raise ValueError('pending supervisor intent differs from its active reservation')
                owned = bool(matches)
            return {'usage': module.usage(db), 'limits': module.limits(db), 'paused': bool(control[0]),
                    'supervisor_reserved': owned,
                    'active': [{'token': item['token'], 'owner_stage': item['owner']['stage']}
                               for item in active]}
    finally:
        sys.path[:] = previous


def capacity_waits(staged, capacity, profiles):
    """Stage admission needs room after the prospective supervisor starts."""
    if capacity is None:
        return {}
    waits = {}
    def large_model(packet):
        # A foundation packet's editor holds a large-model slot and its review runs none
        # (card_agent_optimistic_resources.acquire); this reader is standalone and names the role itself.
        profile = profiles.get(packet['id'], '')
        if packet['status'] == 'candidate':
            return profile != 'sol-foundation-edit'
        return profile.startswith('astra-') or profile == 'sol-foundation-edit'
    stages = [('optimistic:packet:'+p['id'],
               'packet-review' if p['status'] == 'candidate' else 'editor',
               {'model': 1, **({'astra': 1} if large_model(p) else {})})
              for p in staged['packets'] if p['status'] in {'queued','candidate'}]
    stages += [('optimistic:batch:'+b['id'], 'validation' if b['status']=='review-required' else 'review',
                {'validator': 1, 'integration': 1} if b['status']=='review-required' else {'model': 1, 'astra': 1})
               for b in staged['batches'] if b['status'] in {'review-required', 'awaiting-review'}]
    for scope, stage, resources in stages:
        prospective = 0 if capacity.get('supervisor_reserved', False) else 1
        requested = {**resources, 'model': resources.get('model', 0)+prospective,
                     'astra': resources.get('astra', 0)+prospective}
        blocked = [key for key, count in requested.items()
                   if capacity['usage'][key]+count > capacity['limits'][key]]
        database = staged.get('config', {}).get('database')
        owner_stage = f"optimistic-{stage}:{Path(database).resolve()}:{scope.split(':', 2)[2]}" if database else None
        retained = [item['token'] for item in capacity.get('active', []) if item['owner_stage'] == owner_stage]
        if capacity['paused'] or blocked or retained:
            waits[scope] = {'stage': stage, 'reason': 'global leases paused' if capacity['paused'] else
                           'waiting for exact prior stage owner cleanup' if retained else
                           'waiting for shared capacity: '+', '.join(sorted(blocked)),
                           'requested_with_supervisor': requested,
                           'usage': capacity['usage'], 'limits': capacity['limits'], 'retained_tokens': retained}
    return waits


STALE_CLAIM_SECONDS = 30 * 60


def stale_claim_waits(db, lanes, now=None):
    """A lane waiting on a claim never pauses, so it raises no incident. Report
    a wait that has lasted STALE_CLAIM_SECONDS on an owner that no live lane
    generation holds, such as a parked workset. Waits behind another lane's
    current work are ordinary and stay quiet."""
    now = datetime.now(timezone.utc) if now is None else now
    live = {(lane['id'], lane['generation']) for lane in lanes}
    failures = []
    for lane in lanes:
        wait = db.execute("""SELECT id,created_at,payload_json FROM events WHERE entity_type='lane' AND entity_id=?
            AND event_type='lane-repair-ownership-wait' ORDER BY id DESC LIMIT 1""", (lane['id'],)).fetchone()
        if not wait:
            continue
        detail = json.loads(wait['payload_json'])
        owner, claim = detail.get('claim_owner'), detail.get('claim_key')
        if (detail.get('generation') != lane['generation'] or not owner or db.execute(
                """SELECT 1 FROM events WHERE entity_type='lane' AND entity_id=? AND id>?
                AND event_type='lane-repair-ownership-cleared'""", (lane['id'], wait['id'])).fetchone()
                or not db.execute('SELECT 1 FROM claims WHERE claim_key=? AND job_id=?', (claim, owner)).fetchone()
                or (now - datetime.fromisoformat(wait['created_at'])).total_seconds() < STALE_CLAIM_SECONDS):
            continue
        holders = {tuple(row) for row in db.execute('SELECT lane_id,generation FROM lane_jobs WHERE job_id=?', (owner,))}
        if holders & live:
            continue
        status = db.execute('SELECT status FROM jobs WHERE id=?', (owner,)).fetchone()
        failures.append({'scope': 'lane:' + lane['id'], 'generation': lane['generation'],
                         'reason': f"repair admission blocked on {claim} held by {owner} "
                                   f"({status[0] if status else 'unknown'}), which no live lane owns",
                         'claim_key': claim, 'claim_owner': owner})
    return failures


# Vocabulary admission reserves this legacy boundary; see
# card_agent_optimistic_vocabulary_admission.CLAIM.
VOCABULARY_CLAIM = 'serialization:semantic-hash'


def claim_waits(database, staged):
    """A prepared vocabulary request can only be admitted once its legacy
    boundary is free, so a batch blocked on another owner waits rather than
    failing and is not charged for supervisor turns spent elsewhere."""
    staging_database = staged.get('config', {}).get('database')
    ready = {b['id'] for b in staged.get('batches', []) if b['status'] in {'review-required', 'validation-failed'}}
    if not staging_database or not ready:
        return {}
    with closing(sqlite3.connect(Path(staging_database).resolve().as_uri()+'?mode=ro', uri=True, timeout=5)) as db:
        requested = {row[0] for row in db.execute(
            "SELECT json_extract(payload,'$.batch') FROM history WHERE kind='vocabulary-authority-request-prepared'")}
    requested &= ready
    if not requested:
        return {}
    waits = {}
    with closing(sqlite3.connect(Path(database).resolve().as_uri()+'?mode=ro', uri=True, timeout=5)) as db:
        admitted = {row[0] for row in db.execute(
            "SELECT entity_id FROM events WHERE entity_type='optimistic-vocabulary'")}
        holder = db.execute("""SELECT c.job_id, j.status, l.lane_id FROM claims c JOIN jobs j ON j.id=c.job_id
            LEFT JOIN lane_jobs l ON l.job_id=c.job_id WHERE c.claim_key=?""", (VOCABULARY_CLAIM,)).fetchone()
        reserved = db.execute('SELECT owner FROM owner_reservations WHERE claim_key=?', (VOCABULARY_CLAIM,)).fetchone()
    owner = staged.get('config', {}).get('owner')
    if holder:
        reason = (f"vocabulary admission waits for {'lane '+holder[2] if holder[2] else 'legacy'} job "
                  f"{holder[0]} ({holder[1]}) to release {VOCABULARY_CLAIM}")
    elif reserved and reserved[0] != owner:
        reason = f'vocabulary admission waits for reservation owner {reserved[0]} to release {VOCABULARY_CLAIM}'
    else:
        return {}
    for batch in sorted(requested - admitted):
        waits['optimistic:batch:'+batch] = {'stage': 'vocabulary-admission', 'reason': reason}
    return waits


def optimistic_snapshot(config):
    """Project retained status and execution; never infer ownership drained."""
    with closing(sqlite3.connect(Path(config['database']).resolve().as_uri()+'?mode=ro',uri=True,timeout=5)) as db:
        db.row_factory = sqlite3.Row
        db.execute('PRAGMA query_only=ON')
        db.execute('BEGIN')
        cfg = db.execute('SELECT policy,base,paused FROM staging_config').fetchone()
        if not cfg or cfg['policy'] != 'card-optimistic-staging-v1':
            raise ValueError('unknown optimistic staging policy')
        packets = [dict(row) for row in db.execute('SELECT id,status,attempt FROM packets')]
        batches = [dict(row) for row in db.execute('SELECT id,status,worktree FROM batches')]
        members = list(db.execute("SELECT batches.id,json_extract(p.value,'$.job.job_id') "
                                  "FROM batches,json_each(batches.manifest,'$.packets') AS p"))
        successors=batch_successors(db)
        dispatch=dispatch_snapshot(db,config) if config.get('editor_dispatch',False) else []
        driver=driver_snapshot(db,config)
        # Exclude assignments, candidate content, review prompts and raw logs.
        events = [dict(row) for row in db.execute("SELECT id,kind, "
            "json_extract(payload,'$.job_id') AS packet, "
            "coalesce(json_extract(payload,'$.batch'),json_extract(payload,'$.id')) AS batch, "
            "coalesce(json_extract(payload,'$.reservation.token'),json_extract(payload,'$.token')) AS resource, "
            "json_extract(payload,'$.predecessor') AS predecessor, "
            "json_extract(payload,'$.successor') AS successor, "
            "CASE WHEN kind='integration-blocked' THEN json_extract(payload,'$.reason') END AS reason "
            "FROM history ORDER BY id")]
        remote_holds = [row[0] for row in db.execute("SELECT json_extract(s.payload,'$.fleet_resource.reservation.token') "
            "FROM history s WHERE s.kind='independent-review-started' "
            "AND json_extract(s.payload,'$.mode')='remote' AND EXISTS (SELECT 1 FROM history t "
            "WHERE t.kind IN ('independent-review-passed','independent-review-failed') AND t.id>s.id "
            "AND json_extract(t.payload,'$.batch')=json_extract(s.payload,'$.batch') "
            "AND NOT EXISTS (SELECT 1 FROM history n WHERE n.kind='independent-review-started' "
            "AND n.id>s.id AND n.id<t.id AND json_extract(n.payload,'$.batch')=json_extract(s.payload,'$.batch')))")]
    # One pass groups the history by packet, batch and resource, in id order. Scanning every event once per packet
    # and per batch cost 35 s at 84,641 events and 1,478 packets on 2026-10-24 and timed out the 40 s probe under load.
    by_packet, by_batch, by_resource = defaultdict(list), defaultdict(list), defaultdict(list)
    for e in events:
        by_packet[e['packet']].append(e)
        by_batch[e['batch']].append(e)
        by_resource[e['resource']].append(e)
    progress = {'optimistic:fleet':[]}
    for row in packets:
        progress['optimistic:packet:'+row['id']] = ['staging:'+str(e['id']) for e in by_packet.get(row['id'],())
            if e['kind'] in {'editor-started','candidate-retained',
                'packet-review-started','packet-reviewed','packet-review-failed'}]
    integrated = config.get('integrator', False)
    # Integration rounds are progress too when the staging integrator runs them.
    moves = {'combined-validation-started','combined-validation-passed','independent-review-started',
             'independent-review-passed','publication-completed','batch-settled'}
    if integrated:
        moves |= {'integration-submitted','consolidation-sealed','consolidation-reopened','integration-unblocked'}
    for row in batches:
        progress['optimistic:batch:'+row['id']] = ['staging:'+str(e['id']) for e in by_batch.get(row['id'],())
            if e['kind'] in moves]
        blocks = [e for e in by_batch.get(row['id'],()) if e['kind'] in {'integration-blocked','integration-unblocked'}]
        # A retired batch is never blocked: dissolve-batch, a retarget or a scope successor ends it without an
        # `integration-unblocked`, and its incident could otherwise never resolve (four dissolved batches were
        # re-dispatched to the supervisor on 2026-10-12, one of them dissolved on 10-04).
        row['blocked'] = (bool(blocks) and blocks[-1]['kind'] == 'integration-blocked'
                          and row['status'] not in RETIRED_BATCH_STATUSES)
        if row['blocked']:
            row['blocked_reason'] = blocks[-1]['reason']
    # Supersession itself is not progress. Only later execution/publication in
    # the exact checked successor can resolve its predecessor's incident.
    for link in reversed(successors):
        original,successor='optimistic:batch:'+link['predecessor'],'optimistic:batch:'+link['successor']
        progress[original].extend(value for value in progress[successor] if int(value.split(':')[1])>link['after'])
    for batch, packet in members:
        progress.setdefault('optimistic:packet:'+packet,[]).extend(progress['optimistic:batch:'+batch])
    # Assignment replacement alone is not recovery; successor execution is.
    for event in reversed(events):
        if event['kind']=='packet-superseded':
            original, successor = 'optimistic:packet:'+event['predecessor'], 'optimistic:packet:'+event['successor']
            progress.setdefault(original,[]).extend(progress.get(successor,[]))
    failures = []
    retained = {e['resource'] for e in events if e['kind']=='fleet-resource-retained'} | set(remote_holds)
    for token in retained - {None}:
        scope = 'optimistic:resource:'+token
        releases = [e for e in by_resource.get(token,()) if e['kind'] in
                    {'fleet-resource-released','remote-review-resource-released'}]
        progress[scope] = ['resource-release:'+str(e['id']) for e in releases]
        if not releases:
            failures.append({'scope':scope,'reason':'retained optimistic resource needs owned-process completion proof'})
    manage_ready = config.get('manage_ready',False)
    head = subprocess.run(['git','-C',config['worktree'],'rev-parse','HEAD'],capture_output=True,
                          text=True,timeout=10,check=True).stdout.strip()
    dispatched={(v['job_id'],v.get('role','implement')) for v in dispatch if v['status'] in {'running','starting'}}
    driver_managed=set()
    if driver:
        scope = 'optimistic:driver'
        progress[scope] = []
        if driver['status']=='healthy' and head==config['executor_commit']:
            unknown = {v['job_id'] for v in dispatch if v['status']=='unknown-launch'}
            driver_managed=set(driver['managed'])-unknown
            progress[scope] = ['driver-tick:'+str(driver['completed_at'])]
        elif driver['status']=='starting':
            # One bounded restart window. It expires into the stale read above.
            pass
        elif any(row['status'] in {'queued','running'} for row in packets):
            failures.append({'scope':scope,'reason':'optimistic driver requires repair: '+driver.get('reason','executor pin changed')})
            driver = {**driver,'status':'repair-required','managed':[],
                      'reason':driver.get('reason','executor pin changed')}
        else:
            # A stopped driver with nothing queued or running is not stopping
            # anything. The operator holds this driver at review boundaries --
            # `idle-boundary-watcher` waits for zero editors, stops it, and
            # restarts it if review does not approve -- and an incident there
            # invites a supervisor to restart it and break that boundary.
            # The scope stays observable and reopens the moment a packet is
            # queued or running again, which is when a dead driver stops work.
            driver = {**driver,'status':'idle','managed':[],
                      'reason':driver.get('reason','executor pin changed')}
    for launch in dispatch:
        scope='optimistic:dispatch:'+launch['token']
        # A launch later proven live resolves its unknown-launch incident too.
        progress[scope]=(['dispatch-completion:'+str(launch['completion_event'])]
                         if launch['status']=='complete' else
                         ['dispatch-live:'+launch['token']] if launch['status']=='running' else [])
        if launch['status']=='unknown-launch' and not recovering(launch, driver):
            failures.append({'scope':scope,'reason':'unknown editor dispatch launch; retain ownership and inspect exact artifacts'})
    for row in packets:
        role = 'review' if row['status'] == 'candidate' else 'implement'
        managed = (row['id'],role) in dispatched or row['id'] in driver_managed
        if row['status'] in {'parked','review-failed'} or (
                manage_ready and not cfg['paused'] and row['status'] in {'queued','candidate'}
                and not managed):
            failures.append({'scope':'optimistic:packet:'+row['id'],'reason':'staging packet '+row['status']})
    for row in batches:
        if integrated:
            # The integrator reopens, retries and settles on its own; only a
            # batch it gave up on needs the supervisor.
            if row['blocked']:
                failures.append({'scope':'optimistic:batch:'+row['id'],
                                 'reason':'staging integrator blocked: '+str(row.get('blocked_reason') or '')[:1500]})
            continue
        published = any(e['kind']=='publication-completed' for e in by_batch.get(row['id'],()))
        if published and row['status'] != 'settled':
            if manage_ready and not cfg['paused']:
                failures.append({'scope':'optimistic:batch:'+row['id'],'reason':'staging batch awaiting settlement'})
            continue
        if row['status'] in {'conflict','validation-failed','review-failed','review-rejected'} or (
                manage_ready and not cfg['paused'] and row['status'] in
                {'frozen','merging','review-required','awaiting-review','validated-handoff'}):
            failures.append({'scope':'optimistic:batch:'+row['id'],'reason':'staging batch '+row['status']})
    if head != config['executor_commit']:
        failures.append({'scope':'optimistic:fleet','reason':'staging executor differs from configured pin'})
    else:
        # Unrelated card execution cannot resolve an executor-pin incident.
        progress['optimistic:fleet'] = ['verified-executor:'+head]
    return {'failures':failures,'progress':progress,'config':config,
            'policy':cfg['policy'],'base':cfg['base'],'paused':bool(cfg['paused']),
            'observed_executor':head,'packets':packets,'batches':batches,'batch_successors':successors,
            'editor_dispatch':dispatch,'driver':driver,'integrator':integrated,
            'managed_ready': sorted('optimistic:packet:'+row['id'] for row in packets
                if row['status'] in {'queued','candidate'}
                and ((row['id'],'review' if row['status']=='candidate' else 'implement') in dispatched
                     or row['id'] in driver_managed)
                and head==config['executor_commit'])}


def read(database, service, optimistic=None, fleet_config=None, fleet_intent=None):
    with closing(sqlite3.connect(Path(database).resolve().as_uri() + '?mode=ro', uri=True, timeout=5)) as db:
        db.row_factory = sqlite3.Row
        db.execute('PRAGMA query_only=ON')
        db.execute('BEGIN')
        lanes = [dict(r) for r in db.execute('SELECT * FROM pipeline_lanes')]
        control = dict(db.execute('SELECT * FROM queue_control').fetchone())
        events = recent_events(db)
        # Live edit or validation leases: work is running even if no event moved.
        now = datetime.now(timezone.utc).isoformat()
        leases = db.execute('SELECT count(*) FROM jobs WHERE lease_expires_at>? OR validation_lease_expires_at>?',
                            (now, now)).fetchone()[0]
        progress = {'global': []}
        failures = []
        for lane in lanes:
            scope = 'lane:' + lane['id']
            progress[scope] = [str(r[0]) for r in db.execute("""SELECT e.id FROM events e
                JOIN lane_jobs j ON j.job_id=e.entity_id
                WHERE j.lane_id=? AND j.generation=? AND e.event_type IN
                ('job-leased','job-finished','job-promoted','job-verified') ORDER BY e.id DESC LIMIT 50""",
                (lane['id'], lane['generation']))]
            progress[scope] += ['delivery:'+str(r[0]) for r in db.execute("""SELECT e.delivery_commit FROM epochs e
                JOIN lane_epochs l ON l.epoch_id=e.id WHERE l.lane_id=? AND e.delivery_commit IS NOT NULL""",
                (lane['id'],))]
            progress['global'].extend(progress[scope])
            if lane['pause_reason']:
                failures.append({'scope': scope, 'generation': lane['generation'],
                                 'reason': lane['pause_reason'], 'epoch': lane['active_epoch_id']})
        failures.extend(stale_claim_waits(db, lanes))
        if control['leasing_paused']:
            failures.append({'scope': 'global', 'reason': control['reason']})
    service_result = subprocess.run(['systemctl', '--user', 'show', service, '-p', 'ActiveState', '-p', 'Result'],
                                    capture_output=True, text=True, timeout=10, check=True)
    if 'ActiveState=failed' in service_result.stdout:
        failures.append({'scope': 'global', 'reason': 'coordinator service failed: '+service_result.stdout.strip()})
    result = {'observed_at': time.time(), 'failures': failures, 'progress': progress,
              'lanes': lanes, 'control': control, 'events': events, 'service': service_result.stdout,
              'active_leases': leases}
    if optimistic:
        staged = optimistic_snapshot(json.loads(optimistic) if isinstance(optimistic,str) else optimistic)
        result['optimistic'] = staged
        result['failures'].extend(staged['failures'])
        result['progress'].update(staged['progress'])
        if fleet_config and staged['config'].get('manage_ready', False):
            capacity = fleet_snapshot(database, json.loads(fleet_config) if isinstance(fleet_config,str) else fleet_config,
                                      json.loads(fleet_intent) if isinstance(fleet_intent,str) else fleet_intent)
            with closing(sqlite3.connect(Path(staged['config']['database']).resolve().as_uri()+'?mode=ro', uri=True)) as db:
                profiles = dict(db.execute("SELECT id,coalesce(json_extract(job,'$.execution_profile'),'luna-edit') FROM packets"))
            result['capacity_waits'] = capacity_waits(staged, capacity, profiles)
        waiting = claim_waits(database, staged)
        if waiting:
            result['capacity_waits'] = {**waiting, **result.get('capacity_waits', {})}
        # Staging cannot resolve a legacy-global incident or vice versa.
    return result


if __name__ == '__main__':
    print(json.dumps(read(*sys.argv[1:])))
