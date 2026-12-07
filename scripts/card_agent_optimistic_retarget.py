"""Checked forward-main successors; no scope, assignment or validation waiver.

Three forms of successor, told apart by the amendment's keys: a sealed proposal
(`prior_receipt_digest`), an unverified checkpoint (`prior_checkpoint_digest`),
and an open integration round nobody had started (`prior_request`, since
2026-10-17: card_agent_integrator_pending_retarget). The third carries forward
whatever its predecessor carried, so a checkpoint survives any number of moves
of main before its continuation round starts.

`require_history` also checks the lineage's other transitions: a scope
amendment (card_agent_optimistic_scope) and, since 2026-10-21, a batch the
integrator re-scoped without the packets it dropped (card_agent_integrator_drop).
"""
from contextlib import closing, ExitStack
import copy
import hashlib
import json
from pathlib import Path
import re

import card_agent_baseline as baseline
import card_agent_fleet_resources as fleet
import card_agent_integrator_drop as drop
import card_agent_optimistic as staging
import card_agent_optimistic_cutover as cutover
import card_agent_optimistic_scope as scope
import card_agent_publish as publisher
import card_agent_store as store

KEY = 'target_reconciliation'
EVENT = 'consolidation-retargeted'
# An open integration round withdrawn by a retarget: the amendment names it under REQUEST, the journal row
# names the batch, the round, the stale target, the new main and the successor.
REQUEST = 'prior_request'
WITHDRAWN = 'integration-request-withdrawn'
# The turn's fleet reservation (card_agent_integrator_resources.acquire): a round with one is running.
CLAIMED = 'integration-resource-reserved'
# What a successor carries forward from the batch it replaces (`retained_work`).
CARRIED = ('prior_commit', 'prior_receipt_digest', 'prior_checkpoint_digest', 'carried')
# Independent main publications are not failed implementation attempts. Bound
# history inspection, while preserving every validation/review retry below it.
MAX_LINEAGE_BATCHES = 256
IDLE = {'review-required','validation-failed','awaiting-review','review-rejected','review-failed','validated-handoff'}
SHA = re.compile(r'[0-9a-f]{40}')


class RetargetHeld(ValueError):
    """Main or process ownership moved; retry the operation, not implementation."""


def retained_work(manifest, receipt=None):
    """What a successor of the batch with `manifest` and its own `receipt`, if sealed, continues.

    `prior_commit` is the commit the successor's proposal must contain and its
    preparation merges first, None when the batch has no retained work; the
    digest key says whether that commit is a sealed proposal or an unverified
    checkpoint; `carried` names the batch that holds the receipt or checkpoint
    and the target it was made on. The batch's own sealed proposal (a reopened
    batch keeps its receipt) comes first, since it contains whatever the batch
    inherited; a withdrawn-round successor otherwise copies its predecessor's,
    so these are the same however many times a round was withdrawn before it
    started.
    """
    amendment = manifest.get(KEY)
    if receipt:
        return {'prior_commit': receipt.get('proposal_commit', receipt['commit']),
                'prior_receipt_digest': staging.digest(receipt),
                'carried': {'batch': receipt['batch_id'], 'target': manifest['target']}}
    if not amendment:
        # A drop successor leaves the older reconciliation out of its manifest, so a reconciliation key is always
        # the newest transition and a drop amendment without one is.
        return drop.retained_work(manifest) or {'prior_commit': None}
    if REQUEST in amendment:
        return {key: amendment[key] for key in CARRIED if key in amendment}
    digest_key = 'prior_checkpoint_digest' if 'prior_checkpoint_digest' in amendment else 'prior_receipt_digest'
    return {'prior_commit': amendment['prior_commit'], digest_key: amendment[digest_key],
            'carried': {'batch': amendment['prior_batch'], 'target': amendment['previous_target']}}


def retained_batch(manifest):
    """The batch whose receipt or checkpoint this lineage continues, or None."""
    return (retained_work(manifest).get('carried') or {}).get('batch')


def round_events(db, kind, batch, number):
    return [json.loads(row[0]) for row in db.execute(
        "SELECT payload FROM history WHERE kind=? AND json_extract(payload,'$.batch')=? "
        "AND json_extract(payload,'$.round')=? ORDER BY id", (kind, batch, number))]


def withdrawn(db, batch, number):
    """The withdrawal of the batch's integration round `number`, or None while it is open or was submitted."""
    found = round_events(db, WITHDRAWN, batch, number)
    if len(found) > 1:
        raise ValueError('integration round has ambiguous withdrawal history')
    return found[0] if found else None


def claimed(db, batch, number):
    """Whether a worker or the unit itself reserved the round's turn: a claimed round runs to its submission."""
    return db.execute("SELECT 1 FROM history WHERE kind=? AND json_extract(payload,'$.intent.request.batch')=? "
                      "AND json_extract(payload,'$.intent.request.round')=?", (CLAIMED, batch, number)).fetchone() is not None


def require_open_round(db, batch, expected):
    """The batch's newest integration request, exactly `expected` (round and head) and never started."""
    requested = [json.loads(row[0]) for row in db.execute(
        "SELECT payload FROM history WHERE kind='integration-requested' AND json_extract(payload,'$.batch')=? "
        'ORDER BY id', (batch,))]
    if not requested or {'round': requested[-1]['round'], 'head': requested[-1]['head']} != expected:
        raise ValueError('retarget lost its exact open integration request')
    number = expected['round']
    if round_events(db, 'integration-submitted', batch, number) or withdrawn(db, batch, number):
        raise ValueError('retarget lost its exact open integration request')
    from card_agent_integrator_checkpoint import retained
    if retained(db, batch):
        raise ValueError('an open round with a retained checkpoint continues through its checkpoint')
    if claimed(db, batch, number):
        raise RetargetHeld('the integration round has started; it finishes and is retargeted at its submission')
    return requested[-1]


def require_withdrawn(db, old, identity, manifest, event, original):
    """A withdrawn-round successor: the predecessor's round was open, unclaimed and unsubmitted when the
    withdrawal named this successor, and the successor carries exactly what the predecessor carried."""
    amendment = manifest[KEY]
    opened = amendment[REQUEST]
    from card_agent_integrator_checkpoint import retained
    withdrawal = withdrawn(db, old['id'], opened['round'])
    requested = round_events(db, 'integration-requested', old['id'], opened['round'])
    if (old['status'] != 'target-superseded'
            or event != {'batch': identity, 'reconciliation': amendment}
            or staging.digest(original) != amendment['prior_manifest_digest']
            or amendment['previous_target'] != original['target']
            or manifest != {**original, 'target': amendment['target'], KEY: amendment}
            or 'prior_commit' not in amendment
            or {key: amendment[key] for key in CARRIED if key in amendment}
            != retained_work(original, json.loads(old['receipt']) if old['receipt'] else None)
            or len(requested) != 1 or requested[0]['head'] != opened['head']
            or set(opened) != {'round', 'head', 'cause'} or requested[0].get('cause') != opened['cause']
            or round_events(db, 'integration-submitted', old['id'], opened['round'])
            or claimed(db, old['id'], opened['round']) or retained(db, old['id'])
            or withdrawal is None
            or {key: withdrawal.get(key) for key in ('batch', 'round', 'head', 'previous_target', 'target', 'successor')}
            != {'batch': old['id'], 'round': opened['round'], 'head': opened['head'],
                'previous_target': original['target'], 'target': amendment['target'], 'successor': identity}):
        raise ValueError('withdrawn-round reconciliation changed original lineage or obligations')


SCOPE_EVENT = 'consolidation-scope-amended'
# Each transition's history kind and the manifest key that holds its amendment.
AMENDMENTS = {EVENT: KEY, SCOPE_EVENT: scope.KEY, drop.EVENT: drop.KEY}


def transition(db, manifest):
    # `dissolve-batch` records the dissolution in the batch's manifest; the batch's identity is the manifest it was
    # frozen with. Dissolved retarget successor 8da0711d (2026-10-07) otherwise failed `status`, and with it every
    # discovery sweep.
    manifest = {k: v for k, v in manifest.items() if k != 'dissolution'}
    identity = staging.digest(manifest)[:24]
    rows = db.execute("SELECT kind,payload FROM history WHERE kind IN (?,?,?) "
                      "AND json_extract(payload,'$.batch')=?", (*AMENDMENTS, identity)).fetchall()
    if len(rows)>1:
        raise ValueError('ambiguous consolidation successor history')
    if rows:
        return rows[0]['kind'],json.loads(rows[0]['payload'])
    if any(key in manifest for key in AMENDMENTS.values()):
        raise ValueError('consolidation successor lacks its exact history')
    return None,None


def require_history(db, manifest):
    """Validate complete immutable transitions, never strip target from scope."""
    ids = []
    while True:
        identity = staging.digest(manifest)[:24]
        if identity in ids or len(ids) >= MAX_LINEAGE_BATCHES:
            raise ValueError('consolidation lineage is cyclic or exceeds its bound')
        ids.append(identity)
        kind,event = transition(db,manifest)
        if kind is None:
            return ids
        amendment = manifest[AMENDMENTS[kind]]
        old = db.execute('SELECT * FROM batches WHERE id=?',(amendment['prior_batch'],)).fetchone()
        if not old:
            raise ValueError('consolidation successor lost its predecessor')
        original = json.loads(old['manifest'])
        if staging.digest(original)[:24] != old['id']:
            raise ValueError('consolidation predecessor manifest changed')
        if kind == EVENT and REQUEST in amendment:
            require_withdrawn(db, old, identity, manifest, event, original)
            baseline.ancestor(staging.config(db)['repo'],original['target'],manifest['target'])
            if manifest['target'] == original['target']:
                raise ValueError('main reconciliation must advance target')
        elif kind == EVENT:
            checkpointed = 'prior_checkpoint_digest' in amendment
            if checkpointed:
                from card_agent_integrator_checkpoint import require_retained
                receipt = require_retained(db, old['id'], amendment['prior_checkpoint_digest'])
                digest_key = 'prior_checkpoint_digest'
            else:
                receipt = json.loads(old['receipt'])
                digest_key = 'prior_receipt_digest'
            if (old['status'] != 'target-superseded'
                    or event != {'batch':identity,'reconciliation':amendment}
                    or staging.digest(original) != amendment['prior_manifest_digest']
                    or staging.digest(receipt) != amendment[digest_key]
                    or ('prior_receipt_digest' in amendment) == checkpointed
                    or receipt.get('proposal_commit',receipt['commit']) != amendment['prior_commit']
                    or amendment['previous_target'] != original['target']
                    or manifest != {**original,'target':amendment['target'],KEY:amendment}):
                raise ValueError('main reconciliation changed original lineage or obligations')
            baseline.ancestor(staging.config(db)['repo'],original['target'],manifest['target'])
            if manifest['target'] == original['target']:
                raise ValueError('main reconciliation must advance target')
        elif kind == drop.EVENT:
            drop.require_transition(db, old, identity, manifest, event, original)
        else:
            # Exact original scope checker remains unchanged. Recursion checks
            # any earlier target transition beneath that scope-created manifest.
            scope.require_history(db,manifest)
        manifest = original


def prior_commit(db, manifest):
    kind,event = transition(db,manifest)
    if kind is None:
        return None
    return manifest[AMENDMENTS[kind]]['prior_commit']


def require_proposal(db, manifest, repo, proposal):
    require_history(db,manifest)
    prior = prior_commit(db,manifest)
    if prior:
        baseline.ancestor(repo,prior,proposal)


def retarget(database, batch, request, worktree, remote='origin'):
    """Replace `batch` with a successor frozen on `expected_main`.

    `request` names the retained work the successor continues: a sealed
    proposal (`expected_receipt_digest`), an unverified checkpoint
    (`expected_checkpoint_digest`) or an open integration round nobody has
    started (`expected_request`, its round and head), which is withdrawn.
    """
    if not isinstance(request, dict):
        raise ValueError('retarget requires exact receipt, main, approver and reason')
    unstarted = 'expected_request' in request
    checkpointed = 'expected_checkpoint_digest' in request
    digest_key = 'checkpoint_digest' if checkpointed else 'receipt_digest'
    expected = 'expected_request' if unstarted else 'expected_' + digest_key
    if set(request) != {expected,'expected_main','approved_by','reason'}:
        raise ValueError('retarget requires exact receipt, main, approver and reason')
    opened = request[expected] if unstarted else None
    if unstarted and (not isinstance(opened, dict) or set(opened) != {'round', 'head'} or type(opened['round']) is not int
                      or opened['round'] < 1 or not isinstance(opened['head'], str) or not SHA.fullmatch(opened['head'])):
        raise ValueError('retarget of an open round requires its exact round and head')
    for key in ('approved_by','reason'):
        if not isinstance(request[key],str) or not 1<=len(request[key].strip())<=2000:
            raise ValueError('retarget requires a named approver and bounded reason')
    worktree = Path(worktree).resolve()
    if worktree.exists():
        raise ValueError('retarget requires a new consolidation worktree')
    with closing(staging.connect(database)) as db:
        cfg = dict(staging.config(db))
        fences = [json.loads(r[0]) for r in db.execute("SELECT payload FROM history WHERE kind='legacy-canary-fence' ORDER BY id DESC")]
    repo,target = Path(cfg['repo']),request['expected_main']
    publisher.exact_commit(repo,target)
    url = publisher.remote_url(repo,remote,publisher.BRANCH)
    if publisher.remote_head(repo,remote) != target:
        raise RetargetHeld('retarget requires the exact observed main tip')
    with ExitStack() as stack:
        owners = {}
        for path in sorted({f['database'] for f in fences}):
            if not Path(path).is_file():
                raise ValueError('retarget resource coordinator unavailable')
            owner = stack.enter_context(closing(store.connect(Path(path))))
            stack.enter_context(owner)
            owner.execute('BEGIN IMMEDIATE')
            owners[path] = owner
        db = stack.enter_context(closing(staging.connect(database)))
        stack.enter_context(db)
        db.execute('BEGIN IMMEDIATE')
        if dict(staging.config(db)) != cfg or cfg['paused']:
            # An operator pause or a moving staging boundary is a wait, not a failure of this batch.
            raise RetargetHeld('owner pause or staging boundary changed before retarget')
        old = db.execute('SELECT * FROM batches WHERE id=?',(batch,)).fetchone()
        allowed = {'merging', 'conflict'} if checkpointed or unstarted else IDLE
        if not old or old['status'] not in allowed:
            raise ValueError('retarget requires an idle sealed unpublished proposal')
        manifest = json.loads(old['manifest'])
        if staging.digest(manifest)[:24] != batch:
            raise ValueError('retarget proposal or manifest changed')
        work = receipt = None
        if unstarted:
            opened = require_open_round(db, batch, opened)
            work = retained_work(manifest, json.loads(old['receipt']) if old['receipt'] else None)
        elif checkpointed:
            from card_agent_integrator_checkpoint import require_retained
            receipt = require_retained(db, batch, request['expected_checkpoint_digest'])
        else:
            receipt = json.loads(old['receipt'])
        ids = require_history(db,manifest)
        count = sum(transition(db,json.loads(db.execute('SELECT manifest FROM batches WHERE id=?',(i,)).fetchone()[0]))[0] == EVENT for i in ids)
        if len(ids) >= MAX_LINEAGE_BATCHES:
            raise ValueError('main reconciliation history exceeds its inspection bound; retain it for checked continuation')
        if unstarted:
            retained_proposal = work['prior_commit']
        else:
            if (staging.digest(receipt) != request['expected_' + digest_key] or receipt.get('manifest') != manifest
                    or receipt.get('batch_id') != batch):
                raise ValueError('retarget proposal or manifest changed')
            if baseline.commit(repo,receipt['commit']) != receipt['tree']:
                raise ValueError('retained proposal tree changed')
            retained_proposal = receipt.get('proposal_commit',receipt['commit'])
            baseline.ancestor(repo,retained_proposal,receipt['commit'])
        baseline.ancestor(repo,manifest['target'],target)
        if target == manifest['target']:
            raise ValueError('retarget must advance main')
        marks = ','.join('?' for _ in ids)
        if db.execute(f"SELECT 1 FROM history WHERE kind IN ('publication-intended','publication-completed') "
                      f"AND json_extract(payload,'$.batch') IN ({marks})",ids).fetchone():
            raise ValueError('retarget cannot replace a retained publication intent')
        for job in [p['job'] for p in manifest['packets']]:
            packet = db.execute('SELECT * FROM packets WHERE id=?',(job['job_id'],)).fetchone()
            original = next(p for p in manifest['packets'] if p['job']['job_id'] == job['job_id'])
            if (not packet or packet['status'] != 'consolidating' or packet['digest'] != staging.digest(job)
                    or json.loads(packet['job']) != job or json.loads(packet['candidate']) != original['candidate']):
                raise ValueError('retarget lost frozen candidate lineage')
            for card in job['cards']:
                held = db.execute('SELECT packet FROM reservations WHERE key=?',('oracle:'+card['oracle_id'],)).fetchone()
                if not held or held[0] != job['job_id']:
                    raise ValueError('retarget lost its card reservation')
            if fences:
                fence = next((f for f in fences if job['job_id'] in f['jobs']),None)
                if not fence or fence['jobs'][job['job_id']] != packet['digest']:
                    raise ValueError('retarget lost its exact legacy fence')
                cutover.require(owners[fence['database']],fence)
        for owner in owners.values():
            if store.leasing_paused(owner):
                raise RetargetHeld('global owner pause blocks retarget')
            identities = ids + [p['job']['job_id'] for p in manifest['packets']]
            suffixes = {f':{Path(database).resolve()}:{i}' for i in identities}
            if any(any(r['owner']['stage'].endswith(s) or r['owner']['stage'].startswith(
                    ('optimistic-integrator' + s + ':r', 'optimistic-preflight' + s + ':r'))
                    for s in suffixes) for r in fleet.active(owner)):
                raise RetargetHeld('retarget requires stopped prior stage owners')
            if owner.execute(f"SELECT 1 FROM events WHERE entity_type='optimistic-batch' "
                             f"AND event_type IN ('publication-intended','publication-completed') AND entity_id IN ({marks})",ids).fetchone():
                raise ValueError('retarget cannot replace a retained publication intent')
        if publisher.remote_head(repo,remote) != target:
            raise RetargetHeld('main moved before retarget admission')
        if unstarted:
            continued = {REQUEST: {'round': opened['round'], 'head': opened['head'], 'cause': opened.get('cause')}, **work}
        else:
            continued = {'prior_' + digest_key: staging.digest(receipt), 'prior_commit': retained_proposal}
        amendment = {'prior_batch':batch,'prior_manifest_digest':staging.digest(manifest), **continued,
            'previous_target':manifest['target'],'target':target,'approved_by':request['approved_by'],
            'reason':request['reason'],'remote':remote,'remote_url_sha256':hashlib.sha256(url.encode()).hexdigest()}
        successor = {**copy.deepcopy(manifest),'target':target,KEY:amendment}
        identity = staging.digest(successor)[:24]
        db.execute("INSERT INTO batches VALUES(?,?,'frozen',?,NULL)",(identity,json.dumps(successor),str(worktree)))
        db.execute("UPDATE batches SET status='target-superseded' WHERE id=?",(batch,))
        staging.record(db,EVENT,{'batch':identity,'reconciliation':amendment})
        if unstarted:
            # The worker never sees this round again: the batch is no longer active, and `open_request` reads this.
            staging.record(db, WITHDRAWN, {'batch': batch, 'round': opened['round'], 'head': opened['head'],
                'cause': opened.get('cause'), 'executor': opened.get('executor'), 'previous_target': manifest['target'],
                'target': target, 'successor': identity, 'reason': request['reason']})
        staging.record(db,'batch-frozen',{'id':identity,'manifest_digest':staging.digest(successor)})
        return {'batch':identity,'prior_batch':batch,'status':'frozen','target':target,'reconciliation_number':count+1,
                **({'withdrawn_round': opened['round']} if unstarted else {})}
