"""The discovery fix lane's planner: turn PlayerView sweep findings into Luna fix packets (design/discovery-fix-lane.md).

The driver runs `tick` beside the campaign. It never spends a model turn. Each tick it

1. returns to the queue the families of a fix packet an operator released before it published (a published
   fix keeps its families, and its class, reserved until the sweep worker's replay settles it: stage 3,
   `card_agent_discovery_sweep.resolve`);
2. stops when `max_fixes` fix packets are in flight, staging is paused, or no family qualifies;
3. otherwise takes the cause class `(stage, error kind)` with the most pending occurrences that reproduces at
   the current base and has no fix in flight, freezes up to eight of its replayable occurrences in the intake,
   and admits one `discovery-repair` packet for it: no card, an open grant, and the one foundation case the
   editor must write (`foundation.discovery.<class>`), which check, review and integration run like any
   declared case.

A family seen only on older bases is not queued until a sweep at the current base reproduces it (layer 3 of the
design's dedup); one packet per class carries every pending family of the class (layer 1); the staging
reservation `discovery:<class>` keeps a second packet for the class out while one is in flight.
"""

from contextlib import closing
import hashlib
import json
from pathlib import Path

import card_agent_contract as contract
import card_agent_discovery_intake as intake
import card_agent_optimistic as staging
import card_agent_optimistic_intake as optimistic_intake

CONTRACT = 'card-discovery-planner-v1'
MAX_FIXES = 4
MAX_CASES = 8
PREFIX = 'discovery-fix-'
# The staging history event that approves a fix packet for dispatch. A cohort packet is approved by the legacy
# intake that fenced its cards; a fix assigns no card, so the planner records its own approval in the admitting
# transaction, bound to the frozen intake batch that is its fence (`approval`).
APPROVED = 'discovery-approved'
FENCE_CONTRACT = 'card-discovery-fence-v1'


def fence(legacy, identity, digest, cls):
    """The fix packet's `legacy-canary-fence`: it binds the packet to the resource coordinator every stage
    acquires from (editor, review, validation, publication), with no card to reserve (`cutover.require`)."""
    return {'contract': FENCE_CONTRACT, 'discovery': True, 'database': str(Path(legacy).resolve()),
            'owner': 'discovery:' + cls, 'jobs': {identity: digest}, 'cards': []}


def record_fence(db, legacy, identity, job):
    """Record the fix packet's fence once, in the caller's writer transaction."""
    fences = [json.loads(row[0]) for row in db.execute(
        "SELECT payload FROM history WHERE kind='legacy-canary-fence' ORDER BY id DESC")]
    if any(identity in value.get('jobs', {}) for value in fences):
        return False
    staging.record(db, 'legacy-canary-fence', fence(legacy, identity, staging.digest(job), job['discovery']['class']))
    return True

SPEC = '''Discovery fix. A deterministic PlayerView sweep found an engine or recipient fault, grouped as cause class \
{cls} ({stage} / {error}){cards}. {count} frozen occurrence(s) from {families} issue family(ies) are in the \
manifest `discovery-replay` reads; each is a seeded game stopped at the failing boundary, with its checkpoint.
1. Run `discovery-replay` first. It builds this worktree's discovery runner and replays every frozen occurrence; \
read each failure and find the one shared defect. The native stage and error name where it fails.
2. Write the compliance case `{case_path}` (with its `.check`), id `{case_id}`, that reproduces the fault with \
the corpus's generic cards: it must fail on the base and pass once the defect is fixed. It is this packet's \
proof and stays in the corpus after the checkpoints go stale.
3. Repair the shared defect in its typed owner, with a focused Rust test beside it. No card-specific dispatch.
4. Run `discovery-replay` again: its verdict must be `passed`, or `inconclusive` when the occurrences it cannot \
pass are `stale` or `budget` (a checkpoint that no longer loads at this base proves nothing; never restart a \
seeded game in its place). The compliance case is then the proof, and the sweep settles the rest after \
publication. Then the exit sequence: case-check, case-run, test, gates, check, gates, audit, result.
If the fix needs a serialized boundary (codec, state schema, semantic hash), stop and return needs_foundation \
naming the boundary. If the occurrences turn out to be a fault of the discovery runner itself, fix the runner \
(`crates/vizier-magic/examples/player_view_discovery.rs` and its support modules) and complete the packet: the case \
then shows the engine's correct behaviour at that boundary and passes on the base too, and the replay is the \
proof. Return refused only when neither the engine nor the runner is at fault.'''


def class_key(family):
    """The cause class: the parts of a family that describe the engine, not the content."""
    return hashlib.sha256(json.dumps([family.get('stage'), family.get('error_kind')]).encode()).hexdigest()[:12]


def job_id(cls, base):
    return f'{PREFIX}{cls}-{base[:9]}'


def build_job(base, cls, manifest, manifest_path):
    """The fix packet for one cause class at `base`, from its frozen intake manifest."""
    first = manifest['issues'][0]['family']
    cards = sorted({issue['family']['source_card'] for issue in manifest['issues'] if issue['family'].get('source_card')}
                   | {issue['family']['subject'] for issue in manifest['issues'] if issue['family'].get('subject')})[:8]
    count = sum(len(issue['cases']) for issue in manifest['issues'])
    case_id = f'foundation.discovery.{cls}'
    case_path = f'compliance/cases/foundation/discovery/{cls}.mtg'
    spec = SPEC.format(cls=cls, stage=first.get('stage'), error=first.get('error_kind'),
                       cards=f', seen on {", ".join(cards)}' if cards else '', count=count,
                       families=len(manifest['issues']), case_path=case_path, case_id=case_id)
    identity = job_id(cls, base)
    return {
        'contract': contract.JOB_CONTRACT, 'schema_version': 1, 'job_id': identity, 'base_ref': base,
        'set_code': contract.DISCOVERY_SET, 'job_kind': contract.DISCOVERY_KIND, 'route': 'B',
        'delivery_scope': 'engine-local', 'cards': [], 'examples': [],
        'capability_id': f'discovery.{cls}', 'contract_spec': spec[:4000],
        'claims': {'semantic': [f'discovery:{cls}'], 'source_domains': [f'discovery.{cls}'],
                   'serialized_boundaries': []},
        'path_grant': {'exact': [case_path, case_path[:-4] + '.check'], 'required': [case_path],
                       'roots': list(contract.OPEN_GRANT_ROOTS), 'max_changed_files': contract.OPEN_GRANT_MAX_FILES},
        'evidence': {'compiler_tests': [], 'foundation_cases': [case_id], 'set_cases': [], 'roundtrip_tests': [],
                     'runtime_tests': [], 'performance_workloads': []},
        'dependencies': [],
        'discovery': {'issues': [issue['issue_id'] for issue in manifest['issues']], 'class': cls,
                      'case_id': case_id, 'case_path': case_path, 'manifest': str(manifest_path),
                      'source_cards': cards, 'base': base},
    }


def _fixes(db):
    rows = db.execute("SELECT id, status, job FROM packets WHERE id LIKE ?", (PREFIX + '%',)).fetchall()
    return [(identity, status, json.loads(job)) for identity, status, job in rows]


def _released_unpublished(db, identity):
    # A fix an operator landed on main outside staging published: the sweep replays it as it replays one a batch
    # settled (card_agent_optimistic_release_landed).
    from card_agent_optimistic_release import LANDED_EVENT
    return db.execute("SELECT 1 FROM history WHERE kind LIKE 'packet-released-%' AND kind!=? "
                      "AND json_extract(payload,'$.job_id')=?", (LANDED_EVENT, identity)).fetchone() is not None


def recover(database, root):
    """Return the families of released, unpublished fixes, and of reservations no packet took, to the queue."""
    freed = []
    with closing(intake.database(root)) as idb:
        reserved = [row['id'] for row in idb.execute(
            "SELECT id FROM batches WHERE status='reserved' AND id LIKE ?", (PREFIX + '%',))]
    if not reserved:
        return freed
    with closing(optimistic_intake.readonly(database)) as db:
        base = staging.config(db)['base']
        for identity in reserved:
            row = db.execute('SELECT status FROM packets WHERE id=?', (identity,)).fetchone()
            stale = row is None and not identity.endswith('-' + base[:9])
            if stale or (row is not None and row[0] == 'released' and _released_unpublished(db, identity)):
                intake.release(root, identity)
                freed.append(identity)
    return freed


def candidates(root, base):
    """Pending classes that reproduce at `base`, most occurrences first: (class, [issue ids], occurrences)."""
    with closing(intake.database(root)) as db:
        classes = {}
        for issue in db.execute("SELECT id, family FROM issues WHERE status='pending'"):
            family = json.loads(issue['family'])
            cases = [json.loads(row['descriptor']) for row in db.execute(
                'SELECT descriptor FROM occurrences WHERE issue=? AND resolved_by IS NULL', (issue['id'],))]
            usable = [case for case in cases if case['replayable'] and not case['budget']]
            if not usable or not any(case['source_commit'] == base for case in usable):
                continue   # stale or not replayable: wait for a sweep at this base to reproduce it
            entry = classes.setdefault(class_key(family), {'issues': [], 'occurrences': 0})
            entry['issues'].append((len(usable), issue['id']))
            entry['occurrences'] += len(usable)
    ranked = sorted(classes.items(), key=lambda item: (-item[1]['occurrences'], item[0]))
    return [(cls, [identity for _, identity in sorted(value['issues'], reverse=True)][:8], value['occurrences'])
            for cls, value in ranked]


def backfill_fences(database, legacy):
    """Fence every live fix packet admitted before fences were recorded (2026-10-06): without one its editor
    failed at resource acquisition and held a dispatch slot."""
    with closing(optimistic_intake.readonly(database)) as db:
        fenced = {identity for row in db.execute("SELECT payload FROM history WHERE kind='legacy-canary-fence'")
                  for identity in json.loads(row[0]).get('jobs', {})}
        missing = [identity for identity, status, _ in _fixes(db) if status != 'released' and identity not in fenced]
    if not missing:   # the common tick takes no writer lock
        return []
    added = []
    with closing(staging.connect(database)) as db, db:
        db.execute('BEGIN IMMEDIATE')
        for identity, status, job in _fixes(db):
            if identity in missing and status != 'released' and record_fence(db, legacy, identity, job):
                added.append(identity)
    return added


def tick(database, root, max_fixes, *, manifests, legacy=None):
    """One planner pass. `manifests` is the directory the frozen manifests are written to for the editors;
    `legacy` is the resource coordinator the fix packets' fences bind them to."""
    if type(max_fixes) is not int or not 0 <= max_fixes <= MAX_FIXES:
        raise ValueError(f'discovery max_fixes must be in [0, {MAX_FIXES}]')
    root, manifests = Path(root), Path(manifests)
    fenced = backfill_fences(database, legacy) if legacy else []
    if max_fixes == 0:
        return {'status': 'held', 'reason': 'discovery fixes are off (max_fixes 0)',
                **({'fenced': fenced} if fenced else {})}
    if not (root / 'intake.sqlite3').is_file():
        return {'status': 'held', 'reason': 'no discovery intake yet'}
    freed = recover(database, root)
    with closing(optimistic_intake.readonly(database)) as db:
        cfg = staging.config(db)
        fixes = _fixes(db)
    base = cfg['base']
    in_flight = [identity for identity, status, _ in fixes if status != 'released']
    report = {'status': 'held', 'in_flight': len(in_flight), **({'freed': freed} if freed else {}),
              **({'fenced': fenced} if fenced else {})}
    if cfg['paused']:
        return {**report, 'reason': 'staging is paused'}
    if len(in_flight) >= max_fixes:
        return {**report, 'reason': f'{len(in_flight)} fix packet(s) in flight, at max_fixes {max_fixes}'}
    # A class with a fix in flight waits; so does one whose fix at this base was released, until the base moves:
    # re-planning it at once would repeat the packet an operator just pulled. A published fix keeps its class
    # busy until the sweep worker's replay settles it (its intake batch is still reserved): only what still
    # fails then may get the class's next packet (layer 2 of the design).
    with closing(intake.database(root)) as idb:
        awaiting = {row['id'] for row in idb.execute(
            "SELECT id FROM batches WHERE status IN ('reserved', ?) AND id LIKE ?",
            (intake.AWAITING, PREFIX + '%'))}
    busy = {job['discovery']['class'] for identity, status, job in fixes
            if status != 'released' or identity in awaiting or identity == job_id(job['discovery']['class'], base)}
    pending = [entry for entry in candidates(root, base) if entry[0] not in busy]
    if not pending:
        return {**report, 'reason': 'no pending family reproduces at the current base without a fix in flight'}
    cls, issues, occurrences = pending[0]
    identity = job_id(cls, base)
    manifest = intake.reserve_issues(root, base, identity, issues, MAX_CASES)
    manifests.mkdir(parents=True, exist_ok=True)
    path = manifests / f'{identity}.json'
    encoded = json.dumps(manifest, sort_keys=True, indent=2) + '\n'
    if path.exists() and path.read_text() != encoded:
        raise ValueError('frozen discovery manifest changed for ' + identity)
    path.write_text(encoded)
    job = build_job(base, cls, manifest, path.resolve())
    with closing(staging.connect(database)) as db, db:
        db.execute('BEGIN IMMEDIATE')
        staging.admit_in_transaction(db, job)
        if not db.execute("SELECT 1 FROM history WHERE kind=? AND json_extract(payload,'$.job_id')=?",
                          (APPROVED, identity)).fetchone():
            staging.record(db, APPROVED, {'contract': CONTRACT, 'job_id': identity, 'job_digest': staging.digest(job),
                                          'intake': str(root.resolve()), 'batch_id': identity,
                                          'manifest_digest': manifest['digest']})
        if legacy:
            record_fence(db, legacy, identity, job)
    return {'status': 'admitted', 'in_flight': len(in_flight) + 1, 'job_id': identity, 'class': cls,
            'issues': len(manifest['issues']), 'cases': sum(len(i['cases']) for i in manifest['issues']),
            'occurrences': occurrences, **({'freed': freed} if freed else {})}


def approval(db, identity, job, digest):
    """The dispatch approval of fix packet `identity`, or ValueError: dispatch's counterpart of a cohort's intake.

    It holds while the packet's admission record matches its exact assignment and its frozen intake batch is still
    reserved with the same manifest. Releasing the packet releases that batch (`recover`), which withdraws the
    approval, as a released legacy fence withdraws a cohort's.
    """
    if job.get('job_kind') != contract.DISCOVERY_KIND or job.get('cards'):
        raise ValueError('only a card-less discovery fix carries a discovery approval')
    records = [json.loads(row[0]) for row in db.execute(
        "SELECT payload FROM history WHERE kind=? AND json_extract(payload,'$.job_id')=?", (APPROVED, identity))]
    if len(records) != 1 or records[0]['job_digest'] != digest:
        raise ValueError('discovery fix lacks its unique admission approval')
    record = records[0]
    manifest = json.loads(Path(job['discovery']['manifest']).read_text())
    if (manifest.get('digest') != record['manifest_digest']
            or intake.digest({k: v for k, v in manifest.items() if k != 'digest'}) != manifest['digest']
            or manifest['batch_id'] != identity or manifest['base'] != job['base_ref']
            or [issue['issue_id'] for issue in manifest['issues']] != job['discovery']['issues']):
        raise ValueError('discovery fix manifest changed since admission')
    root = Path(record['intake'])
    if not (root / 'intake.sqlite3').is_file():
        raise ValueError('discovery fix lost its intake')
    with closing(intake.readonly(root)) as idb:
        batch = idb.execute('SELECT status, manifest FROM batches WHERE id=?', (identity,)).fetchone()
    if not batch or batch['status'] != 'reserved' or json.loads(batch['manifest']) != manifest:
        raise ValueError('discovery fix intake batch is no longer reserved')
    return {'manifest_digest': record['manifest_digest'], 'intake': record['intake']}
