"""Opt-in reclamation of exact, released staging build caches; never evidence."""

from contextlib import closing, contextmanager
import json
import os
from pathlib import Path
import platform
import shutil
import sqlite3
import stat
from urllib.parse import unquote, urlsplit

import card_agent_fleet_resources as fleet
import card_agent_optimistic as staging
import card_agent_store as store

CONTRACT = 'card-optimistic-cache-cleanup-v1'
PREFIX = 'build-cache-cleanup-'
CLOSED = {'scope-superseded', 'target-superseded', 'settled', 'published', 'superseded', 'dissolved', 'drop-superseded'}


def history(db):
    return [(r[0], r[1], json.loads(r[2])) for r in db.execute('SELECT id,kind,payload FROM history ORDER BY id')]


def producers(rows):
    result = []
    for index, (event, kind, value) in enumerate(rows):
        if kind not in {'combined-validation-started', 'vocabulary-proof-source-started'}:
            continue
        batch = value.get('batch')
        following = []
        for later in rows[index + 1:]:
            if later[1] == kind and later[2].get('batch') == batch:
                break
            following.append(later)
        if kind == 'combined-validation-started':
            evidence = [(n, v) for n, k, v in following if k == 'combined-validation-evidence'
                        and v.get('batch') == batch and v.get('receipt') == value.get('receipt')]
            if len(evidence) != 1:
                continue
            evidence_event, bound = evidence[0]
            terminals = [(n, k, v) for n, k, v in following if n > evidence_event and v.get('batch') == batch
                and (k == 'combined-validation-passed' or k == 'combined-validation-failed' and v.get('evidence') == bound.get('directory'))]
        else:
            bound = value
            terminals = [(n, k, v) for n, k, v in following if k in {'vocabulary-proof-source-completed', 'vocabulary-proof-source-failed'}
                         and all(v.get(key) == value.get(key) for key in value)]
        if len(terminals) != 1 or not bound.get('directory'):
            continue
        terminal = terminals[0]
        result.append({'start_event': event, 'terminal_event': terminal[0], 'kind': kind,
            'terminal_kind': terminal[1], 'batch': batch, 'directory': bound['directory'],
            'binding_digest': staging.digest([value, bound, terminal]), 'fleet_resource': value.get('fleet_resource')})
    return result


def strings(value):
    if isinstance(value, str):
        yield value
    elif isinstance(value, dict):
        for item in value.values():
            yield from strings(item)
    elif isinstance(value, list):
        for item in value:
            yield from strings(item)


def references(value, cache):
    for item in strings(value):
        path = unquote(urlsplit(item).path) if item.startswith('file://') else item
        if path.startswith('/'):
            candidate = Path(path)
            if candidate == cache or cache in candidate.parents:
                return True
    return False


def filesystem(source, cache, *, missing=False):
    if (not source.is_absolute() or source.resolve() != source or cache.resolve() != cache
            or not source.is_dir() or source.stat().st_uid != os.getuid()
            or cache != source / 'target' / 'debug' or not shutil.rmtree.avoids_symlink_attacks):
        raise ValueError('cache requires an owned nonsymlink exact source/target/debug and safe deletion support')
    identity = {'source_commit': staging.git(source, 'rev-parse', 'HEAD'),
                'source_tree': staging.git(source, 'rev-parse', 'HEAD^{tree}'),
                'source_status': staging.digest(staging.git(source, 'status', '--porcelain'))}
    if not cache.exists():
        if missing:
            return identity
        raise ValueError('cache does not exist')
    root = cache.stat()
    if not stat.S_ISDIR(root.st_mode) or root.st_dev != source.stat().st_dev:
        raise ValueError('cache directory or device changed')
    count = size = 0
    for parent, directories, files in os.walk(cache, followlinks=False):
        for path in [Path(parent), *(Path(parent) / name for name in directories + files)]:
            item = path.lstat()
            if stat.S_ISLNK(item.st_mode) or item.st_dev != root.st_dev or item.st_uid != os.getuid():
                raise ValueError('cache contains a symlink, mount boundary or foreign owner')
            count += 1
            size += item.st_size if stat.S_ISREG(item.st_mode) else 0
            if count > 200000:
                raise ValueError('cache inventory exceeds bounded cleanup size')
    return {**identity, 'device': root.st_dev, 'inode': root.st_ino, 'bytes': size}


def check(db, ledger, database, producer, *, missing=False, settled=False):
    binding = producer.get('fleet_resource')
    if not isinstance(binding, dict):
        raise ValueError('unmetered source has no checked cleanup ownership')
    reservation = binding['reservation']
    if (binding['database'] != str(database) or binding['legacy_database'] != str(Path(ledger.execute('PRAGMA database_list').fetchone()[2]).resolve())
            or binding['identity'] != producer['batch'] or binding['stage'] not in {'validation', 'diagnostic'}
            or reservation['owner']['host'] != platform.node()):
        raise ValueError('resource source/host/coordinator binding differs')
    stage = 'validation' if producer['kind'] == 'combined-validation-started' else 'diagnostic'
    if (binding['stage'] != stage or reservation['owner']['attempt'] != reservation['token']
            or reservation['owner']['stage'] != f"optimistic-{stage}:{database}:{producer['batch']}"):
        raise ValueError('resource owner differs from the exact producing stage')
    record = fleet.records(ledger).get(reservation['token'])
    if not record or record['reservation'] != reservation or record['release'] is None:
        raise ValueError('source resource is active or lacks exact legacy release')
    rows = history(db)
    reserved = [v for n, k, v in rows if n < producer['start_event'] and k == 'fleet-resource-reserved' and v == binding]
    if len(reserved) != 1 or record['release']['owner'] != reservation['owner'] or record['release']['token'] != reservation['token']:
        raise ValueError('source lacks exact staged reservation or legacy owner release')
    released = [v for n, k, v in rows if n > producer['terminal_event'] and k == 'fleet-resource-released'
                and all(v.get(key) == val for key, val in binding.items())]
    if len(released) != 1 or released[0].get('quiescence') != record['release']['quiescence']:
        raise ValueError('source lacks matching retained staging release proof')
    if record['release']['quiescence'].get('stopped') is not True:
        raise ValueError('source cleanup is unknown')
    if settled:
        require_settled(db, ledger, database, producer['batch'])
    elif any(item['owner']['stage'].startswith(('optimistic-validation:' + str(database) + ':',
            'optimistic-diagnostic:' + str(database) + ':', 'optimistic-editor:' + str(database) + ':',
            'optimistic-integrator:' + str(database) + ':', 'optimistic-preflight:' + str(database) + ':',
            'optimistic-review:' + str(database) + ':')) for item in fleet.active(ledger)):
        raise ValueError('active staging worker owns shared source access; cleanup waits for idle')
    if not settled and (db.execute("SELECT 1 FROM packets WHERE status='running' LIMIT 1").fetchone()
            or db.execute("SELECT 1 FROM batches WHERE status IN ('validating','reviewing') LIMIT 1").fetchone()):
        raise ValueError('active staging row blocks idle cleanup')
    source = Path(producer['directory']) / 'source'
    cache = source / 'target' / 'debug'
    config = staging.config(db)
    if source == Path(config['repo']) or any(source == Path(r[0]) for r in db.execute('SELECT worktree FROM batches')):
        raise ValueError('current configured or batch source is protected')
    batch = db.execute('SELECT status FROM batches WHERE id=?', (producer['batch'],)).fetchone()
    if not batch:
        raise ValueError('source batch history is unavailable')
    peers = [p for p in producers(rows) if p['batch'] == producer['batch'] and p['kind'] == producer['kind']]
    if (batch[0] not in CLOSED and producer['start_event'] == max(p['start_event'] for p in peers)
            and producer['terminal_kind'] != 'vocabulary-proof-source-failed'):
        raise ValueError('latest validation or usable proof source is current')
    retained_references(db, ledger, rows, cache)
    return {'source': str(source), 'cache': str(cache), **filesystem(source, cache, missing=missing)}


def require_settled(db, ledger, database, batch):
    row = db.execute('SELECT status FROM batches WHERE id=?', (batch,)).fetchone()
    settled = [v for _, k, v in history(db) if k == 'batch-settled' and v.get('batch') == batch]
    if not row or row[0] != 'settled' or len(settled) != 1:
        raise ValueError('automatic cache cleanup requires a durably settled batch')
    prefixes = tuple(f'optimistic-{stage}:{database}:{batch}' for stage in
                     ('validation', 'diagnostic', 'integrator', 'preflight', 'review'))
    if any(item['owner']['stage'] == prefix or item['owner']['stage'].startswith(prefix + ':')
           for item in fleet.active(ledger) for prefix in prefixes):
        raise ValueError('settled batch still has active or retained resource ownership')


def retained_references(db, ledger, rows, cache):
    for _, kind, value in rows:
        if not kind.startswith(PREFIX) and references(value, cache):
            raise ValueError('retained history references a cache artifact')
    for row in ledger.execute('SELECT uri FROM artifacts'):
        if references(row[0], cache):
            raise ValueError('retained legacy artifact references this cache')
    for row in db.execute('SELECT job,candidate,attempt FROM packets'):
        values = []
        for value in row:
            if value:
                try:
                    values.append(json.loads(value))
                except (ValueError, TypeError):
                    values.append(value)
        if any(references(value, cache) for value in values):
            raise ValueError('retained packet references this cache')


@contextmanager
def pair(database, legacy, *, write=False):
    if not database.is_file() or not legacy.is_file() or database == legacy:
        raise ValueError('distinct existing staging and legacy databases required')
    def open_db(path, connect):
        value = connect(path) if write else sqlite3.connect(path.as_uri() + '?mode=ro', uri=True, timeout=10)
        value.row_factory = sqlite3.Row
        return value
    with closing(open_db(legacy, store.connect)) as ledger, closing(open_db(database, staging.connect)) as db:
        if not write:
            ledger.execute('PRAGMA query_only=ON')
            db.execute('PRAGMA query_only=ON')
        ledger.execute('BEGIN IMMEDIATE' if write else 'BEGIN')
        db.execute('BEGIN IMMEDIATE' if write else 'BEGIN')
        yield db, ledger


def plan(database, legacy, *, max_targets=2):
    if type(max_targets) is not int or not 1 <= max_targets <= 2:
        raise ValueError('cleanup is bounded to one or two caches')
    database, legacy = Path(database).resolve(), Path(legacy).resolve()
    selected, skipped = [], []
    with pair(database, legacy) as (db, ledger):
        for producer in producers(history(db)):
            try:
                target = check(db, ledger, database, producer)
            except (ValueError, OSError, KeyError) as error:
                skipped.append({'start_event': producer['start_event'], 'reason': str(error)[:500]})
                continue
            if len(selected) < max_targets:
                selected.append({'producer': producer, 'target': target})
            if len(selected) == max_targets:
                break
    value = {'contract': CONTRACT, 'database': str(database), 'legacy': str(legacy),
             'targets': selected, 'max_targets': max_targets, 'host': platform.node()}
    return {**value, 'digest': staging.digest(value), 'skipped': skipped}


def apply(value, *, authority, reason):
    body = {k: v for k, v in value.items() if k not in {'digest', 'skipped'}}
    if (body.get('contract') != CONTRACT or staging.digest(body) != value.get('digest')
            or body.get('host') != platform.node() or not 1 <= len(body['targets']) <= 2
            or type(body.get('max_targets')) is not int or not len(body['targets']) <= body['max_targets'] <= 2
            or len({item['target']['cache'] for item in body['targets']}) != len(body['targets'])
            or not isinstance(reason, str) or not 1 <= len(reason.strip()) <= 2000):
        raise ValueError('exact bounded cleanup plan and operator reason required')
    database, legacy = Path(body['database']), Path(body['legacy'])
    intent = {'digest': value['digest'], 'plan': body, 'authority': authority, 'reason': reason}
    # Retain intent before deleting. A crash consumes no new cleanup authority:
    # replay rechecks the same producer/release and directory inode under locks.
    with pair(database, legacy, write=True) as (db, ledger):
        require_authority(ledger, authority)
        existing = [v for _, k, v in history(db) if k == PREFIX + 'started' and v.get('digest') == value['digest']]
        if existing and existing != [intent]:
            raise ValueError('cleanup intent authority or reason changed')
        if not existing:
            staging.record(db, PREFIX + 'started', intent)
        ledger.commit()
        db.commit()
    with pair(database, legacy, write=True) as (db, ledger):
        require_authority(ledger, authority)
        done = [v for _, k, v in history(db) if k == PREFIX + 'completed' and v.get('digest') == value['digest']]
        if done:
            return done[0]
        current = {p['start_event']: p for p in producers(history(db))}
        result = {'digest': value['digest'], 'removed': [], 'already_absent': []}
        for item in body['targets']:
            producer, target = item['producer'], item['target']
            if current.get(producer['start_event']) != producer:
                raise ValueError('cache producer binding changed')
            checked = check(db, ledger, database, producer, missing=True)
            keys = ('source', 'cache', 'source_commit', 'source_tree', 'source_status')
            if any(checked[k] != target[k] for k in keys):
                raise ValueError('cache source identity changed')
            cache = Path(checked['cache'])
            if not cache.exists():
                result['already_absent'].append(str(cache))
                continue
            if any(checked[k] != target[k] for k in ('device', 'inode')):
                raise ValueError('cache directory was replaced')
            shutil.rmtree(cache)
            result['removed'].append(str(cache))
        staging.record(db, PREFIX + 'completed', result)
        ledger.commit()
        db.commit()
        return result


def require_authority(db, authority):
    row = db.execute('SELECT lease_authority FROM queue_control WHERE singleton=1').fetchone()
    if not authority or not row or row[0] != authority:
        raise ValueError('cleanup requires exact current coordinator authority')
