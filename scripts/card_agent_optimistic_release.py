"""Retire a queued packet that never started, and free its cards in both coordinators.

On 2026-09-23 the owner replaced capability pioneers with family foundation
packets. Pioneers already admitted under the old design sat queued, holding
their cards and their families' locks. Supersession cannot retire them: it
keeps the cards and needs a successor assignment. This does, for a packet
nothing has touched: it is queued, no editor, reviewer or dispatch intent ever
named it, it holds no candidate or draft and no batch froze it.

Cohort admission reserved each card twice: a staging `reservations` row, and
in the legacy coordinator an owner reservation under the cohort's canary fence
(`card_agent_optimistic_cutover.reserve_in_transaction`). Both are released
here, with an event in each database. The fence's successor is recorded the
way a supersession records one (`canary-released`), so the cohort's other
packets keep starting and publishing under a fence that no longer names these
cards. Staging planning treats the retired packet's cards as unstaged, so the
planner may give them to new packets. Nothing is deleted from either history.

The legacy coordinator commits first, holding both writer locks. If the process
dies between the two commits, rerunning the same command finds the legacy
release already recorded and completes the staging side.

`release_parked` retires a parked packet the same way when its assignment can
never pass: a no-model class packet admitted under a template contract later
found wrong (2X2 Deadly Recluse, 2026-09-24) regenerates the same failing case
on every retry, and supersession must keep its evidence. It needs a packet with
no candidate, in no batch, whose every dispatch intent completed and every
fleet reservation was released. Its attempts and drafts stay on disk. A packet
the integrator dropped from its batch (card_agent_integrator_drop) is parked
this way, its candidate kept in its `packet-dropped` row, and is released or
retried by the same commands.

`release_failed` retires a packet whose last packet review returned
`needs_foundation`: the reviewer found a rule the engine lacks, and neither a
retry nor a supersession, which keeps the same cards, can pass until that rule
is built. Two corpus compiled-card packets each held one hybrid-cost card
(2026-09-25); once the `hybrid-mana` family was registered, the planner can
re-plan the payable cards and hold the hybrid ones on that family, but only if
the failed packets let go of them. It needs a `review-failed` packet, in no
batch, that nothing still runs. Its attempts, candidate and retained review
draft stay as evidence; the record names the failing review.

`release_queued` also retires a queued packet whose every earlier attempt
parked: an editor retry requeues a parked packet with its attempt, so the
never-started release refused it. Three layout-transform foundation packets
duplicated the one being built, parked once on a runner defect and were
retried (2026-09-26). Such a packet never produced a candidate or reached a
review or a batch, and nothing still runs it; its release is recorded as
`packet-released-requeued`, with each parked attempt, which stays on disk.

`release_reviewed` retires a reviewed packet whose candidate the owner's
pre-cutover triage refused on the PlayerView candidate (2026-10-03): applied
onto that candidate, its own change set conflicts in shipped code, fails its
cases in native or --player-view mode, or does not build. Left in staging, the
serial integrator would merge it across the whole branch delta; released, its
cards return to the pool and are re-planned on the unified base. It needs a
`reviewed` packet, in no batch, that nothing still runs, and a verdict naming
the candidate commit it was tried on and the triage classification. The
candidate, attempts and review draft stay as evidence; the record keeps the
candidate digest and the verdict.

`release_drifted` retires a `template` conversion packet whose integration
target no longer derives its frozen conversion (`card_agent_conversion_drift`,
incident 3ea1c23d, 2026-10-17): the class generator moved on main between the
packet's base and the target, so its bytes can neither be kept nor regenerated
there. The integrator releases it at compose, from `reviewed`, or at a retarget
by dissolving its batch (`dissolve_drifted`), from `consolidating`; the planner
re-plans the subject from the next report. The record keeps the candidate
digest and the drift: base, target, and the files, instances or cases that
moved.

`release_landed` (card_agent_optimistic_release_landed) retires `reviewed` or `consolidating` packets whose
candidate commits an operator landed on main outside staging (2026-10-21), with the open batch that holds them.
Its record keeps the candidate digest and the landing: the landed commit, the candidate commit, the base it was
checked on, the batch, and the cards no support shard on that base marks verified.

`dissolve_in` is a dissolution inside the caller's transaction. The integrator uses it to dissolve a cases-only
lane batch whose no-model path fell back (cause `needs-model`, card_agent_integrator_needs_model): it releases
nobody and returns every member to `reviewed`, marked for the next model batch.
"""

from contextlib import ExitStack, closing
import json
from pathlib import Path
import re

import card_agent_contract as contract
import card_agent_optimistic as staging
import card_agent_optimistic_cutover as cutover
import card_agent_store as store
from card_agent_review import digest

CONTRACT = 'card-optimistic-queued-release-v1'
EVENT = 'packet-released-queued'
PARKED_CONTRACT = 'card-optimistic-parked-release-v1'
PARKED_EVENT = 'packet-released-parked'
FAILED_CONTRACT = 'card-optimistic-failed-review-release-v1'
FAILED_EVENT = 'packet-released-review-failed'
REQUEUED_CONTRACT = 'card-optimistic-requeued-release-v1'
REQUEUED_EVENT = 'packet-released-requeued'
REVIEWED_CONTRACT = 'card-optimistic-reviewed-release-v1'
REVIEWED_EVENT = 'packet-released-reviewed'
DISSOLVED_CONTRACT = 'card-optimistic-dissolved-release-v1'
DISSOLVED_EVENT = 'packet-released-dissolved'
DRIFTED_CONTRACT = 'card-optimistic-drifted-release-v1'
DRIFTED_EVENT = 'packet-released-drifted'
LANDED_CONTRACT = 'card-optimistic-landed-release-v1'
# The discovery and migration planners read this release as a publication, not as an operator's release.
LANDED_EVENT = 'packet-released-landed'
DISSOLUTION_CONTRACT = 'card-optimistic-batch-dissolution-v1'
# The operator dissolved a blocked integration batch (`dissolve_batch`): the batch's row, and each member's
# fate.
DISSOLVED_BATCH = 'dissolved'
# A batch re-scoped without the packets its integrator dropped (card_agent_integrator_drop) still lists them.
RETIRED_BATCHES = (DISSOLVED_BATCH, 'target-superseded', 'scope-superseded', 'drop-superseded')
BATCH_EVENT = 'batch-dissolved'
# What a pre-cutover triage may find against a candidate base that justifies retiring a reviewed packet.
TRIAGE_VERDICTS = ('conflict', 'pv-gap', 'native-fail', 'build-failed')
LEGACY_EVENT = 'canary-released'
# {release kind: (record contract, history kind)}
KINDS = {'queued': (CONTRACT, EVENT), 'parked': (PARKED_CONTRACT, PARKED_EVENT),
         'review-failed': (FAILED_CONTRACT, FAILED_EVENT), 'requeued': (REQUEUED_CONTRACT, REQUEUED_EVENT),
         'reviewed': (REVIEWED_CONTRACT, REVIEWED_EVENT), 'dissolved': (DISSOLVED_CONTRACT, DISSOLVED_EVENT),
         'drifted': (DRIFTED_CONTRACT, DRIFTED_EVENT),
         'landed': (LANDED_CONTRACT, LANDED_EVENT)}
# How a packet review that returned `needs_foundation` records its failure (card_agent_optimistic_execution).
NEEDS_FOUNDATION = 'packet review returned needs_foundation:'
# A review that refused its packet is as final: the reviewer judged that the work must not be done as assigned
# (discovery-fix-0fe301a158bb, 2026-10-06: the fault was the discovery runner's, not the engine's).
FINAL_REVIEW_FAILURES = (NEEDS_FOUNDATION, 'packet review returned refused:')
# Staging history that shows a packet was started, reviewed or dispatched. Any of them names its id.
STARTED = ('editor-dispatch-intended', 'editor-started', 'editor-parked', 'editor-escalated-to-review',
           'candidate-retained', 'packet-review-started', 'packet-reviewed', 'packet-review-failed',
           'stage-retry', 'fleet-resource-reserved', 'batch-frozen', 'packet-superseded')
# History that shows a packet produced a candidate or reached a review or a batch: a requeued packet has none.
BEYOND_EDITOR = ('candidate-retained', 'editor-escalated-to-review', 'packet-review-started', 'packet-reviewed',
                 'packet-review-failed', 'batch-frozen')


def retired(db):
    """Packets retired by these commands: their cards are no longer staged."""
    events = [event for _, event in KINDS.values()]
    return {json.loads(payload)['job_id'] for (payload,) in db.execute(
        f"SELECT payload FROM history WHERE kind IN ({','.join('?' for _ in events)})", events)}


def _approval(approved_by, reason):
    for label, value in (('approver', approved_by), ('reason', reason)):
        if not isinstance(value, str) or not 1 <= len(value.strip()) <= 2000:
            raise ValueError(f'releasing a packet needs a bounded {label}')
    return {'approved_by': approved_by.strip(), 'reason': reason.strip()}


def _quiescent(db, packet):
    """Refuse a started packet any dispatch or fleet reservation still names."""
    def tokens(kind, key, field):
        return {(value.get(field) or {}).get('token') if field else value.get('token')
                for value in (json.loads(payload) for (payload,) in db.execute(
                    'SELECT payload FROM history WHERE kind=?', (kind,))) if value.get(key) == packet}
    intended = tokens('editor-dispatch-intended', 'job_id', None)
    completed = {json.loads(payload).get('token') for (payload,) in db.execute(
        "SELECT payload FROM history WHERE kind='editor-dispatch-completed'")}
    if intended - completed:
        raise ValueError(f'{packet} has a dispatch that has not completed')
    # A remote packet review and a remote editor (card_agent_optimistic_remote_editor, 2026-09-30) each release
    # their reservation under their own history kind, which names only the token.
    remote = {json.loads(payload).get('token') for (payload,) in db.execute(
        "SELECT payload FROM history WHERE kind IN "
        "('remote-packet-review-resource-released','remote-editor-resource-released')")}
    if tokens('fleet-resource-reserved', 'identity', 'reservation') - tokens(
            'fleet-resource-released', 'identity', 'reservation') - remote:
        raise ValueError(f'{packet} holds a fleet reservation that was not released')


def _review_failure(db, packet):
    """The packet's last packet-review failure, when it returned `needs_foundation` or `refused`; a retry cannot
    pass either."""
    row = db.execute("SELECT id,payload FROM history WHERE kind='packet-review-failed' "
                     "AND json_extract(payload,'$.job_id')=? ORDER BY id DESC LIMIT 1", (packet,)).fetchone()
    value = json.loads(row['payload']) if row else {}
    error = str(value.get('error') or '')
    if not error.startswith(FINAL_REVIEW_FAILURES):
        raise ValueError(f'{packet}\'s last packet review did not return needs_foundation or refused; '
                         'a failed review that a repair or retry can pass is not released')
    return {'history_id': row['id'], 'attempt': value.get('attempt'), 'error': error}


def _history(db, packet, kinds):
    """The first of these history kinds whose payload names the packet."""
    marks = ','.join('?' for _ in kinds)
    found = db.execute(f'SELECT kind FROM history WHERE kind IN ({marks}) AND instr(payload, ?) > 0 LIMIT 1',
                       (*kinds, json.dumps(packet))).fetchone()
    return found[0] if found else None


def _parked_attempts(db, packet, started):
    """Each earlier attempt of a requeued packet, if every one parked before any candidate or review."""
    beyond = _history(db, packet, BEYOND_EDITOR)
    if beyond:
        raise ValueError(f'{packet} has {beyond} history; a started packet is released as queued only when '
                         'every attempt parked')

    def payloads(kind):
        return [json.loads(payload) for (payload,) in db.execute(
            "SELECT payload FROM history WHERE kind=? AND json_extract(payload,'$.job_id')=? ORDER BY id",
            (kind, packet))]
    starts, parks = payloads('editor-started'), payloads('editor-parked')
    if not starts or {value['attempt'] for value in starts} != {value.get('attempt') for value in parks}:
        raise ValueError(f'{packet} has {started} history; release only work nothing has started '
                         'or whose every attempt parked')
    return [{'attempt': value.get('attempt'), 'error': value.get('error')} for value in parks]


def _releasable(db, packet, kind='queued'):
    """The packet's exact job and the release it takes, if nothing ever started it or nothing still runs it.

    A queued packet with started history is `requeued`: every earlier attempt must have parked.
    """
    row = db.execute('SELECT * FROM packets WHERE id=?', (packet,)).fetchone()
    if not row:
        raise ValueError('unknown staging packet: ' + packet)
    held = ' and holds a candidate' if row['candidate'] is not None else ''
    if kind == 'parked':
        if row['status'] != 'parked' or held:
            raise ValueError(f'only a parked packet without a candidate may be released this way; {packet} is '
                             f'{row["status"]}' + held)
    elif kind == 'review-failed':
        if row['status'] != 'review-failed':
            raise ValueError(f'only a review-failed packet may be released this way; {packet} is {row["status"]}')
    elif kind == 'reviewed':
        if row['status'] != 'reviewed' or not held:
            raise ValueError(f'only a reviewed packet holding its candidate may be released this way; {packet} is '
                             f'{row["status"]}' + ('' if held else ' without a candidate'))
    elif kind == 'dissolved':
        # `dissolve_batch` leaves the members it releases consolidating, so the composer cannot freeze them again.
        if row['status'] != 'consolidating' or not held:
            raise ValueError(f'only a dissolved batch member holding its candidate may be released this way; '
                             f'{packet} is {row["status"]}' + ('' if held else ' without a candidate'))
    elif kind == 'drifted':
        # A reviewed conversion the composer screened, or a member of the batch `dissolve_drifted` retired.
        if row['status'] not in ('reviewed', 'consolidating') or not held:
            raise ValueError(f'only a reviewed or dissolved conversion holding its candidate may be released as '
                             f'drifted; {packet} is {row["status"]}' + ('' if held else ' without a candidate'))
    elif kind == 'landed':
        # A reviewed packet, or a member of a batch `release_landed` retired, whose candidate main now contains.
        if row['status'] not in ('reviewed', 'consolidating') or not held:
            raise ValueError(f'only a reviewed or consolidating packet holding its candidate may be released as '
                             f'landed; {packet} is {row["status"]}' + ('' if held else ' without a candidate'))
    elif row['status'] != 'queued' or held:
        raise ValueError(f'only a queued packet may be released this way; {packet} is {row["status"]}' + held)
    evidence = {}
    if kind == 'queued' and (started := _history(db, packet, STARTED)):
        evidence['parked_attempts'] = _parked_attempts(db, packet, started)
        kind = 'requeued'
    elif kind == 'queued' and row['attempt'] is not None:
        raise ValueError(f'{packet} holds an attempt but no start history')
    if kind != 'queued':
        _quiescent(db, packet)
    job = json.loads(row['job'])
    if row['digest'] != digest(job):
        raise ValueError('packet assignment binding changed')
    # A dissolved batch (`dissolve_batch`) returned its members to the pool, and a superseded one handed them to its
    # successor; every other batch still holds them. Batch 8da0711d (2026-10-07) was a retarget successor: its
    # target-superseded predecessor still listed the imprint foundation, so the release was refused.
    marks = ','.join('?' * len(RETIRED_BATCHES))
    if db.execute(f"SELECT 1 FROM batches b, json_each(b.manifest, '$.packets') p "
                  f"WHERE json_extract(p.value, '$.job.job_id')=? AND b.status NOT IN ({marks})",
                  (packet, *RETIRED_BATCHES)).fetchone():
        raise ValueError(f'{packet} is in an integration batch')
    # A card-less packet holds its marker's key in place of cards (contract.exclusive_keys).
    keys = sorted(contract.exclusive_keys(job))
    owned = sorted(key for (key,) in db.execute('SELECT key FROM reservations WHERE packet=?', (packet,)))
    if owned != keys:
        raise ValueError(f'{packet} does not hold exactly its cards\' staging reservations')
    return row, job, kind, evidence


def _fence(db, packet):
    fences = [json.loads(payload) for (payload,) in db.execute(
        "SELECT payload FROM history WHERE kind='legacy-canary-fence' ORDER BY id DESC")]
    fence = next((value for value in fences if packet in value['jobs']), None)
    if fences and fence is None:
        # A card-less discovery fix is admitted without a legacy fence: it reserves no card, so there is nothing
        # for the legacy coordinator to give back (card_agent_discovery_planner).
        row = db.execute('SELECT job FROM packets WHERE id=?', (packet,)).fetchone()
        job = json.loads(row[0]) if row else {}
        if contract.cardless(job):
            return None
        raise ValueError('live packet lacks its canary fence')
    if fence is not None and (fence.get('discovery') is True or fence.get('cardless') is True):
        # A fenced discovery fix (card_agent_discovery_planner.fence) binds only the resource coordinator: it
        # reserved no card, so the legacy coordinator has nothing to give back either. Treating it as a canary
        # fence refused the first refused fix's release on 2026-10-07 ("canary original reservation evidence
        # changed").
        return None
    return fence


def _successor(fence, job):
    original = fence.get('reservation', fence)
    cards = sorted(card['oracle_id'] for card in job['cards'])
    jobs = dict(fence['jobs'])
    if jobs.pop(job['job_id'], None) != digest(job) or not set(cards) <= set(fence['cards']):
        raise ValueError('packet differs from its exact canary fence')
    return {**original, 'jobs': jobs, 'cards': sorted(set(fence['cards']) - set(cards)), 'reservation': original}


def _release_legacy(owner, fence, job, updated, record):
    """Delete the cohort's owner reservations for these cards and record the fence's successor."""
    original = fence.get('reservation', fence)
    reason = cutover.CONTRACT + ':' + staging.digest(original)
    for oracle in sorted(card['oracle_id'] for card in job['cards']):
        deleted = owner.execute('DELETE FROM owner_reservations WHERE claim_key=? AND owner=? AND reason=? '
                                'AND expires_epoch IS NULL', ('oracle:' + oracle, fence['owner'], reason)).rowcount
        if deleted != 1:
            raise ValueError('legacy owner reservation changed: ' + oracle)
    store.record_event(owner, 'optimistic-canary', fence['owner'], LEGACY_EVENT,
                       {'previous_digest': staging.digest(fence), 'fence': updated, 'release': record})


def release_queued(database, packet, *, approved_by, reason):
    """Retire one queued packet that never started, or whose every attempt parked, and free its cards in staging
    and the legacy coordinator."""
    return _release(database, packet, approved_by, reason, 'queued')


def release_parked(database, packet, *, approved_by, reason):
    """Retire one parked packet that nothing still runs, keeping its attempts, and free its cards."""
    return _release(database, packet, approved_by, reason, 'parked')


def release_failed(database, packet, *, approved_by, reason):
    """Retire one review-failed packet whose review returned needs_foundation or refused, keeping its evidence, and
    free its cards."""
    return _release(database, packet, approved_by, reason, 'review-failed')


def release_reviewed(database, packet, *, approved_by, reason, verdict):
    """Retire one reviewed packet whose candidate the pre-cutover triage refused on the PlayerView candidate,
    keeping its evidence, and free its cards. `verdict` names that candidate commit and the classification."""
    return _release(database, packet, approved_by, reason, 'reviewed', verdict=_verdict(verdict))


def release_drifted(database, packet, *, drift, approved_by, reason):
    """Retire one `template` conversion whose integration target no longer derives its frozen conversion, keeping
    its evidence, and free its subject. `drift` is `card_agent_conversion_drift.record`: base, target, what moved."""
    return _release(database, packet, approved_by, reason, 'drifted', verdict=_drift(drift, packet))


def _drift(value, packet):
    """The drift record, checked: this packet, its 40-hex base and target, and either what moved or the refusal."""
    import card_agent_conversion_drift as drift
    if (not isinstance(value, dict) or value.get('contract') != drift.CONTRACT or value.get('job_id') != packet
            or any(not isinstance(value.get(key), str) or not re.fullmatch(r'[0-9a-f]{40}', value[key])
                   for key in ('base', 'target'))
            or ('printings' in value) == ('error' in value)
            or not isinstance(value.get('printings', {}), dict) or not isinstance(value.get('error', ''), str)):
        raise ValueError('releasing a drifted conversion needs its drift record: the packet, its 40-hex base and '
                         'target, and the printings that moved or the refusal')
    return value


def _verdict(value):
    """The triage verdict, bounded: the candidate commit it was tried on, its classification and a short detail."""
    if (not isinstance(value, dict) or not isinstance(value.get('candidate'), str)
            or not re.fullmatch(r'[0-9a-f]{40}', value['candidate'])
            or value.get('classification') not in TRIAGE_VERDICTS
            or not isinstance(value.get('detail', ''), str) or len(value.get('detail', '')) > 4000):
        raise ValueError('releasing a reviewed packet needs a triage verdict: the 40-hex candidate commit it was '
                         f'tried on, a classification in {TRIAGE_VERDICTS} and at most 4000 characters of detail')
    return {'candidate': value['candidate'], 'classification': value['classification'],
            'detail': value.get('detail', '')}


def _release(database, packet, approved_by, reason, kind, *, verdict=None, before=None, rehearse=False):
    """Release one packet in both coordinators. `before(db)` runs first in the staging transaction; `rehearse`
    makes every check and write of the release, then rolls both databases back."""
    approval = _approval(approved_by, reason)
    database = Path(database).resolve()
    with closing(staging.connect(database)) as db:
        fence = _fence(db, packet)
    if fence is not None and 'transfer_digest' in fence.get('reservation', fence):
        raise ValueError('a transferred assignment keeps its checked allowance; release it where it was transferred')
    legacy = Path(fence['database']) if fence is not None else None
    if legacy is not None and not legacy.is_file():
        raise ValueError('legacy coordinator unavailable for the release')
    with ExitStack() as stack:
        owner = stack.enter_context(closing(store.connect(legacy))) if legacy else None
        db = stack.enter_context(closing(staging.connect(database)))
        try:
            if owner is not None:
                owner.execute('BEGIN IMMEDIATE')
            db.execute('BEGIN IMMEDIATE')
            if _fence(db, packet) != fence:
                raise ValueError('the canary fence changed; rerun the release')
            if before is not None:
                before(db)
            row, job, kind, evidence = _releasable(db, packet, kind)
            contract, event = KINDS[kind]
            record = {'contract': contract, 'job_id': packet, 'job_digest': row['digest'],
                      'cards': sorted(card['oracle_id'] for card in job['cards']), **approval, **evidence}
            if kind == 'review-failed':
                # The retained evidence it leaves in place: the candidate by digest, and the review that failed.
                record['candidate_digest'] = digest(json.loads(row['candidate'])) if row['candidate'] else None
                record['review_failure'] = _review_failure(db, packet)
            elif kind == 'reviewed':
                record['candidate_digest'] = digest(json.loads(row['candidate']))
                record['triage'] = verdict
            elif kind == 'dissolved':
                record['candidate_digest'] = digest(json.loads(row['candidate']))
                record['batch'] = verdict
            elif kind == 'drifted':
                record['candidate_digest'] = digest(json.loads(row['candidate']))
                record['drift'] = verdict
            elif kind == 'landed':
                record['candidate_digest'] = digest(json.loads(row['candidate']))
                record['landed'] = verdict
            updated = None
            if fence is not None:
                updated = _successor(fence, job)
                current = cutover.effective_fence(owner, fence.get('reservation', fence))
                if current == fence:
                    cutover.require(owner, fence)
                    _release_legacy(owner, fence, job, updated, record)
                    if not rehearse:
                        owner.commit()   # first, under both locks; a rerun completes staging
                elif current != updated:
                    raise ValueError('the legacy fence moved to another successor; rerun the release')
            db.execute('DELETE FROM reservations WHERE packet=?', (packet,))
            db.execute("UPDATE packets SET status='released' WHERE id=?", (packet,))
            if updated is not None:
                staging.record(db, 'legacy-canary-fence', updated)
            staging.record(db, event, {**record, **({'fence': updated} if updated is not None else {})})
            if not rehearse:
                db.commit()
        finally:
            db.rollback()
            if owner is not None:
                owner.rollback()
    return {'status': 'released', **record, 'legacy': str(legacy) if legacy else None,
            'remaining_cohort_packets': sorted(updated['jobs']) if updated is not None else None}


def dissolve_batch(database, batch, released, *, approved_by, reason):
    """Dissolve one blocked integration batch: release the named members and return the rest to the pool.

    The integrator reports a batch blocked when its merged tree needs an authority no frozen packet carries
    (batch f949c871, 2026-10-04: a pre-cutover foundation whose correct support needs wire changes it never
    claimed). It cannot amend frozen authority, and nothing could leave the batch, so the lane stopped until an
    operator decided. This retires the batch (`dissolved`), releases the packets the operator names so the planner
    re-plans their work on the live base, and returns the other members to `reviewed`, from where the composer
    freezes the next batch as usual. The integrator's checkpoint is not carried: the successor starts from its
    candidates. Rerunning after a partial release completes the releases it names.
    """
    approval = _approval(approved_by, reason)
    if not isinstance(released, (list, tuple)) or not released or len(set(released)) != len(released):
        raise ValueError('dissolving a batch names at least one distinct member to release')
    from card_agent_optimistic_integrator import blocked

    def admitted(db, row):
        if not blocked(db, row['id']):
            raise ValueError('only a batch the integrator reported blocked may be dissolved; unblock or wait '
                             'for it otherwise')
    members = _dissolve(database, batch, sorted(released), approval, admitted)
    results = _release_members(database, released, approved_by, reason, 'dissolved', lambda packet: batch)
    return {'status': DISSOLVED_BATCH, 'batch': batch, 'released': results,
            'kept': sorted(set(members) - set(released))}


def dissolve_drifted(database, batch, drifts, *, approved_by, reason):
    """Dissolve one integration batch the integrator was about to retarget, because the new target no longer
    derives the conversions in `drifts` ({job id: drift record}, `card_agent_conversion_drift`).

    A retarget successor is prepared from the retained proposal commit, which carries the drifted member's
    bytes, so the batch cannot continue without it: the drifted members are released as `drifted`, the others
    return to `reviewed` and the next tick composes them on the new main, where the compose-time predictor runs
    again. The dissolution names the cause, the target and each member's drift. Rerunning completes the releases.
    """
    approval = _approval(approved_by, reason)
    if not isinstance(drifts, dict) or not drifts:
        raise ValueError('dissolving a batch for drift names at least one drifted member')
    for packet, value in drifts.items():
        _drift(value, packet)
    from card_agent_optimistic_integrator import ACTIVE
    import card_agent_conversion_drift as drift
    from card_agent_optimistic_retarget import IDLE
    targets = {value['target'] for value in drifts.values()}
    if len(targets) != 1:
        raise ValueError('a batch dissolves for drift onto one target')

    def admitted(db, row):
        if row['status'] not in set(ACTIVE) | IDLE:
            raise ValueError(f'only a batch awaiting its retarget dissolves for drift; {batch} is {row["status"]}')
    extra = {'cause': drift.CAUSE, 'target': targets.pop(), 'drift': drifts}
    members = _dissolve(database, batch, sorted(drifts), approval, admitted, extra)
    results = _release_members(database, sorted(drifts), approved_by, reason, 'drifted', drifts.__getitem__)
    return {'status': DISSOLVED_BATCH, 'batch': batch, 'cause': drift.CAUSE, 'released': results,
            'kept': sorted(set(members) - set(drifts))}


def _dissolve(database, batch, released, approval, admitted, extra=None):
    """Retire `batch` as dissolved, once, in its own transaction (`dissolve_in`). Returns the members."""
    with closing(staging.connect(database)) as db, db:
        db.execute('BEGIN IMMEDIATE')
        return dissolve_in(db, batch, released, approval, admitted, extra)


def dissolve_in(db, batch, released, approval, admitted, extra=None):
    """In the caller's staging transaction: retire `batch` as dissolved, once. The kept members return to the
    pool, the released stay consolidating until their release. `admitted(db, row)` refuses a batch this
    dissolution may not retire. Returns the members.

    The integrator dissolves a cases-only lane batch whose no-model path fell back here too, with the
    fallback and each member's needs-model mark in the same transaction (card_agent_integrator_needs_model)."""
    row = db.execute('SELECT * FROM batches WHERE id=?', (batch,)).fetchone()
    if not row:
        raise ValueError('unknown integration batch: ' + batch)
    manifest = json.loads(row['manifest'])
    members = [item['job']['job_id'] for item in manifest['packets']]
    missing = sorted(set(released) - set(members))
    if missing:
        raise ValueError('not members of the batch: ' + ', '.join(missing))
    if row['status'] == DISSOLVED_BATCH:
        if sorted(manifest.get('dissolution', {}).get('released', [])) != sorted(released):
            raise ValueError('the batch was dissolved releasing other members; rerun with the same list')
        return members
    admitted(db, row)
    statuses = {m: db.execute('SELECT status FROM packets WHERE id=?', (m,)).fetchone()[0] for m in members}
    busy = sorted(m for m, status in statuses.items() if status != 'consolidating')
    if busy:
        raise ValueError('batch members are not all consolidating: ' + ', '.join(busy))
    dissolution = {'contract': DISSOLUTION_CONTRACT, 'released': sorted(released),
                   'kept': sorted(set(members) - set(released)), **approval, **(extra or {})}
    manifest['dissolution'] = dissolution
    db.execute('UPDATE batches SET status=?, manifest=? WHERE id=?', (DISSOLVED_BATCH, json.dumps(manifest), batch))
    # Only the kept members return to the pool. The released ones stay consolidating until their release:
    # on 2026-10-07 the composer re-froze all eight members of dissolved batch 8da0711d seven seconds
    # later, the imprint foundation it was dissolved to release among them.
    db.executemany("UPDATE packets SET status='reviewed' WHERE id=?", [(m,) for m in members if m not in released])
    staging.record(db, BATCH_EVENT, {'batch': batch, 'previous_status': row['status'], **dissolution})
    return members


def _release_members(database, released, approved_by, reason, kind, verdict_of):
    """Release each named member of a dissolved batch, skipping the ones an earlier run already released."""
    results = []
    for packet in sorted(released):
        with closing(staging.connect(database)) as db:
            status = db.execute('SELECT status FROM packets WHERE id=?', (packet,)).fetchone()[0]
        if status == 'released':
            results.append({'job_id': packet, 'status': 'released'})
            continue
        results.append(_release(database, packet, approved_by, reason, kind, verdict=verdict_of(packet)))
    return results
