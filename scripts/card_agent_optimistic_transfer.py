"""Checked investigation handoff; preserve old rows, claims, attempts and spend."""

from contextlib import closing
import json
from pathlib import Path

import card_agent_optimistic as staging
import card_agent_optimistic_cutover as cutover
import card_agent_optimistic_frontier as frontier
import card_agent_optimistic_intake as intake
import card_agent_optimistic_transfer_plan as planning
import card_agent_store as store

CONTRACT='card-optimistic-investigation-transfer-v1'
INTENDED='optimistic-transfer-intended'
COMPLETED='optimistic-transfer-completed'
DISPOSITION='optimistic-investigation-disposed'


def disposition(value, plan):
    if (not isinstance(value,dict) or set(value) != {'plan_digest','decision','approved_by','reason','max_editor_attempts','authority'}
            or value['plan_digest'] != plan['plan_digest'] or value['decision'] != 'handoff-investigation'
            or type(value['max_editor_attempts']) is not int or not 1 <= value['max_editor_attempts'] <= 3
            or (value['authority'] is not None and (not isinstance(value['authority'],str) or not 1 <= len(value['authority']) <= 100))
            or any(not isinstance(value[k],str) or not 1 <= len(value[k].strip()) <= 2000 for k in ('approved_by','reason'))):
        raise ValueError('handoff requires explicit exact-plan investigation disposition and 1–3 new editor attempts per packet')


def lineage(db, jobs, oracles):
    encoded=json.dumps(sorted(jobs))
    def owned(table,field='job_id'):
        return [frontier.compact(r) for r in frontier.rows(db,
            f'SELECT * FROM {table} WHERE {field} IN (SELECT value FROM json_each(?)) ORDER BY rowid',(encoded,))]
    return {'jobs':owned('jobs','id'),'attempts':owned('attempts'),'claims':owned('claims'),
        'members':owned('lane_jobs'),'candidates':owned('candidates'),'job_cards':owned('job_cards'),
        'identities':frontier.rows(db,'SELECT * FROM card_identities WHERE oracle_id IN '
            '(SELECT value FROM json_each(?)) ORDER BY oracle_id',(json.dumps(sorted(oracles)),))}


def source_jobs(db, plan):
    selection=plan['selection']
    planning.require_quiescent_jobs(db,selection['lineage_jobs'])
    digests=sorted(r['digest'] for r in plan['artifact_records'])
    for digest in digests:
        planning.artifact(db,digest)
    return {**lineage(db,selection['lineage_jobs'],selection['oracle_ids']),
        'artifacts':frontier.rows(db,'SELECT * FROM artifacts WHERE digest IN (SELECT value FROM json_each(?)) ORDER BY digest',
            (json.dumps(digests),))}


def generated(db, plan):
    cfg=plan['destination']['config']
    chosen=set(plan['selection']['oracle_ids'])
    all_ids={r[0] for r in db.execute('SELECT oracle_id FROM card_identities')}
    inputs,possible,_=intake.packets.sources.catalog_pool(Path(cfg['repo']),cfg['base'],
        Path(plan['source']['snapshot']['path']),plan['source']['sets'],excluded_oracles=all_ids-chosen)
    jobs=[intake.packets.packet_identity(j) for j in possible.values()
          if {c['oracle_id'] for c in j['cards']} <= chosen]
    covered={c['oracle_id'] for j in jobs for c in j['cards']}
    unsupported=sorted(chosen-covered)
    invalid=[j['job_id'] for j in jobs if j['job_kind'] not in {'parsed-consumer','compiler-cluster'}
             or j['dependencies'] or j['claims']['serialized_boundaries']]
    if unsupported or invalid:
        return {'status':'route-required','unsupported_oracles':unsupported,'ineligible_packets':invalid,
            'route':'checked current-base foundation investigation/approval; no inherited foundation or schema grant'}
    if not 2 <= len(jobs) <= 4:
        return {'status':'route-required','packet_count':len(jobs),
            'route':'select a complete eligible 2–4 packet cohort; do not silently omit or split retained identities'}
    related=set(plan['selection']['lineage_jobs'])
    for job in jobs:
        for key,_ in store.job_requirement_rows(job):
            claim=db.execute('SELECT job_id FROM claims WHERE claim_key=?',(key,)).fetchone()
            if claim and claim[0] not in related:
                raise ValueError('generated grant overlaps an unrelated retained owner: '+key)
            if db.execute('SELECT 1 FROM owner_reservations WHERE claim_key=?',(key,)).fetchone():
                raise ValueError('generated grant overlaps a retained reservation: '+key)
    return {'status':'prepared','inputs':inputs,'jobs':jobs}


def scope(plan):
    """Discovery is broad; handoff authority binds only its complete selected lineage."""
    evidence=plan['evidence']
    jobs=set(plan['selection']['lineage_jobs'])
    cards=set(plan['selection']['oracle_ids'])
    attempts={r['id'] for r in evidence['attempts'] if r['job_id'] in jobs}
    candidates={r['id'] for r in evidence['candidates'] if r['job_id'] in jobs}
    epochs={r['epoch_id'] for r in evidence['epoch_selections'] if r['candidate_id'] in candidates}
    builds={r['id'] for r in evidence['builds'] if r['epoch_id'] in epochs}
    members=[r for r in evidence['members'] if r['job_id'] in jobs]
    generations={(r['lane_id'],r['generation']) for r in members}
    lanes={r['lane_id'] for r in members}
    keys={r['claim_key'] for r in evidence['claims'] if r['job_id'] in jobs}|{'oracle:'+v for v in cards}
    charges=[r for r in evidence['budget_references'] if (r['lane_id'],r['generation']) in generations]
    budget_ids={r['budget_event_id'] for r in charges}
    event_ids=jobs|attempts|candidates|builds
    refs={r['source_id'] for r in evidence['identities'] if r['oracle_id'] in cards}
    refs.update(r['source_id'] for r in evidence['inventory'])
    projected={
        'jobs':[r for r in evidence['jobs'] if r['id'] in jobs],
        'attempts':[r for r in evidence['attempts'] if r['job_id'] in jobs],
        'spend':[r for r in evidence['spend'] if r['attempt_id'] in attempts],
        'claims':[r for r in evidence['claims'] if r['job_id'] in jobs or r['claim_key'] in keys],
        'reservations':[r for r in evidence['reservations'] if r['owner'] in jobs or r['claim_key'] in keys],
        'identities':[r for r in evidence['identities'] if r['oracle_id'] in cards],
        'card_sets':[r for r in evidence['card_sets'] if r['oracle_id'] in cards],
        'job_cards':[r for r in evidence['job_cards'] if r['job_id'] in jobs],
        'members':members,
        'lanes':[{k:v for k,v in r.items() if k!='updated_at'} for r in evidence['lanes'] if r['id'] in lanes],
        'dependencies':[r for r in evidence['dependencies'] if r['job_id'] in jobs or r['dependency_id'] in jobs],
        'worksets':[r for r in evidence['worksets'] if r['source_id'] in jobs],
        'refreshes':[r for r in evidence['refreshes'] if r['job_id'] in jobs],
        'epoch_selections':[r for r in evidence['epoch_selections'] if r['candidate_id'] in candidates],
        'epochs':[r for r in evidence['epochs'] if r['id'] in epochs],
        'builds':[r for r in evidence['builds'] if r['id'] in builds],
        'sources':[r for r in evidence['sources'] if r['id'] in refs],
        'source_inventory':[{k:r[k] for k in ('set_code','source_id','source_digest')} for r in evidence['inventory']],
        'budget_references':charges,'budget_events':[r for r in evidence['budget_events'] if r['id'] in budget_ids],
        'events':[r for r in evidence['events'] if r['entity_type']!='lane' and r['entity_id'] in event_ids]}
    for name in ('candidates','validations','candidate_sources','candidate_lifecycle','candidate_paths','candidate_dependencies','candidate_replays'):
        projected[name]=[r for r in evidence[name] if (r['id'] in candidates if name=='candidates' else r['candidate_id'] in candidates)]
    return {'selection':plan['selection'],'approval':{k:v for k,v in plan['approval'].items() if k!='inventory_digest'},
        'destination':{'database':plan['destination']['database'],'config':{k:v for k,v in plan['destination']['config'].items() if k not in {'paused','capacity'}}},
        'source':{k:v for k,v in plan['source'].items() if k not in {'inventory_digest','inventory_limit'}},
        'evidence':projected,'proofs':plan['proofs'],'requirements':plan['requirements'],
        'artifact_records':plan['artifact_records'],'artifact_checks':plan['artifact_checks'],'draft_references':plan['draft_references']}


def prepare(plan, decision):
    if (plan.get('contract') != planning.CONTRACT or plan.get('plan_digest') !=
            staging.digest({k:v for k,v in plan.items() if k!='plan_digest'})):
        raise ValueError('transfer plan digest changed')
    disposition(decision,plan)
    if plan['status'] not in {'planned','requires-disposition'} or any(
            r['kind']!='new-disposition-required' for r in plan['requirements']):
        raise ValueError('active ownership, partial lineage or unverifiable evidence cannot be waived by disposition')
    with closing(intake.readonly(plan['legacy'])) as db, closing(intake.readonly(plan['destination']['database'])) as target:
        db.execute('PRAGMA query_only=ON')
        db.execute('BEGIN')
        target.execute('PRAGMA query_only=ON')
        target.execute('BEGIN')
        store.require_lease_authority(db,decision['authority'])
        inventory=frontier.plan(plan['legacy'],plan['source']['snapshot']['path'],plan['source']['sets'],
            max_cards=plan['source']['inventory_limit'],connection=db,oracle_ids=plan['selection']['oracle_ids'])
        approved={**plan['approval'],'inventory_digest':inventory['evidence_digest']}
        fresh=planning.plan(plan['legacy'],plan['destination']['database'],plan['source']['snapshot']['path'],
            plan['source']['sets'],approved,inventory_limit=plan['source']['inventory_limit'],connection=db,target_connection=target,
            frontier_oracles=plan['selection']['oracle_ids'])
        if scope(fresh)!=scope(plan):
            raise ValueError('selected transfer lineage changed before explicit disposition')
        selected=generated(db,plan)
        if selected['status']!='prepared':
            return {**selected,'plan_digest':plan['plan_digest'],'apply_authorized':False}
        history=source_jobs(db,plan)
    result={'contract':CONTRACT,'plan':plan,'disposition':decision,'lineage':history,
            'inputs':selected['inputs'],'jobs':selected['jobs'],'owner':plan['approval']['owner'],
            'database':plan['destination']['database'],'legacy':plan['legacy']}
    return {**result,'manifest_digest':staging.digest(result)}


def manifest_digest(value):
    return staging.digest({k:v for k,v in value.items() if k!='manifest_digest'})


def reservation(value):
    if 'reassessment' in value:
        from card_agent_optimistic_reassessment_transport import ADMISSION
        return ADMISSION.reservation(value)
    # The transferred packets were admitted already; their fence is re-derived, not re-judged.
    return {**cutover.reservation(value['legacy'],value['jobs'],value['owner'],admissions=None),
            'transfer_digest':value['manifest_digest']}


def pending(db, owner):
    rows=db.execute("SELECT payload_json FROM events WHERE entity_type='optimistic-canary' AND entity_id=? AND event_type=?",
                    (owner,INTENDED)).fetchall()
    if len(rows)>1:
        raise ValueError('duplicate retained handoff intent')
    return json.loads(rows[0][0]) if rows else None


def require_source(db, value):
    plan=value['plan']
    if source_jobs(db,plan) != value['lineage']:
        raise ValueError('transferred source jobs, attempts, claims or spend changed')


def require_fence(db, original):
    value=pending(db,original['owner'])
    if (not value or value.get('contract')!=CONTRACT or manifest_digest(value)!=original.get('transfer_digest')
            or value['manifest_digest']!=original['transfer_digest'] or reservation(value)!=original):
        raise ValueError('transferred fence lost its exact disposition/intent')
    disposition(value['disposition'],value['plan'])
    store.require_lease_authority(db,value['disposition']['authority'])
    retained=db.execute("SELECT payload_json FROM events WHERE entity_type='optimistic-canary' AND entity_id=? AND event_type=?",
                        (value['owner'],DISPOSITION)).fetchall()
    if len(retained)!=1 or json.loads(retained[0][0]) != {'manifest_digest':value['manifest_digest'],
            'disposition':value['disposition'],'source_plan_digest':value['plan']['plan_digest']}:
        raise ValueError('transfer disposition changed')
    require_source(db,value)
    if 'reassessment' in value:
        from card_agent_optimistic_reassessment_transport import ADMISSION
        ADMISSION.require_retained(db,value)
    for oracle in original['cards']:
        key='oracle:'+oracle
        expected=next((r for r in value['lineage']['claims'] if r['claim_key']==key),None)
        actual=db.execute('SELECT * FROM claims WHERE claim_key=?',(key,)).fetchone()
        if (dict(actual) if actual else None)!=expected:
            raise ValueError('transferred Oracle tombstone ownership changed')
    return value


def blocked_job(db, identity):
    if db.execute("SELECT 1 FROM events e,json_each(e.payload_json,'$.migration.plan.overlaps') j "
        "WHERE e.entity_type='optimistic-canary' AND e.event_type=? "
        "AND json_extract(j.value,'$.owner')=? LIMIT 1", (INTENDED, identity)).fetchone():
        return True
    return db.execute("SELECT 1 FROM events e,json_each(e.payload_json,'$.plan.selection.lineage_jobs') j "
        "WHERE e.entity_type='optimistic-canary' AND e.event_type=? AND j.value=? LIMIT 1",(INTENDED,identity)).fetchone() is not None


def completion(value):
    return {'manifest_digest':value['manifest_digest'],'owner':value['owner'],
            'jobs':{j['job_id']:staging.digest(j) for j in value['jobs']},
            'base':value['plan']['destination']['config']['base'],'source_digest':value['inputs']['source_digest'],
            'max_editor_attempts':value['disposition']['max_editor_attempts']}


def require_admitted(db, value):
    result=completion(value)
    rows=db.execute("SELECT payload FROM history WHERE kind=? AND json_extract(payload,'$.manifest_digest')=?",
                    (COMPLETED,value['manifest_digest'])).fetchall()
    if len(rows)!=1 or json.loads(rows[0][0])!=result:
        raise ValueError('transfer completion lost exact staging evidence')
    for job in value['jobs']:
        row=db.execute('SELECT job,digest FROM packets WHERE id=?',(job['job_id'],)).fetchone()
        if not row or row['digest']!=staging.digest(job) or json.loads(row['job'])!=job:
            raise ValueError('transfer completion assignment changed')


def apply(database, value):
    if (value.get('contract')!=CONTRACT or value.get('manifest_digest')!=manifest_digest(value)
            or value.get('database')!=str(Path(database).resolve())):
        raise ValueError('handoff manifest belongs to another contract/database or changed')
    disposition(value['disposition'],value['plan'])
    legacy=Path(value['legacy'])
    if not legacy.is_file() or not Path(database).is_file() or legacy.resolve()==Path(database).resolve():
        raise ValueError('handoff requires distinct existing coordinators')
    fence=reservation(value)
    with closing(store.connect(legacy)) as db,closing(staging.connect(database)) as target:
        try:
            db.execute('BEGIN IMMEDIATE')
            target.execute('BEGIN IMMEDIATE')
            store.require_lease_authority(db,value['disposition']['authority'])
            saved=pending(db,value['owner'])
            if saved is not None and saved!=value:
                raise ValueError('handoff owner already spent a different exact intent')
            if saved is None:
                # prepare uses independent readers only; the legacy writer prevents source mutation.
                if 'reassessment' in value:
                    from card_agent_optimistic_reassessment_transport import ADMISSION
                    fresh = ADMISSION.regenerate(value)
                else:
                    fresh = prepare(value['plan'],value['disposition'])
                if fresh != value:
                    raise ValueError('handoff generation or retained history changed')
                if store.leasing_paused(db) or staging.config(target)['paused']:
                    return {'status':'held','reason':'global or staging intake paused'}
                intake.require_room(target,value['jobs'])
                keys = fence.get('exclusive_keys', ['oracle:'+oracle for oracle in fence['cards']])
                for key in keys:
                    if db.execute('SELECT 1 FROM owner_reservations WHERE claim_key=?',(key,)).fetchone():
                        raise ValueError('handoff Oracle already reserved')
                stamp=store.now()
                for key in keys:
                    db.execute('INSERT INTO owner_reservations VALUES(?,?,?,NULL,?,?)',
                        (key,value['owner'],cutover.CONTRACT+':'+staging.digest(fence),stamp,stamp))
                store.record_event(db,'optimistic-canary',value['owner'],DISPOSITION,
                    {'manifest_digest':value['manifest_digest'],'disposition':value['disposition'],
                     'source_plan_digest':value['plan']['plan_digest']})
                store.record_event(db,'optimistic-canary',value['owner'],INTENDED,value)
                store.record_event(db,'optimistic-canary',value['owner'],'canary-reserved',fence)
            cutover.require(db,fence)
            db.commit()  # Original jobs/tombstones/spend stay intact; disposition cannot be refunded.
            target.rollback()
            db.execute('BEGIN IMMEDIATE')
            target.execute('BEGIN IMMEDIATE')
            cutover.require(db,fence)
            result=completion(value)
            old=target.execute("SELECT payload FROM history WHERE kind=? AND json_extract(payload,'$.manifest_digest')=?",
                               (COMPLETED,value['manifest_digest'])).fetchone()
            if old:
                require_admitted(target,value)
                prior=intake.prior(db,value['owner'],COMPLETED)
                if prior is not None and prior!=result:
                    raise ValueError('legacy transfer completion changed')
                if prior is None:
                    store.record_event(db,'optimistic-canary',value['owner'],COMPLETED,result)
                db.commit()
                return {'status':'already-admitted',**result}
            if store.leasing_paused(db) or staging.config(target)['paused']:
                return {'status':'held','reason':'spent transfer intent retained while intake paused'}
            if any(staging.config(target)[k]!=value['plan']['destination']['config'][k] for k in ('policy','repo','base')):
                raise ValueError('spent transfer retained; destination boundary changed')
            intake.require_room(target,value['jobs'])
            for job in value['jobs']:
                staging.admit_in_transaction(target,job)
            staging.record(target,'legacy-canary-fence',fence)
            staging.record(target,COMPLETED,result)
            target.commit()
            store.record_event(db,'optimistic-canary',value['owner'],COMPLETED,result)
            db.commit()
            return {'status':'admitted',**result}
        finally:
            target.rollback()
            db.rollback()


def approved(db, identity, job, digest):
    records=[json.loads(r[0]) for r in db.execute('SELECT payload FROM history WHERE kind=?',(COMPLETED,))]
    matches=[v for v in records if v['jobs'].get(identity)==digest]
    if not matches:
        return None
    if len(matches)!=1:
        raise ValueError('duplicate transferred assignment approval')
    result=matches[0]
    fences=[json.loads(r[0]) for r in db.execute("SELECT payload FROM history WHERE kind='legacy-canary-fence' ORDER BY id DESC")]
    fence=next((f for f in fences if identity in f['jobs']),None)
    if not fence or not fence.get('transfer_digest'):
        raise ValueError('transferred assignment lacks its exact fence')
    with closing(intake.readonly(fence['database'])) as legacy:
        cutover.require(legacy,fence)
        value=require_fence(legacy,fence.get('reservation',fence))
        if (completion(value)!=result or intake.prior(legacy,value['owner'],COMPLETED)!=result
                or job not in value['jobs'] or value['database']!=str(Path(db.execute('PRAGMA database_list').fetchone()[2]).resolve())):
            raise ValueError('transferred assignment admission changed')
    return result


def editor_limit(db, identity, default):
    fences=[json.loads(r[0]) for r in db.execute("SELECT payload FROM history WHERE kind='legacy-canary-fence' ORDER BY id DESC")]
    fence=next((v for v in fences if identity in v['jobs']),None)
    if not fence or 'transfer_digest' not in fence:
        return default
    row=db.execute('SELECT job,digest FROM packets WHERE id=?',(identity,)).fetchone()
    value=approved(db,identity,json.loads(row['job']),row['digest'])
    if value is None:
        raise ValueError('transferred editor lost its immutable admission budget')
    return min(default,value['max_editor_attempts'])
