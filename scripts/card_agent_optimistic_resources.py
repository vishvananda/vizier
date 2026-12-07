"""Meter live optimistic stages against their exact legacy ownership fence.

Offline staging with no live fence stays unmetered. Lock order is legacy then
staging. No capacity wait starts a stage, consumes a retry, or creates artifacts; a coordinator another writer
keeps locked is such a wait.
Unknown process cleanup retains its token for trusted operational recovery.
"""

from contextlib import closing
from contextvars import ContextVar
from functools import wraps
import json
from pathlib import Path
import platform
import sqlite3
import uuid

import card_agent_fleet_resources as fleet
import card_agent_optimistic as staging
import card_agent_optimistic_cutover as cutover
import card_agent_profiles as profiles
import card_agent_store as store
from card_agent_process import OperationalFailure, observe_groups
from card_agent_paths import ROOT


def review_is_native(job):
    import card_agent_foundation_review as foundation_review
    return foundation_review.native(job)


def editor_is_native(job):
    """Whether no model edits this packet: a class packet, whose editor generates its cards' cases.

    The job says so itself (card_agent_class_assignment.native reads its template assignment), not its id, so
    dispatch, this fleet reservation and the runner agree on the same packets.
    """
    import card_agent_class_assignment as assignment
    return assignment.native(job)


_CURRENT = ContextVar('optimistic_resource_binding', default=None)
STAGES = {'editor': ('packets', 'queued'), 'packet-review': ('packets', 'candidate'),
          'validation': ('batches', 'review-required'),
          'review': ('batches', 'awaiting-review'),
          'integrator': ('batches', ('merging', 'conflict')),
          'preflight': ('batches', ('merging', 'conflict')),
          'diagnostic': ('batches', ('review-required', 'validation-failed'))}


def resource_binding():
    value = _CURRENT.get()
    return {'fleet_resource': value} if value else {}


def model_repair(db, identity):
    """A checked retry may promote a failed native foundation check to metered review."""
    row = db.execute("SELECT payload FROM history WHERE kind='stage-retry' "
                     "AND json_extract(payload,'$.stage')='packet-review' "
                     "AND json_extract(payload,'$.identity')=? ORDER BY id DESC LIMIT 1",
                     (identity,)).fetchone()
    return bool(row and json.loads(row[0]).get('repair_with_model') is True)


def scope(db, stage, identity):
    fences = [json.loads(row[0]) for row in db.execute(
        "SELECT payload FROM history WHERE kind='legacy-canary-fence' ORDER BY id DESC")]
    if not fences:
        return [], []
    table, expected = STAGES[stage]
    row = db.execute(f'SELECT * FROM {table} WHERE id=?', (identity,)).fetchone()
    if not row or row['status'] not in (expected if isinstance(expected, tuple) else (expected,)):
        raise ValueError('optimistic stage is already started or unavailable')
    jobs = [json.loads(row['job'])] if stage in {'editor', 'packet-review'} else [
        item['job'] for item in json.loads(row['manifest'])['packets']]
    selected = []
    for job in jobs:
        fence = next((f for f in fences if job['job_id'] in f['jobs']), None)
        packet = db.execute('SELECT digest FROM packets WHERE id=?', (job['job_id'],)).fetchone()
        if not fence or not packet or packet[0] != staging.digest(job) or fence['jobs'][job['job_id']] != packet[0]:
            raise ValueError('live optimistic stage lacks its exact assignment fence')
        selected.append(fence)
    if len({str(Path(f['database']).resolve()) for f in selected}) != 1:
        raise ValueError('optimistic stage spans different resource coordinators')
    return jobs, selected


def begin(db):
    """Open the acquisition's write transaction, or report that another writer kept the file past its busy timeout.

    Nothing is written before this statement, so a busy coordinator is a capacity wait like a full pool. Editor
    dispatch 57a488ca (corpus-ev-22adc9f9, 2026-10-22) died here on the legacy coordinator after its 30 s timeout,
    the eighth such launch that day; each recorded repair-required and needed checked recovery for a launch that
    had reserved nothing.
    """
    try:
        db.execute('BEGIN IMMEDIATE')
    except sqlite3.OperationalError as error:
        if 'database is locked' not in str(error):
            raise
        return False
    return True


def busy(stage, identity, path):
    return {'status': 'held', 'stage': stage, 'identity': identity,
            'reason': f'resource coordinator is busy: {path} stayed locked past its busy timeout'}


def acquire(database, stage, identity):
    database = Path(database).resolve()
    with closing(staging.connect(database)) as db:
        _, initial = scope(db, stage, identity)
    if not initial:
        return None
    legacy = Path(initial[0]['database']).resolve()
    if not legacy.is_file():
        raise ValueError('live resource coordinator unavailable')
    with closing(store.connect(legacy)) as owner_db, owner_db:
        if not begin(owner_db):
            return busy(stage, identity, legacy)
        with closing(staging.connect(database)) as db, db:
            if not begin(db):
                return busy(stage, identity, database)
            jobs, fences = scope(db, stage, identity)
            if fences != initial:
                raise ValueError('optimistic fence changed before resource acquisition')
            if staging.config(db)['paused'] or store.leasing_paused(owner_db):
                return {'status': 'held', 'stage': stage, 'identity': identity, 'reason': 'global or optimistic starts paused'}
            for fence in fences:
                cutover.require(owner_db, fence)
            authority = owner_db.execute('SELECT lease_authority FROM queue_control WHERE singleton=1').fetchone()[0]
            # A class packet's editor runs no model (editor_is_native): it holds a `class` build slot, bounded
            # by fleet.CLASS_EDITORS like the dispatcher's class bound, and leaves every model slot alone.
            native_editor = stage == 'editor' and editor_is_native(jobs[0])
            # A template or foundation packet's review is native (card_agent_foundation_review.native): it runs no
            # model, so like a class editor it holds a `class` build slot and no model slot. Until 2026-10-25 it
            # reserved `model`, and migration template reviews that take seconds waited three hours behind five
            # editors holding every model slot (294 holds, six reviews in three hours).
            native_review = (stage == 'packet-review' and review_is_native(jobs[0])
                             and not model_repair(db, identity))
            resources = ({'validator': 1, 'integration': 1} if stage in {'validation', 'diagnostic'} else
                         {'class': 1} if native_editor or native_review else {'model': 1})
            large_editor = (stage == 'editor' and not native_editor
                            and profiles.large_model_editor(jobs[0].get('execution_profile', '')))
            if stage == 'review' or stage == 'packet-review' and not native_review or large_editor:
                resources['astra'] = 1
            stage_owner = f'optimistic-{stage}:{database}:{identity}'
            # Packet reviews run for hours, three at a time. As background work they leave the fleet's last
            # large-model slot to what cannot wait: a batch's own review and the repair supervisor's turn.
            # The foundation editor takes the place of the review its packets skip, so it is background too.
            background = (stage == 'packet-review'
                          or large_editor and jobs[0].get('execution_profile') == profiles.FOUNDATION_EDIT)
            if any(item['owner']['stage'] == stage_owner for item in fleet.active(owner_db)):
                return {'status': 'held', 'stage': stage, 'identity': identity,
                        'reason': 'prior stage ownership is retained'}
            # Name the short resource: a full pool and a stale lease need different operators.
            if short := fleet.shortages(owner_db, resources, authority=authority, background=background):
                return {'status': 'held', 'stage': stage, 'identity': identity,
                        'reason': 'shared fleet capacity is occupied: ' + fleet.describe(short)}
            token = 'optimistic-' + uuid.uuid4().hex
            owner = {'stage': stage_owner, 'attempt': token, 'host': platform.node(),
                     'executor': staging.git(ROOT, 'rev-parse', 'HEAD')}
            receipt = fleet.reserve(owner_db, token, owner, resources, authority=authority, background=background)
            value = {'legacy_database': str(legacy), 'database': str(database),
                     'stage': stage, 'identity': identity, 'reservation': receipt}
            staging.record(db, 'fleet-resource-reserved', value)
            return value


def finish(value, observations, error=None):
    if value is None:
        return
    uncertain = (isinstance(error, (OperationalFailure, KeyboardInterrupt, SystemExit, OSError)) or
                 any(not item['stopped'] for item in observations))
    proof = {'stopped': not uncertain, 'evidence': json.dumps({
        'groups': observations, 'no_bounded_child_started': not observations,
        'error': str(error)[:1500] if error else None,
        'scope': 'bounded owned groups; runner/reviewer owns separately detached child cleanup'}, sort_keys=True)}
    with closing(store.connect(Path(value['legacy_database']))) as owner_db, owner_db:
        owner_db.execute('BEGIN IMMEDIATE')
        with closing(staging.connect(Path(value['database']))) as db, db:
            db.execute('BEGIN IMMEDIATE')
            if not uncertain:
                receipt = value['reservation']
                fleet.release(owner_db, receipt['token'], receipt['owner'], proof)
            staging.record(db, 'fleet-resource-retained' if uncertain else 'fleet-resource-released',
                           {**value, 'quiescence': proof})


def metered(stage):
    def decorate(function):
        @wraps(function)
        def run(database, identity, *args, **kwargs):
            value = acquire(database, stage, identity)
            if value and value.get('status') == 'held':
                return value
            current = _CURRENT.set(value)
            error = None
            try:
                with observe_groups() as observations:
                    try:
                        return function(database, identity, *args, **kwargs)
                    except BaseException as caught:
                        error = caught
                        raise
                    finally:
                        finish(value, observations, error)
            finally:
                _CURRENT.reset(current)
        return run
    return decorate
