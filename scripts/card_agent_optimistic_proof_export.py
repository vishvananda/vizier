"""Retain metered exports against a checked preparation; no acceptance credit."""
from contextlib import closing
import json
from pathlib import Path

import card_agent_optimistic as staging
import card_agent_optimistic_proof_prepare as preparation
import card_agent_optimistic_resources as resources
import card_agent_reports as reports

KINDS = ('vocabulary', 'graph', 'indexes', 'trace', 'old-catalog')
PREFIX = 'vocabulary-proof-export'
MAX_ATTEMPTS = 2


def execute(source, directory, kind):
    root = Path(source['source'])
    base, commit = source['base_commit'], source['source_commit']
    if kind == 'vocabulary':
        import card_agent_vocabulary_diagnostic as exporter
        return exporter.inspect(root, directory, base_commit=base, source_commit=commit)
    if kind == 'old-catalog':
        import card_agent_old_catalog as exporter
        return exporter.run(root, directory, base_commit=base, source_commit=commit)
    if kind == 'graph':
        import card_agent_card_embedding as exporter
    elif kind == 'indexes':
        import card_agent_catalog_indexes as exporter
    else:
        import card_agent_vocabulary_trace as exporter
    directory.mkdir()
    return {label: exporter.export(root, directory / label, commit=value)
            for label, value in [('base', base), ('source', commit)]}


@resources.metered('diagnostic')
def export(database, batch, directory, *, event_id, kind, reason):
    if kind not in KINDS or not isinstance(reason, str) or not 1 <= len(reason.strip()) <= 2000:
        raise ValueError('bounded export kind and reason required')
    directory = Path(directory).resolve()
    if directory.exists():
        raise ValueError('export requires a new retained directory')
    with closing(staging.connect(database)) as db, db:
        db.execute('BEGIN IMMEDIATE')
        source = preparation.verify(database, batch, event_id)
        prior = [json.loads(r[0]) for r in db.execute('SELECT payload FROM history WHERE kind=?', (PREFIX+'-started',))]
        prior = [p for p in prior if p['preparation_event'] == event_id and p['kind'] == kind]
        if len(prior) >= MAX_ATTEMPTS:
            raise ValueError('retained export allowance exhausted')
        binding = {'batch': batch, 'preparation_event': event_id, 'preparation_artifact': source['preparation_artifact'],
                   'source_commit': source['source_commit'], 'source_tree': source['source_tree'],
                   'base_commit': source['base_commit'], 'kind': kind, 'reason': reason.strip(),
                   'directory': str(directory), 'attempt': len(prior)+1, 'allowance': MAX_ATTEMPTS,
                   'acceptance_authority': False, **resources.resource_binding()}
        staging.record(db, PREFIX+'-started', binding)
    try:
        result = execute(source, directory, kind)
        with closing(staging.connect(database)) as db, db:
            db.execute('BEGIN IMMEDIATE')
            if preparation.verify(database, batch, event_id) != source:
                raise ValueError('prepared source binding changed during export')
            value = {**binding, 'result': result}
            with (directory/'checked-export.json').open('x') as stream:
                json.dump(value, stream, indent=2)
            artifact = reports.describe(directory/'checked-export.json')
            staging.record(db, PREFIX+'-completed', {**value, 'artifact': artifact})
            return {**value, 'artifact': artifact, 'export_event': db.execute('SELECT last_insert_rowid()').fetchone()[0]}
    except BaseException as error:
        with closing(staging.connect(database)) as db, db:
            staging.record(db, PREFIX+'-failed', {**binding, 'error': str(error)[:1500]})
        raise
