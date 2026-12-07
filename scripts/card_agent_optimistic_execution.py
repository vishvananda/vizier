"""Reuse production editor, focused checks and independent semantic reviewer."""

from contextlib import closing
import base64
import hashlib
import importlib.util
import json
import os
from pathlib import Path
import re
import secrets
import shutil
import subprocess
import sys
import tempfile

import card_agent_optimistic as staging
import card_agent_backend as backend
import card_agent_contract as contract
import card_agent_baseline as baseline
import card_agent_reports as reports
import card_agent_review as review
import card_agent_draft as draft
import card_agent_optimistic_resources as resources
import card_agent_model_group_proof as model_group_proof
import card_agent_profiles as profiles
from card_agent_process import bounded_run, observe_groups
from card_agent_resources import verification_environment
import validation_timing as timing
from validation_limits import CHECK_TIMEOUT_SECONDS
from card_agent_paths import ROOT

MAX_ATTEMPTS = 3
# An operator may raise one stage's ceiling with a recorded reason, the way the
# repair supervisor grants an extra turn. The default stays the policy; the
# override is an auditable exception, never a silent reset, and it only ever
# raises so a recorded exception cannot shorten the ordinary budget.
ALLOWANCE_KIND = 'stage-attempt-allowance'
# An open-grant packet builds engine support over hours, and its early parks
# were operational: time and tool budgets, not a wrong approach.
OPEN_MAX_ATTEMPTS = 6
# A failed validation or review returns to the integrator that built the
# proposal, never to an editor. Each reopen costs a full revalidation.
# A validated handoff returns when the handoff refuses its proposal for a reason the tree can repair
# (card_agent_optimistic_handoff.ProposalRefused), never once a publication intent is retained.
REOPENABLE = {'validation-failed', 'review-rejected', 'review-failed', 'validated-handoff'}
MAX_REOPENS = 6


MAX_DRAFT_ATTEMPT_SCAN = 8
REVIEWABLE_DECISIONS = {'needs_review', 'needs_foundation'}
# Runner stages that mean the editor ran out of room on a packet it could not finish, as opposed
# to an interruption or an infrastructure failure. Every candidate is finished by the packet
# reviewer anyway, so another editor attempt only delays that: of 65 packets through 2026-09-18,
# 47 reached review only after parks, a median of two more attempts and 3.2 hours later.
OUT_OF_ROOM = {'agent-timeout'}
# A second stop of these kinds is no longer worth a third editor attempt.
REPEATED = {'agent-failed', 'exit-criteria-unmet'}
# The runner grants open-root editors six hours.  Its owner must outlive that
# ceiling so a legitimate long edit is not killed by the dispatch wrapper.
EDITOR_WRAPPER_TIMEOUT_SECONDS = 7 * 60 * 60
# The runner gives an open-grant review six hours and says so in its task; this wrapper stopped it at three.
# Four reviews on 2026-09-20 were killed here mid-repair and recorded as operational timeouts. As for the
# editor, the owner must outlive the ceiling of the process it owns.
PACKET_REVIEW_WRAPPER_TIMEOUT_SECONDS = 7 * 60 * 60
# A review is stuck when it used all its time or a whole budget and still had work left. After this many on
# one packet the next review starts on the role's escalation binding, from the same retained draft.
STUCK_REVIEWS_BEFORE_ESCALATION = 2
# A runner retains its unverified draft while shutting down, and that
# checkpoint is megabytes of worktree diff. The default two-second stop grace
# SIGKILLs it mid-write, so a wrapper deadline threw away every hour the
# attempt had spent. This is an upper bound: a runner that exits promptly is
# not waited on.
RUNNER_STOP_GRACE_SECONDS = 120


def draft_attempts(db, job_id, current, start_kind='editor-started'):
    """Newest-first retained attempt directories, the packet's current one first."""
    ordered = [current]
    if db is None:
        return ordered
    rows = db.execute("SELECT payload FROM history WHERE kind=? AND "
                      "json_extract(payload,'$.job_id')=? ORDER BY id DESC LIMIT ?",
                      (start_kind, job_id, MAX_DRAFT_ATTEMPT_SCAN)).fetchall()
    for row in rows:
        value = json.loads(row[0]).get('attempt')
        if isinstance(value, str) and value and value not in ordered:
            ordered.append(value)
    return ordered


def retained_draft(row, expected=None, db=None, *, assignment=None,
                   start_kind='editor-started'):
    """Recheck the prior runner's exact, unverified checkpoint without granting credit.

    A launch that dies before its runner retains a draft kept nothing, so it must
    not hide the draft the previous attempt left behind: the fleet fault of
    2026-09-13 (a runtime worktree deployed without research/snapshots) killed
    three editors inside a second each and orphaned two large drafts this way,
    and the full disk of 2026-09-14 orphaned another after 36 minutes of work.
    An attempt is skipped when it retained nothing at all: no `state.json`, or
    one naming no checkpoint. An attempt that did retain a checkpoint and then
    fails any check still raises, because then the draft itself really did change.
    """
    job = assignment or json.loads(row['job'])
    if not row['attempt']:
        raise ValueError('draft retry requires a retained previous runner attempt')
    for attempt in draft_attempts(db, job['job_id'], row['attempt'], start_kind):
        directory = Path(attempt) / 'jobs' / job['job_id']
        try:
            state_bytes = draft.read_bounded(directory / 'state.json')
        except OSError:
            continue
        state = json.loads(state_bytes)
        # A runner that dies mid-attempt still leaves the state it started from,
        # which carries the draft it resumed rather than one of its own. Reading
        # that as a failed check would strand the older attempt's real draft.
        if state.get('draft_checkpoint') is None:
            continue
        return checked_draft(job, directory, state, expected)
    raise ValueError('draft retry found no attempt that retained its own state')


def checked_draft(job, directory, state, expected=None):
    """Every retained-draft guarantee, applied to one exact attempt directory."""
    previous_job = json.loads(draft.read_bounded(directory / 'job.json'))
    descriptor = state.get('draft_checkpoint')
    if not isinstance(descriptor, dict) or descriptor.get('verification') != 'unverified':
        raise ValueError('retained draft descriptor is missing or verified')
    if descriptor.get('path') != str(directory / 'draft-checkpoint.json'):
        raise ValueError('retained draft descriptor path changed')
    if expected is not None and descriptor != expected:
        raise ValueError('retained draft descriptor changed after authorization')
    if draft.job_binding(previous_job) != draft.job_binding(job):
        raise ValueError('retained draft original assignment changed')
    parent = draft.identifier(previous_job.get('attempt_id', job['job_id']))
    if descriptor.get('attempt_id') != parent:
        raise ValueError('retained draft parent attempt changed')
    data = draft.read_bounded(Path(descriptor['path']))
    if hashlib.sha256(data).hexdigest() != descriptor.get('sha256'):
        raise ValueError('retained draft checkpoint digest changed')
    checkpoint = draft.validate_checkpoint(json.loads(data), job, parent)
    if (descriptor.get('changed_paths') != [item['path'] for item in checkpoint['files']]
            or descriptor.get('parent') != checkpoint['parent']):
        raise ValueError('retained draft descriptor differs from its checkpoint')
    return descriptor, data


def materialize_reviewable_draft(
    repository, job, data, directory, *, candidate_job=None, candidate_source=None
):
    """Package an unverified checkpoint as a direct-base seed for packet review.

    This grants no validation credit. The ordinary packet review restores
    the diff, finishes required files, and must pass every normal exit gate.
    """
    directory = Path(directory).resolve()
    directory.mkdir(parents=True, exist_ok=False)
    checkpoint = draft.validate_checkpoint(
        json.loads(data), job, json.loads(data)['attempt_id'])
    candidate_job = candidate_job or job
    candidate_source = candidate_source or job
    if ('executor_provenance' not in candidate_source
            or 'execution' not in candidate_source):
        raise ValueError('draft candidate source lacks retained execution provenance')
    files = draft.validate_files(checkpoint, job)
    if (len(files) > candidate_job['path_grant']['max_changed_files']
            or any(not contract.grant_allows(candidate_job['path_grant'], path)
                   for path, _, _ in files)):
        raise ValueError('retained draft exceeds the corrected assignment grant')
    worktree = directory / 'worktree'
    bundle = directory / 'reviewable-draft.bundle'
    base = job['base_commit']
    repository = Path(repository).resolve()
    staging.git(repository, 'worktree', 'add', '--detach', str(worktree), base)
    try:
        for relative, mode, content in files:
            path = draft.safe_file(worktree, relative)
            draft.check_base_path(worktree, base, relative)
            if content is None:
                path.unlink(missing_ok=True)
            else:
                path.parent.mkdir(parents=True, exist_ok=True)
                with os.fdopen(os.open(path, os.O_WRONLY | os.O_CREAT | os.O_TRUNC | os.O_NOFOLLOW,
                                       0o600), 'wb') as output:
                    output.write(content)
                path.chmod(0o755 if mode == '100755' else 0o644)
        changed = draft.changed_paths(worktree, base)
        if not changed:
            raise ValueError('reviewable draft contains no changed files')
        staging.git(worktree, 'add', '--all')
        staging.git(worktree, '-c', 'user.name=Card Agent',
                    '-c', 'user.email=card-agent@vizier.invalid',
                    'commit', '-qm', f"Retain {candidate_job['job_id']} draft for packet review")
        commit = staging.git(worktree, 'rev-parse', 'HEAD')
        tree = staging.git(worktree, 'rev-parse', 'HEAD^{tree}')
        staging.git(worktree, 'bundle', 'create', str(bundle), 'HEAD', '^' + base)
    finally:
        try:
            staging.git(repository, 'worktree', 'remove', '--force', str(worktree))
        finally:
            shutil.rmtree(worktree, ignore_errors=True)
    return {
        'contract': 'card-edit-candidate-v1', 'schema_version': 1,
        'job_id': candidate_job['job_id'], 'base_commit': base, 'commit': commit, 'tree': tree,
        'bundle': str(bundle), 'bundle_sha256': hashlib.sha256(bundle.read_bytes()).hexdigest(),
        'changed_paths': changed, 'claims': candidate_job['claims'], 'verification': 'unverified',
        'executor_provenance': candidate_source['executor_provenance'],
        'execution': candidate_source['execution'],
    }


def superseded_review_draft(database, predecessor, successor, directory):
    """Rebind one failed review checkpoint to a broader same-card assignment.

    The predecessor remains immutable. The returned candidate is a fresh bundle
    on the exact recorded review base, built from the checked stopped reviewer
    checkpoint and carrying the successor identity and claims.
    """
    with closing(staging.connect(database)) as db:
        row = db.execute('SELECT * FROM packets WHERE id=?', (predecessor,)).fetchone()
        if (not row or row['status'] != 'review-failed' or not row['candidate']
                or not row['attempt']):
            raise ValueError('review draft supersession requires a failed retained review')
        original = json.loads(row['job'])
        implementation = json.loads(row['candidate'])
        pinned = staging.retained_review_base(db, predecessor)
        if pinned is None:
            raise ValueError('review draft supersession requires a recorded review base')
        staging.successor_job(original, successor, review_base=pinned)
        review_job = {**original, 'execution_profile': 'opus-packet-review',
                      'base_ref': pinned, 'base_commit': pinned}
        descriptor, data = retained_draft(
            row, db=db, assignment=review_job, start_kind='packet-review-started')
        repository = staging.config(db)['repo']
    candidate = materialize_reviewable_draft(
        repository, review_job, data, directory, candidate_job=successor,
        candidate_source=implementation)
    return {'candidate': candidate, 'review_base': pinned,
            'checkpoint_sha256': descriptor['sha256'],
            'parent_attempt_id': descriptor['attempt_id']}


def handoff_unfinished(database, repository, identity, directory):
    """Hand the draft of an editor that ran out of room to the packet reviewer, or return None.

    It applies only to a stop the runner itself classified, with edits retained. An interrupted
    or never-started attempt has no such stage and parks as before.
    """
    output = Path(directory) / 'jobs' / identity
    try:
        job = packet_job(database, identity)
        if job is not None and foundation_job(job):
            return None  # No model reviewer takes a foundation packet's draft; it parks for an editor retry.
        state = json.loads(draft.read_bounded(output / 'state.json'))
        stage = state.get('stage')
        with closing(staging.connect(database)) as db:
            parks = db.execute("SELECT COUNT(*) FROM history WHERE kind='editor-parked' "
                               "AND json_extract(payload,'$.job_id')=?", (identity,)).fetchone()[0]
        if state.get('draft_checkpoint') is None or not (
                stage in OUT_OF_ROOM or stage in REPEATED and parks):
            return None
        job = json.loads(draft.read_bounded(output / 'job.json'))
        descriptor, data = checked_draft(job, output, state)
        candidate = materialize_reviewable_draft(repository, job, data, Path(directory) / 'reviewable-draft')
        source = {'decision': 'unfinished', 'attempt': str(directory), 'checkpoint_sha256': descriptor['sha256'],
                  'reason': f'the editor stopped at {stage} without a result; its retained draft may be partial'}
        return {'status': 'candidate', 'job_id': identity, 'candidate': candidate,
                'handoff': staging.reviewable_draft(database, identity, candidate, source)}
    except (OSError, ValueError, KeyError, TypeError, subprocess.SubprocessError) as error:
        print(f'unfinished draft not handed to packet review: {error}', file=sys.stderr)
        return None


def handoff_parked_draft(database, identity, directory):
    """Recover a parked review/foundation checkpoint into the review queue."""
    with closing(staging.connect(database)) as db:
        row = db.execute('SELECT * FROM packets WHERE id=?', (identity,)).fetchone()
        if not row or row['status'] != 'parked' or not row['attempt'] or row['candidate']:
            raise ValueError('only a parked packet with a retained attempt can be handed off')
        attempt = row['attempt']
        repository = staging.config(db)['repo']
    output = Path(attempt) / 'jobs' / identity
    outcome = blocked_outcome(output)
    if outcome is None or outcome['decision'] not in REVIEWABLE_DECISIONS:
        raise ValueError('parked packet did not request packet review or foundation work')
    state = json.loads(draft.read_bounded(output / 'state.json'))
    job = json.loads(draft.read_bounded(output / 'job.json'))
    descriptor, data = checked_draft(job, output, state)
    candidate = materialize_reviewable_draft(repository, job, data, directory)
    source = {'decision': outcome['decision'], 'reason': outcome['reason'],
              'attempt': attempt, 'checkpoint_sha256': descriptor['sha256']}
    event = staging.reviewable_draft(database, identity, candidate, source)
    return {'status': 'candidate', 'job_id': identity, 'candidate': candidate,
            'handoff': event}


def attempt_allowance(db, kind, identity):
    """The highest granted ceiling for one stage, or None when none was granted."""
    granted = [json.loads(r[0]) for r in db.execute(
        "SELECT payload FROM history WHERE kind=? ORDER BY id", (ALLOWANCE_KIND,))]
    ceilings = [v["limit"] for v in granted
                if v.get("stage") == kind and v.get("identity") == identity
                and type(v.get("limit")) is int and v["limit"] > 0]
    return max(ceilings) if ceilings else None


def grant_attempts(database, kind, identity, limit, reason):
    """Raise one stage's attempt ceiling with a bounded, recorded reason.

    Retrying an operator-authorized continuation is not a policy failure: an
    attempt that died on host capacity says nothing about the work. The repair
    supervisor already grants extra turns this way for its own incidents; this
    gives the staging stages the same explicit, retained exception instead of
    forcing a hand edit of the staging database.
    """
    if kind not in ('editor', 'packet-review', 'validation', 'review'):
        raise ValueError('allowance requires a known stage')
    if not isinstance(reason, str) or not 1 <= len(reason.strip()) <= 2000:
        raise ValueError('allowance requires a bounded explicit reason')
    if type(limit) is not int or not 1 <= limit <= 100:
        raise ValueError('allowance limit must be from 1 through 100')
    with closing(staging.connect(database)) as db, db:
        db.execute('BEGIN IMMEDIATE')
        row = db.execute('SELECT status FROM packets WHERE id=?', (identity,)).fetchone()
        if not row:
            raise ValueError('allowance requires an admitted packet')
        prior = attempt_allowance(db, kind, identity)
        granted = max(limit, prior or 0)
        staging.record(db, ALLOWANCE_KIND, {
            'stage': kind, 'identity': identity, 'limit': granted,
            'prior_limit': prior, 'reason': reason.strip()})
        return {'stage': kind, 'identity': identity, 'limit': granted, 'prior_limit': prior}


def stage_channel_hold(kind, job=None):
    """The active hold on the credential a stage's role would spend; an editor's role is its packet's."""
    profile_name = {'editor': (job or {}).get('execution_profile', 'luna-edit'),
                    'packet-review': 'opus-packet-review',
                    'validation': None, 'review': 'astra-review'}.get(kind)
    if profile_name is None:
        return None
    channel = profiles.credential_channel(profiles.resolve(profile_name).backend)
    if not channel:
        return None
    value = backend.capacity_hold(channel)
    return None if value is None else {'channel': channel, 'capacity_hold': value}


def native_refused_before_runner(db, identity, attempt):
    """Whether the packet's last review was a native foundation review that failed before its runner started.

    Only the exact attempt counts: its start is the newest packet-review start, recorded native for the foundation
    editor, and a failure of that same attempt follows it. The runner, had it started, would have written the
    attempt's state; the caller requires that state to be absent.
    """
    import card_agent_foundation_review as foundation_review
    events = [(number, kind, json.loads(payload)) for number, kind, payload in db.execute(
        "SELECT id,kind,payload FROM history WHERE kind IN ('packet-review-started','packet-review-failed') "
        "AND json_extract(payload,'$.job_id')=? ORDER BY id", (identity,))]
    starts = [(number, value) for number, kind, value in events if kind == 'packet-review-started']
    if not starts or not attempt:
        return False
    started_at, start = starts[-1]
    return (start.get('mode') == 'native' and start.get('reason') == foundation_review.REASON
            and start.get('attempt') == attempt
            and any(kind == 'packet-review-failed' and number > started_at and value.get('attempt') == attempt
                    for number, kind, value in events))


def retry(database, kind, identity, reason, *, resume_draft=False, repair_with_model=False):
    """Requeue a failed stage explicitly, retaining every prior receipt and path."""
    stages = {'editor': ('packets', 'parked', 'queued'),
              'packet-review': ('packets', 'review-failed', 'candidate'),
              'validation': ('batches', 'validation-failed', 'review-required'),
              'review': ('batches', 'review-failed', 'awaiting-review')}
    if kind not in stages or not isinstance(reason, str) or not reason.strip() or len(reason.encode()) > 4096:
        raise ValueError('retry requires a known stage and a reason')
    if resume_draft and (kind not in {'editor', 'packet-review'}
                         or len(reason) > draft.MAX_RETRY_REASON_CHARS):
        raise ValueError('draft resume requires an editor or packet-review retry reason of at most 500 characters')
    if repair_with_model and kind != 'packet-review':
        raise ValueError('model repair requires a packet-review retry')
    # A granted allowance raises the attempt ceiling; it does not make a spent
    # credential spendable. Requeuing into a hold would burn the granted
    # attempt and strand another reservation, so refuse until the channel frees.
    job = packet_job(database, identity) if kind in {'editor', 'packet-review'} else None
    hold = stage_channel_hold(kind, job)
    # A template or foundation packet's review is native and spends no credential.
    if hold is not None and not (kind == 'packet-review' and job is not None
                                and native_review(job) and not repair_with_model):
        raise ValueError(
            f'{kind} cannot start while {hold["channel"]} capacity is held until its recorded reset')
    table, failed, ready = stages[kind]
    with closing(staging.connect(database)) as db, db:
        db.execute('BEGIN IMMEDIATE')
        row = db.execute(f'SELECT * FROM {table} WHERE id=?', (identity,)).fetchone()
        if not row or row['status'] != failed:
            raise ValueError('only a failed stage can be retried; semantic rejection requires a new proposal')
        previous = [json.loads(r[0]) for r in db.execute(
            "SELECT payload FROM history WHERE kind='stage-retry'")]
        identities = [identity]
        if table == 'batches' and any(k in json.loads(row['manifest'])
                                      for k in ('scope_amendment','target_reconciliation','packet_drop')):
            from card_agent_optimistic_retarget import require_history
            identities = require_history(db,json.loads(row['manifest']))
        count = sum(p['stage'] == kind and p['identity'] in identities for p in previous)
        from card_agent_optimistic_transfer import editor_limit
        attempts = OPEN_MAX_ATTEMPTS if (kind == 'editor'
                                         and json.loads(row['job'])['path_grant'].get('roots')) else MAX_ATTEMPTS
        limit = editor_limit(db,identity,attempts) if kind == 'editor' else attempts
        granted = attempt_allowance(db, kind, identity)
        if granted is not None:
            limit = max(limit, granted)
        if count >= limit - 1:
            raise ValueError('stage retry budget exhausted')
        assignment = None
        start_kind = 'editor-started'
        if repair_with_model and not foundation_job(json.loads(row['job'])):
            raise ValueError('model repair is only for a failed native foundation check')
        prior_model_repair = (kind == 'packet-review' and
                              resources.model_repair(db, identity))
        if repair_with_model and not prior_model_repair:
            state_path = Path(row['attempt'] or '') / 'jobs' / identity / 'state.json'
            if not state_path.exists() and native_refused_before_runner(db, identity, row['attempt']):
                # The native review refused the candidate before its runner started (the template opt-out
                # check, foundation corpus-fnd-e49a88ac, 2026-10-16), so it seeded no draft. The
                # model reviewer starts from the candidate itself, as an ordinary model review does.
                if resume_draft:
                    raise ValueError('a native review refused before its runner retained no draft to resume')
            elif not resume_draft:
                raise ValueError('model repair requires a packet-review retry with its retained draft')
            else:
                try:
                    prior_state = json.loads(draft.read_bounded(state_path))
                except (OSError, ValueError) as error:
                    raise ValueError('model repair requires the failed native review state') from error
                if prior_state.get('stage') != 'native-foundation-review':
                    raise ValueError('model repair requires a failed native foundation check')
        elif repair_with_model and not resume_draft:
            raise ValueError('model repair requires a packet-review retry with its retained draft')
        if kind == 'packet-review' and resume_draft and native_review(json.loads(row['job'])) and not repair_with_model:
            raise ValueError('a native review retains no draft to resume')
        if kind == 'packet-review':
            assignment = {**json.loads(row['job']), 'execution_profile': (
                json.loads(row['job'])['execution_profile']
                if repair_with_model and not prior_model_repair else 'opus-packet-review')}
            # Rebuild the assignment the way run_packet_review does, pin included.
            # A review is pinned to the staging base of its first start, which is
            # later than the packet's admitted base whenever the base advanced
            # between admission and review. Rebuilding without that pin gives the
            # retained draft a different base_commit, so its binding check always
            # failed and no such packet could ever resume its own draft.
            pinned = staging.recorded_review_base(db, identity)
            if pinned is not None:
                assignment['base_ref'] = pinned
            start_kind = 'packet-review-started'
        retained = ({'draft_checkpoint': retained_draft(
            row, db=db, assignment=assignment, start_kind=start_kind)[0]}
            if resume_draft else {})
        staging.record(db, 'stage-retry', {'stage': kind, 'identity': identity,
            'attempt_number': count + 2, 'reason': reason, 'previous': dict(row), **retained,
            **({'repair_with_model': True,
                'native_seed_draft': not prior_model_repair} if repair_with_model else {})})
        db.execute(f'UPDATE {table} SET status=? WHERE id=?', (ready, identity))
    return {'stage': kind, 'identity': identity, 'status': ready, 'attempt_number': count + 2}


def reopen(database, identity, reason, evidence=None):
    """Return a failed proposal to its integrator on the same worktree."""
    if not isinstance(reason, str) or not reason.strip() or len(reason.encode()) > 4096:
        raise ValueError('reopen requires a bounded reason')
    evidence = {} if evidence is None else evidence
    if not isinstance(evidence, dict) or len(json.dumps(evidence).encode()) > 65536:
        raise ValueError('reopen evidence must be a bounded object')
    with closing(staging.connect(database)) as db, db:
        db.execute('BEGIN IMMEDIATE')
        row = db.execute('SELECT * FROM batches WHERE id=?', (identity,)).fetchone()
        if not row or row['status'] not in REOPENABLE:
            raise ValueError('only a failed validation or review, or a refused handoff, returns to its integrator')
        if row['status'] == 'validated-handoff' and db.execute(
                "SELECT 1 FROM history WHERE kind IN ('publication-intended','publication-completed') "
                "AND json_extract(payload,'$.batch')=?", (identity,)).fetchone():
            raise ValueError('a batch with a retained publication intent cannot return to its integrator')
        if not Path(row['worktree']).is_dir():
            raise ValueError('reopen requires the retained consolidation worktree')
        from card_agent_optimistic_retarget import require_history
        lineage = require_history(db, json.loads(row['manifest']))
        marks = ','.join('?' for _ in lineage)
        # An operator who unblocks a batch grants it a fresh allowance.
        cleared = db.execute("SELECT COALESCE(MAX(id),0) FROM history WHERE kind='integration-unblocked' "
                             f"AND json_extract(payload,'$.batch') IN ({marks})", lineage).fetchone()[0]
        count = db.execute("SELECT COUNT(*) FROM history WHERE kind='consolidation-reopened' AND id>? "
                           f"AND json_extract(payload,'$.batch') IN ({marks})", (cleared, *lineage)).fetchone()[0]
        if count >= MAX_REOPENS:
            raise ValueError('integrator reopen budget exhausted')
        receipt = json.loads(row['receipt']) if row['receipt'] else None
        staging.record(db, 'consolidation-reopened', {
            'batch': identity, 'from': row['status'], 'reason': reason, 'evidence': evidence,
            'receipt_digest': staging.digest(receipt) if receipt else None, 'reopen_number': count + 1})
        db.execute("UPDATE batches SET status='merging' WHERE id=?", (identity,))
    return {'batch': identity, 'status': 'merging', 'reopen_number': count + 1}


def module(name):
    spec = importlib.util.spec_from_file_location(name.replace('-','_'),ROOT/'scripts'/f'{name}.py')
    value = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(value)
    return value


def start_editor(database, identity, directory, *, dispatch_token=None, remote=None, resource=None):
    """Mark one queued packet running and record its editor start; the runner's inputs, or a capacity hold.

    Shared by the staging host's dispatcher (`run_packet`) and a remote editor host
    (`card_agent_optimistic_remote_editor.prepare`), so a packet starts the same way wherever its editor runs.
    `remote` ({'host', 'token'}) marks a start whose runner runs on that host; `resource` is its fleet
    reservation, which the dispatcher instead binds through `resources.metered`.
    """
    with closing(staging.connect(database)) as db, db:
        db.execute('BEGIN IMMEDIATE')
        if staging.config(db)['paused']:
            raise ValueError('new editor starts are paused')
        row = db.execute('SELECT * FROM packets WHERE id=?',(identity,)).fetchone()
        if not row or row['status']!='queued':
            raise ValueError('packet already started or unavailable')
        source_job = json.loads(row['job'])
        profile = profiles.resolve(source_job.get('execution_profile', 'luna-edit'))
        channel = None if resources.editor_is_native(source_job) else profiles.credential_channel(profile.backend)
        if channel and (hold := backend.capacity_hold(channel)) is not None:
            return {'status': 'held', 'job_id': identity,
                    'reason': 'Claude capacity is held until its recorded reset',
                    'capacity_hold': hold}
        repository = staging.config(db)['repo']
        retry_note = db.execute("SELECT id,payload FROM history WHERE kind='stage-retry' "
            "AND json_extract(payload,'$.stage')='editor' AND json_extract(payload,'$.identity')=? "
            "ORDER BY id DESC LIMIT 1", (identity,)).fetchone()
        attempt_id = draft.identifier(identity + '-attempt-' + secrets.token_hex(6)) if retry_note else identity
        envelope = None
        if retry_note:
            note = json.loads(retry_note['payload'])
            if 'draft_checkpoint' in note:
                if note['previous']['job'] != row['job'] or note['previous']['digest'] != row['digest']:
                    raise ValueError('draft retry assignment changed after authorization')
                descriptor, data = retained_draft(note['previous'], note['draft_checkpoint'], db=db)
                envelope = {'authorization': {'contract': draft.CONTINUATION,
                    **draft.job_binding(json.loads(row['job'])),
                    'parent_attempt_id': descriptor['attempt_id'], 'attempt_id': attempt_id,
                    'checkpoint_sha256': descriptor['sha256'],
                    'authorization': {'event_id': retry_note['id'],
                        'event_type': 'terminal-retry-authorized', 'reason': note['reason']}},
                    'checkpoint_base64': base64.b64encode(data).decode()}
                draft.validate_continuation(envelope, json.loads(row['job']), attempt_id)
        # A rebased successor (card_agent_optimistic_rebase) starts from its predecessor's rebased change set.
        import card_agent_optimistic_rebase as rebase
        seed = rebase.seed_for(db, identity) if not retry_note else None
        seed_patch = rebase.read_patch(seed) if seed else None
        db.execute("UPDATE packets SET status='running',attempt=? WHERE id=?",(str(directory),identity))
        binding = {'fleet_resource': resource} if resource else resources.resource_binding()
        staging.record(db,'editor-started',{'job_id':identity,'attempt':str(directory),'attempt_id':attempt_id,
                                          **({'dispatch_token': dispatch_token} if dispatch_token else {}),
                                          **({'mode': 'remote', **remote} if remote else {}),
                                          **binding})
    return {'status': 'started', 'job': row['job'], 'source_job': source_job, 'repository': repository,
            'attempt_id': attempt_id, 'envelope': envelope, 'seed_patch': seed_patch,
            'guidance': json.loads(retry_note['payload'])['reason'] if retry_note
            else rebase.guidance_text(seed) if seed else None}


def editor_inputs(directory, job_text, guidance, envelope, seed_patch=None):
    """Write the runner's inputs into its attempt directory; the runner arguments that name them.

    `seed_patch` is a rebased successor's starting change set (card_agent_optimistic_rebase); the guidance
    tells the editor where it is, so it needs no runner argument.
    """
    directory = Path(directory)
    (directory/'assignment.json').write_text(job_text)
    if seed_patch:
        import card_agent_optimistic_rebase as rebase
        (directory/rebase.PATCH).write_bytes(seed_patch)
    arguments = []
    if guidance is not None:
        notes = directory/'retry-guidance.txt'
        notes.write_text(guidance)
        arguments += ['--guidance-file', str(notes)]
    if envelope is not None:
        path = directory / 'resume-draft.json'
        draft.write_json(path, envelope, draft.MAX_ENVELOPE_BYTES)
        arguments += ['--resume-draft', str(path)]
    return arguments


def finish_editor(database, identity, directory, source_job, repository, error=None):
    """Turn a finished editor attempt into a candidate, a reviewable draft or a park.

    `error` is how the runner failed, if it did; a runner that ran on another host is judged here the same way
    once its attempt directory is back at the same path (`card_agent_optimistic_remote_editor.deliver`).
    Raises after parking an unclassified failure, as the dispatcher's worker expects.
    """
    directory = Path(directory)
    try:
        if error is not None:
            raise error
        outcome = blocked_outcome(directory/'jobs'/identity)
        if outcome is not None:
            output = directory / 'jobs' / identity
            state_path = output / 'state.json'
            # A foundation packet has no model reviewer to finish a draft: it parks for its own editor's retry.
            if (outcome['decision'] in REVIEWABLE_DECISIONS and state_path.is_file()
                    and not foundation_job(source_job)):
                state = json.loads(draft.read_bounded(state_path))
                if state.get('draft_checkpoint') is not None:
                    resolved_job = json.loads(draft.read_bounded(output / 'job.json'))
                    descriptor, data = checked_draft(resolved_job, output, state)
                    candidate = materialize_reviewable_draft(
                        repository, resolved_job, data, directory / 'reviewable-draft')
                    source = {'decision': outcome['decision'], 'reason': outcome['reason'],
                              'attempt': str(directory),
                              'checkpoint_sha256': descriptor['sha256']}
                    handoff = staging.reviewable_draft(database, identity, candidate, source)
                    return {'status': 'candidate', 'job_id': identity,
                            'candidate': candidate, 'handoff': handoff}
            # A blocked or refused editor is a normal result: park it with its
            # own reason so dispatch frees the slot instead of needing repair.
            with closing(staging.connect(database)) as db,db:
                db.execute("UPDATE packets SET status='parked' WHERE id=? AND status='running'",(identity,))
                staging.record(db,'editor-parked',{'job_id':identity,'attempt':str(directory),
                    'error':(f"editor returned {outcome['decision']}: {outcome['reason']}")[:1500]})
            return {'status':'parked','job_id':identity,**outcome}
        candidate = json.loads((directory/'jobs'/identity/'candidate.json').read_text())
        staging.candidate(database,identity,candidate)
    except BaseException as error:
        handed = handoff_unfinished(database, repository, identity, directory) if isinstance(error, Exception) else None
        if handed is not None:
            return handed
        with closing(staging.connect(database)) as db,db:
            db.execute("UPDATE packets SET status='parked' WHERE id=? AND status='running'",(identity,))
            staging.record(db,'editor-parked',{'job_id':identity,'error':str(error)[:1500],'attempt':str(directory)})
        raise


def runner_command(directory, attempt_id, job, arguments):
    """The editor's runner invocation, the same on the staging host and on a remote editor host."""
    return [sys.executable,str(ROOT/'scripts/card-agent-runner.py'),'--state-dir',str(directory),
            'run',str(job),'--quiet','--attempt-id',attempt_id,*arguments]


@resources.metered('editor')
def run_packet(database, identity, directory, *, dispatch_token=None):
    directory = Path(directory).resolve()
    directory.mkdir(parents=True,exist_ok=False)
    started = start_editor(database, identity, directory, dispatch_token=dispatch_token)
    if started['status'] == 'held':
        return started
    source_job, repository, attempt_id = started['source_job'], started['repository'], started['attempt_id']
    error = None
    try:
        arguments = editor_inputs(directory, started['job'], started['guidance'], started['envelope'],
                                  seed_patch=started.get('seed_patch'))
        job = directory/'assignment.json'
        with (directory/'runner.log').open('w') as log:
            proof_path = directory/'model-groups.jsonl'
            metered = bool(resources.resource_binding())
            environment = None
            if metered:
                model_group_proof.initialize(proof_path, source_job, attempt_id)
                environment = {**os.environ, model_group_proof.ENV: str(proof_path)}
            with observe_groups() as groups:
                try:
                    bounded_run(runner_command(directory, attempt_id, job, arguments),cwd=ROOT,stdout=log,
                           stderr=subprocess.STDOUT, check=True, timeout=EDITOR_WRAPPER_TIMEOUT_SECONDS,
                           stop_grace_seconds=RUNNER_STOP_GRACE_SECONDS,
                           **({'env': environment} if metered else {}))
                finally:
                    if metered:
                        groups.extend(model_group_proof.observations(proof_path, source_job, attempt_id))
    except BaseException as caught:
        error = caught
    return finish_editor(database, identity, directory, source_job, repository, error)




def review_budget_spent(error):
    """Whether a needs_review reason says a bounded review allowance is gone."""
    prefix = 'packet review returned needs_review:'
    if not error.startswith(prefix):
        return False
    reason = error[len(prefix):].lower()
    resource = re.search(r'\b(?:budget|allowance|runs?)\b', reason)
    exhausted = re.search(r'\b(?:exhausted|expired|spent|depleted)\b|\bno budget remains\b', reason)
    return bool(resource and exhausted)


def stuck_reviews(db, identity, *, last_only=False):
    """How many of this packet's reviews ended out of time or out of budget, not on a fault or a verdict."""
    count = 0
    rows = db.execute("SELECT payload FROM history WHERE kind='packet-review-failed' "
                      "AND json_extract(payload,'$.job_id')=? ORDER BY id DESC", (identity,)).fetchall()
    for (payload,) in rows[:1] if last_only else rows:
        value = json.loads(payload)
        error = str(value.get('error') or '')
        stage = None
        try:
            stage = json.loads((Path(value['attempt']) / 'jobs' / identity / 'state.json').read_text()).get('stage')
        except (OSError, ValueError, KeyError, TypeError):
            pass
        if (error.startswith('operational:timeout') or stage == 'agent-timeout'
                or (stage == 'needs_review' and review_budget_spent(error))):
            count += 1
    return count


def provider_interrupted(db, identity):
    """Whether the packet's last review ended because the provider stopped it, rather than because the work did.

    A usage limit or a model at capacity ends the attempt wherever it stands and the runner keeps its draft. That
    is not a stuck review: it says nothing about whether this reviewer can finish this packet, so it earns a
    continuation from the draft but never an escalation. On 2026-09-21 the account's weekly limit ended three
    reviews at once and nothing continued them until an operator did it by hand.
    """
    row = db.execute("SELECT payload FROM history WHERE kind='packet-review-failed' AND "
                     "json_extract(payload,'$.job_id')=? ORDER BY id DESC LIMIT 1", (identity,)).fetchone()
    if not row:
        return False
    try:
        value = json.loads(row[0])
        state = json.loads((Path(value['attempt']) / 'jobs' / identity / 'state.json').read_text())
    except (OSError, ValueError, KeyError, TypeError):
        return False
    return bool(state.get('provider_limit'))


def editor_provider_interrupted(db, identity):
    """(stopped by the provider, draft retained) for a packet's last parked editor attempt.

    The editor counterpart of `provider_interrupted`: a usage limit or a model at capacity ends an editor wherever it
    stands, often before it writes anything. Nothing about the work is wrong, but before 2026-10-12 only reviews
    were continued, so each such park waited for the repair supervisor (adamant and the commander foundation both
    stopped within 31 s on "Selected model is at capacity").
    """
    row = db.execute("SELECT payload FROM history WHERE kind='editor-parked' AND "
                     "json_extract(payload,'$.job_id')=? ORDER BY id DESC LIMIT 1", (identity,)).fetchone()
    if not row:
        return False, False
    try:
        value = json.loads(row[0])
        state = json.loads((Path(value['attempt']) / 'jobs' / identity / 'state.json').read_text())
    except (OSError, ValueError, KeyError, TypeError):
        return False, False
    if not state.get('provider_limit'):
        return False, False
    return True, bool(state.get('draft_checkpoint'))


FOUNDATION_EDITOR_REASON = ('Your foundation attempt returned needs_review with work left and kept its draft. A '
                            'foundation packet has no reviewer to finish it, so the driver continues it from that '
                            'draft while each attempt advances it: finish what your last result named, then check, '
                            'gates and audit. Return needs_review again only when a budget is spent or the work '
                            'needs an operator.')
FOUNDATION_CONTINUATIONS = 2   # driver continuations in a row before a stop is the supervisor's


def driver_continuations(db, identity):
    """How many of the packet's latest editor retries, newest first, were the driver's own continuation."""
    count = 0
    for (reason,) in db.execute("SELECT json_extract(payload,'$.reason') FROM history WHERE kind='stage-retry' "
                                "AND json_extract(payload,'$.stage')='editor' AND json_extract(payload,'$.identity')=? "
                                "ORDER BY id DESC", (identity,)):
        if reason != FOUNDATION_EDITOR_REASON:
            break
        count += 1
    return count


def foundation_editor_unfinished(db, identity):
    """Whether a foundation packet's last editor stopped unfinished with its draft and was never continued.

    A foundation packet has no model reviewer to finish a draft (`complete_editor` parks it for its own editor), and
    the editor prompt tells an editor out of budget or time to return `needs_review` because "a continuation resumes
    them". Nothing resumed them: the companion foundation (corpus-fnd-d91b38e9, 2026-10-21) stopped after 28 of its
    60 minutes with its budgets nearly unspent and waited for the repair supervisor. A stop is continued while the
    attempt advanced the draft: the first stop, or one whose checkpoint differs from the one the last editor retry
    resumed. The voting foundation (corpus-fnd-1525e00d, 2026-10-22) grew its draft from 5 to 123 files in its second
    hour and parked again on the one-hour window. A stop that left the resumed draft as it was is the supervisor's,
    and the stage's attempt ceiling still ends the run.

    So is a stop after FOUNDATION_CONTINUATIONS continuations in a row: a draft also advances while the editor
    waits on a tool it cannot change. The definition fold 4e40836e (2026-10-23) parked four times in two hours on
    the same `definition_predict` refusal, editing a little each time, and spent four of its six attempts before
    the fixed predictor deployed. A supervisor's or operator's retry starts the count again.
    """
    row = db.execute("SELECT payload FROM history WHERE kind='editor-parked' AND "
                     "json_extract(payload,'$.job_id')=? ORDER BY id DESC LIMIT 1", (identity,)).fetchone()
    packet = db.execute('SELECT job FROM packets WHERE id=?', (identity,)).fetchone()
    if not row or not packet:
        return False
    try:
        value = json.loads(row[0])
        if not str(value.get('error', '')).startswith('editor returned needs_review:'):
            return False
        if not foundation_job(json.loads(packet[0])):
            return False
        state = json.loads((Path(value['attempt']) / 'jobs' / identity / 'state.json').read_text())
    except (OSError, ValueError, KeyError, TypeError):
        return False
    checkpoint = state.get('draft_checkpoint')
    if not isinstance(checkpoint, dict) or not checkpoint.get('sha256') or state.get('provider_limit'):
        return False
    retried = db.execute("SELECT payload FROM history WHERE kind='stage-retry' AND json_extract(payload,'$.stage')='editor' "
                         "AND json_extract(payload,'$.identity')=? ORDER BY id DESC LIMIT 1", (identity,)).fetchone()
    if retried is None:
        return True
    if driver_continuations(db, identity) >= FOUNDATION_CONTINUATIONS:
        return False
    resumed = (json.loads(retried[0]).get('draft_checkpoint') or {}).get('sha256')
    return checkpoint['sha256'] != resumed


def review_environment(database, identity):
    """The runner's environment, naming the escalation binding once the packet has been stuck often enough."""
    with closing(staging.connect(database)) as db:
        stuck = stuck_reviews(db, identity)
    if (stuck < STUCK_REVIEWS_BEFORE_ESCALATION
            or profiles.escalation_binding('opus-packet-review') is None):
        return dict(os.environ), False
    return {**os.environ, profiles.ESCALATED_ENV: 'opus-packet-review'}, True


@resources.metered('packet-review')
def run_packet_review(database, identity, directory, *, dispatch_token=None):
    """Let the configured reviewer inspect and finish a packet in one edit turn."""
    if template_packet(database, identity):
        return run_template_review(database, identity, directory, dispatch_token=dispatch_token)
    with closing(staging.connect(database)) as db:
        repair_with_model = resources.model_repair(db, identity)
    if foundation_packet(database, identity) and not repair_with_model:
        return run_foundation_review(database, identity, directory, dispatch_token=dispatch_token)
    directory = Path(directory).resolve()
    directory.mkdir(parents=True, exist_ok=False)
    base_environment, escalated = review_environment(database, identity)
    review_profile = profiles.resolve('opus-packet-review', environ=base_environment)
    review_channel = profiles.credential_channel(review_profile.backend)
    if review_channel and (hold := backend.capacity_hold(review_channel)) is not None:
        return {'status': 'held', 'job_id': identity,
                'reason': 'Claude capacity is held until its recorded reset',
                'capacity_hold': hold}
    with closing(staging.connect(database)) as db, db:
        db.execute('BEGIN IMMEDIATE')
        if staging.config(db)['paused']:
            raise ValueError('new packet reviews are paused')
        row = db.execute('SELECT * FROM packets WHERE id=?', (identity,)).fetchone()
        if not row or row['status'] != 'candidate' or not row['candidate']:
            raise ValueError('packet is not awaiting packet review')
        source_job = json.loads(row['job'])
        implementation = json.loads(row['candidate'])
        repository = staging.config(db)['repo']
        retry_note = db.execute("SELECT id,payload FROM history WHERE kind='stage-retry' "
            "AND json_extract(payload,'$.stage')='packet-review' "
            "AND json_extract(payload,'$.identity')=? ORDER BY id DESC LIMIT 1", (identity,)).fetchone()
        # Pin the review to the staging base of its first start (see staging.review_base). A packet whose
        # earlier review left a draft is bound to the base that draft was made on, so it stays there.
        pinned = staging.recorded_review_base(db, identity)
        if pinned is None:
            resumes = bool(retry_note) and 'draft_checkpoint' in json.loads(retry_note['payload'])
            current, pinned = staging.config(db)['base'], source_job['base_ref']
            if not resumes and current != pinned and subprocess.run(
                    ['git', '-C', staging.config(db)['repo'], 'merge-base', '--is-ancestor', pinned, current],
                    capture_output=True).returncode == 0:
                pinned = current
        review_job = {**source_job, 'execution_profile': 'opus-packet-review', 'base_ref': pinned}
        contract.parse_job(review_job)
        attempt_id = draft.identifier(identity + '-opus-review-' + secrets.token_hex(6))
        envelope = None
        if retry_note:
            note = json.loads(retry_note['payload'])
            if 'draft_checkpoint' in note:
                if (note['previous']['job'] != row['job']
                        or note['previous']['digest'] != row['digest']
                        or note['previous']['candidate'] != row['candidate']):
                    raise ValueError('packet-review draft assignment changed after authorization')
            if 'draft_checkpoint' in note and not note.get('native_seed_draft'):
                descriptor, data = retained_draft(
                    note['previous'], note['draft_checkpoint'], db=db,
                    assignment=review_job, start_kind='packet-review-started')
                envelope = {'authorization': {'contract': draft.CONTINUATION,
                    **draft.job_binding(review_job),
                    'parent_attempt_id': descriptor['attempt_id'], 'attempt_id': attempt_id,
                    'checkpoint_sha256': descriptor['sha256'],
                    'authorization': {'event_id': retry_note['id'],
                        'event_type': 'terminal-retry-authorized', 'reason': note['reason']}},
                    'checkpoint_base64': base64.b64encode(data).decode()}
                draft.validate_continuation(envelope, review_job, attempt_id)
            elif 'draft_checkpoint' in note and note.get('native_seed_draft'):
                native_job = {**source_job, 'base_ref': pinned}
                retained_draft(note['previous'], note['draft_checkpoint'], db=db,
                               assignment=native_job, start_kind='packet-review-started')
        db.execute("UPDATE packets SET status='reviewing',attempt=? WHERE id=?",
                   (str(directory), identity))
        staging.record(db, 'packet-review-started', {
            'job_id': identity,
            'attempt': str(directory),
            'attempt_id': attempt_id,
            'implementation_digest': staging.digest(implementation),
            'review_base': pinned,
            **({'dispatch_token': dispatch_token} if dispatch_token else {}),
            **({'escalated': {'model': review_profile.model, 'reasoning_effort': review_profile.reasoning_effort}}
               if escalated else {}),
            **resources.resource_binding(),
        })
    try:
        assignment = directory / 'assignment.json'
        seed = directory / 'implementation-candidate.json'
        assignment.write_text(json.dumps(review_job))
        seed.write_text(json.dumps(implementation))
        guidance = []
        # A model repairing a family foundation weighs its "template": "none" declarations against the pending
        # pool, which the native review would have refused above the threshold.
        opt_out = opt_out_guidance(repository, source_job, implementation) if repair_with_model else ''
        if retry_note or opt_out:
            notes = directory / 'retry-guidance.txt'
            notes.write_text('\n\n'.join(text for text in (
                json.loads(retry_note['payload'])['reason'] if retry_note else '', opt_out) if text))
            guidance = ['--guidance-file', str(notes)]
        continuation = []
        if envelope is not None:
            path = directory / 'resume-draft.json'
            draft.write_json(path, envelope, draft.MAX_ENVELOPE_BYTES)
            continuation = ['--resume-draft', str(path)]
        seed_arguments = ([] if envelope is not None else
                          ['--seed-candidate', str(seed)])
        proof_path = directory / 'model-groups.jsonl'
        metered = bool(resources.resource_binding())
        environment = base_environment
        if metered:
            model_group_proof.initialize(proof_path, review_job, attempt_id)
            environment = {**base_environment, model_group_proof.ENV: str(proof_path)}
        with (directory / 'runner.log').open('w') as log, observe_groups() as groups:
            try:
                bounded_run([
                    sys.executable,
                    str(ROOT / 'scripts/card-agent-runner.py'),
                    '--state-dir', str(directory),
                    'run', str(assignment), '--quiet', '--attempt-id', attempt_id,
                    *seed_arguments, *guidance, *continuation,
                ], cwd=ROOT, stdout=log, stderr=subprocess.STDOUT, check=True,
                   timeout=PACKET_REVIEW_WRAPPER_TIMEOUT_SECONDS,
                   stop_grace_seconds=RUNNER_STOP_GRACE_SECONDS,
                   **({'env': environment} if metered or escalated else {}))
            finally:
                if metered:
                    groups.extend(model_group_proof.observations(
                        proof_path, review_job, attempt_id))
        output = directory / 'jobs' / identity
        outcome = blocked_outcome(output)
        if outcome is not None:
            raise ValueError(
                f"packet review returned {outcome['decision']}: {outcome['reason']}"
            )
        reviewed = json.loads((output / 'candidate.json').read_text())
        result = json.loads((output / 'result.json').read_text())
        receipt = {
            'contract': 'card-packet-review-v1',
            'job_id': identity,
            'implementation_digest': staging.digest(implementation),
            'reviewed_digest': staging.digest(reviewed),
            'result': result,
            'execution': reviewed.get('execution'),
            **review.runner_attestation(output / 'state.json'),
        }
        staging.reviewed_candidate(database, identity, implementation, reviewed, receipt)
        return {'status': 'reviewed', 'job_id': identity, 'candidate': reviewed,
                'review': receipt}
    except BaseException as error:
        error = terminal_decision_detail(directory / 'jobs' / identity, error)
        with closing(staging.connect(database)) as db, db:
            db.execute("UPDATE packets SET status='review-failed' "
                       "WHERE id=? AND status='reviewing'", (identity,))
            staging.record(db, 'packet-review-failed', {
                'job_id': identity, 'attempt': str(directory), 'error': str(error)[:1500]})
        raise


def packet_job(database, identity):
    with closing(staging.connect(database)) as db:
        row = db.execute('SELECT job FROM packets WHERE id=?', (identity,)).fetchone()
    return json.loads(row['job']) if row else None


def opt_out_guidance(repository, job, implementation):
    """The template opt-out measurement of a family foundation, as guidance for its model reviewer."""
    import card_agent_foundation_opt_out as opt_out
    try:
        return opt_out.guidance(opt_out.report(repository, implementation['commit'], job))
    except (OSError, ValueError, KeyError, subprocess.CalledProcessError) as error:
        return f'Template opt-out check could not run ({str(error)[:300]}); weigh any "template": "none" yourself.\n'


def native_review(job):
    """Whether no model reviews this packet: a template packet or one the foundation role edited."""
    import card_agent_foundation_review as foundation_review
    return foundation_review.native(job)


def foundation_job(job):
    import card_agent_foundation_review as foundation_review
    return foundation_review.applies(job)


def template_packet(database, identity):
    """Whether this packet's review is the native template check."""
    import card_agent_class_review as class_review
    job = packet_job(database, identity)
    return job is not None and class_review.applies(job)


def foundation_packet(database, identity):
    """Whether this packet's review is the no-model foundation check."""
    job = packet_job(database, identity)
    return job is not None and foundation_job(job)


def run_foundation_review(database, identity, directory, *, dispatch_token=None):
    """Review a foundation-role packet with no model turn, then hand it to the integrator.

    The owner dropped the model review for packets the foundation role edited
    (card_agent_foundation_review). The deterministic part of that stage still
    runs: the Git and receipt checks here, then the runner seeds the exact
    candidate and runs `check`, `gates` and the authority audit on its tree.
    Like the template review it shares the model review's states, history kinds
    and failure path. Nothing is repaired automatically: a failure is an
    ordinary `packet-review-failed`. A checked draft-bound retry may explicitly
    select a metered model reviewer to repair that failed candidate.
    """
    import card_agent_foundation_review as foundation_review
    directory = Path(directory).resolve()
    directory.mkdir(parents=True, exist_ok=False)
    with closing(staging.connect(database)) as db, db:
        db.execute('BEGIN IMMEDIATE')
        if staging.config(db)['paused']:
            raise ValueError('new packet reviews are paused')
        row = db.execute('SELECT * FROM packets WHERE id=?', (identity,)).fetchone()
        if not row or row['status'] != 'candidate' or not row['candidate']:
            raise ValueError('packet is not awaiting packet review')
        source_job = json.loads(row['job'])
        implementation = json.loads(row['candidate'])
        repository = staging.config(db)['repo']
        pinned = staging.recorded_review_base(db, identity)
        review_job = {**source_job, 'base_ref': pinned or source_job['base_ref']}
        attempt_id = draft.identifier(identity + '-foundation-review-' + secrets.token_hex(6))
        db.execute("UPDATE packets SET status='reviewing',attempt=? WHERE id=?",
                   (str(directory), identity))
        staging.record(db, 'packet-review-started', {
            'job_id': identity,
            'mode': 'native',
            'reason': foundation_review.REASON,
            'attempt': str(directory),
            'attempt_id': attempt_id,
            'implementation_digest': staging.digest(implementation),
            'review_base': review_job['base_ref'],
            **({'dispatch_token': dispatch_token} if dispatch_token else {}),
            **resources.resource_binding(),
        })
    try:
        assignment = directory / 'assignment.json'
        seed = directory / 'implementation-candidate.json'
        assignment.write_text(json.dumps(review_job))
        seed.write_text(json.dumps(implementation))
        if resources.resource_binding():
            proof_path = directory / 'model-groups.jsonl'
            model_group_proof.initialize(proof_path, review_job, attempt_id)
            model_group_proof.no_model(proof_path)
        if review_job['base_ref'] != source_job['base_ref']:
            raise ValueError('an earlier model review pinned this foundation packet to another base; '
                             'a no-model review accepts it only on its assignment base')
        evidence = foundation_review.review(repository, source_job, implementation)
        measured = foundation_review.opt_outs(repository, source_job, implementation)
        if measured:
            evidence[foundation_review.OPT_OUTS] = measured
        with (directory / 'runner.log').open('w') as log:
            bounded_run([
                sys.executable, str(ROOT / 'scripts/card-agent-runner.py'),
                '--state-dir', str(directory),
                'run', str(assignment), '--quiet', '--attempt-id', attempt_id,
                '--seed-candidate', str(seed), '--certify-seed',
            ], cwd=ROOT, stdout=log, stderr=subprocess.STDOUT, check=True,
               timeout=PACKET_REVIEW_WRAPPER_TIMEOUT_SECONDS,
               stop_grace_seconds=RUNNER_STOP_GRACE_SECONDS)
        state = directory / 'jobs' / identity / 'state.json'
        evidence['certification'] = foundation_review.certification(state, implementation)
        receipt = foundation_review.receipt(identity, implementation, evidence, review.runner_attestation(state))
        staging.foundation_reviewed(database, identity, implementation, receipt)
        return {'status': 'reviewed', 'job_id': identity, 'candidate': implementation, 'review': receipt}
    except BaseException as error:
        with closing(staging.connect(database)) as db, db:
            db.execute("UPDATE packets SET status='review-failed' "
                       "WHERE id=? AND status='reviewing'", (identity,))
            staging.record(db, 'packet-review-failed', {
                'job_id': identity, 'attempt': str(directory), 'error': str(error)[:1500]})
        raise


def run_template_review(database, identity, directory, *, dispatch_token=None):
    """Review a template packet with the native check: no model, credential or quota.

    It shares the model review's states, history kinds and failure path, so a
    rejection is an ordinary `packet-review-failed` that the usual retry budget
    and recovery handle. A failure never falls back to a model reviewer: the
    handoff demands the assigned bytes of every template packet, which a model
    may not change, so a model review could only repeat the rejection slowly.
    """
    import card_agent_class_review as class_review
    directory = Path(directory).resolve()
    directory.mkdir(parents=True, exist_ok=False)
    with closing(staging.connect(database)) as db, db:
        db.execute('BEGIN IMMEDIATE')
        if staging.config(db)['paused']:
            raise ValueError('new packet reviews are paused')
        row = db.execute('SELECT * FROM packets WHERE id=?', (identity,)).fetchone()
        if not row or row['status'] != 'candidate' or not row['candidate']:
            raise ValueError('packet is not awaiting packet review')
        source_job = json.loads(row['job'])
        implementation = json.loads(row['candidate'])
        repository = staging.config(db)['repo']
        # A model review that started before this check existed may have pinned a newer base. Recovery rebuilds
        # the assignment with that pin, so it is kept here and refused below, after the start is recorded.
        pinned = staging.recorded_review_base(db, identity)
        review_job = {**class_review.review_assignment(source_job), 'base_ref': pinned or source_job['base_ref']}
        attempt_id = draft.identifier(identity + '-template-review-' + secrets.token_hex(6))
        db.execute("UPDATE packets SET status='reviewing',attempt=? WHERE id=?",
                   (str(directory), identity))
        staging.record(db, 'packet-review-started', {
            'job_id': identity,
            'mode': 'native',
            'attempt': str(directory),
            'attempt_id': attempt_id,
            'implementation_digest': staging.digest(implementation),
            'review_base': review_job['base_ref'],
            **({'dispatch_token': dispatch_token} if dispatch_token else {}),
            **resources.resource_binding(),
        })
    state = directory / 'jobs' / identity / 'state.json'
    try:
        (directory / 'assignment.json').write_text(json.dumps(review_job))
        if resources.resource_binding():
            proof_path = directory / 'model-groups.jsonl'
            model_group_proof.initialize(proof_path, review_job, attempt_id)
            model_group_proof.no_model(proof_path)
        state.parent.mkdir(parents=True)
        state.write_text(json.dumps({'schema_version': 1, 'stage': class_review.PROFILE,
                                     'profile': class_review.PROFILE}))
        if review_job['base_ref'] != source_job['base_ref']:
            raise ValueError('an earlier model review pinned this template packet to another base; '
                             'a native review accepts it only on its assignment base')
        evidence = class_review.review(repository, source_job, implementation)
        receipt = class_review.receipt(identity, implementation, evidence)
        staging.template_reviewed(database, identity, implementation, receipt)
        state.write_text(json.dumps({'schema_version': 1, 'stage': 'reviewed', 'profile': class_review.PROFILE}))
        return {'status': 'reviewed', 'job_id': identity, 'candidate': implementation, 'review': receipt}
    except BaseException as error:
        with closing(staging.connect(database)) as db, db:
            db.execute("UPDATE packets SET status='review-failed' "
                       "WHERE id=? AND status='reviewing'", (identity,))
            staging.record(db, 'packet-review-failed', {
                'job_id': identity, 'attempt': str(directory), 'error': str(error)[:1500]})
        raise


BLOCKED_DECISIONS = {'needs_review','needs_foundation','refused'}


def terminal_decision_detail(job_directory, error):
    """Keep the editor's terminal decision when the runner then fails.

    The runner can write a terminal non-patch decision and still exit non-zero
    afterwards -- leftover worktree residue fails `require_clean` on the way
    out. The incident then records only a `CalledProcessError` naming a long
    argv, so the reason the packet actually stopped is buried in the transcript.
    Packet review ice-cap-7da2b44c stopped that way on 2026-09-19: it returned
    `needs_foundation`, and the incident said only that a command exited 2.
    """
    outcome = blocked_outcome(job_directory)
    if outcome is None or f"returned {outcome['decision']}" in str(error):
        return error
    return ValueError(f"packet review returned {outcome['decision']}: {outcome['reason']}"
                      f"; the runner then failed: {str(error)[:600]}")


def blocked_outcome(job_directory):
    """The editor's terminal non-candidate decision, if it returned one."""
    if (job_directory/'candidate.json').exists() or not (job_directory/'result.json').is_file():
        return None
    try:
        result = json.loads((job_directory/'result.json').read_text())
    except ValueError:
        return None
    if not isinstance(result,dict) or result.get('decision') not in BLOCKED_DECISIONS:
        return None
    return {'decision':result['decision'],'reason':str(result.get('reason') or result.get('summary') or '')[:1500]}


def amended_cases(manifest):
    """Witness cases a sealed scope amendment added, by card. Normalization
    links them into the support fixtures, so focused promotion must keep them."""
    amended = {}
    for case in (manifest.get('scope_amendment') or {}).get('cases', []):
        amended.setdefault(case['oracle_id'], []).append(case['case_id'])
    return amended


def validation_commands(manifest, root, directory, *, reuse=None):
    """`reuse` names gate stages the round's narrow passes stand in for (card_agent_reports.gate_command)."""
    import card_agent_validation_scope as scope
    epoch = module('card-agent-epoch-build')
    contexts = [{'job':p['job'],'candidate':{'id':p['job']['job_id']}} for p in manifest['packets']]
    amended = amended_cases(manifest)
    if scope.supported(root):
        import card_agent_packet_union as union
        jobs = [epoch.focused_job(c, manifest['target'], contexts, root, amended=amended) for c in contexts]
        commands = [union.command(manifest, jobs, directory)]
    else:
        commands = [epoch.focused_command(c,directory,manifest['target'],contexts,root,amended=amended) for c in contexts]
    gate = reports.gate_command(directory, scope='card' if scope.supported(root) else 'full',
                                base=manifest['target'], reuse=reuse)
    commands += [epoch.test_inventory_command(contexts,directory),epoch.consolidation_command(), gate]
    return commands


# Normalization's stages, by name, in the order `normalize_publication` runs them. The builder below takes its
# commands from this sequence, and every check of a receipt's normalization reads it (`require_normalization`).
PUBLICATION, BENCH_BOARD_KEYS, TEST_INVENTORY, CHARACTERIZATION = (
    'publication', 'bench-board-keys', 'test-inventory', 'characterization')
BENCH_BOARD_PATHS = ('scripts/bench_board_keys.py', 'fixtures/bench/board-keys.txt')


def normalization_stages(manifest, *, conditional, bench_board_record):
    """The stages `normalize_publication` runs for this manifest, in order.

    `conditional` is whether publication runs as publication preparation, the tree's validation tooling being
    the runtime's (`card_agent_validation_scope.supported`); `bench_board_record` whether the tree holds the
    bench boards' record and its refresh script (`BENCH_BOARD_PATHS`). Publication preparation refreshes the
    record's keys when the supported pack alone moved them. The full publication command, which a tree whose
    tooling differs from the runtime takes, never did, and normalized tests then failed on the stale record
    (batch f6b47743, 2026-10-16), so that path runs the tree's own refresh right after it, unless a scope
    amendment's metadata command stands in for publication.
    """
    refresh = not conditional and not manifest.get('scope_amendment') and bench_board_record
    return (PUBLICATION, *((BENCH_BOARD_KEYS,) if refresh else ()), TEST_INVENTORY, CHARACTERIZATION)


def bench_board_record(root):
    """Whether the tree at `root` holds the bench boards' record and its refresh script."""
    return root is not None and all((Path(root) / path).is_file() for path in BENCH_BOARD_PATHS)


def tree_normalization_stages(manifest, root):
    """`normalization_stages` for the tree at `root`, decided as `artifact_normalization_commands` decides them."""
    import card_agent_validation_scope as scope
    return normalization_stages(manifest, conditional=root is not None and scope.supported(root),
                                bench_board_record=bench_board_record(root))


def bench_board_keys_command(manifest):
    """The tree's own refresh. It rewrites the record only when the target's pack gives the target's keys."""
    return (sys.executable, BENCH_BOARD_PATHS[0], '--base', manifest['target'])


def artifact_normalization_commands(receipt, directory, root=None):
    epoch = module('card-agent-epoch-build')
    import card_agent_validation_scope as scope
    contexts = [{'job': p['job'], 'candidate': {'id': p['job']['job_id']}}
                for p in receipt['manifest']['packets']]
    publication = epoch.publication_command()
    conditional = root is not None and scope.supported(root)
    preparation = ('--base', receipt['manifest']['target'],
                   '--report', str(directory / 'publication-preparation.json')) if conditional else ()
    if conditional:
        # The packet union's promotions first, on the same retained inventory its validation reads, so the
        # union finds nothing left to write (card_agent_packet_union.promote).
        import card_agent_packet_union as union
        amended = amended_cases(receipt['manifest'])
        jobs = [epoch.focused_job(c, receipt['manifest']['target'], contexts, root, amended=amended) for c in contexts]
        publication = (sys.executable, str(ROOT / 'scripts/card_agent_publication_prepare.py'), *preparation,
                       *union.promotion_arguments(receipt['manifest'], jobs, directory))
    if receipt['manifest'].get('scope_amendment'):
        manifest = receipt['manifest']
        path = directory / 'scope-normalization-manifest.json'
        contents = json.dumps(manifest, sort_keys=True, indent=2) + '\n'
        if path.exists():
            if path.is_symlink() or path.read_text() != contents:
                raise ValueError('retained scope normalization manifest changed')
        else:
            path.write_text(contents)
        publication = (sys.executable, str(ROOT / 'scripts/card_agent_optimistic_scope_metadata.py'),
                       '--manifest', str(path), '--manifest-digest', staging.digest(manifest), *preparation)
    stages = normalization_stages(receipt['manifest'], conditional=conditional,
                                  bench_board_record=bench_board_record(root))
    built = {PUBLICATION: publication, TEST_INVENTORY: epoch.test_inventory_command(contexts, directory)}
    if BENCH_BOARD_KEYS in stages:
        built[BENCH_BOARD_KEYS] = bench_board_keys_command(receipt['manifest'])
    # The characterization refresh is the last stage; normalize_publication appends it with its manifest.
    return [built[stage] for stage in stages if stage != CHARACTERIZATION]


def prepared_publication(command, manifest):
    """Whether a recorded publication command ran publication preparation: only that path passes the
    integration target and a preparation report (`artifact_normalization_commands`)."""
    marker = ['--base', manifest['target'], '--report']
    return any(list(command[index:index + len(marker)]) == marker for index in range(len(command)))


def committed_bench_board_record(repo, commit):
    """`bench_board_record` for a commit, read from Git instead of a checkout."""
    try:
        listed = staging.git(repo, '--literal-pathspecs', 'ls-tree', '-z', '--full-tree', commit, '--',
                             *BENCH_BOARD_PATHS)
    except (OSError, subprocess.SubprocessError) as error:
        raise ValueError(f'normalization base {commit} is not a commit here') from error
    found = {row.partition('\t')[2] for row in listed.split('\0') if row.split(maxsplit=2)[1:2] == ['blob']}
    return all(path in found for path in BENCH_BOARD_PATHS)


def require_normalization(steps, manifest, repo, base, *, final=True):
    """Refuse normalization evidence that is not the stages `normalization_stages` gives this manifest and the
    tree normalization began from (`base`, the proposal commit), and return those stages.

    Final preflight, its adoption, the vocabulary refresh and the handoff check the shape here instead of
    counting stages. They can run under other tooling and paths than the executor, so the publication path
    that ran is read from the recorded publication command, and the bench boards' record from `base`. The
    fallback path's bench board refresh must be exactly `bench_board_keys.py --base TARGET`, right after
    publication, and no other stage may run it. Until 2026-10-19 final preflight required exactly three
    stages, so every round on the fallback path passed narrow and full and then refused at final: cases-only
    batch f880427655 fell back to a model round on its four (publication, bench board refresh, test inventory,
    characterization). `final=False` checks the artifact stages alone, a vocabulary preparation's
    (`card_agent_optimistic_proof_prepare.normalize`); a vocabulary refresh's host write stands in for the
    characterization stage.
    """
    if (not isinstance(steps, list) or not steps
            or any(not isinstance(step, dict) or not isinstance(step.get('command'), list) for step in steps)):
        raise ValueError('normalization evidence is incomplete')
    stages = normalization_stages(manifest, conditional=prepared_publication(steps[0]['command'], manifest),
                                  bench_board_record=committed_bench_board_record(repo, base))
    stages = stages if final else stages[:-1]
    if len(steps) != len(stages):
        raise ValueError(f'normalization evidence is incomplete: {len(steps)} stages where this tree takes '
                         f'{len(stages)} ({", ".join(stages)})')
    refresh = list(bench_board_keys_command(manifest)[1:])
    for stage, step in zip(stages, steps):
        command = [str(argument) for argument in step['command']]
        if stage == BENCH_BOARD_KEYS:
            if command[1:] != refresh or not Path(command[0]).name.startswith('python'):
                raise ValueError('the fallback bench board refresh must be exactly ' + ' '.join(refresh))
        elif any(Path(argument).name == Path(BENCH_BOARD_PATHS[0]).name for argument in command):
            raise ValueError(f'normalization runs the bench board refresh as its {stage} stage')
    return stages


def run_normalization(commands, root, directory, *, reuse=None):
    """Run each stage and commit what it wrote. Given the round's retained stages (`reuse`,
    a `card_agent_normalization_reuse.Stages`), a stage whose result the committed tree
    already holds is adopted from the attempt that ran it instead of running again."""
    epoch = module('card-agent-epoch-build')
    retained = []
    for index, command in enumerate(commands):
        log_path = directory / f'normalization-{index}.log'
        # The stage's inputs, so a rerun's timeline shows whether it began from the tree its predecessor had.
        binding = {'command': list(command), 'commit': staging.git(root, 'rev-parse', 'HEAD'),
                   'tree': staging.git(root, 'rev-parse', 'HEAD^{tree}')}
        stage = reuse.reusable(root, index, command) if reuse is not None else None
        if stage is not None:
            with timing.span(directory / 'timeline.jsonl', f'normalization-{index}',
                             binding={**binding, 'reused_from': stage['directory'], 'key': stage['key']}):
                retained.append(reuse.adopt(root, stage))
            continue
        present = reuse.present() if reuse is not None else set()   # the evidence this stage adds is recorded
        with timing.span(directory / 'timeline.jsonl', f'normalization-{index}',
                         binding=binding), log_path.open('x') as log:
            bounded_run(command, cwd=root, env=verification_environment(), stdout=log,
                        stderr=subprocess.STDOUT, check=True, timeout=CHECK_TIMEOUT_SECONDS)
        epoch.commit_changes(root, 'Normalize optimistic consolidation artifacts')
        step = {'command': list(command), 'log': reports.describe(log_path),
                'commit': staging.git(root, 'rev-parse', 'HEAD')}
        preparation = directory / 'publication-preparation.json'
        if index == 0 and preparation.is_file():
            step['publication_preparation'] = reports.describe(preparation)
            refreshed = json.loads(preparation.read_bytes()).get('bench_board_keys')
            if refreshed and refreshed.get('status') != 'unchanged':
                step['bench_board_keys'] = refreshed  # a baseline normalization rewrote; review sees which and why
        retained.append(step)
        if reuse is not None:
            reuse.retain(root, index, command, binding['tree'], step, reuse.present() - present)
    return retained


def normalize_publication(receipt, root, directory, *, reuse=None):
    """The trusted generator owns metadata outside editor file grants."""
    commands = artifact_normalization_commands(receipt, directory, root)
    manifest_path = directory / 'characterization-manifest.json'
    manifest_path.write_text(json.dumps(receipt['manifest'], indent=2) + '\n')
    commands.append((sys.executable, str(ROOT / 'scripts/card_agent_integrator_characterization.py'),
                     '--root', str(root), '--output', str(directory / 'characterization'),
                     '--base-commit', receipt['manifest']['target'], '--manifest', str(manifest_path)))
    retained = run_normalization(commands, root, directory, reuse=reuse)
    receipt['proposal_commit'] = receipt['commit']
    receipt['normalization'] = retained
    receipt['commit'] = staging.git(root, 'rev-parse', 'HEAD')
    receipt['tree'] = staging.git(root, 'rev-parse', 'HEAD^{tree}')


def characterization_evidence(root, directory, manifest=None):
    """Check the refreshed behavior baseline here, and show review the proof.

    Normalization refreshes the baseline with the executor's helper. Adding
    cards moves the compiled ruleset, and every recorded hash that embeds it
    moves along, so the helper re-records them under the rebaseline contract.
    A reviewer cannot confirm that from the tree: the tree keeps an older copy
    of the same helper for its own epoch flow, and that copy forbids the
    rewrite it is looking at. So run the contract check in this loop, where a
    failure costs a validation instead of a review, and hand review the probes
    and an exact account of which hashes moved.
    """
    import card_agent_characterization as characterization
    output = Path(directory) / 'characterization'
    record_path = output / 'characterization-refresh.json'
    if not record_path.exists():
        return None
    record = json.loads(record_path.read_bytes())
    import card_agent_integrator_characterization as integration
    if record.get('contract') == integration.CONTRACT:
        integration.require_refresh(root, record, manifest)
    else:
        characterization.require_refresh(root, record)
    proof = json.loads(Path(record['proof']['path']).read_bytes())
    helper = Path(characterization.__file__)
    in_tree = Path(root) / 'scripts' / helper.name
    summary = rebaseline_summary(record, proof, characterization.digest(helper.read_bytes()),
                                 characterization.digest(in_tree.read_bytes()) if in_tree.is_file() else None)
    if record.get('contract') == integration.CONTRACT:
        summary.update(manifest_digest=record['manifest_digest'], versions=record['versions'],
                       workflow=proof['key'],
                       authority='The pinned integration proof permits production engine/state/codec repairs, '
                                 'preserves retained cases and command traces, and verifies registered migration chains. '
                                 'State and event differences below require independent semantic review.')
    return summary


def rebaseline_summary(record, proof, helper_sha256, in_tree_helper_sha256):
    """Say exactly which recorded hashes moved, and refuse a moved command trace."""
    anchors = ('command_trace_hash', 'event_chain_hash', 'ruleset_hash', 'cardpack_hash')
    cases, moved = [], {}
    for old, new in zip(proof['base']['cases'], proof['source']['cases'], strict=True):
        changed = sorted(key for key in set(old) | set(new) if old.get(key) != new.get(key))
        for key in changed:
            moved.setdefault(key, []).append(old['case'])
        if changed:
            cases.append({'case': old['case'], 'changed': changed,
                          **{key: {'base': old.get(key), 'source': new.get(key)} for key in anchors}})
    traces = moved.get('command_trace_hash', [])
    if traces:
        # Identical commands recorded under new hashes are a re-recording; new
        # commands are the engine doing something else, which is a regression
        # to root-cause rather than to accept as the new baseline.
        raise ValueError(
            f'characterization refresh re-recorded command traces for {len(traces)} cases; '
            'the engine issued different commands, which is a behavior change to root-cause '
            'rather than re-record: ' + ', '.join(sorted(traces)[:8]))
    return {
        'contract': record['contract'], 'status': record['status'],
        'base_commit': record['base_commit'], 'source_commit': record['source_commit'],
        'changed_state_hashes': record['changed_state_hashes'],
        'rebaselined_cases': record.get('rebaselined_cases', []),
        'changed_fields': {key: len(value) for key, value in sorted(moved.items())},
        'command_traces_equal': True,
        'helper_sha256': helper_sha256, 'in_tree_helper_sha256': in_tree_helper_sha256,
        'authority': 'The executor helper named above produced this refresh and accepted it under its '
                     'own contract, which this validation re-checked. The tree carries an older copy of '
                     'the same file for the legacy epoch flow; that copy predates the rebaseline contract '
                     'and is not the authority for this record.',
        'probes': {label: record[key]['sha256']
                   for label, key in (('base', 'base_probe'), ('source', 'source_probe'), ('proof', 'proof'))},
        'cases': cases,
    }


def check_normalized(receipt, root, directory, *, build_slot=True, reuse=None):
    """The exact normalized-tree checks shared by preflight and validation.

    With `build_slot` false the checks run in `root` itself, on its own Cargo target:
    the in-turn preflight's candidate checkout, whose target already holds the
    round's narrow build (tests, clippy) and normalization builds, so the packet
    union and the gate compile incrementally instead of in a fixed slot that last
    built another batch. Each round has its own checkout, so concurrent rounds
    stay isolated. The slot still serves a diagnostic checkout with no target.
    `reuse` names the gate stages the round's narrow passes stand in for
    (card_agent_integrator_narrow_reuse.gate_reuse); the gate verifies each.
    """
    root = root.resolve()
    characterization = characterization_evidence(root,directory,receipt['manifest'])
    if characterization is not None:
        receipt['characterization'] = characterization
    import card_agent_validation_scope as scope
    if not scope.supported(root):
        return check_normalized_commands(receipt, root, directory, reuse=reuse)
    import release_binding
    source = release_binding.source(root)
    if (source['commit'], source['tree']) != (receipt['commit'], receipt['tree']):
        raise ValueError('validation source moved after normalization')
    if not build_slot:
        from card_agent_validation_slot import CONTRACT as SLOT_CONTRACT
        result = check_normalized_commands(receipt, root, directory, reuse=reuse)
        if release_binding.source(root) != source:
            raise ValueError('candidate source changed while it was being validated')
        result['build_slot'] = {'contract': SLOT_CONTRACT, 'status': 'candidate', 'root': str(root),
                                'reason': "the candidate target holds this round's narrow and normalization builds",
                                'computation_reuse': False}
        return result
    from card_agent_validation_slot import checkout
    with checkout(root, receipt['commit'], directory, verification_environment()) as (checked_root, info):
        if checked_root != root:
            from card_agent_snapshots import materialize
            materialize(ROOT, checked_root, 'stable validation slot')
        environment = verification_environment()
        if checked_root != root:
            environment['CARGO_TARGET_DIR'] = str(checked_root / 'target')
        result = check_normalized_commands(receipt, checked_root, directory, environment=environment, reuse=reuse)
        if release_binding.source(root) != source:
            raise ValueError('candidate source changed while its fixed checkout was being validated')
    result['build_slot'] = info
    return result


def check_normalized_commands(receipt, root, directory, *, environment=None, reuse=None):
    """Execute every obligation at the chosen source path, retaining evidence outside it."""
    commands = validation_commands(receipt['manifest'], root, directory, reuse=reuse)
    environment = verification_environment() if environment is None else environment
    checks=[]
    for index,command in enumerate(commands):
        log_path=directory/f'{index}.log'
        with timing.span(directory / 'timeline.jsonl', f'validation-{index}',
                         binding={'command': list(command), 'commit': receipt['commit'],
                                  'tree': receipt['tree'], 'manifest_digest': staging.digest(receipt['manifest'])}), log_path.open('w') as log:
            bounded_run(command,cwd=root,env=environment,stdout=log,
                        stderr=subprocess.STDOUT,check=True,timeout=CHECK_TIMEOUT_SECONDS)
        checks.append({'command':list(command),'log':reports.describe(log_path)})
    if staging.git(root,'rev-parse','HEAD')!=receipt['commit'] or staging.git(root,'status','--porcelain'):
        raise ValueError('validation changed the consolidated tree')
    gate=reports.gate_report(commands[-1],required=True)
    if not gate:
        raise ValueError('validation requires a retained production gate report')
    proof=baseline.gate_proof(root,receipt['commit'],Path(gate['path']),base=receipt['manifest']['target'])
    if proof['tested_commit'] != receipt['commit']:
        raise ValueError('production gate must test the exact consolidated commit')
    receipt['validation']={'commit':receipt['commit'],'tree':receipt['tree'],'checks':checks,
                           'gate':gate,'gate_proof':proof}
    if len(commands[0]) > 1 and Path(commands[0][1]).name == 'card_agent_packet_union.py':
        import card_agent_packet_union as union
        descriptor = reports.describe(directory / 'packet-union-report.json')
        union.require_report(descriptor, receipt['manifest'], receipt['commit'], receipt['tree'])
        receipt['validation']['packet_union'] = descriptor
    return receipt['validation']


@resources.metered('validation')
def validate(database, identity):
    from card_agent_optimistic_vocabulary_admission import resolve
    vocabulary = resolve(database,identity)
    with closing(staging.connect(database)) as db,db:
        db.execute('BEGIN IMMEDIATE')
        row = db.execute('SELECT * FROM batches WHERE id=?',(identity,)).fetchone()
        if not row or row['status']!='review-required':
            raise ValueError('seal a consolidated proposal before validation')
        receipt = json.loads(row['receipt'])
        # Old saves need not keep working: schema and hash changes are
        # re-recorded by normalization instead of needing compatibility admission.
        db.execute("UPDATE batches SET status='validating' WHERE id=?",(identity,))
        staging.record(db,'combined-validation-started',{'batch':identity,'receipt':receipt, **resources.resource_binding()})
    directory = None
    try:
        source = Path(row['worktree'])
        directory = Path(tempfile.mkdtemp(prefix=identity+'-validation-',dir=source.parent))
        with closing(staging.connect(database)) as db,db:
            staging.record(db,'combined-validation-evidence',{'batch':identity,'directory':str(directory),
                'receipt':receipt})
        with (directory/'proposal.json').open('x') as artifact:
            json.dump(receipt,artifact,indent=2)
        root = directory/'source'
        source_commit = vocabulary['plan']['evidence']['source']['source_commit'] if vocabulary else receipt['commit']
        staging.git(source,'worktree','add','--detach',str(root),source_commit)
        from card_agent_snapshots import materialize
        materialize(ROOT,root,'optimistic consolidation validation')
        if vocabulary:
            from card_agent_optimistic_vocabulary_refresh import normalize
            normalize(database,identity,receipt,root,directory,vocabulary)
        else:
            normalize_publication(receipt,root,directory)
        check_normalized(receipt,root,directory)
        receipt['status'] = 'validated-consolidation'
        receipt['publishable'] = False
        with closing(staging.connect(database)) as db,db:
            db.execute("UPDATE batches SET status='validated-handoff',receipt=? WHERE id=?",
                       (json.dumps(receipt),identity))
            staging.record(db,'combined-validation-passed',{
                'batch':identity,'receipt_digest':staging.digest(receipt)})
        return receipt
    except BaseException as error:
        with closing(staging.connect(database)) as db,db:
            db.execute("UPDATE batches SET status='validation-failed' WHERE id=?",(identity,))
            staging.record(db,'combined-validation-failed',{'batch':identity,'error':str(error)[:1500],
                'evidence':str(directory) if directory else None,'receipt':receipt})
        raise


REVIEW_EVIDENCE_ITEMS = 16   # card_agent_review.parse_job's bound


def review_job(receipt):
    manifest=receipt['manifest']
    evidence=[]
    if 'vocabulary' in receipt:
        content=json.dumps(receipt['vocabulary'],sort_keys=True)
        evidence.append({'label':'vocabulary-compatibility','content':content,'sha256':hashlib.sha256(content.encode()).hexdigest()})
    common=([('consolidation',receipt['review']),('validation',receipt['validation']),
             ('normalization',receipt['normalization'])]
            +([('characterization',receipt['characterization'])] if 'characterization' in receipt else []))
    packets=manifest['packets']
    # The review contract takes at most 16 evidence items. A full batch (16 packets) plus the common items
    # exceeded it and blocked batch 508abecc (2026-09-25), so candidates share items when they must: whole
    # packets in order, as few per item as the remaining slots allow. Nothing is dropped.
    slots=REVIEW_EVIDENCE_ITEMS-len(evidence)-len(common)
    if len(packets)<=slots:
        candidates=[(f'candidate-{index}',p) for index,p in enumerate(packets)]
    else:
        size=-(-len(packets)//slots)
        candidates=[(f'candidates-{start}-{min(start+size,len(packets))-1}',packets[start:start+size])
                    for start in range(0,len(packets),size)]
    for label,value in common+candidates:
        content=json.dumps(value,sort_keys=True)
        if len(content) > 32000:
            from card_agent_review_evidence import attachment
            evidence.append(attachment(label, 'optimistic-' + label + '.json', content.encode(),
                {'target_commit': receipt['commit'], 'target_tree': receipt['tree']}))
        else:
            evidence.append({'label':label,'content':content,'sha256':hashlib.sha256(content.encode()).hexdigest()})
    from card_agent_optimistic_scope import paths
    scope=receipt.get('scope') or staging.review_scope(paths(manifest))
    return review.parse_job({'contract':review.CONTRACT,'job_id':'optimistic-review-'+receipt['batch_id'],
        'base_ref':receipt['commit'],'execution_profile':'astra-review','job_kind':'semantic-review',
        'subject':'Review merged card behavior and removal of temporary duplicate implementations',
        'scope':scope,'questions':['Verify all original candidate obligations on the consolidated tree. Reject lost behaviors, weakened tests or duplicated production implementations. Check every reported overlap resolution and compatibility.'],
        'evidence':evidence,'lineage_id':'optimistic-'+receipt['batch_id'],
        'failure_fingerprint':staging.digest(manifest)})


@resources.metered('review')
def independent_review(database,identity,directory):
    directory=Path(directory).resolve()
    with closing(staging.connect(database)) as db,db:
        db.execute('BEGIN IMMEDIATE')
        row=db.execute('SELECT * FROM batches WHERE id=?',(identity,)).fetchone()
        if not row or row['status']!='awaiting-review':
            raise ValueError('combined deterministic validation must pass first; review may already be started')
        receipt=json.loads(row['receipt'])
        db.execute("UPDATE batches SET status='reviewing' WHERE id=?",(identity,))
        staging.record(db,'independent-review-started',{'batch':identity,'directory':str(directory),'receipt':receipt,
                                                     **resources.resource_binding()})
    job, result = None, None
    try:
        job=review_job(receipt)
        result=module('card-agent-review').run(job,directory)
        review.gate(job,result,receipt['commit'],receipt['tree'])
    except BaseException as error:
        # A returned review that fails admission requires investigation or a
        # corrected proposal, never repeated sampling until it approves.
        status='review-rejected' if result is not None else 'review-failed'
        with closing(staging.connect(database)) as db,db:
            db.execute('UPDATE batches SET status=? WHERE id=?',(status,identity))
            staging.record(db,'independent-review-failed',{'batch':identity,'status':status,
                'error':str(error)[:1500],'directory':str(directory),'job':job,'result':result,
                'receipt':receipt})
        raise
    receipt['independent_review']={'job':job,'receipt':result}
    # This handoff cannot bypass the existing main publisher's epoch contract.
    receipt['status']='validated-consolidation'; receipt['publishable']=False
    with closing(staging.connect(database)) as db,db:
        db.execute("UPDATE batches SET status='validated-handoff',receipt=? WHERE id=?",(json.dumps(receipt),identity))
        staging.record(db,'independent-review-passed',{'batch':identity,'receipt_digest':staging.digest(receipt)})
    return receipt
