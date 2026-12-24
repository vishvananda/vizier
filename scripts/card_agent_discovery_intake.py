"""Separate, source-bound discovery intake; no writes to the card staging DB."""
from __future__ import annotations

from contextlib import closing
import hashlib
import json
from pathlib import Path
import re
import shutil
import time
import sqlite3
import tempfile

import supported_pack

CONTRACT = 'player-view-discovery-v1'
SHA = re.compile(r'[0-9a-f]{40}')
NAME = re.compile(r'[A-Za-z0-9][A-Za-z0-9_.-]{0,160}')
BUDGET_STAGES = {'work_limit', 'root_work_limit', 'payment_work_limit'}
REPLAY_STAGES = {'cursor', 'deck_context', 'export', 'encode', 'decode', 'round_trip',
                 'hypothesis', 'root', 'sampled_root', 'root_export', 'root_round_trip',
                 'action_binding', 'action_decode', 'dispatch', 'engine', 'root_transition', 'payment'}
ROOT_STAGES = {'hypothesis', 'root', 'sampled_root', 'root_export', 'root_round_trip', 'root_transition'}
COMMAND_STAGES = {'action_binding', 'action_decode', 'dispatch', 'engine'}
# A retained release directory; a pack in one artifact keeps the suffix `.vzc`.
RELEASE_SUFFIX = '.release'


def digest(value):
    return hashlib.sha256(json.dumps(value, sort_keys=True, separators=(',', ':')).encode()).hexdigest()


def file_hash(path):
    with Path(path).open('rb') as stream:
        return hashlib.file_digest(stream, 'sha256').hexdigest()


def regular(path, limit=32 * 1024 * 1024):
    path = Path(path)
    if path.is_symlink() or not path.is_file() or path.stat().st_size > limit:
        raise ValueError(f'not a bounded regular artifact: {path}')
    return path


def artifact(directory, name):
    if not isinstance(name, str) or not NAME.fullmatch(name):
        raise ValueError('artifact must be a local filename')
    return regular(Path(directory) / name)


def database(root):
    root = Path(root)
    root.mkdir(parents=True, exist_ok=True)
    db = sqlite3.connect(root / 'intake.sqlite3', timeout=30)
    db.row_factory = sqlite3.Row
    db.executescript('''
        PRAGMA journal_mode=WAL;
        CREATE TABLE IF NOT EXISTS issues (
            id TEXT PRIMARY KEY, family TEXT NOT NULL, status TEXT NOT NULL, owner TEXT);
        CREATE TABLE IF NOT EXISTS occurrences (
            id TEXT PRIMARY KEY, issue TEXT NOT NULL, descriptor TEXT NOT NULL,
            resolved_by TEXT);
        CREATE TABLE IF NOT EXISTS batches (
            id TEXT PRIMARY KEY, base TEXT NOT NULL, manifest TEXT NOT NULL, status TEXT NOT NULL);
        CREATE TABLE IF NOT EXISTS replays (
            id INTEGER PRIMARY KEY, batch_id TEXT, at REAL NOT NULL, source_commit TEXT NOT NULL,
            status TEXT NOT NULL, result TEXT NOT NULL);
    ''')
    return db


def readonly(root):
    """A read-only connection to an existing intake: approval checks must not create or migrate it."""
    path = Path(root) / 'intake.sqlite3'
    if not path.is_file():
        raise ValueError(f'no discovery intake at {root}')
    db = sqlite3.connect(f'file:{path}?mode=ro', uri=True, timeout=30)
    db.row_factory = sqlite3.Row
    return db


def store_release(root, source):
    """A release is pinned by its descriptor, which commits to every part; the loader checks each part."""
    sha = supported_pack.digest(source)
    target = Path(root) / 'objects' / (sha + RELEASE_SUFFIX)
    target.parent.mkdir(parents=True, exist_ok=True)
    if not target.exists():
        with tempfile.TemporaryDirectory(dir=target.parent) as temporary:
            staged = Path(temporary) / 'release'
            shutil.copytree(source, staged)
            if supported_pack.digest(staged) != sha:
                raise ValueError('artifact changed while copying')
            staged.replace(target)
    if supported_pack.digest(target) != sha:
        raise ValueError('retained artifact hash changed')
    return str(target.resolve()), sha


def store(root, source, suffix):
    """Content addressing preserves older runner and pack pins."""
    if Path(source).is_dir():
        return store_release(root, source)
    source = regular(source, 512 * 1024 * 1024)
    sha = file_hash(source)
    target = Path(root) / 'objects' / (sha + suffix)
    target.parent.mkdir(parents=True, exist_ok=True)
    if not target.exists():
        with tempfile.NamedTemporaryFile(dir=target.parent, delete=False) as stream:
            temporary = Path(stream.name)
        shutil.copyfile(source, temporary)
        if file_hash(temporary) != sha:
            temporary.unlink()
            raise ValueError('artifact changed while copying')
        temporary.replace(target)
    if file_hash(regular(target, 512 * 1024 * 1024)) != sha:
        raise ValueError('retained artifact hash changed')
    if suffix == '.runner':
        target.chmod(0o755)
    return str(target.resolve()), sha


def pinned(root, run, key, suffix):
    sha = run[key + '_sha256']
    if not isinstance(sha, str) or not re.fullmatch(r'[0-9a-f]{64}', sha):
        raise ValueError('invalid retained artifact hash')
    release = Path(root) / 'objects' / (sha + RELEASE_SUFFIX)
    if suffix == '.vzc' and release.is_dir():
        if supported_pack.digest(release) != sha:
            raise ValueError('retained artifact changed')
        return str(release.resolve()), sha
    retained = Path(root) / 'objects' / (sha + suffix)
    if retained.exists():
        if file_hash(regular(retained, 512 * 1024 * 1024)) != sha:
            raise ValueError('retained artifact changed')
        return str(retained.resolve()), sha
    return store(root, run[key], suffix)


def ingest(root, directory):
    directory = Path(directory)
    run = json.loads(regular(directory / 'run.json').read_text())
    pin = run.get('source_commit')
    if run.get('contract') != CONTRACT or not isinstance(pin, str) or not SHA.fullmatch(pin):
        raise ValueError('intake requires a source-bound discovery run')
    cases = sorted(directory.glob('*.case.json'))
    if len(cases) > 10_000:
        raise ValueError('too many cases in one run')
    runner, runner_hash = pinned(root, run, 'runner', '.runner')
    pack, pack_hash = pinned(root, run, 'pack', '.vzc')
    if runner_hash != run['runner_sha256'] or pack_hash != run['pack_sha256']:
        raise ValueError('run artifacts differ from their recorded pins')
    prepared, rejected = [], []
    for path in cases:
        try:
            prepared.append(prepare(root, path, run, runner, pack))
        except (ValueError, KeyError, OSError) as error:
            rejected.append({'case': str(path), 'error': str(error)})
    with closing(database(root)) as db, db:
        for issue, family, case_id, descriptor in prepared:
            db.execute('INSERT OR IGNORE INTO issues VALUES (?, ?, ?, NULL)',
                       (issue, json.dumps(family, sort_keys=True), 'pending'))
            inserted = db.execute('INSERT OR IGNORE INTO occurrences VALUES (?, ?, ?, NULL)',
                                  (case_id, issue, json.dumps(descriptor, sort_keys=True))).rowcount
            if inserted:
                db.execute("UPDATE issues SET status='pending' WHERE id=? AND status='resolved'", (issue,))
    return {'contract': CONTRACT, 'cases': len(prepared), 'issues': sorted({item[0] for item in prepared}),
            'status': 'failure' if rejected else 'ingested', 'rejected': rejected}


def prepare(root, path, run, runner, pack):
    case = json.loads(regular(path).read_text())
    if (case.get('contract') != CONTRACT or case.get('kind') != 'failure'
            or case.get('source_commit') != run['source_commit']
            or case.get('cardpack_hash') != run['cardpack_hash']):
        raise ValueError('case differs from the pinned run')
    stage = case.get('stage')
    if stage not in REPLAY_STAGES | BUDGET_STAGES | {'enumeration', 'native_binding'}:
        raise ValueError(f'unknown discovery stage: {stage}')
    files = {key: artifact(path.parent, case[key]) for key in ('checkpoint', 'action', 'view', 'command')
             if case.get(key) is not None}
    if 'checkpoint' not in files:
        raise ValueError('case has no checkpoint')
    hashes = {key: file_hash(value) for key, value in files.items()}
    identity = {key: case.get(key) for key in ('source_commit', 'cardpack_hash', 'stage', 'error',
                                             'subject', 'source_card', 'player', 'seed', 'step',
                                             'command_meta', 'command_codec', 'native_stage')}
    case_id = digest({'facts': identity, 'artifacts': hashes})
    destination = Path(root) / 'cases' / case_id
    destination.mkdir(parents=True, exist_ok=True)
    for key, source in files.items():
        case[key] = key + '.pb'
        target = destination / case[key]
        if not target.exists():
            shutil.copyfile(source, target)
        if file_hash(regular(target)) != hashes[key]:
            raise ValueError('retained case hash changed')
    target = destination / 'case.json'
    encoded = json.dumps(case, sort_keys=True, indent=2) + '\n'
    if target.exists() and target.read_text() != encoded:
        raise ValueError('retained case metadata changed')
    target.write_text(encoded)
    # A family is a routing hint, never a claim that every occurrence has one cause.
    family = {'stage': stage, 'error_kind': str(case.get('error', '')).split('(', 1)[0].split('{', 1)[0],
              'subject': case.get('subject'), 'source_card': case.get('source_card')}
    issue = digest(family)
    descriptor = {'case_id': case_id, 'case': str(target.resolve()), 'case_sha256': file_hash(target),
                  'source_commit': run['source_commit'], 'runner': runner, 'pack': pack,
                  'runner_sha256': run['runner_sha256'], 'pack_sha256': run['pack_sha256'],
                  'artifacts': hashes, 'stage': stage, 'budget': stage in BUDGET_STAGES,
                  'replayable': (stage in REPLAY_STAGES
                                 and (stage not in ROOT_STAGES | {'payment'} or 'view' in files)
                                 and (stage != 'root_transition' or 'action' in files)
                                 and (stage not in COMMAND_STAGES or 'command' in files))}
    return issue, family, case_id, descriptor


def reserve(root, base, batch_id, maximum=4):
    if not isinstance(base, str) or not SHA.fullmatch(base) or not NAME.fullmatch(batch_id):
        raise ValueError('batch needs an exact base SHA and a safe batch ID')
    if type(maximum) is not int or not 1 <= maximum <= 16:
        raise ValueError('batch maximum must be in [1,16]')
    with closing(database(root)) as db, db:
        db.execute('BEGIN IMMEDIATE')
        previous = db.execute('SELECT * FROM batches WHERE id=?', (batch_id,)).fetchone()
        if previous:
            if previous['base'] != base or previous['status'] != 'reserved':
                raise ValueError('batch pin changed or batch closed; use a new batch ID')
            return json.loads(previous['manifest'])
        issues = db.execute("SELECT * FROM issues WHERE status='pending' ORDER BY rowid").fetchall()
        selected = []
        for issue in issues:
            cases = [json.loads(row['descriptor']) for row in db.execute(
                'SELECT descriptor FROM occurrences WHERE issue=? AND resolved_by IS NULL ORDER BY id',
                (issue['id'],))]
            if not cases or all(case['budget'] for case in cases):
                continue
            selected.append({'issue_id': issue['id'], 'family': json.loads(issue['family']), 'cases': cases})
            if len(selected) == maximum:
                break
        manifest = {'contract': CONTRACT, 'batch_id': batch_id, 'base': base, 'issues': selected,
                    'validated': False, 'authority': 'discovery-evidence-only'}
        manifest['digest'] = digest(manifest)
        db.execute('INSERT INTO batches VALUES (?, ?, ?, ?)',
                   (batch_id, base, json.dumps(manifest, sort_keys=True), 'reserved'))
        for issue in selected:
            db.execute("UPDATE issues SET status='reserved', owner=? WHERE id=?", (batch_id, issue['issue_id']))
        return manifest


def reserve_issues(root, base, batch_id, issue_ids, max_cases=8):
    """Freeze `issue_ids` for one fix packet: their unresolved, replayable occurrences, at most `max_cases`.

    The fix lane's planner calls it with one cause class's families (design/discovery-fix-lane.md). Cases seen
    at `base` come first, then distinct source cards, so the editor reproduces the failure on its own base and
    sees the defect from as many cards as the bound allows. Calling again with the same ID and base returns
    the same manifest; a changed base or a closed batch is refused, as `reserve` refuses it.
    """
    if not isinstance(base, str) or not SHA.fullmatch(base) or not NAME.fullmatch(batch_id):
        raise ValueError('batch needs an exact base SHA and a safe batch ID')
    if (not isinstance(issue_ids, list) or not 1 <= len(issue_ids) <= 8 or len(set(issue_ids)) != len(issue_ids)
            or type(max_cases) is not int or not 1 <= max_cases <= 16):
        raise ValueError('a fix batch freezes one to eight issues and one to sixteen cases')
    with closing(database(root)) as db, db:
        db.execute('BEGIN IMMEDIATE')
        previous = db.execute('SELECT * FROM batches WHERE id=?', (batch_id,)).fetchone()
        if previous:
            if previous['base'] != base or previous['status'] != 'reserved':
                raise ValueError('batch pin changed or batch closed; use a new batch ID')
            return json.loads(previous['manifest'])
        candidates = []
        for order, issue_id in enumerate(issue_ids):
            row = db.execute('SELECT * FROM issues WHERE id=?', (issue_id,)).fetchone()
            if row is None or row['status'] != 'pending':
                raise ValueError(f'issue {issue_id[:12]} is not pending')
            for occurrence in db.execute('SELECT descriptor FROM occurrences WHERE issue=? AND resolved_by IS NULL '
                                         'ORDER BY id', (issue_id,)):
                case = json.loads(occurrence['descriptor'])
                if case['replayable'] and not case['budget']:
                    candidates.append((case['source_commit'] != base, order, issue_id, case))
        chosen, cards = [], set()
        for current, order, issue_id, case in sorted(candidates, key=lambda item: item[:2]):
            card = json.loads(db.execute('SELECT family FROM issues WHERE id=?', (issue_id,)).fetchone()[0]).get('source_card')
            if len(chosen) < max_cases and (card not in cards or len(chosen) < max_cases // 2):
                chosen.append((issue_id, case))
                cards.add(card)
        if not chosen:
            raise ValueError('no replayable unresolved occurrence to freeze')
        selected = []
        for issue_id in issue_ids:
            cases = [case for owner, case in chosen if owner == issue_id]
            if cases:
                family = json.loads(db.execute('SELECT family FROM issues WHERE id=?', (issue_id,)).fetchone()[0])
                selected.append({'issue_id': issue_id, 'family': family, 'cases': cases})
        manifest = {'contract': CONTRACT, 'batch_id': batch_id, 'base': base, 'issues': selected,
                    'validated': False, 'authority': 'discovery-evidence-only'}
        manifest['digest'] = digest(manifest)
        db.execute('INSERT INTO batches VALUES (?, ?, ?, ?)',
                   (batch_id, base, json.dumps(manifest, sort_keys=True), 'reserved'))
        for issue in selected:
            db.execute("UPDATE issues SET status='reserved', owner=? WHERE id=?", (batch_id, issue['issue_id']))
        return manifest


def release(root, batch_id):
    with closing(database(root)) as db, db:
        if not db.execute("UPDATE batches SET status='released' WHERE id=? AND status='reserved'", (batch_id,)).rowcount:
            raise ValueError('no reserved batch with that ID')
        db.execute("UPDATE issues SET status='pending', owner=NULL WHERE owner=?", (batch_id,))
    return {'status': 'released', 'batch_id': batch_id}


def finish(root, manifest, source_commit, passed):
    """Only the replay executor calls this, with every exact captured case passed."""
    if not SHA.fullmatch(source_commit):
        raise ValueError('resolution needs an exact repaired source')
    expected = {case['case_id'] for issue in manifest['issues'] for case in issue['cases']}
    if passed != expected or not expected:
        raise ValueError('every frozen occurrence must pass; budget/stale is not success')
    with closing(database(root)) as db, db:
        db.execute('BEGIN IMMEDIATE')
        row = db.execute('SELECT * FROM batches WHERE id=?', (manifest['batch_id'],)).fetchone()
        if not row or row['status'] != 'reserved' or json.loads(row['manifest']) != manifest:
            raise ValueError('batch changed or no longer owns these issues')
        for case_id in expected:
            db.execute('UPDATE occurrences SET resolved_by=? WHERE id=?', (source_commit, case_id))
        for issue in manifest['issues']:
            remaining = db.execute('SELECT 1 FROM occurrences WHERE issue=? AND resolved_by IS NULL',
                                   (issue['issue_id'],)).fetchone()
            db.execute('UPDATE issues SET status=?, owner=NULL WHERE id=?',
                       ('pending' if remaining else 'resolved', issue['issue_id']))
        db.execute("UPDATE batches SET status='resolved' WHERE id=?", (manifest['batch_id'],))
    return {'status': 'resolved', 'batch_id': manifest['batch_id'], 'source_commit': source_commit}


FIX_PREFIX = 'discovery-fix-'
# A published fix whose frozen occurrences could not be judged waits in this batch status for a sweep.
AWAITING = 'awaiting-sweep'
# Replay verdicts that prove nothing about the fix: the checkpoint no longer loads, or the run hit its budget.
INCONCLUSIVE = frozenset({'stale', 'budget'})
# A sweep this long with no occurrence of the class resolves a waiting fix; one sweep is 32 games.
MIN_CLEAN_GAMES = 32
SAMPLES_PER_FAMILY = 4
MAX_SAMPLES = 16


def _replayed(results, expected):
    """Validated replay results for exactly `expected` case IDs: {case_id: passed}."""
    if not isinstance(results, list) or any(not isinstance(item, dict) for item in results):
        raise ValueError('replay results must be a list of objects')
    passed = {item.get('case_id'): item.get('passed') is True for item in results}
    if set(passed) != set(expected) or len(passed) != len(results):
        raise ValueError('replay results must cover exactly the frozen cases')
    return passed


def resolution_plan(root, published):
    """Reserved fix batches whose packet has published, with sampled cases of their class to recheck.

    `published` maps a fix packet ID to the main commit its batch published (staging's `batch-settled`). Each
    entry names the manifest to replay and up to `SAMPLES_PER_FAMILY` replayable unresolved occurrences of every
    other pending family of the same cause class (layer 2 of the design: a fix may close what it was not given).
    """
    plan = []
    with closing(database(root)) as db:
        for row in db.execute("SELECT * FROM batches WHERE status='reserved' AND id LIKE ? ORDER BY id",
                              (FIX_PREFIX + '%',)):
            if row['id'] not in published:
                continue
            manifest = json.loads(row['manifest'])
            classes = {(issue['family'].get('stage'), issue['family'].get('error_kind')) for issue in manifest['issues']}
            owned = {issue['issue_id'] for issue in manifest['issues']}
            samples = []
            for issue in db.execute("SELECT id, family FROM issues WHERE status='pending' ORDER BY rowid"):
                family = json.loads(issue['family'])
                if issue['id'] in owned or (family.get('stage'), family.get('error_kind')) not in classes:
                    continue
                cases = [json.loads(occurrence['descriptor']) for occurrence in db.execute(
                    'SELECT descriptor FROM occurrences WHERE issue=? AND resolved_by IS NULL ORDER BY rowid DESC',
                    (issue['id'],))]
                samples += [case for case in cases if case['replayable'] and not case['budget']][:SAMPLES_PER_FAMILY]
            plan.append({'batch_id': row['id'], 'published': published[row['id']], 'manifest': manifest,
                         'samples': samples[:MAX_SAMPLES]})
    return plan


def settle(root, batch_id, source_commit, results, samples=()):
    """Record a published fix's replay at `source_commit`: resolve its families, or return them to the queue.

    Every frozen occurrence passing resolves the batch (`finish`). A replay that failed returns the batch's
    families to pending, with the replay result kept in `replays`, so the planner may queue the class again at a
    later base. A replay with no failure but with stale or over-budget occurrences proves nothing either way (the
    checkpoints stopped loading when another foundation moved the state codec): the batch waits as
    `awaiting-sweep` and a sweep on a base with the fix settles it (`settle_sweep`). Sampled occurrences of other
    families that pass are resolved too; a family with none left unresolved is resolved without a packet.
    Returns what changed.
    """
    if not SHA.fullmatch(source_commit):
        raise ValueError('settlement needs the exact source the replay ran at')
    with closing(database(root)) as db:
        row = db.execute('SELECT * FROM batches WHERE id=?', (batch_id,)).fetchone()
    if row is None or row['status'] != 'reserved' or not batch_id.startswith(FIX_PREFIX):
        raise ValueError('settlement needs a reserved fix batch')
    manifest = json.loads(row['manifest'])
    expected = {case['case_id'] for issue in manifest['issues'] for case in issue['cases']}
    passed = _replayed(results, expected)
    if all(passed.values()):
        outcome = finish(root, manifest, source_commit, set(passed))['status']
    elif _inconclusive(results):
        with closing(database(root)) as db, db:
            db.execute('BEGIN IMMEDIATE')
            if not db.execute("UPDATE batches SET status=? WHERE id=? AND status='reserved'",
                              (AWAITING, batch_id)).rowcount:
                raise ValueError('fix batch changed during settlement')
        outcome = AWAITING
    else:
        with closing(database(root)) as db, db:
            db.execute('BEGIN IMMEDIATE')
            if not db.execute("UPDATE batches SET status='returned' WHERE id=? AND status='reserved'", (batch_id,)).rowcount:
                raise ValueError('fix batch changed during settlement')
            db.execute("UPDATE issues SET status='pending', owner=NULL WHERE owner=?", (batch_id,))
        outcome = 'returned'
    resolved = resolve_cases(root, source_commit, samples) if samples else []
    with closing(database(root)) as db, db:
        db.execute('INSERT INTO replays(batch_id, at, source_commit, status, result) VALUES (?, ?, ?, ?, ?)',
                   (batch_id, time.time(), source_commit, outcome,
                    json.dumps({'results': results, 'samples': list(samples)}, sort_keys=True)))
    return {'batch_id': batch_id, 'status': outcome, 'passed': sum(passed.values()), 'cases': len(passed),
            'samples_resolved': resolved}


def _inconclusive(results):
    """Whether a replay has no real failure but at least one occurrence that could not be judged."""
    return (all(item.get('passed') is True or item.get('status') in INCONCLUSIVE for item in results)
            and not all(item.get('passed') is True for item in results))


def replay_verdict(results):
    """What a fix packet's `discovery-replay` proves, judged as settlement judges it: `passed` when every
    occurrence passed, `failed` when any loadable one still fails, else `inconclusive` (each other occurrence is
    stale or over budget: its checkpoint no longer loads at this base, which proves nothing either way)."""
    if results and all(item.get('passed') is True for item in results):
        return 'passed'
    return 'inconclusive' if results and _inconclusive(results) else 'failed'


def _reopen_stale(db):
    """Batches returned only because every replay was inconclusive wait for a sweep instead (2026-10-06: the first
    published fix was returned with four stale cases although its class had stopped failing)."""
    reopened = []
    for row in db.execute("SELECT id, manifest FROM batches WHERE status='returned' AND id LIKE ?", (FIX_PREFIX + '%',)):
        last = db.execute('SELECT status, result FROM replays WHERE batch_id=? ORDER BY id DESC LIMIT 1',
                          (row['id'],)).fetchone()
        if last is None or last['status'] != 'returned':
            continue
        results = json.loads(last['result']).get('results') or []
        if not results or not _inconclusive(results):
            continue
        issues = [issue['issue_id'] for issue in json.loads(row['manifest'])['issues']]
        free = [db.execute("SELECT 1 FROM issues WHERE id=? AND status='pending' AND owner IS NULL", (issue,)).fetchone()
                for issue in issues]
        if not all(free):
            continue   # a later packet owns one of them now
        db.execute('UPDATE batches SET status=? WHERE id=?', (AWAITING, row['id']))
        for issue in issues:
            db.execute("UPDATE issues SET status='reserved', owner=? WHERE id=?", (row['id'], issue))
        reopened.append(row['id'])
    return reopened


def awaiting(root):
    """Fix batches waiting for a sweep, each with the base its inconclusive replay ran at (a base with the fix)."""
    with closing(database(root)) as db, db:
        db.execute('BEGIN IMMEDIATE')
        _reopen_stale(db)
        found = []
        for row in db.execute('SELECT id FROM batches WHERE status=? AND id LIKE ? ORDER BY id',
                              (AWAITING, FIX_PREFIX + '%')):
            last = db.execute('SELECT source_commit FROM replays WHERE batch_id=? ORDER BY id DESC LIMIT 1',
                              (row['id'],)).fetchone()
            if last is not None:
                found.append({'batch_id': row['id'], 'replayed_at': last['source_commit']})
    return found


def settle_sweep(root, source_commit, games, seen, batches):
    """Settle fix batches that wait for a sweep, from one sweep at `source_commit`, a base that holds their fix.

    `seen` is the issue IDs the sweep ingested. A batch whose cause class the sweep reproduced returns its
    families to the queue; one the sweep did not reproduce in at least MIN_CLEAN_GAMES games is resolved, with
    every unresolved occurrence of its families; a shorter clean sweep leaves it waiting. A family that recurs
    later reopens as any resolved family does.
    """
    if not SHA.fullmatch(source_commit):
        raise ValueError('sweep settlement needs the exact base the sweep ran at')
    if type(games) is not int or games < 0 or not isinstance(seen, list) or not isinstance(batches, list):
        raise ValueError('sweep settlement needs a game count, the ingested issues and the batches to settle')
    outcomes = []
    with closing(database(root)) as db, db:
        db.execute('BEGIN IMMEDIATE')
        families = {row['id']: json.loads(row['family']) for row in db.execute('SELECT id, family FROM issues')}
        reproduced = {(families[issue].get('stage'), families[issue].get('error_kind'))
                      for issue in seen if issue in families}
        for batch_id in batches:
            row = db.execute('SELECT * FROM batches WHERE id=? AND status=?', (batch_id, AWAITING)).fetchone()
            if row is None:
                continue
            manifest = json.loads(row['manifest'])
            classes = {(issue['family'].get('stage'), issue['family'].get('error_kind'))
                       for issue in manifest['issues']}
            owned = [issue['issue_id'] for issue in manifest['issues']]
            if classes & reproduced:
                db.execute("UPDATE batches SET status='returned' WHERE id=?", (batch_id,))
                db.execute("UPDATE issues SET status='pending', owner=NULL WHERE owner=?", (batch_id,))
                outcome = 'returned'
            elif games >= MIN_CLEAN_GAMES:
                for issue in owned:
                    db.execute('UPDATE occurrences SET resolved_by=? WHERE issue=? AND resolved_by IS NULL',
                               (source_commit, issue))
                    db.execute("UPDATE issues SET status='resolved', owner=NULL WHERE id=? AND owner=?",
                               (issue, batch_id))
                db.execute("UPDATE batches SET status='resolved' WHERE id=?", (batch_id,))
                outcome = 'resolved'
            else:
                outcome = AWAITING
            db.execute('INSERT INTO replays(batch_id, at, source_commit, status, result) VALUES (?, ?, ?, ?, ?)',
                       (batch_id, time.time(), source_commit, outcome,
                        json.dumps({'sweep': {'games': games, 'seen': sorted(seen)}}, sort_keys=True)))
            outcomes.append({'batch_id': batch_id, 'status': outcome})
    return outcomes


def resolve_cases(root, source_commit, results):
    """Mark passing replays of pending families' occurrences resolved; return the families that closed."""
    if not SHA.fullmatch(source_commit):
        raise ValueError('resolution needs an exact repaired source')
    if not isinstance(results, (list, tuple)) or any(not isinstance(item, dict) for item in results):
        raise ValueError('sample results must be a list of objects')
    closed = []
    with closing(database(root)) as db, db:
        db.execute('BEGIN IMMEDIATE')
        touched = set()
        for item in results:
            if item.get('passed') is not True:
                continue
            row = db.execute('SELECT o.issue FROM occurrences o JOIN issues i ON i.id=o.issue '
                             "WHERE o.id=? AND o.resolved_by IS NULL AND i.status='pending'",
                             (item.get('case_id'),)).fetchone()
            if row:
                db.execute('UPDATE occurrences SET resolved_by=? WHERE id=?', (source_commit, item['case_id']))
                touched.add(row['issue'])
        for issue in sorted(touched):
            if not db.execute('SELECT 1 FROM occurrences WHERE issue=? AND resolved_by IS NULL', (issue,)).fetchone():
                db.execute("UPDATE issues SET status='resolved', owner=NULL WHERE id=?", (issue,))
                closed.append(issue)
    return closed
