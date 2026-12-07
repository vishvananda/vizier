"""Drop the packets an integrator cannot integrate and continue its turn on the rest of the batch.

Since 2026-10-21 a model batch holds everything reviewed when it starts (owner: "configure it to actually
integrate everything that is pending when it starts"). In the operator merge of 62 reviewed packets that led
there, the integrator set aside, with a reason, each packet that needed a design decision or foundation work it
could not do, and merged the rest. Until then one such packet blocked its whole batch until an operator
dissolved it (card_agent_optimistic_release.dissolve_batch).

The integrator takes the packets' changes back out of its tree, commits, and replies
`{"dropped": [{"job_id": ..., "reason": ...}]}` (`check`, also `--checks drop`). The coordinator then, in one
transaction (`accept`):

- freezes a successor batch whose manifest is the frozen one without those packets (`successor`): packets,
  bases, overlaps and obligations as `freeze` computes them, under a `packet_drop` amendment that names the
  predecessor and its manifest digest, the round and its head, the submitted commit (`prior_commit`) and each
  dropped packet's reason and job and candidate digests;
- marks the predecessor `drop-superseded` and records `consolidation-packets-dropped` (the lineage transition
  `card_agent_optimistic_retarget.require_history` checks) and the successor's `batch-frozen`;
- parks each dropped packet (`packet-dropped`): `parked`, its candidate cleared (the row keeps it), its card
  reservations kept, so its families stay held and the planner does not plan its cards again. No unretired
  batch lists it and nothing runs it, so an operator retries it (`retry editor`), corrects it (`supersede`) or
  releases it (`release-parked`);
- records the round's submission and its result, so a lost response replays.

The next tick prepares the successor from the submitted commit and asks the same session to finish
(`continuation`). Its report, preflight, seal, handoff, publication and settlement see a batch of the kept
packets only. The successor carries the work unverified (`retained_work`): a retarget before it seals continues
it as it would a checkpoint.
"""

from contextlib import closing
import json
from pathlib import Path, PurePosixPath
import subprocess
import uuid

import card_agent_baseline as baseline
import card_agent_optimistic as staging

KEY = 'packet_drop'
EVENT = 'consolidation-packets-dropped'
DROPPED = 'packet-dropped'
SUPERSEDED = 'drop-superseded'
CONTRACT = 'card-integrator-packet-drop-v1'
CAUSE = 'drop'
MAX_REASON = 2000
# Manifest keys a successor recomputes or does not carry: a drop successor's newest transition is the drop, so
# an older retarget's amendment leaves it (retained_work reads the newest amendment by key).
RECOMPUTED = ('base', 'bases', 'packets', 'overlaps', 'obligations', 'target_reconciliation', KEY, 'dissolution')


def report_value(report, manifest):
    """The drop reply's entries, checked against the frozen manifest: members, each once, one packet kept."""
    if not isinstance(report, dict) or set(report) != {'dropped'}:
        raise ValueError('a drop reply carries only "dropped": [{"job_id": ..., "reason": ...}]')
    entries = report['dropped']
    if not isinstance(entries, list) or not entries:
        raise ValueError('a drop reply names at least one packet')
    for entry in entries:
        if (not isinstance(entry, dict) or set(entry) != {'job_id', 'reason'} or not isinstance(entry['job_id'], str)
                or not isinstance(entry['reason'], str) or not 1 <= len(entry['reason'].strip()) <= MAX_REASON):
            raise ValueError(f'each dropped packet names its job_id and a reason of 1 to {MAX_REASON} characters')
    identities = [entry['job_id'] for entry in entries]
    members = [packet['job']['job_id'] for packet in manifest['packets']]
    if len(set(identities)) != len(identities):
        raise ValueError('a drop reply names each packet once')
    if missing := sorted(set(identities) - set(members)):
        raise ValueError('not members of the batch: ' + ', '.join(missing))
    if len(identities) >= len(members):
        raise ValueError('a drop keeps at least one packet; when none can be integrated, report the batch blocked')
    cards = {card['oracle_id'] for packet in manifest['packets'] if packet['job']['job_id'] in identities
             for card in packet['job']['cards']}
    witnesses = [case['oracle_id'] for case in (manifest.get('scope_amendment') or {}).get('cases', [])]
    if cards.intersection(witnesses):
        raise ValueError('a dropped packet owns a witness of the approved scope amendment; integrate it or report '
                         'the batch blocked')
    return [{'job_id': entry['job_id'], 'reason': entry['reason'].strip()} for entry in entries]


def successor(original, amendment):
    """The manifest of the batch without the amendment's dropped packets, derived as `freeze` derives one."""
    dropped = {entry['job_id'] for entry in amendment['dropped']}
    kept = [packet for packet in original['packets'] if packet['job']['job_id'] not in dropped]
    jobs = [packet['job'] for packet in kept]
    bases = sorted({packet['candidate']['base_commit'] for packet in kept})
    value = {key: item for key, item in original.items() if key not in RECOMPUTED}
    value.update({'base': bases[0]} if len(bases) == 1 else {'bases': bases})
    value.update(packets=kept, overlaps=staging.overlap(jobs),
                 obligations={job['job_id']: job['evidence'] for job in jobs})
    value[KEY] = amendment
    return value


def case_pairs(manifest, identities):
    """The compliance case pairs of the named packets' cards."""
    return sorted(path for packet in manifest['packets'] if packet['job']['job_id'] in identities
                  for card in packet['job']['cards']
                  for path in (card['case_path'], str(PurePosixPath(card['case_path']).with_suffix('.check'))))


def require_reverted(repo, manifest, identities, commit):
    """Refuse a commit that still ships a dropped packet's card cases: they are at the target's version."""
    paths = case_pairs(manifest, identities)
    if not paths:
        return
    changed = staging.git(repo, 'diff', '--no-renames', '--name-only', manifest['target'], commit, '--',
                          *paths).splitlines()
    if changed:
        raise ValueError('the tree still carries a dropped packet\'s cards; restore them to TASK.target '
                         '(git checkout TASK.target -- PATH, or delete what it added) and commit: '
                         + ', '.join(changed[:12]))


def check(root, request, report):
    """The drop reply's checks on a worktree: its entries, a clean committed tree that keeps TASK.head, the target
    and every prior commit, and no dropped card left in it. The coordinator repeats them at `accept`."""
    entries = report_value(report, request['manifest'])
    if staging.git(root, 'status', '--porcelain'):
        raise ValueError('commit your work in a clean worktree before dropping packets')
    if subprocess.run(('git', 'rev-parse', '-q', '--verify', 'MERGE_HEAD'), cwd=root,
                      stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL).returncode == 0:
        raise ValueError('finish or abort the merge in progress before dropping packets')
    head = staging.git(root, 'rev-parse', 'HEAD')
    require_contained(root, request, head)
    require_reverted(root, request['manifest'], {entry['job_id'] for entry in entries}, head)
    return {'commit': head, 'dropped': entries,
            'kept': [packet['job']['job_id'] for packet in request['manifest']['packets']
                     if packet['job']['job_id'] not in {entry['job_id'] for entry in entries}]}


def require_contained(repo, request, commit):
    from card_agent_integrator_checkpoint import ancestors
    for previous in ancestors(request):
        try:
            baseline.ancestor(repo, previous, commit)
        except ValueError as error:
            raise ValueError(f'the dropping commit must contain {previous}') from error


def accept(config, row, pending, number, commit, report, identity):
    """Re-scope `row`'s batch without the reported packets, under the caller's operation lock.

    A ValueError is a refusal the integrator repairs (`card_agent_optimistic_integrator.accept` returns it as
    the round's rejection); nothing is written before every check passed.
    """
    import card_agent_optimistic_integrator as integrator
    import card_agent_integrator_submission as submission
    batch, manifest = row['id'], json.loads(row['manifest'])
    entries = report_value(report, manifest)
    identities = [entry['job_id'] for entry in entries]
    staging.commit(config['repo'], commit)
    require_contained(config['repo'], {'head': pending['head'], 'manifest': manifest}, commit)
    require_reverted(config['repo'], manifest, set(identities), commit)
    worktree = Path(config['state_dir']) / 'worktrees' / uuid.uuid4().hex
    with closing(staging.connect(config['database'])) as db, db:
        db.execute('BEGIN IMMEDIATE')
        current = db.execute('SELECT * FROM batches WHERE id=?', (batch,)).fetchone()
        from card_agent_integrator_checkpoint import retained
        if (not current or dict(current) != dict(row) or integrator.open_request(db, batch) != pending
                or integrator.blocked(db, batch) or retained(db, batch)):
            raise ValueError('the integration request changed before the drop; obtain the current request')
        from card_agent_optimistic_retarget import require_history
        require_history(db, manifest)
        packets = {packet['job']['job_id']: packet for packet in manifest['packets']}
        for packet in packets.values():
            frozen(db, packet)
        amendment = {'contract': CONTRACT, 'prior_batch': batch, 'prior_manifest_digest': staging.digest(manifest),
                     'round': number, 'request_head': pending['head'], 'prior_commit': commit,
                     'dropped': [{**entry, 'job_digest': staging.digest(packets[entry['job_id']]['job']),
                                  'candidate_digest': staging.digest(packets[entry['job_id']]['candidate'])}
                                 for entry in entries]}
        value = successor(manifest, amendment)
        following = staging.digest(value)[:24]
        if db.execute('SELECT 1 FROM batches WHERE id=?', (following,)).fetchone():
            raise ValueError('the re-scoped batch already exists')
        db.execute("INSERT INTO batches VALUES(?,?,'frozen',?,NULL)", (following, json.dumps(value), str(worktree)))
        db.execute('UPDATE batches SET status=? WHERE id=?', (SUPERSEDED, batch))
        for entry in amendment['dropped']:
            parked = db.execute("UPDATE packets SET status='parked',candidate=NULL WHERE id=? AND status='consolidating'",
                                (entry['job_id'],)).rowcount
            if parked != 1:
                raise ValueError(f"{entry['job_id']} is no longer consolidating")
            staging.record(db, DROPPED, {'job_id': entry['job_id'], 'batch': batch, 'successor': following,
                                         'round': number, 'reason': entry['reason'], 'job_digest': entry['job_digest'],
                                         'candidate_digest': entry['candidate_digest'],
                                         'candidate': packets[entry['job_id']]['candidate']})
        staging.record(db, EVENT, {'batch': following, 'drop': amendment})
        staging.record(db, 'batch-frozen', {'id': following, 'manifest_digest': staging.digest(value)})
        staging.record(db, integrator.SUBMITTED, {**identity, 'dropped': identities})
        result = {'status': 'dropped', 'batch': batch, 'round': number, 'successor': following,
                  'dropped': identities, 'kept': [p['job']['job_id'] for p in value['packets']]}
        submission.save(db, identity, result)
    integrator.progress(config, batch, 'dropped')
    return result


def frozen(db, packet):
    """Refuse a member that left its frozen state: consolidating, with its job, candidate and card reservations."""
    job = packet['job']
    row = db.execute('SELECT * FROM packets WHERE id=?', (job['job_id'],)).fetchone()
    if (not row or row['status'] != 'consolidating' or json.loads(row['job']) != job
            or row['candidate'] is None or json.loads(row['candidate']) != packet['candidate']):
        raise ValueError(f"{job['job_id']} lost its frozen candidate lineage")
    for card in job['cards']:
        owner = db.execute('SELECT packet FROM reservations WHERE key=?', ('oracle:' + card['oracle_id'],)).fetchone()
        if not owner or owner[0] != job['job_id']:
            raise ValueError(f"{job['job_id']} lost its card reservation")


def require_transition(db, old, identity, manifest, event, original):
    """A drop successor: exactly its predecessor without the named packets, from the round and commit it names."""
    amendment = manifest[KEY]
    if (old['status'] != SUPERSEDED or event != {'batch': identity, 'drop': amendment}
            or not isinstance(amendment, dict) or amendment.get('contract') != CONTRACT
            or amendment.get('prior_manifest_digest') != staging.digest(original)
            or manifest != successor(original, amendment)):
        raise ValueError('packet drop changed original lineage or obligations')
    entries = report_value({'dropped': [{key: entry.get(key) for key in ('job_id', 'reason')}
                                        for entry in amendment['dropped']]}, original)
    packets = {packet['job']['job_id']: packet for packet in original['packets']}
    for entry, saved in zip(entries, amendment['dropped']):
        packet = packets[entry['job_id']]
        if (set(saved) != {'job_id', 'reason', 'job_digest', 'candidate_digest'}
                or saved['job_digest'] != staging.digest(packet['job'])
                or saved['candidate_digest'] != staging.digest(packet['candidate'])):
            raise ValueError('packet drop names a packet other than the frozen one')
    requested = [json.loads(value) for (value,) in db.execute(
        "SELECT payload FROM history WHERE kind='integration-requested' AND json_extract(payload,'$.batch')=? "
        "AND json_extract(payload,'$.round')=?", (old['id'], amendment['round']))]
    if len(requested) != 1 or requested[0]['head'] != amendment['request_head']:
        raise ValueError('packet drop lost the exact integration request it answered')
    baseline.ancestor(staging.config(db)['repo'], amendment['request_head'], amendment['prior_commit'])


def retained_work(manifest):
    """The unverified work a drop successor carries, in `card_agent_optimistic_retarget.retained_work`'s shape."""
    amendment = manifest.get(KEY)
    if not amendment:
        return None
    return {'prior_commit': amendment['prior_commit'], 'prior_checkpoint_digest': staging.digest(amendment),
            'carried': {'batch': amendment['prior_batch'], 'target': manifest['target']}}


def continuation(config, batch, manifest):
    """The first request of a drop successor whose newest transition is the drop, or None for any other batch."""
    import card_agent_optimistic_integrator as integrator
    from card_agent_optimistic_retarget import transition
    with closing(staging.connect(config['database'])) as db:
        kind, _ = transition(db, manifest)
        status = db.execute('SELECT status FROM batches WHERE id=?', (batch,)).fetchone()[0]
    if kind != EVENT:
        return None
    amendment = manifest[KEY]
    dropped = '\n'.join(f"- {entry['job_id']}: {entry['reason']}" for entry in amendment['dropped'])
    feedback = (f"The coordinator dropped {len(amendment['dropped'])} packet(s) from batch {amendment['prior_batch']} "
                f"as you reported; they are parked for an operator:\n{dropped}\n"
                f"This batch, {batch}, holds the other {len(manifest['packets'])}. TASK.manifest is its frozen "
                'manifest, so its manifest_digest, obligations and overlap keys differ from the last TASK; TASK.head '
                'is the work you submitted, merged onto TASK.target. Continue from it: rerun --checks narrow, then '
                '--checks full and --checks final with a report for this TASK, and reply with that report.')
    if status == 'conflict':
        feedback += '\nThe executor stopped at a merge conflict preparing this batch; finish it first.'
    evidence = {'kind': CAUSE, 'prior_batch': amendment['prior_batch'],
                'dropped': [entry['job_id'] for entry in amendment['dropped']]}
    return integrator.request(config, batch, CAUSE, feedback, evidence)


def awaiting_operator(db, identity):
    """Whether a parked packet's last park is the integrator's drop: an operator retries or releases it, and the
    driver does not continue it as a provider-stopped editor."""
    row = db.execute("SELECT kind FROM history WHERE kind IN ('editor-parked', ?) "
                     "AND json_extract(payload,'$.job_id')=? ORDER BY id DESC LIMIT 1", (DROPPED, identity)).fetchone()
    return bool(row) and row[0] == DROPPED
