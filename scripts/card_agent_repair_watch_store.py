"""Local repair inbox; independent of the coordinator's writable database."""

import hashlib
import json
import sqlite3
import time


def connect(path):
    db = sqlite3.connect(path, timeout=10)
    db.row_factory = sqlite3.Row
    db.execute("PRAGMA journal_mode=WAL")
    db.executescript("""
        CREATE TABLE IF NOT EXISTS settings(key TEXT PRIMARY KEY, value TEXT NOT NULL);
        INSERT OR IGNORE INTO settings VALUES('enabled','true');
        CREATE TABLE IF NOT EXISTS incidents(
            id TEXT PRIMARY KEY, scope TEXT NOT NULL, payload TEXT NOT NULL,
            status TEXT NOT NULL DEFAULT 'pending', tries INTEGER NOT NULL DEFAULT 0,
            first_seen REAL NOT NULL, last_seen REAL NOT NULL, next_try REAL NOT NULL DEFAULT 0,
            present INTEGER NOT NULL DEFAULT 1, baseline TEXT NOT NULL,
            resolution TEXT);
        CREATE TABLE IF NOT EXISTS turns(
            id INTEGER PRIMARY KEY, started REAL NOT NULL, finished REAL,
            status TEXT NOT NULL, thread TEXT, incidents TEXT NOT NULL,
            directory TEXT NOT NULL, usage TEXT, error TEXT);
    """)
    return db


def setting(db, key, default=None):
    row = db.execute("SELECT value FROM settings WHERE key=?", (key,)).fetchone()
    return json.loads(row[0]) if row else default


def set_setting(db, key, value):
    db.execute("INSERT OR REPLACE INTO settings VALUES(?,?)", (key, json.dumps(value)))


def identity(failure):
    return hashlib.sha256(json.dumps(failure, sort_keys=True).encode()).hexdigest()[:24]


def allowance(db, identity, default=3):
    return max(default, setting(db, 'continuation_allowances', {}).get(identity, default))


def grant_turn(db, reason):
    """Record one explicit additional turn, including for an active repair."""
    if not isinstance(reason, str) or not 1 <= len(reason.strip()) <= 2000:
        raise ValueError('repair continuation requires a bounded explicit reason')
    limits = setting(db, 'continuation_allowances', {})
    changes = []
    for row in db.execute("SELECT id,tries,status FROM incidents WHERE status!='resolved'").fetchall():
        # Existing eligible turns already satisfy this request. Active/parked
        # work at its ceiling needs one future turn, not an attempt reset.
        before = allowance(db, row['id'])
        after = max(before, row['tries']+1)
        limits[row['id']] = after
        changes.append({'incident': row['id'], 'tries': row['tries'], 'prior_limit': before, 'limit': after})
    set_setting(db, 'continuation_allowances', limits)
    notices = setting(db, 'continuation_receipts', [])
    notices.append({'at': time.time(), 'reason': reason.strip(), 'changes': changes})
    set_setting(db, 'continuation_receipts', notices)
    db.execute("UPDATE incidents SET status='pending',next_try=0 WHERE status='parked'")


def retired_staging_scope(scope, staged):
    """A staging object missing from the configured database can't make progress.

    That happens when the configuration moves to a fresh staging database."""
    kind, _, identity = scope.removeprefix('optimistic:').partition(':')
    # A snapshot that does not carry a list cannot prove anything absent from it.
    listed = {'batch': ('batches', 'id'), 'packet': ('packets', 'id'),
              'dispatch': ('editor_dispatch', 'token')}.get(kind)
    if not scope.startswith('optimistic:') or listed is None or listed[0] not in staged or not identity:
        return False
    return identity not in {row.get(listed[1]) for row in staged[listed[0]]}


def observe(db, snapshot, now=None):
    now = time.time() if now is None else now
    absent = {r[0] for r in db.execute("SELECT id FROM incidents WHERE present=0 AND status='resolved'")}
    db.execute("UPDATE incidents SET present=0")
    for failure in snapshot['failures']:
        key = identity(failure)
        baseline = snapshot['progress'].get(failure['scope'], [])
        db.execute("""INSERT INTO incidents(id,scope,payload,first_seen,last_seen,baseline)
            VALUES(?,?,?,?,?,?) ON CONFLICT(id) DO UPDATE SET last_seen=excluded.last_seen,present=1""",
            (key, failure['scope'], json.dumps(failure), now, now, json.dumps(baseline)))
        if key in absent:
            # Recurrence keeps lifetime attempt counts; flapping cannot reset spend.
            db.execute("""UPDATE incidents SET status=CASE WHEN tries>=? THEN 'parked' ELSE 'pending' END,
                       baseline=?,resolution=NULL WHERE id=?""", (allowance(db,key), json.dumps(baseline), key))
    # A removed pause is insufficient: require new execution or publication on
    # that lane (global incidents may use any lane), recorded after detection.
    staged = snapshot.get('optimistic')
    for row in db.execute("SELECT * FROM incidents WHERE present=0 AND status!='resolved'").fetchall():
        before = set(json.loads(row['baseline']))
        after = set(snapshot['progress'].get(row['scope'], []))
        if after - before:
            db.execute("UPDATE incidents SET status='resolved',resolution=? WHERE id=?",
                       (json.dumps({'at': now, 'new_progress': sorted(after - before)}), row['id']))
        elif staged and retired_staging_scope(row['scope'], staged):
            db.execute("UPDATE incidents SET status='resolved',resolution=? WHERE id=?",
                       (json.dumps({'at': now, 'retired': 'not in the configured staging database'}), row['id']))
    set_setting(db, 'last_snapshot', snapshot)
    set_setting(db, 'last_poll', now)


def pending(db, now=None):
    now = time.time() if now is None else now
    waits = setting(db, 'last_snapshot', {}).get('capacity_waits', {})
    managed = setting(db, 'last_snapshot', {}).get('optimistic', {}).get('managed_ready', [])
    # A failure the last snapshot no longer shows cannot be repaired. It stays
    # open until progress closes it and is dispatched again if it comes back; a
    # model turn spent on it meanwhile only rediscovers that nothing is wrong.
    return [dict(r) for r in db.execute("""SELECT * FROM incidents
        WHERE status IN ('pending','verifying') AND present=1 AND next_try<=? ORDER BY first_seen""", (now,))
        if r['scope'] not in waits and r['scope'] not in managed][:8]


def begin(db, rows, directory):
    ids = [r['id'] for r in rows]
    cursor = db.execute("INSERT INTO turns(started,status,thread,incidents,directory) VALUES(?,'running',?,?,?)",
                        (time.time(), setting(db, 'thread'), json.dumps(ids), str(directory)))
    for key in ids:
        db.execute("UPDATE incidents SET status='running',tries=tries+1 WHERE id=?", (key,))
    return cursor.lastrowid


def finish(db, turn, error=None, usage=None, cooldown=300, max_tries=3):
    row = db.execute("SELECT * FROM turns WHERE id=?", (turn,)).fetchone()
    usage = usage or json.loads(row['usage'] or 'null')
    db.execute("UPDATE turns SET status=?,finished=?,usage=?,error=? WHERE id=?",
               ('failed' if error else 'finished', time.time(), json.dumps(usage), error, turn))
    for key in json.loads(row['incidents']):
        db.execute("""UPDATE incidents SET status=CASE WHEN tries>=? THEN 'parked' ELSE 'verifying' END,
            next_try=? WHERE id=? AND status!='resolved'""", (allowance(db,key,max_tries), time.time()+cooldown, key))


def capacity_retry(db, turn, error, usage, until):
    """A provider usage limit returns the attempt and delays retry to the reset."""
    row = db.execute("SELECT * FROM turns WHERE id=?", (turn,)).fetchone()
    usage = usage or json.loads(row['usage'] or 'null')
    db.execute("UPDATE turns SET status='failed',finished=?,usage=?,error=? WHERE id=?",
               (time.time(), json.dumps(usage), error, turn))
    for key in json.loads(row['incidents']):
        db.execute("""UPDATE incidents SET status='pending',tries=MAX(0,tries-1),next_try=?
            WHERE id=? AND status!='resolved'""", (until, key))


def status(db):
    execution = setting(db, 'execution') or {'model': 'gpt-6-astra', 'reasoning_effort': 'low'}
    return {'model': execution.get('model'), 'reasoning_effort': execution.get('reasoning_effort'),
            'backend': execution.get('backend', 'codex'),
            'enabled': setting(db, 'enabled'), 'thread': setting(db, 'thread'),
            'last_poll': setting(db, 'last_poll'), 'poll_error': setting(db, 'poll_error'),
            'fleet_wait': setting(db, 'fleet_wait'),
            'rate_wait': setting(db, 'rate_wait'),
            'capacity_hold': setting(db, 'capacity_hold'),
            'capacity_waits': setting(db, 'last_snapshot', {}).get('capacity_waits', {}),
            'driver': setting(db, 'last_snapshot', {}).get('optimistic', {}).get('driver'),
            'continuation_receipts': setting(db, 'continuation_receipts', [])[-20:],
            'fleet_pending_reservation': setting(db, 'fleet_pending_reservation'),
            'fleet_pending_release': setting(db, 'fleet_pending_release'),
            'operator_notices': setting(db, 'operator_notices', [])[-20:],
            'incidents': [dict(r) for r in db.execute("SELECT * FROM incidents ORDER BY first_seen DESC")],
            'turns': [dict(r) for r in db.execute("SELECT * FROM turns ORDER BY id DESC LIMIT 20")]}
