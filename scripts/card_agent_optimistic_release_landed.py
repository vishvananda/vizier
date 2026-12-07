"""Retire packets an operator landed on main outside staging, and the open batch that holds them.

On 2026-10-21 the owner landed the reviewed model-lane backlog, about sixty packets, as one operator-built branch
instead of through staging batches. That branch merges each packet's candidate commit, so every landed candidate is
an ancestor of the landed main. After the landing and `advance-base`, staging still held the packets: most
`reviewed`, which the composer would freeze again, and seven `consolidating` in a frozen model batch whose round
was stopped mid-turn with its `integration-requested` still open.

`release_landed` retires them as `landed` (`packet-released-landed`, `card-optimistic-landed-release-v1`). The
landed commit must be the staging base or its ancestor, and must contain each packet's candidate commit, both
checked in the staging repository. A packet must be `reviewed`, or `consolidating` in a batch, hold its candidate,
and be one no dispatch or fleet reservation still names (`_quiescent`). An open batch whose every member is being
landed is retired with them, without the integrator reporting it blocked: it becomes `dissolved` with a
dissolution of cause `landed`, and its open integration round is withdrawn (`integration-request-withdrawn`), so
the worker's `next` and the integrator's tick leave it alone. A batch that would keep a member not being landed is
refused (that is `dissolve-batch`'s work), as is a batch with a publication intent and one that a fleet
reservation still names: a stopped round's turn holds one until the integrator's `recover --apply` releases it.

Nothing is written unless every packet and batch passes: each batch retirement and each packet release is first
rehearsed in its own transaction, with every check and write the real one makes, and rolled back. Then the batches
are retired in one transaction and the packets released one at a time as the other releases are (legacy first,
under both locks), so a rerun after an interruption skips packets already released as landed and completes the
rest.

A landed card is not planned again. The capability planner reads verification from the staging base: the catalog
reader (`card_agent_lane_admission.catalog_sources`) excludes every card a support shard on the base marks
verified, whichever set the shard is in, and the candidate's own promotion wrote those shards. The record lists the
packet's cards no shard on the base marks verified; those return to the pool as after any release. An identical
assignment keeps its retired identity. The discovery and migration planners count a landed packet as published.
"""

from contextlib import ExitStack, closing
import json
from pathlib import Path
import re
import subprocess

import card_agent_fleet_resources as fleet
import card_agent_optimistic as staging
import card_agent_optimistic_release as release
import card_agent_store as store
from card_agent_process import git

KIND = 'landed'
# The dissolution's cause when a batch retires because its members landed.
CAUSE = 'landed'
SHA = re.compile(r'[0-9a-f]{40}')
SUPPORT = 'fixtures/card-support'
RELEASABLE = ('reviewed', 'consolidating')


def packet_ids(packets=(), packets_file=None):
    """The packets the command line names: repeated `--packet`, then `--packets-file`, a JSON list or one id a line."""
    found = list(packets or ())
    if packets_file is not None:
        text = Path(packets_file).read_text().strip()
        if text.startswith('['):
            value = json.loads(text)
            if not isinstance(value, list) or not all(isinstance(item, str) for item in value):
                raise ValueError('a packets file holds a JSON list of packet ids or one id a line')
            found += value
        else:
            found += [line.strip() for line in text.splitlines() if line.strip()]
    return found


def release_landed(database, packets, landed, *, approved_by, reason):
    """Retire `packets`, whose candidate commits the landed main commit `landed` contains, and each open batch
    whose every member is among them. Refused whole, before any write, if one packet or batch cannot be retired."""
    approval = release._approval(approved_by, reason)
    if (not isinstance(packets, (list, tuple)) or not packets or len(set(packets)) != len(packets)
            or not all(isinstance(packet, str) for packet in packets)):
        raise ValueError('releasing landed packets names at least one distinct packet id')
    if not isinstance(landed, str) or not SHA.fullmatch(landed):
        raise ValueError('releasing landed packets needs the exact 40-hex landed commit')
    database = Path(database).resolve()
    plan = _plan(database, list(packets), landed)
    members = set(packets)
    refused, failed = [], set()
    for batch in plan['batches']:
        try:
            _retire_batches(database, [batch], members, approval, landed, rehearse=True)
        except ValueError as error:
            refused.append(str(error))
            failed.add(batch)
    for packet in plan['pending']:
        if failed & set(plan['retire_with'][packet]):
            continue   # its batch's refusal names it

        def before(db, batches=plan['retire_with'][packet]):
            for batch in batches:
                _retire_locked(db, batch, members, approval, landed)
        try:
            release._release(database, packet, approved_by, reason, KIND, verdict=plan['records'][packet],
                             before=before, rehearse=True)
        except ValueError as error:
            refused.append(f'{packet}: {error}')
    _refuse(refused)
    retired = _retire_batches(database, plan['batches'], members, approval, landed) if plan['batches'] else []
    results = [release._release(database, packet, approved_by, reason, KIND, verdict=plan['records'][packet])
               for packet in plan['pending']]
    unverified = {packet: plan['records'][packet]['unverified_on_base'] for packet in plan['pending']}
    return {'status': 'released', 'landed': landed, 'base': plan['base'], 'batches': retired, 'released': results,
            'already_released': plan['done'],
            'unverified_on_base': {packet: cards for packet, cards in unverified.items() if cards}}


def _refuse(refused):
    if refused:
        raise ValueError(f'{len(refused)} refusal(s); nothing was released: ' + '; '.join(refused))


def _plan(database, packets, landed):
    """What the call releases and retires, read without a writer lock, with every refusal Git or a status can show."""
    with closing(staging.connect(database)) as db:
        cfg = dict(staging.config(db))
        rows = {packet: db.execute('SELECT * FROM packets WHERE id=?', (packet,)).fetchone() for packet in packets}
        done = sorted(packet for packet, row in rows.items() if row is not None and row['status'] == 'released'
                      and db.execute("SELECT 1 FROM history WHERE kind=? AND json_extract(payload,'$.job_id')=?",
                                     (release.LANDED_EVENT, packet)).fetchone())
        listed = {packet: [(row[0], row[1]) for row in db.execute(
            "SELECT b.id, b.status FROM batches b, json_each(b.manifest, '$.packets') m "
            "WHERE json_extract(m.value, '$.job.job_id')=? ORDER BY b.rowid", (packet,))] for packet in packets}
    refused, candidates = [], {}
    for packet in packets:
        row = rows[packet]
        if row is None:
            refused.append('unknown staging packet: ' + packet)
        elif packet in done:
            continue
        elif row['status'] not in RELEASABLE:
            refused.append(f'{packet} is {row["status"]}; only a reviewed or consolidating packet is released '
                           'as landed')
        elif not SHA.fullmatch(str((json.loads(row['candidate'] or '{}')).get('commit'))):
            refused.append(f'{packet} holds no candidate commit')
        elif row['status'] == 'consolidating' and not listed[packet]:
            refused.append(f'{packet} is consolidating in no integration batch')
        else:
            candidates[packet] = json.loads(row['candidate'])['commit']
    repo, base = cfg['repo'], cfg['base']
    if not _contains(repo, landed, base):
        refused.insert(0, f'landed commit {landed} is neither the staging base {base} nor its ancestor; '
                          'run advance-base onto the landing first')
    for packet, commit in candidates.items():
        try:
            if not _contains(repo, commit, landed):
                refused.append(f'{packet}\'s candidate {commit} is not contained in the landed commit')
        except ValueError as error:
            refused.append(f'{packet}: {error}')
    _refuse(refused)
    unverified = _unverified(repo, base, [json.loads(rows[packet]['job']) for packet in candidates])
    retire_with, records = {}, {}
    for packet, commit in candidates.items():
        consolidating = rows[packet]['status'] == 'consolidating'
        retire_with[packet] = [batch for batch, status in listed[packet]
                               if consolidating and status not in release.RETIRED_BATCHES]
        # The batch that held it: the open one this call retires, or the one an earlier run or dissolution retired.
        held = retire_with[packet] or [batch for batch, status in listed[packet]
                                       if consolidating and status == release.DISSOLVED_BATCH]
        records[packet] = {'commit': landed, 'candidate': commit, 'base': base, 'batch': (held or [None])[-1],
                           'unverified_on_base': unverified[packet]}
    return {'base': base, 'done': done, 'pending': sorted(candidates), 'records': records, 'retire_with': retire_with,
            'batches': sorted({batch for batches in retire_with.values() for batch in batches})}


def _contains(repo, ancestor, descendant):
    """Whether commit `descendant` contains commit `ancestor`, in the staging repository."""
    for value in (ancestor, descendant):
        if subprocess.run(('git', 'cat-file', '-e', value + '^{commit}'), cwd=repo, stdout=subprocess.DEVNULL,
                          stderr=subprocess.DEVNULL, timeout=60).returncode:
            raise ValueError(f'{value} is not a commit in the staging repository')
    return subprocess.run(('git', 'merge-base', '--is-ancestor', ancestor, descendant), cwd=repo,
                          stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, timeout=300).returncode == 0


def _unverified(repo, base, jobs):
    """Each job's cards no support shard on `base` marks verified, in any set, as the capability planner reads it."""
    wanted = {card['oracle_id'] for job in jobs for card in job['cards']}
    verified = set()
    if wanted:
        for path in git(repo, 'ls-tree', '-r', '--name-only', base, '--', SUPPORT).splitlines():
            parts = path.split('/')
            if len(parts) == 6 and parts[3] == 'cards' and parts[5].removesuffix('.json') in wanted:
                value = json.loads(git(repo, 'show', f'{base}:{path}'))
                if value.get('verification_status') == 'verified':
                    verified.add(value.get('oracle_id'))
    return {job['job_id']: sorted(card['oracle_id'] for card in job['cards'] if card['oracle_id'] not in verified)
            for job in jobs}


def _coordinators(db, batches):
    """The resource coordinators the batches' members are fenced to: where their stages reserve the fleet."""
    members = set()
    for batch in batches:
        row = db.execute('SELECT manifest FROM batches WHERE id=?', (batch,)).fetchone()
        if row is not None:
            members.update(item['job']['job_id'] for item in json.loads(row[0])['packets'])
    fences = [json.loads(payload) for (payload,) in db.execute(
        "SELECT payload FROM history WHERE kind='legacy-canary-fence'")]
    return sorted({str(Path(fence['database']).resolve()) for fence in fences
                   if fence.get('database') and set(fence.get('jobs', {})) & members})


def _retire_batches(database, batches, members, approval, landed, *, rehearse=False):
    """Retire each open batch whose members all landed, under the fleet's and staging's writer locks."""
    with closing(staging.connect(database)) as db:
        paths = _coordinators(db, batches)
    with ExitStack() as stack:
        owners = []
        for path in paths:
            if not Path(path).is_file():
                raise ValueError('legacy coordinator unavailable for the release')
            owner = stack.enter_context(closing(store.connect(Path(path))))
            owner.execute('BEGIN IMMEDIATE')
            stack.callback(owner.rollback)
            owners.append(owner)
        db = stack.enter_context(closing(staging.connect(database)))
        db.execute('BEGIN IMMEDIATE')
        stack.callback(db.rollback)
        if _coordinators(db, batches) != paths:
            raise ValueError('the batch members\' fences changed; rerun the release')
        retired = []
        for batch in batches:
            for owner in owners:
                _leases(owner, database, batch)
            retired.append(_retire_locked(db, batch, members, approval, landed))
        if not rehearse:
            db.commit()
    return retired


def _leases(owner, database, batch):
    """Refuse a batch an active fleet reservation names: its round's turn or preflight, or one of its stages."""
    suffix = f':{database}:{batch}'
    rounds = tuple(f'optimistic-{stage}{suffix}:r' for stage in ('integrator', 'preflight'))
    for item in fleet.active(owner):
        stage = item['owner']['stage']
        if stage.endswith(suffix) or stage.startswith(rounds):
            raise ValueError(f'integration batch {batch} is still named by fleet reservation {item["token"]} '
                             f'({stage}); recover it first: the integrator\'s recover --apply releases a stopped round')


def _retire_locked(db, batch, members, approval, landed):
    """In the caller's staging transaction: retire `batch` as dissolved by its landing and withdraw its open round."""
    from card_agent_optimistic_integrator import ACTIVE, WITHDRAWN, open_request
    from card_agent_optimistic_retarget import IDLE
    row = db.execute('SELECT * FROM batches WHERE id=?', (batch,)).fetchone()
    if row is None:
        raise ValueError('unknown integration batch: ' + batch)
    if row['status'] not in set(ACTIVE) | IDLE:
        raise ValueError(f'integration batch {batch} is {row["status"]}; only an open batch retires with its landing')
    manifest = json.loads(row['manifest'])
    held = [item['job']['job_id'] for item in manifest['packets']]
    kept = sorted(set(held) - members)
    if kept:
        raise ValueError(f'integration batch {batch} also holds {", ".join(kept)}, which are not being landed; '
                         'dissolve it with dissolve-batch instead')
    busy = sorted(packet for packet in held if tuple(db.execute(
        'SELECT status FROM packets WHERE id=?', (packet,)).fetchone() or ()) != ('consolidating',))
    if busy:
        raise ValueError(f'integration batch {batch} members are not all consolidating: ' + ', '.join(busy))
    if db.execute("SELECT 1 FROM history WHERE kind IN ('publication-intended','publication-completed') "
                  "AND json_extract(payload,'$.batch')=?", (batch,)).fetchone():
        raise ValueError(f'integration batch {batch} has a retained publication intent; settle it instead')
    release._quiescent(db, batch)
    pending = open_request(db, batch)
    dissolution = {'contract': release.DISSOLUTION_CONTRACT, 'cause': CAUSE, 'landed': landed,
                   'released': sorted(held), 'kept': [], **approval}
    manifest['dissolution'] = dissolution
    db.execute('UPDATE batches SET status=?, manifest=? WHERE id=?',
               (release.DISSOLVED_BATCH, json.dumps(manifest), batch))
    staging.record(db, release.BATCH_EVENT, {'batch': batch, 'previous_status': row['status'], **dissolution})
    if pending is not None:
        # `open_request` honours this, so the worker's `next` never offers the round again.
        staging.record(db, WITHDRAWN, {'batch': batch, 'round': pending['round'], 'head': pending['head'],
                                       'cause': pending.get('cause'), 'executor': pending.get('executor'),
                                       'landed': landed, 'reason': approval['reason']})
    return {'batch': batch, 'previous_status': row['status'], 'released': sorted(held),
            'withdrawn_round': pending['round'] if pending is not None else None}
