"""Small public projection of the private repair supervisor state."""

from contextlib import closing
import json
from pathlib import Path
import sqlite3
import time


# Keep in step with MODEL_NAMES in card-dashboard/status.mjs. The generation is part of the name: the
# supervisor ran GPT-5.6 Sol before it ran GPT-6 Sol.
MODEL_NAMES = {'gpt-6-sol': 'GPT-6 Sol', 'gpt-6.1-sol': 'GPT-6.1 Sol', 'gpt-6-luna': 'GPT-6 Luna', 'gpt-6-astra': 'GPT-6 Astra',
               'gpt-5.6-sol': 'GPT-5.6 Sol', 'gpt-5.6-terra': 'GPT-5.6 Terra', 'gpt-5.6-luna': 'GPT-5.6 Luna',
               'claude-opus-5-5': 'Claude Opus 5.5', 'claude-opus-5': 'Claude Opus 5',
               'claude-fable-5-1': 'Claude Fable 5.1', 'claude-sonnet-5': 'Claude Sonnet 5',
               'claude-haiku-4-5': 'Claude Haiku 4.5'}


def model_label(execution):
    """The dispatcher's configured binding; old state without one ran Astra/low."""
    if not isinstance(execution, dict):
        execution = {'model': 'gpt-6-astra', 'reasoning_effort': 'low'}
    model = execution.get('model')
    return f"{MODEL_NAMES.get(model, model)} / {execution.get('reasoning_effort')}"


def read(state):
    if state is None:
        return {'status': 'not configured'}
    try:
        with closing(sqlite3.connect((state/'repair.sqlite').as_uri()+'?mode=ro', uri=True, timeout=2)) as db:
            db.row_factory = sqlite3.Row
            db.execute('BEGIN')
            settings = {r[0]: json.loads(r[1]) for r in db.execute('SELECT * FROM settings')}
            # An incident whose failure is no longer observed is history the supervisor keeps for its own
            # bookkeeping. Listing seventeen of them from an outage two days gone read as seventeen live failures.
            rows = db.execute("SELECT id,scope,status,tries,next_try,payload FROM incidents WHERE status!='resolved' AND present=1 ORDER BY first_seen LIMIT 20").fetchall()
            cleared = db.execute("SELECT COUNT(*) FROM incidents WHERE status!='resolved' AND present=0").fetchone()[0]
            turn = db.execute('SELECT * FROM turns ORDER BY id DESC LIMIT 1').fetchone()
        now = time.time()
        waits = settings.get('last_snapshot', {}).get('capacity_waits', {})
        driver = settings.get('last_snapshot', {}).get('optimistic', {}).get('driver')
        stale = now-settings.get('last_poll', 0)>90
        status = 'status stale' if stale else 'working' if turn and turn['status']=='running' else 'idle'
        if not stale and status == 'idle' and rows:
            status = 'parked' if all(r['status']=='parked' for r in rows) else 'waiting to retry / verify'
        if not stale and status != 'working' and settings.get('fleet_wait'):
            status = 'waiting for shared capacity / cleanup'
        if not stale and status != 'working' and waits:
            status = 'waiting for shared stage capacity'
        if not stale and status != 'working' and settings.get('rate_wait'):
            status = 'waiting for hourly turn limit'
        hold = settings.get('capacity_hold')
        if not stale and status != 'working' and isinstance(hold, dict) and hold.get('until', 0) > now:
            status = 'waiting for Claude usage reset'
        if not settings.get('enabled', True):
            status = 'dispatch paused'
        output = {'status': status, 'last_poll': settings.get('last_poll'),
                  'model': model_label(settings.get('execution')),
                  'poll_error': bool(settings.get('poll_error')),
                  'rate_wait': settings.get('rate_wait'),
                  'driver': ({'status':driver['status'], 'completed_at':driver.get('completed_at'),
                              'managed_packets':len(driver.get('managed',[])),
                              'reason':driver.get('reason','')[:500]} if driver else None),
                  'capacity_waits': {scope: {'stage': value['stage'], 'reason': value['reason']}
                                     for scope, value in waits.items()},
                  'incidents': [{k:r[k] for k in ('id','scope','status','tries','next_try')} |
                                {'reason': json.loads(r['payload']).get('reason','')[:500],
                                 'limit': max(3, settings.get('continuation_allowances', {}).get(r['id'], 3))} for r in rows],
                  'cleared_incidents': cleared, 'turn': None}
        if turn:
            directory = Path(turn['directory']).resolve()
            result, activity = '', None
            # Only read dispatcher-owned files; never publish paths or raw commands.
            if directory.is_relative_to((state/'turns').resolve()):
                transcript = directory/'events.jsonl'
                if transcript.exists():
                    activity = transcript.stat().st_mtime
                response = directory/'result.txt'
                if response.exists():
                    result = response.read_text()[:1000].split('\n\n')[0]
            output['turn'] = {k:turn[k] for k in ('id','status','started','finished')}
            output['turn'].update(activity_at=activity, summary=result,
                                  elapsed_seconds=max(0,(turn['finished'] or now)-turn['started']))
        return output
    except (OSError, ValueError, sqlite3.Error):
        return {'status': 'unavailable'}
