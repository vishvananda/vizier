"""Explicit retained-frontier handoff planning; no apply or acceptance authority."""

from contextlib import closing, nullcontext
import json
from pathlib import Path
import re

import card_agent_optimistic as staging
import card_agent_optimistic_frontier as frontier
import card_agent_optimistic_intake as intake
import card_agent_lane_retirement as retirement
import card_agent_workset_settlement as settlement
from card_agent_epoch_checkpoint import artifact
from card_agent_epoch_repair import require_quiescent_jobs

CONTRACT='card-optimistic-retained-transfer-plan-v1'


def approval(value):
    fields={'inventory_digest','oracle_ids','source_jobs','max_cards','max_source_jobs','owner','approved_by','reason'}
    if not isinstance(value,dict) or set(value) != fields:
        raise ValueError('transfer planning requires exact inventory, chosen identities/jobs, bounds, owner, approver and reason')
    for key,maximum in (('oracle_ids',16),('source_jobs',128)):
        entries=value[key]
        if (not isinstance(entries,list) or not 1 <= len(entries) <= maximum
                or any(not isinstance(v,str) or not v for v in entries) or sorted(set(entries)) != entries):
            raise ValueError('transfer selection must be sorted, unique and bounded: '+key)
    if (type(value['max_cards']) is not int or not len(value['oracle_ids']) <= value['max_cards'] <= 16
            or type(value['max_source_jobs']) is not int or not len(value['source_jobs']) <= value['max_source_jobs'] <= 128
            or not isinstance(value['inventory_digest'],str) or not re.fullmatch('[0-9a-f]{64}',value['inventory_digest'])
            or not isinstance(value['owner'],str) or not re.fullmatch('optimistic-canary-[a-z0-9-]{1,64}',value['owner'])):
        raise ValueError('transfer planning bounds, inventory digest or target owner are invalid')
    if any(not isinstance(value[k],str) or not 1 <= len(value[k].strip()) <= 2000 for k in ('approved_by','reason')):
        raise ValueError('transfer planning requires explicit approver and reason')


def retained_proofs(db, evidence, selected_jobs):
    """Existing checks are useful evidence, not the only future disposition path."""
    proofs,covered,invalid=[],set(),[]
    for workset in evidence['worksets']:
        ids={workset[k] for k in ('source_id','review_job_id','implementation_job_id')}-{None}
        if not ids & selected_jobs or not workset['implementation_job_id']:
            continue
        event=db.execute("SELECT id FROM events WHERE entity_type='workset' AND entity_id=? AND event_type=?",
                         (workset['source_id'],settlement.EVENT)).fetchone()
        if not event:
            continue
        member=next((r for r in evidence['members'] if r['job_id']==workset['source_id']),None)
        lane=next((r for r in evidence['lanes'] if member and r['id']==member['lane_id']),None)
        try:
            if not lane:
                raise ValueError('settlement lost exact lane membership')
            value=settlement.retained(db,workset['source_id'],owner=lane['authority'],
                base=workset['base_commit'],lane_id=lane['id'],generation=member['generation'])
            if value is None:
                raise ValueError('recorded settlement no longer verifies')
            proofs.append({'kind':'workset-settlement','event_id':event[0],
                           'digest':staging.digest(value),'jobs':sorted(ids)})
            covered.update(ids)
        except (ValueError,OSError,KeyError) as error:
            invalid.append({'kind':'existing-settlement-invalid','source_id':workset['source_id'],'reason':str(error)[:1000]})
    for row in db.execute("SELECT id,entity_id,payload_json FROM events WHERE event_type=? AND entity_type='lane' ORDER BY id",(retirement.APPLIED,)):
        event=json.loads(row['payload_json'])
        if row['entity_id'] not in {r['lane_id'] for r in evidence['members'] if r['job_id'] in selected_jobs}:
            continue
        try:
            value=retirement.retained_audit(db,event['retirement_digest'])
            saved=json.loads(artifact(db,value['snapshot_digest']).read_text())
            ids={r['id'] for r in saved['jobs']}
            if not ids & selected_jobs:
                continue
            for old in saved['attempts']:
                current=db.execute('SELECT * FROM attempts WHERE id=?',(old['id'],)).fetchone()
                if current is None or retirement.compact(current) != old:
                    raise ValueError('retired source attempt history changed')
            proofs.append({'kind':'lane-retirement','event_id':row['id'],
                           'digest':event['retirement_digest'],'jobs':sorted(ids)})
            covered.update(ids)
        except (ValueError,OSError,KeyError) as error:
            invalid.append({'kind':'existing-retirement-invalid','event_id':row['id'],'reason':str(error)[:1000]})
    return proofs,covered,invalid


def draft_references(db, selected_jobs):
    """Bind retained checkpoint bytes, without exporting their private content."""
    rows=frontier.rows(db,"SELECT e.* FROM events e JOIN attempts a ON e.entity_type='attempt' AND e.entity_id=a.id "
        "WHERE e.event_type='draft-retained' AND a.job_id IN (SELECT value FROM json_each(?)) ORDER BY e.id",
        (json.dumps(sorted(selected_jobs)),))
    result=[]
    for row in rows:
        value=json.loads(row['payload_json'])
        digest=value.get('digest')
        if not isinstance(digest,str) or not re.fullmatch('[0-9a-f]{64}',digest):
            raise ValueError('retained draft lost its exact checkpoint artifact digest')
        result.append({'event_id':row['id'],'attempt_id':row['entity_id'],'digest':digest})
    return result


def plan(legacy, database, snapshot, sets, value, *, inventory_limit=128, connection=None, target_connection=None, frontier_oracles=None):
    approval(value)
    legacy,database=Path(legacy).resolve(),Path(database).resolve()
    if legacy==database:
        raise ValueError('transfer requires distinct legacy and staging coordinators')
    with (closing(intake.readonly(legacy)) if connection is None else nullcontext(connection)) as db, \
            (closing(intake.readonly(database)) if target_connection is None else nullcontext(target_connection)) as target:
        if connection is None:
            db.execute('PRAGMA query_only=ON')
            db.execute('BEGIN')
        if target_connection is None:
            target.execute('PRAGMA query_only=ON')
            target.execute('BEGIN')
        elif (not target.in_transaction or target.execute('PRAGMA query_only').fetchone()[0]!=1 or
                Path(target.execute('PRAGMA database_list').fetchone()[2]).resolve()!=database):
            raise ValueError('transfer target requires exact query-only read transaction')
        inventory=frontier.plan(legacy,snapshot,sets,max_cards=inventory_limit,connection=db,oracle_ids=frontier_oracles)
        if inventory['evidence_digest'] != value['inventory_digest']:
            raise ValueError('retained inventory changed since explicit planning approval')
        cards={r['oracle_id']:r for r in inventory['cards']}
        if not set(value['oracle_ids']) <= cards.keys():
            raise ValueError('selection is not in the exact retained frontier')
        selected=[cards[key] for key in value['oracle_ids']]
        sources=sorted({key for r in selected for key in r['source_jobs']})
        if sources != value['source_jobs']:
            raise ValueError('selected identities differ from the exact approved source jobs')
        related={key for r in selected for key in r['lineage_jobs']}
        if len(related) > value['max_source_jobs']:
            raise ValueError('retained source/review/implementation lineage exceeds approved job bound')
        evidence=inventory['evidence']
        requirements=[]
        for card in selected:
            if card['classification']=='active-owner':
                requirements.append({'kind':'active-owner','oracle_id':card['oracle_id'],'reasons':card['reasons']})
        peers=[r['oracle_id'] for r in inventory['cards'] if set(r['lineage_jobs']) & related
               and r['oracle_id'] not in value['oracle_ids']]
        if peers:
            requirements.append({'kind':'partial-retained-lineage','oracle_ids':peers,
                                 'reason':'select the complete nonverified source-job lineage or obtain an explicit partition disposition'})
        try:
            require_quiescent_jobs(db,related)
        except ValueError as error:
            requirements.append({'kind':'source-not-quiescent','reason':str(error)[:1000]})
        proofs,covered,invalid=retained_proofs(db,evidence,related)
        requirements.extend(invalid)
        pending=sorted(related-covered)
        if pending:
            requirements.append({'kind':'new-disposition-required','jobs':pending,
                'reason':'historical investigation lacks applicable checked closure; exact quiescent history may receive a new explicit disposition, never infer it from terminal labels'})
        if db.execute("SELECT 1 FROM events WHERE entity_type='optimistic-canary' AND entity_id=? LIMIT 1",(value['owner'],)).fetchone():
            requirements.append({'kind':'owner-already-used','owner':value['owner']})
        cfg=dict(staging.config(target))
        drafts=draft_references(db,related)
        selected_artifacts={r['bundle_digest'] for r in evidence['candidates'] if r['job_id'] in related}
        selected_artifacts.update(r['digest'] for r in drafts)
        selected_artifacts.update(r['report_digest'] for r in evidence['validations']
            if r['candidate_id'] in {c['id'] for c in evidence['candidates'] if c['job_id'] in related} and r['report_digest'])
        artifact_checks=[]
        for digest in sorted(selected_artifacts):
            try:
                artifact(db,digest)
                artifact_checks.append({'digest':digest,'status':'bytes-verified'})
            except (ValueError,OSError) as error:
                requirements.append({'kind':'artifact-recovery-required','digest':digest,'reason':str(error)[:1000]})
        blocked=any(r['kind']!='new-disposition-required' for r in requirements)
        result={'contract':CONTRACT,'status':'blocked' if blocked else 'requires-disposition' if pending else 'planned',
            'approval':value,'legacy':str(legacy),'destination':{'database':str(database),'config':cfg},
            'source':{'snapshot':inventory['snapshot'],'sets':sets,'inventory_limit':inventory_limit,
                      'inventory_digest':inventory['evidence_digest']},
            'selection':{'oracle_ids':value['oracle_ids'],'source_jobs':sources,'lineage_jobs':sorted(related)},
            'evidence':evidence,'proofs':proofs,'draft_references':drafts,'artifact_checks':artifact_checks,
            'artifact_records':frontier.rows(db,'SELECT * FROM artifacts WHERE digest IN (SELECT value FROM json_each(?)) ORDER BY digest',
                (json.dumps(sorted(selected_artifacts)),)), 'requirements':requirements,
            'authority':{'apply':False,'claim_release':False,'retry':False,'candidate_acceptance':False,
                         'foundation_grant':False,'budget_reset':False},
            'future_apply_requires':['recheck exact plan and original budget/attempt/spend references',
                'checked disposition for every chosen source lineage; retain original Oracle tombstones',
                'new generated current-base assignments and explicit execution budget; no inherited foundation grants',
                'exact logical ownership transfer and dual-ledger intent before admission']}
        return {**result,'plan_digest':staging.digest(result)}
