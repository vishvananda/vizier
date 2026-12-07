"""Retain vocabulary diagnostics without issuing validation or scope authority."""
from contextlib import closing
import json
from pathlib import Path

import card_agent_optimistic as staging
import card_agent_optimistic_scope as scope
import card_agent_optimistic_resources as resources


@resources.metered('diagnostic')
def diagnose(database, batch, directory):
    from card_agent_vocabulary_diagnostic import inspect
    directory = Path(directory).resolve()
    if directory.exists():
        raise ValueError('diagnostic requires a new artifact directory')
    with closing(staging.connect(database)) as db, db:
        db.execute('BEGIN IMMEDIATE')
        if staging.config(db)['paused']:
            raise ValueError('owner pause blocks new diagnostics')
        row = db.execute('SELECT * FROM batches WHERE id=?', (batch,)).fetchone()
        if not row or row['status'] not in {'review-required', 'validation-failed'}:
            raise ValueError('diagnostic requires an idle sealed batch')
        receipt = json.loads(row['receipt'])
        manifest = json.loads(row['manifest'])
        from card_agent_optimistic_retarget import require_history
        require_history(db, manifest)
        predecessor = batch
        failure = db.execute("SELECT * FROM history WHERE kind='combined-validation-failed' "
            "AND json_extract(payload,'$.batch')=? ORDER BY id DESC LIMIT 1", (predecessor,)).fetchone()
        if failure is None:
            predecessor = manifest.get(scope.KEY, {}).get('prior_batch',batch)
            failure = db.execute("SELECT * FROM history WHERE kind='combined-validation-failed' "
                "AND json_extract(payload,'$.batch')=? ORDER BY id DESC LIMIT 1", (predecessor,)).fetchone()
        if failure is None:
            raise ValueError('diagnostic requires retained failed validation evidence')
        failed = json.loads(failure['payload'])
        if failed['receipt']['manifest']['target'] != manifest['target']:
            raise ValueError('diagnostic baseline changed; retain fresh validation evidence at the new target')
        prior = db.execute('SELECT receipt FROM batches WHERE id=?', (predecessor,)).fetchone()
        if prior is None or json.loads(prior['receipt']) != failed['receipt']:
            raise ValueError('failed proposal evidence changed')
        source = Path(failed['evidence']).resolve() / 'source'
        commit = staging.git(source, 'rev-parse', 'HEAD')
        if staging.git(source, 'status', '--porcelain'):
            raise ValueError('diagnostic source must be clean')
        staging.git(source, 'merge-base', '--is-ancestor', failed['receipt']['commit'], commit)
        staging.git(source, 'merge-base', '--is-ancestor', manifest['target'], commit)
        binding = {'batch': batch, 'receipt_digest': staging.digest(receipt),
            'failure_event_id': failure['id'], 'failure_digest': staging.digest(failed),
            'source': str(source), 'base_commit': manifest['target'], 'source_commit': commit,
            'directory': str(directory), 'acceptance_authority': False, **resources.resource_binding()}
        staging.record(db, 'vocabulary-diagnostic-started', binding)
    try:
        result = inspect(source, directory, base_commit=binding['base_commit'], source_commit=commit)
        with closing(staging.connect(database)) as db, db:
            current = db.execute('SELECT receipt,status FROM batches WHERE id=?', (batch,)).fetchone()
            if current['status'] != row['status'] or staging.digest(json.loads(current['receipt'])) != binding['receipt_digest']:
                raise ValueError('proposal changed during diagnostic')
            staging.record(db, 'vocabulary-diagnostic-completed', {**binding, 'result': result})
        return {**binding, 'result': result}
    except BaseException as error:
        with closing(staging.connect(database)) as db, db:
            staging.record(db, 'vocabulary-diagnostic-failed', {**binding, 'error': str(error)[:1500]})
        raise
