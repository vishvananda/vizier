"""Bind vocabulary evidence to owned cards before compatibility admission."""
from contextlib import closing
import json
from pathlib import Path

import card_agent_optimistic as staging
import card_agent_optimistic_handoff as handoff
import card_agent_optimistic_proof_prepare as preparation
import card_agent_optimistic_proof_compose as composed
import card_agent_optimistic_resources as resources
import card_agent_reports as reports
import card_agent_store as store


def additions(report, manifest):
    cards=[c for p in manifest['packets'] for c in p['job']['cards']]
    names={c['name'] for c in cards}
    if len(names)!=len(cards) or not cards:
        raise ValueError('vocabulary scope needs distinct owned card names')
    expected=None
    if len(report['cases'])!=24:
        raise ValueError('complete vocabulary cases required')
    for case in report['cases']:
        delta=case['semantics']
        if delta['removed'] or delta['changed'] or any(case['natives'].values()):
            raise ValueError('vocabulary scope excludes changed existing definitions')
        rows=delta['added']
        if len(rows)!=len(names) or {r['external_id'] for r in rows}!=names:
            raise ValueError('vocabulary additions differ from owned cards')
        if any(r['namespace']!='CardName' or r['required_capabilities'] or r['schema_version']!=1 for r in rows):
            raise ValueError('vocabulary scope excludes new mechanics or capabilities')
        ordered=sorted(rows,key=lambda r:r['external_id'])
        if expected is not None and expected!=ordered:
            raise ValueError('vocabulary additions differ between cases')
        expected=ordered
    return {'cards':cards,'descriptors':expected,'manifest_digest':staging.digest(manifest)}


@resources.metered('diagnostic')
def prepare(database,batch,directory,*,composition_event):
    directory=Path(directory).resolve()
    if directory.exists():raise ValueError('scope request requires a new directory')
    with closing(staging.connect(database)) as db:
        row=db.execute('SELECT payload FROM history WHERE id=? AND kind=?',
            (composition_event,composed.PREFIX+'-completed')).fetchone()
        if not row:raise ValueError('completed composition required')
        saved=json.loads(row[0]);handoff.retained(saved['artifact'])
        if saved['batch']!=batch or json.loads(Path(saved['artifact']['path']).read_bytes())!={k:v for k,v in saved.items() if k!='artifact'}:
            raise ValueError('composition history binding changed')
        source=preparation.verify(database,batch,saved['preparation_event'])
        dirs,checksums,events=composed.anchors(db,batch,source,[e['event'] for e in saved['exports']])
        if saved['context']!={**{k:source[k] for k in ('base_commit','source_commit','proposal_commit')},'receipt_anchors':checksums} or saved['exports']!=events or saved['packets']!=source['packets']:
            raise ValueError('composition differs from prepared lineage')
        proposal=json.loads(Path(source['proposal']['path']).read_bytes())
        report=json.loads((Path(dirs['vocabulary'])/'vocabulary-diagnostic.json').read_bytes())
        scope=additions(report,proposal['manifest'])
        fences=resources.scope(db,'diagnostic',batch)[1]
    blockers=[]
    if fences:
        with closing(store.connect(Path(fences[0]['database']))) as owner:
            for key in ('serialization:semantic-hash','serialization:snapshot-codec','serialization:version-migration'):
                for table in ('claims','owner_reservations'):
                    blockers.extend({'table':table,'reservation':dict(r)} for r in owner.execute(f'SELECT * FROM {table} WHERE claim_key=?',(key,)))
    value={'batch':batch,'composition_event':composition_event,'composition_artifact':saved['artifact'],
           'preparation_event':source['preparation_event'],'scope':scope,'context':saved['context'],
           'acceptance_authority':False,'blocking_reservations':blockers,
           'remaining_gates':['checked compatibility authority','independent validation','independent review','publication','settlement'],
           **resources.resource_binding()}
    with closing(staging.connect(database)) as db,db:
        db.execute('BEGIN IMMEDIATE')
        if preparation.verify(database,batch,source['preparation_event'])!=source:
            raise ValueError('scope request source changed')
        directory.mkdir()
        with (directory/'request.json').open('x') as stream:json.dump(value,stream,indent=2)
        artifact=reports.describe(directory/'request.json');staging.record(db,'vocabulary-authority-request-prepared',{**value,'artifact':artifact})
        return {**value,'artifact':artifact,'event':db.execute('SELECT last_insert_rowid()').fetchone()[0]}
