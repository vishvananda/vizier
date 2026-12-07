"""Reserve supplemental vocabulary proof authority, never card acceptance.

Only the legacy ledger writes authority and its semantic-hash reservation.
The staging request remains immutable evidence. Rechecks reject a moved source,
changed grant, or superseded batch before any later proof may use this authority.
"""
from contextlib import closing
import json
from pathlib import Path

import card_agent_characterization as characterization
import card_agent_optimistic as staging
import card_agent_optimistic_cutover as cutover
import card_agent_optimistic_handoff as handoff
import card_agent_optimistic_intake as intake
import card_agent_optimistic_proof_compose as composed
import card_agent_optimistic_proof_prepare as preparation
import card_agent_optimistic_vocabulary_scope as scope
import card_agent_store as store

CONTRACT = 'card-optimistic-vocabulary-authority-v1'
EVENT = 'vocabulary-authority-admitted'
CLAIM = 'serialization:semantic-hash'


def request(database, batch, event_id):
    """Recompute the evidence, not the retained success flags."""
    with closing(intake.readonly(database)) as db:
        db.execute('BEGIN')
        row = db.execute("SELECT payload FROM history WHERE id=? AND kind='vocabulary-authority-request-prepared'",
                         (event_id,)).fetchone()
        if not row:
            raise ValueError('missing checked vocabulary authority request')
        saved = json.loads(row[0])
        handoff.retained(saved['artifact'])
        if (saved['batch'] != batch or json.loads(Path(saved['artifact']['path']).read_bytes()) !=
                {k:v for k,v in saved.items() if k!='artifact'}):
            raise ValueError('vocabulary request differs from exact retained history')
        raw = db.execute('SELECT payload FROM history WHERE id=? AND kind=?',
                         (saved['composition_event'],composed.PREFIX+'-completed')).fetchone()
        if not raw:
            raise ValueError('request lost completed composition')
        result = json.loads(raw[0])
        handoff.retained(result['artifact'])
        if (result['batch'] != batch or saved['composition_artifact'] != result['artifact']
                or json.loads(Path(result['artifact']['path']).read_bytes()) != {k:v for k,v in result.items() if k!='artifact'}):
            raise ValueError('request composition history changed')
        source = preparation.verify(database,batch,saved['preparation_event'],historical=True)
        directories, checksums, events = composed.anchors(db,batch,source,[v['event'] for v in result['exports']])
        context = {**{k:source[k] for k in ('base_commit','source_commit','proposal_commit')},'receipt_anchors':checksums}
        if (result['preparation_event'] != saved['preparation_event'] or result['exports'] != events
                or result['context'] != context or saved['context'] != context or result['packets'] != source['packets']):
            raise ValueError('request differs from prepared source and export lineage')
        repo = Path(source['source'])
        proposal = json.loads(Path(source['proposal']['path']).read_bytes())
        report = json.loads((Path(directories['vocabulary'])/'vocabulary-diagnostic.json').read_bytes())
        owned = scope.additions(report,proposal['manifest'])
        if saved['scope'] != owned:
            raise ValueError('request vocabulary differs from owned card additions')
        baseline = characterization.baseline_value(characterization.blob(repo,source['base_commit'],characterization.BASELINE))
        fixtures = [p for c in baseline['cases'] for p in (c['case'],str(Path(c['case']).with_suffix('.check')))]
        characterization.require_proof_sources(repo,source['base_commit'],source['source_commit'],fixtures)
        trace_index=scope.reports.describe(Path(directories['trace-source'])/'trace-index.json')
        # The byte comparison is CPU-heavy. Do not hold a staging read lock
        # through it; recheck the exact source and ownership afterward.
        db.commit()
        if composed.composition.compose(repo,directories,context) != result['result']:
            raise ValueError('recomputed vocabulary composition changed')
        handoff.retained(trace_index)
        if preparation.verify(database,batch,saved['preparation_event'],historical=True)!=source:
            raise ValueError('vocabulary source changed during composition')
        fences = [json.loads(r[0]) for r in db.execute("SELECT payload FROM history WHERE kind='legacy-canary-fence' ORDER BY id DESC")]
        selected = []
        for packet in proposal['manifest']['packets']:
            job = packet['job']
            fence = next((f for f in fences if f['jobs'].get(job['job_id'])==staging.digest(job)),None)
            if fence is None:
                raise ValueError('vocabulary admission requires the exact live card fence')
            selected.append(fence)
        return {'request_event':event_id,'request_artifact':saved['artifact'],'source':source,
                'context':context,'scope':owned,'fences':selected,
                'trace_index':trace_index}


def plan(legacy, database, batch, request_event):
    legacy, database = Path(legacy).resolve(), Path(database).resolve()
    if legacy == database or not legacy.is_file() or not database.is_file():
        raise ValueError('distinct existing coordinators required')
    checked = request(database,batch,request_event)
    if any(Path(f['database']).resolve()!=legacy for f in checked['fences']):
        raise ValueError('request belongs to another legacy coordinator')
    with closing(intake.readonly(legacy)) as db:
        authority = db.execute('SELECT lease_authority FROM queue_control WHERE singleton=1').fetchone()[0]
        for fence in checked['fences']:
            cutover.require(db,fence)
    if not authority:
        raise ValueError('supplemental vocabulary authority requires an active queue owner')
    value = {'contract':CONTRACT,'legacy':str(legacy),'database':str(database),'batch':batch,
             'authority':authority,'owner':'optimistic-vocabulary-'+batch,'claim':CLAIM,
             'evidence':checked,'acceptance':False}
    return {**value,'plan_digest':staging.digest(value)}


def approval(value, decision):
    if (not isinstance(decision,dict) or set(decision)!={'plan_digest','authority','approved_by','reason','strategy'}
            or decision['plan_digest']!=value['plan_digest'] or decision['authority']!=value['authority']
            or decision['strategy']!='additive-card-vocabulary-retain-pinned-engine'
            or any(not isinstance(decision[k],str) or not 1<=len(decision[k].strip())<=2000 for k in ('approved_by','reason'))):
        raise ValueError('exact-plan explicit vocabulary compatibility decision required')


def admit(value, decision):
    """Reserve proof authority atomically; no staging status or retry changes."""
    if (value.get('contract')!=CONTRACT or value.get('plan_digest')!=staging.digest({k:v for k,v in value.items() if k!='plan_digest'})):
        raise ValueError('vocabulary plan digest changed')
    approval(value,decision)
    if not Path(value['legacy']).is_file() or not Path(value['database']).is_file():
        raise ValueError('vocabulary authority coordinators are unavailable')
    binding={'plan':value,'decision':decision}
    with closing(store.connect(Path(value['legacy']))) as db,db:
        db.execute('BEGIN IMMEDIATE')
        if plan(value['legacy'],value['database'],value['batch'],value['evidence']['request_event'])!=value:
            raise ValueError('vocabulary source or authority changed before admission')
        with closing(intake.readonly(value['database'])) as target:
            row=target.execute('SELECT status FROM batches WHERE id=?',(value['batch'],)).fetchone()
            if store.leasing_paused(db) or staging.config(target)['paused'] or not row or row[0] not in {'review-required','validation-failed'}:
                raise ValueError('vocabulary admission requires an unpaused idle sealed batch')
        prior=db.execute('SELECT payload_json FROM events WHERE entity_type=? AND entity_id=? AND event_type=?',
                         ('optimistic-vocabulary',value['batch'],EVENT)).fetchall()
        if prior:
            if len(prior)!=1 or json.loads(prior[0][0])!=binding:
                raise ValueError('vocabulary admission is immutable')
            require_claim(db,binding)
            return {'status':'already-admitted','binding':binding}
        if (db.execute('SELECT 1 FROM claims WHERE claim_key=?',(CLAIM,)).fetchone()
                or db.execute('SELECT 1 FROM owner_reservations WHERE claim_key=?',(CLAIM,)).fetchone()):
            raise ValueError('semantic-hash has an existing owner; retain the vocabulary request')
        stamp=store.now()
        db.execute('INSERT INTO owner_reservations(claim_key,owner,reason,expires_epoch,created_at,updated_at) VALUES(?,?,?,NULL,?,?)',
                   (CLAIM,value['owner'],CONTRACT+':'+staging.digest(binding),stamp,stamp))
        store.record_event(db,'optimistic-vocabulary',value['batch'],EVENT,binding)
    return {'status':'admitted','binding':binding}


def require_claim(db, binding):
    value=binding['plan']
    row=db.execute('SELECT owner,reason,expires_epoch FROM owner_reservations WHERE claim_key=?',(CLAIM,)).fetchone()
    if (not row or row['owner']!=value['owner'] or row['expires_epoch'] is not None
            or row['reason']!=CONTRACT+':'+staging.digest(binding)
            or db.execute('SELECT 1 FROM claims WHERE claim_key=?',(CLAIM,)).fetchone()
            or db.execute('SELECT lease_authority FROM queue_control WHERE singleton=1').fetchone()[0]!=value['authority']):
        raise ValueError('supplemental vocabulary ownership changed')


def resolve(database,batch):
    """Resolve the host's admission; a candidate JSON file cannot mint it."""
    with closing(intake.readonly(database)) as target:
        row=target.execute('SELECT status,manifest FROM batches WHERE id=?',(batch,)).fetchone()
        if not row:
            raise ValueError('unknown vocabulary batch')
        manifest=json.loads(row['manifest'])
        fences=[json.loads(r[0]) for r in target.execute("SELECT payload FROM history WHERE kind='legacy-canary-fence' ORDER BY id DESC")]
        if not fences:
            return None
        members={p['job']['job_id'] for p in manifest['packets']}
        databases={f['database'] for f in fences if members.intersection(f['jobs'])}
        if not databases:
            return None
        if len(databases)!=1:
            raise ValueError('ambiguous vocabulary authority coordinator')
        legacy=next(iter(databases))
    with closing(intake.readonly(legacy)) as db:
        entries=db.execute('SELECT payload_json FROM events WHERE entity_type=? AND entity_id=? AND event_type=?',
                           ('optimistic-vocabulary',batch,EVENT)).fetchall()
        if not entries:
            return None
        if len(entries)!=1:
            raise ValueError('duplicate vocabulary admission')
        binding=json.loads(entries[0][0]); value=binding['plan']
        if (value['contract']!=CONTRACT or value['batch']!=batch or value['legacy']!=str(Path(legacy).resolve())
                or value['database']!=str(Path(database).resolve())
                or value['claim']!=CLAIM or value['owner']!='optimistic-vocabulary-'+batch or value['acceptance'] is not False
                or value['plan_digest']!=staging.digest({k:v for k,v in value.items() if k!='plan_digest'})):
            raise ValueError('retained vocabulary admission binding changed')
        approval(value,binding['decision'])
        evidence=request(database,batch,value['evidence']['request_event'])
        if evidence!=value['evidence']:
            raise ValueError('retained vocabulary evidence changed')
        released=db.execute("SELECT payload_json FROM events WHERE entity_type='optimistic-vocabulary' AND entity_id=? AND event_type='vocabulary-authority-released'",(batch,)).fetchall()
        if released:
            with closing(intake.readonly(database)) as target:
                settlements=target.execute("SELECT payload FROM history WHERE kind='batch-settled' AND json_extract(payload,'$.batch')=?",(batch,)).fetchall()
            if (len(released)!=1 or row['status']!='settled'
                    or len(settlements)!=1 or json.loads(released[0][0])!={
                        'authority_digest':staging.digest(binding),
                        'publication':json.loads(settlements[0][0])['publication']}):
                raise ValueError('vocabulary authority release lacks its exact settlement')
        else:
            require_claim(db,binding)
        if row['status']!='settled':
            for fence in evidence['fences']:
                cutover.require(db,fence)
        return binding


def release_settled(owner, target, settled):
    """Called inside the existing verified settlement transaction and replay."""
    row=target.execute('SELECT status,receipt FROM batches WHERE id=?',(settled['batch'],)).fetchone()
    vocabulary=json.loads(row['receipt']).get('vocabulary') if row else None
    if vocabulary is None:
        return
    binding=vocabulary['authority']
    prior=target.execute("SELECT payload FROM history WHERE kind='batch-settled' AND json_extract(payload,'$.batch')=?",(settled['batch'],)).fetchall()
    if not owner.in_transaction or not target.in_transaction or row['status']!='settled' or len(prior)!=1 or json.loads(prior[0][0])!=settled:
        raise ValueError('vocabulary release requires exact checked settlement')
    from card_agent_optimistic_publication import verify_bound_receipt
    if verify_bound_receipt(settled['binding'],settled['ledger']) is None:
        raise ValueError('vocabulary release lacks durable publication')
    value={'authority_digest':staging.digest(binding),'publication':settled['publication']}
    old=owner.execute("SELECT payload_json FROM events WHERE entity_type='optimistic-vocabulary' AND entity_id=? AND event_type='vocabulary-authority-released'",(settled['batch'],)).fetchall()
    if old:
        if len(old)!=1 or json.loads(old[0][0])!=value:
            raise ValueError('vocabulary release changed')
        return
    require_claim(owner,binding)
    owner.execute('DELETE FROM owner_reservations WHERE claim_key=? AND owner=?',(CLAIM,binding['plan']['owner']))
    store.record_event(owner,'optimistic-vocabulary',settled['batch'],'vocabulary-authority-released',value)
