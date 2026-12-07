"""Compose exact history-anchored exports, without granting compatibility."""
from contextlib import closing
import json
from pathlib import Path

import card_agent_optimistic as staging
import card_agent_optimistic_handoff as handoff
import card_agent_optimistic_proof_prepare as preparation
import card_agent_optimistic_proof_export as exports
import card_agent_optimistic_resources as resources
import card_agent_reports as reports
import card_agent_vocabulary_composition as composition

PREFIX = 'vocabulary-proof-composition'


def anchors(db, batch, source, event_ids):
    if len(event_ids) != 5 or len(set(event_ids)) != 5:
        raise ValueError('exactly five distinct export events required')
    directories, checksums, saved_events, kinds = {}, {}, [], set()
    for identity in event_ids:
        row = db.execute('SELECT payload FROM history WHERE id=? AND kind=?',
                         (identity, exports.PREFIX+'-completed')).fetchone()
        if not row:
            raise ValueError('missing completed export event')
        saved = json.loads(row[0])
        kind = saved['kind']
        if kind not in exports.KINDS or kind in kinds:
            raise ValueError('duplicate or unknown export kind')
        kinds.add(kind)
        for key in ('preparation_event', 'preparation_artifact', 'source_commit', 'source_tree', 'base_commit'):
            if saved[key] != source[key]:
                raise ValueError('export differs from exact preparation')
        if saved['batch'] != batch:
            raise ValueError('export belongs to another batch')
        handoff.retained(saved['artifact'])
        if json.loads(Path(saved['artifact']['path']).read_bytes()) != {k:v for k,v in saved.items() if k!='artifact'}:
            raise ValueError('checked export differs from coordinator history')
        directory, result = Path(saved['directory']), saved['result']
        legs = [('base', result['base']), ('source', result['source'])] if kind in {'graph','indexes','trace'} else [('',result)]
        for side, receipt in legs:
            name = kind+'-'+side if side else kind
            folder = directory/side if side else directory
            file = folder / ('export-receipt.json' if kind=='trace' else 'vocabulary-diagnostic.json' if kind=='vocabulary' else 'receipt.json')
            if kind=='vocabulary':
                if file.resolve() != Path(receipt['report']['path']):
                    raise ValueError('vocabulary report path changed')
                composition.read(file,receipt['report']['sha256'])
            elif composition.read(file) != receipt:
                raise ValueError('export receipt differs from history anchor')
            directories[name], checksums[name] = str(folder), reports.describe(file)['sha256']
        saved_events.append({'event':identity,'artifact':saved['artifact']})
    return directories, checksums, saved_events


@resources.metered('diagnostic')
def compose(database, batch, directory, *, event_id, export_events, reason):
    if not isinstance(reason,str) or not 1 <= len(reason.strip()) <= 2000:
        raise ValueError('bounded composition reason required')
    directory=Path(directory).resolve()
    if directory.exists():
        raise ValueError('composition requires a new retained directory')
    with closing(staging.connect(database)) as db,db:
        db.execute('BEGIN IMMEDIATE')
        source=preparation.verify(database,batch,event_id)
        dirs,checksums,events=anchors(db,batch,source,export_events)
        prior=[json.loads(r[0]) for r in db.execute('SELECT payload FROM history WHERE kind=?',(PREFIX+'-started',))]
        count=sum(p['preparation_event']==event_id for p in prior)
        if count>=2:
            raise ValueError('retained composition allowance exhausted')
        context={key:source[key] for key in ('base_commit','source_commit','proposal_commit')}
        context['receipt_anchors']=checksums
        binding={'batch':batch,'preparation_event':event_id,'preparation_artifact':source['preparation_artifact'],
                 'exports':events,'context':context,'packets':source['packets'],
                 'directory':str(directory),'reason':reason.strip(),'attempt':count+1,'allowance':2,
                 'acceptance_authority':False,**resources.resource_binding()}
        staging.record(db,PREFIX+'-started',binding)
    try:
        directory.mkdir()
        result=composition.compose(Path(source['source']),dirs,context)
        with closing(staging.connect(database)) as db,db:
            db.execute('BEGIN IMMEDIATE')
            if preparation.verify(database,batch,event_id)!=source or anchors(db,batch,source,export_events)!=(dirs,checksums,events):
                raise ValueError('composition inputs changed')
            value={**binding,'result':result}
            with (directory/'composed.json').open('x') as stream:json.dump(value,stream,indent=2)
            artifact=reports.describe(directory/'composed.json')
            staging.record(db,PREFIX+'-completed',{**value,'artifact':artifact})
            return {**value,'artifact':artifact,'composition_event':db.execute('SELECT last_insert_rowid()').fetchone()[0]}
    except BaseException as error:
        with closing(staging.connect(database)) as db,db:
            staging.record(db,PREFIX+'-failed',{**binding,'error':str(error)[:1500]})
        raise
