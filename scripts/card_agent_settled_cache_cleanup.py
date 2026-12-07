"""Reclaim released validation caches without waiting for unrelated card work.

Called after durable settlement while the coordinator owns its operation lock.
Cleanup failure is reported separately and cannot retry an already published batch.
"""

from contextlib import closing
import os
from pathlib import Path
import sqlite3
import subprocess
import time

import card_agent_optimistic as staging
import card_agent_optimistic_cache_cleanup as ownership
import card_agent_prune_cache as pruning


def candidates(config, batch):
    database, legacy = (Path(config[key]).resolve() for key in ('database', 'legacy_database'))
    root = Path(config['state_dir']).resolve() / 'worktrees'
    with ownership.pair(database, legacy) as (db, ledger):
        ownership.require_settled(db, ledger, database, batch)
        return [p for p in ownership.producers(ownership.history(db))
                if p['batch'] == batch and p['kind'] == 'combined-validation-started'], root


def checked_source(config, batch, producer, root):
    database, legacy = (Path(config[key]).resolve() for key in ('database', 'legacy_database'))
    directory = Path(producer['directory'])
    source = directory / 'source'
    if (directory.parent != root or not directory.name.startswith(batch + '-validation-')
            or source.resolve() != source or source.stat().st_uid != os.getuid()):
        raise ValueError('settled cleanup requires the exact owned validation worktree')
    with ownership.pair(database, legacy) as (db, ledger):
        current = {p['start_event']: p for p in ownership.producers(ownership.history(db))}
        if current.get(producer['start_event']) != producer:
            raise ValueError('settled validation producer binding changed')
        ownership.check(db, ledger, database, producer, missing=True, settled=True)
        rows = ownership.history(db)
        for name in pruning.MANAGED:
            ownership.retained_references(db, ledger, rows, source / name)
    return source


def record(config, kind, value):
    with closing(staging.connect(config['database'])) as db, db:
        staging.record(db, ownership.PREFIX + 'settled-' + kind, value)


def release(config, batch, *, dry_run=False):
    started = time.monotonic()
    result = {'batch': batch, 'dry_run': dry_run, 'status': 'nothing-to-prune',
              'released': [], 'retained': [], 'profiles': list(pruning.MANAGED)}
    try:
        producers, root = candidates(config, batch)
        for producer in producers:
            item = {'start_event': producer['start_event'], 'directory': producer['directory']}
            try:
                source = checked_source(config, batch, producer, root)
                if not dry_run:
                    # A crash leaves intent. Retrying rechecks release, references,
                    # original locks and current processes; it does not replay a pass.
                    record(config, 'started', {'batch': batch, 'producer': producer})
                report = pruning.prune(source, dry_run=dry_run)
                item['pruning'] = report
                if report['status'] in ('planned', 'pruned', 'nothing-to-prune'):
                    result['released'].append(item)
                else:
                    result['retained'].append(item)
            except (OSError, ValueError, KeyError, sqlite3.Error, subprocess.SubprocessError) as error:
                result['retained'].append({**item, 'reason': str(error)})
        result['status'] = ('retained' if result['retained'] else
                            'planned' if dry_run else 'complete')
        if producers and not dry_run:
            record(config, 'completed', result)
    except (OSError, ValueError, KeyError, sqlite3.Error, subprocess.SubprocessError) as error:
        result.update(status='retained', reason=str(error))
    finally:
        result['elapsed_seconds'] = time.monotonic() - started
    return result
