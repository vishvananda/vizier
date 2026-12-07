"""Read-only retained frontier evidence. No transfer, retry, reuse or spend grant."""

from contextlib import closing, nullcontext
import hashlib
import json
from pathlib import Path

from card_agent_lane_admission import PACKET as packets
import card_agent_lanes as lanes
import card_agent_optimistic as staging
import card_agent_optimistic_intake as intake
import card_agent_store as store
import card_agent_usage as usage

CONTRACT = 'card-optimistic-retained-frontier-inventory-v1'


def rows(db, query, args=(), limit=4096):
    result = [dict(row) for row in db.execute(query, args).fetchmany(limit+1)]
    if len(result) > limit:
        raise ValueError('retained frontier exceeds bounded evidence projection')
    return result


def compact(row):
    """Bind private JSON without exporting prompts, logs or full model results."""
    return {k:({'sha256':hashlib.sha256(v.encode()).hexdigest()} if v is not None else None)
            if k.endswith('_json') else v for k,v in row.items()}


def plan(database, snapshot, sets, *, max_cards=128, connection=None, oracle_ids=None):
    packets._approval({'sets':sets,'max_cards':1,'approved_by':'read-only inventory','reason':'retained evidence only'})
    if type(max_cards) is not int or not 1 <= max_cards <= 256:
        raise ValueError('inventory requires a 1–256 card bound')
    if oracle_ids is not None and (not isinstance(oracle_ids,list) or not 1 <= len(oracle_ids) <= max_cards
            or any(not isinstance(v,str) or not v for v in oracle_ids) or sorted(set(oracle_ids))!=oracle_ids):
        raise ValueError('scoped frontier requires sorted distinct bounded Oracle identities')
    database,snapshot = Path(database).resolve(),Path(snapshot).resolve()
    with snapshot.open('rb') as stream:
        checksum=hashlib.file_digest(stream,'sha256').hexdigest()
    with (closing(intake.readonly(database)) if connection is None else nullcontext(connection)) as db:
        if connection is None:
            db.execute('PRAGMA query_only=ON')
            db.execute('BEGIN')
        elif (not db.in_transaction or db.execute('PRAGMA query_only').fetchone()[0] != 1
                or Path(db.execute('PRAGMA database_list').fetchone()[2]).resolve() != database):
            raise ValueError('frontier connection requires the exact query-only read transaction')
        codes=json.dumps(sets)
        inventory=rows(db,'SELECT i.*,s.digest AS source_digest FROM set_inventory i JOIN sources s ON s.id=i.source_id '
            'WHERE i.set_code IN (SELECT value FROM json_each(?)) ORDER BY i.set_code',(codes,))
        if {r['set_code'] for r in inventory} != set(sets) or any(r['source_digest'] != checksum for r in inventory):
            raise ValueError('snapshot differs from exact retained source inventory pins')
        identities=rows(db,"SELECT DISTINCT i.* FROM card_identities i JOIN card_sets s ON s.oracle_id=i.oracle_id "
            "WHERE s.set_code IN (SELECT value FROM json_each(?)) AND i.implementation_status!='verified' "
            "AND (? IS NULL OR i.oracle_id IN (SELECT value FROM json_each(?))) "
            "AND (EXISTS (SELECT 1 FROM job_cards c WHERE c.oracle_id=i.oracle_id) OR EXISTS "
            "(SELECT 1 FROM jobs j,json_each(j.job_json,'$.cards') c WHERE json_extract(c.value,'$.oracle_id')=i.oracle_id)) "
            "ORDER BY i.oracle_id",(codes,json.dumps(oracle_ids) if oracle_ids is not None else None,
                                   json.dumps(oracle_ids) if oracle_ids is not None else None),max_cards)
        oracles=json.dumps([r['oracle_id'] for r in identities])
        jobs=rows(db,"SELECT DISTINCT j.* FROM jobs j WHERE EXISTS (SELECT 1 FROM job_cards c WHERE c.job_id=j.id "
            "AND c.oracle_id IN (SELECT value FROM json_each(?))) OR EXISTS (SELECT 1 FROM json_each(j.job_json,'$.cards') c "
            "WHERE json_extract(c.value,'$.oracle_id') IN (SELECT value FROM json_each(?))) ORDER BY j.id",(oracles,oracles))
        original={r['id'] for r in jobs}
        ids=set(original)
        worksets=rows(db,'SELECT * FROM card_worksets ORDER BY source_id')
        while True:
            before=set(ids)
            for row in worksets:
                linked={row[k] for k in ('source_id','review_job_id','implementation_job_id')}-{None}
                if ids & linked:
                    ids.update(linked)
            if ids==before:
                break
        encoded=json.dumps(sorted(ids))
        jobs=rows(db,'SELECT * FROM jobs WHERE id IN (SELECT value FROM json_each(?)) ORDER BY id',(encoded,))
        if {r['id'] for r in jobs} != ids:
            raise ValueError('retained workset lost a source/review/implementation job')
        def owned(table, field='job_id'):
            return rows(db,f'SELECT * FROM {table} WHERE {field} IN (SELECT value FROM json_each(?)) ORDER BY rowid',(encoded,))
        attempts,candidates=owned('attempts'),owned('candidates')
        candidate_ids=json.dumps([r['id'] for r in candidates])
        def candidate_rows(table):
            return rows(db,f'SELECT * FROM {table} WHERE candidate_id IN (SELECT value FROM json_each(?)) ORDER BY rowid',(candidate_ids,))
        validations=candidate_rows('validations')
        members=owned('lane_jobs')
        lane_ids=json.dumps(sorted({r['lane_id'] for r in members}))
        lane_rows=rows(db,'SELECT * FROM pipeline_lanes WHERE id IN (SELECT value FROM json_each(?)) ORDER BY id',(lane_ids,))
        claims=rows(db,'SELECT * FROM claims WHERE job_id IN (SELECT value FROM json_each(?)) OR claim_key IN '
            "(SELECT 'oracle:'||value FROM json_each(?)) ORDER BY claim_key",(encoded,oracles))
        keys=json.dumps(sorted({r['claim_key'] for r in claims}|{'oracle:'+r['oracle_id'] for r in identities}))
        reservations=rows(db,'SELECT * FROM owner_reservations WHERE owner IN (SELECT value FROM json_each(?)) '
            'OR claim_key IN (SELECT value FROM json_each(?)) ORDER BY claim_key',(encoded,keys))
        dependencies=rows(db,'SELECT d.*,j.status AS dependent_status FROM dependencies d JOIN jobs j ON j.id=d.job_id '
            'WHERE d.job_id IN (SELECT value FROM json_each(?)) OR d.dependency_id IN '
            '(SELECT value FROM json_each(?)) ORDER BY d.job_id,d.dependency_id',(encoded,encoded))
        selections=candidate_rows('epoch_candidates')
        epochs=rows(db,'SELECT * FROM epochs WHERE id IN (SELECT epoch_id FROM epoch_candidates WHERE candidate_id IN '
            '(SELECT value FROM json_each(?))) ORDER BY id',(candidate_ids,))
        refreshes=owned('refresh_requests')
        builds=rows(db,'SELECT DISTINCT b.* FROM epoch_builds b JOIN epoch_build_candidates c ON c.build_id=b.id '
            'WHERE c.candidate_id IN (SELECT value FROM json_each(?)) ORDER BY b.id',(candidate_ids,))
        event_ids=json.dumps(sorted(ids|{r['id'] for r in attempts+candidates+builds}))
        events=rows(db,"SELECT * FROM events WHERE (entity_type IN ('job','attempt','candidate','epoch-build','workset') "
            'AND entity_id IN (SELECT value FROM json_each(?))) OR (entity_type=\'lane\' AND entity_id IN '
            '(SELECT value FROM json_each(?))) ORDER BY id',(event_ids,lane_ids),16384)
        charges=[]
        for event in events:
            payload=json.loads(event['payload_json'])
            if event['entity_type']=='lane' and isinstance(payload,dict) and 'budget_event_id' in payload:
                charges.append({'event_id':event['id'],'lane_id':event['entity_id'],
                    'event_type':event['event_type'],'budget_event_id':payload['budget_event_id'],
                    'generation':payload.get('generation')})
        budget_events=rows(db,'SELECT * FROM events WHERE id IN (SELECT value FROM json_each(?)) ORDER BY id',
            (json.dumps(sorted({r['budget_event_id'] for r in charges if r['budget_event_id'] is not None})),))
        if {r['id'] for r in budget_events} != {r['budget_event_id'] for r in charges if r['budget_event_id'] is not None}:
            raise ValueError('retained lane charge lost its referenced budget event')
        sources=rows(db,'SELECT * FROM sources WHERE id IN (SELECT source_id FROM set_inventory WHERE set_code IN '
            '(SELECT value FROM json_each(?))) OR id IN (SELECT source_id FROM card_identities WHERE oracle_id IN '
            '(SELECT value FROM json_each(?))) OR id IN (SELECT source_id FROM candidate_sources WHERE candidate_id IN '
            '(SELECT value FROM json_each(?))) OR id IN (SELECT source_id FROM card_sets WHERE oracle_id IN '
            '(SELECT value FROM json_each(?))) ORDER BY id',(codes,oracles,candidate_ids,oracles))
        card_sets=rows(db,'SELECT * FROM card_sets WHERE oracle_id IN (SELECT value FROM json_each(?)) '
            'ORDER BY oracle_id,set_code,printing_id',(oracles,))
        artifacts=rows(db,'SELECT * FROM artifacts WHERE digest IN (SELECT bundle_digest FROM candidates WHERE id IN '
            '(SELECT value FROM json_each(?))) OR digest IN (SELECT report_digest FROM validations WHERE candidate_id IN '
            '(SELECT value FROM json_each(?))) ORDER BY digest',(candidate_ids,candidate_ids))
        card_rows=owned('job_cards')
        report=[]
        for identity in identities:
            oracle=identity['oracle_id']
            direct={r['id'] for r in jobs if r['id'] in original and (any(c.get('oracle_id')==oracle for c in json.loads(r['job_json'])['cards'])
                    or any(c['job_id']==r['id'] and c['oracle_id']==oracle for c in card_rows))}
            related=set(direct)
            while True:
                old=set(related)
                for row in worksets:
                    linked={row[k] for k in ('source_id','review_job_id','implementation_job_id')}-{None}
                    if related & linked:
                        related.update(linked)
                if related==old:
                    break
            cs=[r for r in candidates if r['job_id'] in related]
            reasons=[]
            if any(r['id'] in related and (r['status'] not in lanes.TERMINAL_JOBS|{'reviewed'} or
                    any(r[k] is not None for k in ('worker','lease_expires_at','validation_worker','validation_lease_expires_at'))) for r in jobs):
                reasons.append('unfinished or retained job ownership')
            if any(r['job_id'] in related and (not r['finished_at'] or r['stage'] not in store.TERMINAL_ATTEMPT_STATES) for r in attempts):
                reasons.append('unfinished or ambiguous attempt')
            cids={r['id'] for r in cs}
            if any(r['candidate_id'] in cids and not r['finished_at'] for r in validations):
                reasons.append('unfinished validation')
            if any(r['job_id'] in related and r['status'] in {'pending','queued','leased'} for r in refreshes):
                reasons.append('pending candidate refresh')
            related_keys={r['claim_key'] for r in claims if r['job_id'] in related}|{'oracle:'+oracle}
            related_keys.update('oracle:'+r['oracle_id'] for r in card_rows if r['job_id'] in related)
            if any(r['owner'] in related or r['claim_key'] in related_keys for r in reservations):
                reasons.append('retained reservation (no expiry inference)')
            if any(r['claim_key']=='oracle:'+oracle and r['job_id'] not in related for r in claims):
                reasons.append('Oracle claim belongs to another retained lineage')
            if any(r['dependency_id'] in related and r['job_id'] not in related and r['dependent_status'] not in lanes.TERMINAL_JOBS for r in dependencies):
                reasons.append('unfinished incoming dependent')
            owned_lanes={r['lane_id'] for r in members if r['job_id'] in related}
            if any(r['id'] in owned_lanes and (r['active_epoch_id'] or r['ready_build_id']) for r in lane_rows):
                reasons.append('lane epoch/build still owned')
            current_epochs={r['id'] for r in epochs if r['status'] not in {'completed','retired'}}
            if any(r['candidate_id'] in cids and r['epoch_id'] in current_epochs for r in selections):
                reasons.append('retained epoch selection needs publication/closure investigation')
            if any(not r['finished_at'] for r in builds if r['epoch_id'] in {e['epoch_id'] for e in selections if e['candidate_id'] in cids}):
                reasons.append('unfinished epoch build')
            proposed=any(r['status'] in {'verified','unverified'} and r['superseded_by'] is None for r in cs)
            classification='active-owner' if reasons else 'reusable-candidate-proposed' if proposed else 'investigation-only'
            report.append({'oracle_id':oracle,'classification':classification,'source_jobs':sorted(direct),
                'lineage_jobs':sorted(related),'candidate_ids':sorted(cids),'reasons':reasons or
                ['retained candidate requires existing bundle/tree/grant/base checks; no reuse verified' if proposed else 'retained history is evidence, not new execution authority']})
        spend=[{'attempt_id':r['id'],'job_id':r['job_id'],'state_digest':compact(r)['state_json'],
                'usage':json.loads(r['state_json']).get('usage')} for r in attempts]
        evidence={'identities':identities,'inventory':inventory,'sources':sources,'jobs':[compact(r) for r in jobs],
            'job_cards':card_rows,'card_sets':card_sets,'attempts':[compact(r) for r in attempts],'candidates':[compact(r) for r in candidates],
            'validations':[compact(r) for r in validations],'claims':claims,'reservations':reservations,
            'members':members,'lanes':[compact(r) for r in lane_rows],'dependencies':dependencies,
            'worksets':[r for r in worksets if r['source_id'] in ids],'epoch_selections':selections,
            'epochs':[compact(r) for r in epochs],'refreshes':[compact(r) for r in refreshes],
            'builds':[compact(r) for r in builds],'events':[compact(r) for r in events],'artifacts':artifacts,
            'candidate_sources':candidate_rows('candidate_sources'),'candidate_lifecycle':candidate_rows('candidate_lifecycle'),
            'candidate_paths':candidate_rows('candidate_paths'),'candidate_dependencies':candidate_rows('candidate_dependencies'),
            'candidate_replays':[compact(r) for r in candidate_rows('candidate_replays')],'spend':spend}
        evidence.update(budget_references=charges,budget_events=[compact(r) for r in budget_events])
        return {'contract':CONTRACT,'database':str(database),'snapshot':{'path':str(snapshot),'sha256':checksum},
            'sets':sets,'max_cards':max_cards,'evidence':evidence,'evidence_digest':staging.digest(evidence),
            'cards':report,'spend':usage.totals([r['usage'] for r in spend]),
            'authority':{'transfer':False,'retry':False,'candidate_reuse_verified':False,'budget_reset':False}}
