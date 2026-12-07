#!/usr/bin/env python3
"""Opt-in overlapping card edits and mandatory exact-tree consolidation.

Use a NEW local staging SQLite file, never the live coordinator. Existing card
workers and schemas remain unchanged. Run distinct packets concurrently with
separate run commands; each retains its own worktree and model attempt.
"""

import argparse
from contextlib import closing
import json
from pathlib import Path

import card_agent_optimistic as staging
import card_agent_optimistic_execution as execution
import card_agent_optimistic_cutover as cutover
import card_agent_optimistic_remote_review as remote_review
import card_agent_optimistic_handoff as handoff
import card_agent_optimistic_publication as publication
import card_agent_optimistic_retarget as retarget


def batch_status(db,row):
    manifest = json.loads(row['manifest'])
    kind,_ = retarget.transition(db,manifest)
    return {**{k:row[k] for k in ('id','status','worktree')},
            'packets':[p['job']['job_id'] for p in manifest['packets']],
            'scope_predecessor':manifest['scope_amendment']['prior_batch'] if kind == 'consolidation-scope-amended' else None,
            'target_predecessor':manifest[retarget.KEY]['prior_batch'] if kind == retarget.EVENT else None,
            'drop_predecessor':manifest[retarget.drop.KEY]['prior_batch'] if kind == retarget.drop.EVENT else None}


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--database',type=Path,required=True)
    sub=parser.add_subparsers(dest='command',required=True)
    init=sub.add_parser('init');init.add_argument('--repo',type=Path,required=True);init.add_argument('--base',required=True);init.add_argument('--capacity',type=int,default=16)
    admit=sub.add_parser('admit');admit.add_argument('job',type=Path)
    reserve=sub.add_parser('reserve-canary');reserve.add_argument('--legacy-database',type=Path,required=True);reserve.add_argument('--owner',required=True);reserve.add_argument('jobs',type=Path,nargs='+')
    reserved=sub.add_parser('admit-reserved');reserved.add_argument('--legacy-database',type=Path,required=True);reserved.add_argument('--owner',required=True);reserved.add_argument('job',type=Path)
    successor=sub.add_parser('supersede');successor.add_argument('predecessor');successor.add_argument('job',type=Path);successor.add_argument('--reason',required=True);successor.add_argument('--resume-draft',action='store_true');successor.add_argument('--directory',type=Path)
    retry=sub.add_parser('retry');retry.add_argument('kind',choices=['editor','packet-review','validation','review']);retry.add_argument('identity');retry.add_argument('--reason',required=True);retry.add_argument('--resume-draft',action='store_true');retry.add_argument('--repair-with-model',action='store_true')
    run=sub.add_parser('run');run.add_argument('packet');run.add_argument('--directory',type=Path,required=True)
    handoff_draft=sub.add_parser('handoff-draft');handoff_draft.add_argument('packet');handoff_draft.add_argument('--directory',type=Path,required=True)
    candidate=sub.add_parser('candidate');candidate.add_argument('packet');candidate.add_argument('artifact',type=Path)
    freeze=sub.add_parser('freeze');freeze.add_argument('packets',nargs='+');freeze.add_argument('--target',required=True);freeze.add_argument('--worktree',type=Path,required=True)
    prepare=sub.add_parser('prepare');prepare.add_argument('batch')
    seal=sub.add_parser('seal');seal.add_argument('batch');seal.add_argument('report',type=Path)
    amend=sub.add_parser('scope-amend');amend.add_argument('batch');amend.add_argument('request',type=Path);amend.add_argument('--worktree',type=Path,required=True)
    target=sub.add_parser('retarget');target.add_argument('batch');target.add_argument('request',type=Path);target.add_argument('--worktree',type=Path,required=True);target.add_argument('--remote',default='origin')
    validate=sub.add_parser('validate');validate.add_argument('batch')
    diagnostic=sub.add_parser('diagnose-vocabulary');diagnostic.add_argument('batch');diagnostic.add_argument('--directory',type=Path,required=True)
    proof_source=sub.add_parser('prepare-vocabulary');proof_source.add_argument('batch');proof_source.add_argument('--directory',type=Path,required=True);proof_source.add_argument('--expected-receipt-digest',required=True);proof_source.add_argument('--reason',required=True)
    proof_verify=sub.add_parser('verify-vocabulary-source');proof_verify.add_argument('batch');proof_verify.add_argument('--event-id',type=int,required=True)
    proof_export=sub.add_parser('export-vocabulary');proof_export.add_argument('batch');proof_export.add_argument('--event-id',type=int,required=True);proof_export.add_argument('--kind',choices=('vocabulary','graph','indexes','trace','old-catalog'),required=True);proof_export.add_argument('--directory',type=Path,required=True);proof_export.add_argument('--reason',required=True)
    proof_compose=sub.add_parser('compose-vocabulary');proof_compose.add_argument('batch');proof_compose.add_argument('--event-id',type=int,required=True);proof_compose.add_argument('--export-events',type=int,nargs=5,required=True);proof_compose.add_argument('--directory',type=Path,required=True);proof_compose.add_argument('--reason',required=True)
    vocabulary_scope=sub.add_parser('prepare-vocabulary-authority');vocabulary_scope.add_argument('batch');vocabulary_scope.add_argument('--composition-event',type=int,required=True);vocabulary_scope.add_argument('--directory',type=Path,required=True)
    authority_plan=sub.add_parser('vocabulary-plan');authority_plan.add_argument('batch');authority_plan.add_argument('--legacy-database',type=Path,required=True);authority_plan.add_argument('--request-event',type=int,required=True)
    authority_admit=sub.add_parser('vocabulary-admit');authority_admit.add_argument('plan',type=Path);authority_admit.add_argument('decision',type=Path)
    review=sub.add_parser('review');review.add_argument('batch');review.add_argument('--directory',type=Path,required=True)
    review_prepare=sub.add_parser('review-prepare');review_prepare.add_argument('batch')
    review_accept=sub.add_parser('review-accept');review_accept.add_argument('batch');review_accept.add_argument('result',type=Path)
    review_fail=sub.add_parser('review-fail');review_fail.add_argument('batch');review_fail.add_argument('--job-digest',required=True);review_fail.add_argument('--reason',required=True)
    for command in (review_accept,review_fail):command.add_argument('--stop-evidence',type=Path)
    review_complete=sub.add_parser('review-complete');review_complete.add_argument('batch');review_complete.add_argument('stop_evidence',type=Path)
    proof=sub.add_parser('verify-handoff');proof.add_argument('batch');proof.add_argument('--repo',type=Path,required=True);proof.add_argument('--expected-main',required=True)
    for name in ('publish', 'verify-publication', 'settle'):
        publish=sub.add_parser(name);publish.add_argument('batch');publish.add_argument('--legacy-database',type=Path,required=True);publish.add_argument('--repo',type=Path,required=True);publish.add_argument('--ledger',type=Path,required=True);publish.add_argument('--expected-main',required=True);publish.add_argument('--remote',default='origin')
    capacity=sub.add_parser('set-capacity');capacity.add_argument('capacity',type=int)
    grant=sub.add_parser('grant-attempts');grant.add_argument('kind',choices=['editor','packet-review','validation','review']);grant.add_argument('identity');grant.add_argument('--limit',type=int,required=True);grant.add_argument('--reason',required=True)
    dispatch_recovery=sub.add_parser('dispatch-recovery');dispatch_recovery.add_argument('token');dispatch_recovery.add_argument('--intent-digest',required=True)
    dispatch_resource=dispatch_recovery.add_mutually_exclusive_group(required=True)
    dispatch_resource.add_argument('--resource-token')
    dispatch_resource.add_argument('--no-resource-acquired',action='store_true')
    dispatch_recovery.add_argument('--reason',required=True)
    stranded=sub.add_parser('recover-stranded');stranded.add_argument('token');stranded.add_argument('--reason',required=True);stranded.add_argument('--proof',type=Path,required=True)
    request=sub.add_parser('stranded-request');request.add_argument('token')
    retained=sub.add_parser('recover-retained',help='release a retained fleet reservation of a finished local stage after a fresh census of its owned groups on this host');retained.add_argument('token');retained.add_argument('--reason',required=True)
    advance=sub.add_parser('advance-base');advance.add_argument('commit');advance.add_argument('--legacy-database',type=Path,required=True)
    queued=sub.add_parser('release-queued',help='retire a queued packet that never started, or whose every attempt parked, and free its cards')
    queued.add_argument('packet');queued.add_argument('--approved-by',required=True);queued.add_argument('--reason',required=True)
    parked=sub.add_parser('release-parked',help='retire a parked packet that nothing still runs and free its cards')
    parked.add_argument('packet');parked.add_argument('--approved-by',required=True);parked.add_argument('--reason',required=True)
    failed=sub.add_parser('release-failed',help='retire a review-failed packet whose review returned needs_foundation and free its cards')
    failed.add_argument('packet');failed.add_argument('--approved-by',required=True);failed.add_argument('--reason',required=True)
    dissolve=sub.add_parser('dissolve-batch',help='retire an integration batch the integrator reported blocked: release the named members (their cards are re-planned) and return the rest to reviewed for the next batch')
    dissolve.add_argument('batch');dissolve.add_argument('--release',action='append',required=True,metavar='PACKET');dissolve.add_argument('--approved-by',required=True);dissolve.add_argument('--reason',required=True)
    reviewed=sub.add_parser('release-reviewed',help='retire a reviewed packet the pre-cutover triage refused on the PlayerView candidate and free its cards; --verdict is the triage JSON naming the candidate commit and classification')
    reviewed.add_argument('packet');reviewed.add_argument('--approved-by',required=True);reviewed.add_argument('--reason',required=True);reviewed.add_argument('--verdict',type=Path,required=True)
    landing=sub.add_parser('release-landed',help='retire reviewed or consolidating packets whose candidate commits an operator landed on main outside staging, with each open batch whose members are all landed; --landed is the exact landed commit (the staging base or its ancestor), packets come from --packet and --packets-file (a JSON list or one id a line); nothing is released unless all pass')
    landing.add_argument('--landed',required=True,metavar='SHA');landing.add_argument('--packet',action='append',default=[],metavar='ID');landing.add_argument('--packets-file',type=Path);landing.add_argument('--approved-by',required=True);landing.add_argument('--reason',required=True)
    rebased=sub.add_parser('rebase-reviewed',help='supersede a reviewed packet with the same assignment on the staging base, seeded with its candidate rebased three-way; --verdict is the cutover triage JSON, --directory a new directory for the seed')
    rebased.add_argument('predecessor');rebased.add_argument('--base',required=True);rebased.add_argument('--reason',required=True);rebased.add_argument('--verdict',type=Path,required=True);rebased.add_argument('--directory',type=Path,required=True);rebased.add_argument('--approved-by',default='operator')
    rebased_drop=sub.add_parser('rebase-dropped',help='supersede a packet an integrator dropped with the same assignment on the staging base, seeded with its dropped candidate rebased three-way; its editor is told the drop reason; --directory a new directory for the seed')
    rebased_drop.add_argument('predecessor');rebased_drop.add_argument('--base',required=True);rebased_drop.add_argument('--reason',required=True);rebased_drop.add_argument('--directory',type=Path,required=True);rebased_drop.add_argument('--approved-by',default='operator')
    duplicates=sub.add_parser('foundation-duplicates',help='list families two or more unreleased foundation packets build')
    duplicates.add_argument('--family')
    admit_serialized=sub.add_parser('admit-serialized',help='approve one packet that claims a serialized boundary outside the large-model foundation policy: feature:NAME[,feature:NAME] takes its boundaries from the registry, a job id needs --boundary')
    admit_serialized.add_argument('subject');admit_serialized.add_argument('--approved-by',required=True);admit_serialized.add_argument('--reason',required=True)
    admit_serialized.add_argument('--boundary',action='append',help='a serialized boundary the approval admits (repeatable)')
    for name in ('status','pause','resume'):sub.add_parser(name)
    a=parser.parse_args(); db=a.database.resolve()
    if a.command=='init':result=staging.initialize(db,a.repo,a.base,a.capacity)
    elif a.command=='admit':result=staging.admit(db,json.loads(a.job.read_text()))
    elif a.command=='reserve-canary':result=cutover.reserve(a.legacy_database,[json.loads(p.read_text()) for p in a.jobs],a.owner)
    elif a.command=='admit-reserved':result=cutover.admit(db,a.legacy_database,a.owner,json.loads(a.job.read_text()))
    elif a.command=='supersede':
        successor_job=json.loads(a.job.read_text())
        if a.resume_draft:
            if a.directory is None:
                raise ValueError('review draft supersession requires --directory')
            prepared=execution.superseded_review_draft(db,a.predecessor,successor_job,a.directory)
            result=cutover.supersede(db,a.predecessor,successor_job,a.reason,
                                     candidate=prepared['candidate'],review_base=prepared['review_base'])
            result={**result,'retained_checkpoint':prepared['checkpoint_sha256'],
                    'parent_attempt_id':prepared['parent_attempt_id']}
        else:
            if a.directory is not None:
                raise ValueError('--directory requires --resume-draft')
            result=cutover.supersede(db,a.predecessor,successor_job,a.reason)
    elif a.command=='retry':result=execution.retry(db,a.kind,a.identity,a.reason,resume_draft=a.resume_draft,repair_with_model=a.repair_with_model)
    elif a.command=='grant-attempts':result=execution.grant_attempts(db,a.kind,a.identity,a.limit,a.reason)
    elif a.command=='dispatch-recovery':
        import card_agent_optimistic_dispatch_recovery as dispatch_recovery
        result=dispatch_recovery.recover(db,a.token,expected_intent_digest=a.intent_digest,
            expected_resource_token=a.resource_token,expect_no_resource=a.no_resource_acquired,
            reason=a.reason)
    elif a.command=='recover-retained':
        import card_agent_optimistic_resource_recovery as retained_recovery
        result=retained_recovery.recover_retained(db,a.token,a.reason)
    elif a.command=='stranded-request':
        import card_agent_optimistic_resource_recovery as stranded_recovery
        result=stranded_recovery.stranded_request(db,a.token)
    elif a.command=='recover-stranded':
        import card_agent_optimistic_resource_recovery as stranded_recovery
        if not a.reason.strip() or len(a.reason)>500:
            raise ValueError('stranded recovery requires a bounded reason')
        # The census must be taken where the groups were owned, which is not
        # where their reservation lives, so the proof is supplied by the caller
        # that asked for it and took it. This host only checks and releases.
        proof=json.loads(a.proof.read_text())
        # The release receipt itself carries the reason, so the retained
        # history stays one coherent record instead of an extra side note.
        with closing(staging.connect(db)) as record_db, record_db:
            staging.record(record_db,'stranded-resource-recovery-requested',{'token':a.token,'reason':a.reason.strip()})
        result=stranded_recovery.recover_stranded(db,a.token,proof)
    elif a.command=='run':
        cutover.check_start(db,a.packet)
        result=execution.run_packet(db,a.packet,a.directory)
    elif a.command=='handoff-draft':result=execution.handoff_parked_draft(db,a.packet,a.directory)
    elif a.command=='candidate':result=staging.candidate(db,a.packet,json.loads(a.artifact.read_text()))
    elif a.command=='set-capacity':result=staging.set_capacity(db,a.capacity)
    elif a.command=='advance-base':result=staging.advance_base(db,a.commit,legacy=a.legacy_database)
    elif a.command=='release-queued':
        from card_agent_optimistic_release import release_queued
        result=release_queued(db,a.packet,approved_by=a.approved_by,reason=a.reason)
    elif a.command=='release-parked':
        from card_agent_optimistic_release import release_parked
        result=release_parked(db,a.packet,approved_by=a.approved_by,reason=a.reason)
    elif a.command=='release-failed':
        from card_agent_optimistic_release import release_failed
        result=release_failed(db,a.packet,approved_by=a.approved_by,reason=a.reason)
    elif a.command=='rebase-reviewed':
        from card_agent_optimistic_rebase import rebase_reviewed
        result=rebase_reviewed(db,a.predecessor,a.base,a.reason,verdict=json.loads(a.verdict.read_text()),directory=a.directory,approved_by=a.approved_by)
    elif a.command=='rebase-dropped':
        from card_agent_optimistic_rebase import rebase_dropped
        result=rebase_dropped(db,a.predecessor,a.base,a.reason,directory=a.directory,approved_by=a.approved_by)
    elif a.command=='dissolve-batch':
        from card_agent_optimistic_release import dissolve_batch
        result=dissolve_batch(db,a.batch,a.release,approved_by=a.approved_by,reason=a.reason)
    elif a.command=='release-reviewed':
        from card_agent_optimistic_release import release_reviewed
        result=release_reviewed(db,a.packet,approved_by=a.approved_by,reason=a.reason,verdict=json.loads(a.verdict.read_text()))
    elif a.command=='release-landed':
        from card_agent_optimistic_release_landed import packet_ids,release_landed
        result=release_landed(db,packet_ids(a.packet,a.packets_file),a.landed,approved_by=a.approved_by,reason=a.reason)
    elif a.command=='admit-serialized':
        from card_agent_serialized_admission import approve
        result=approve(db,a.subject,approved_by=a.approved_by,reason=a.reason,boundaries=a.boundary)
    elif a.command=='foundation-duplicates':
        from card_agent_optimistic_capability import foundation_duplicates
        from card_agent_optimistic_intake import readonly
        with closing(readonly(db)) as connection:
            result=foundation_duplicates(connection,a.family)
    elif a.command=='freeze':result=staging.freeze(db,a.packets,a.target,a.worktree)
    elif a.command=='prepare':result=staging.prepare(db,a.batch)
    elif a.command=='seal':result=staging.seal(db,a.batch,json.loads(a.report.read_text()))
    elif a.command=='scope-amend':
        from card_agent_optimistic_scope import amend
        result=amend(db,a.batch,json.loads(a.request.read_text()),a.worktree)
    elif a.command=='validate':result=execution.validate(db,a.batch)
    elif a.command=='diagnose-vocabulary':
        from card_agent_optimistic_diagnostic import diagnose
        result=diagnose(db,a.batch,a.directory)
    elif a.command=='prepare-vocabulary':
        from card_agent_optimistic_proof_prepare import prepare
        result=prepare(db,a.batch,a.directory,expected_receipt_digest=a.expected_receipt_digest,reason=a.reason)
    elif a.command=='verify-vocabulary-source':
        from card_agent_optimistic_proof_prepare import verify
        result=verify(db,a.batch,a.event_id)
    elif a.command=='export-vocabulary':
        from card_agent_optimistic_proof_export import export
        result=export(db,a.batch,a.directory,event_id=a.event_id,kind=a.kind,reason=a.reason)
    elif a.command=='compose-vocabulary':
        from card_agent_optimistic_proof_compose import compose
        result=compose(db,a.batch,a.directory,event_id=a.event_id,export_events=a.export_events,reason=a.reason)
    elif a.command=='prepare-vocabulary-authority':
        from card_agent_optimistic_vocabulary_scope import prepare
        result=prepare(db,a.batch,a.directory,composition_event=a.composition_event)
    elif a.command=='vocabulary-plan':
        from card_agent_optimistic_vocabulary_admission import plan
        result=plan(a.legacy_database,db,a.batch,a.request_event)
    elif a.command=='vocabulary-admit':
        from card_agent_optimistic_vocabulary_admission import admit
        value=json.loads(a.plan.read_text())
        if Path(value['database']).resolve()!=db:raise ValueError('vocabulary plan belongs to another staging database')
        result=admit(value,json.loads(a.decision.read_text()))
    elif a.command=='review':result=execution.independent_review(db,a.batch,a.directory)
    elif a.command=='retarget':result=retarget.retarget(db,a.batch,json.loads(a.request.read_text()),a.worktree,a.remote)
    elif a.command=='review-prepare':result=remote_review.prepare_review(db,a.batch)
    elif a.command=='review-accept':result=remote_review.accept_review(db,a.batch,json.loads(a.result.read_text()),stopped_evidence=json.loads(a.stop_evidence.read_text()) if a.stop_evidence else None)
    elif a.command=='review-fail':result=remote_review.fail_review(db,a.batch,a.reason,job_digest=a.job_digest,stopped_evidence=json.loads(a.stop_evidence.read_text()) if a.stop_evidence else None)
    elif a.command=='review-complete':result=remote_review.complete_review_resource(db,a.batch,json.loads(a.stop_evidence.read_text()))
    elif a.command=='verify-handoff':result=handoff.proof(db,a.batch,a.repo,a.expected_main)
    elif a.command in {'publish','verify-publication','settle'}:
        action={'publish':publication.publish,'verify-publication':publication.verify_receipt,'settle':publication.settle}[a.command]
        result=action(db,a.batch,a.legacy_database,a.repo,a.ledger,expected_main=a.expected_main,remote=a.remote)
    else:
        with closing(staging.connect(db)) as connection,connection:
            if a.command!='status':
                connection.execute('UPDATE staging_config SET paused=?',(int(a.command=='pause'),))
                staging.record(connection,a.command,{})
            result={'config':dict(staging.config(connection)),
                    # Both admission bounds beside what each lane retains (card_agent_optimistic.lane).
                    'capacity':staging.occupancy(connection),
                    'packets':[dict(r) for r in connection.execute('SELECT id,status,attempt FROM packets')],
                    'batches':[batch_status(connection,r)
                               for r in connection.execute('SELECT id,status,worktree,manifest FROM batches')]}
    print(json.dumps(result,indent=2))


if __name__=='__main__':main()
