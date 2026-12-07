"""Opt-in isolated candidate staging. Never mutates a legacy coordinator."""

from contextlib import closing
import hashlib
import json
from pathlib import Path
import re
import sqlite3
import subprocess
import time

import card_agent_contract as contract
from card_agent_process import git
import card_agent_review as review
from card_agent_review import digest
from card_agent_profiles import trusted_role_execution

POLICY = 'card-optimistic-staging-v1'


# How many reviewed packets one integration batch may hold. It was 4 until 2026-09-19, when three reviewers
# produced about 2.5 packets an hour against 1.3 from an integrator whose per-batch cost is largely fixed
# (full preflight, narrow checks, artifact regeneration). The owner raised the working size to 6, then 8, and
# a cases-only batch to 16. On 2026-10-21, after a one-shot operator merge of 62 reviewed packets succeeded in
# about a day, the owner had the model integrator take everything pending when it starts: a model batch holds
# up to this many too (card_agent_optimistic_integrator.MAX_MODEL_PACKETS), and the manifest, the handoff
# proof, publication and the focused validation inputs (card_agent_tools.BATCH_PACKETS) admit it.
MAX_BATCH_PACKETS = 128
# How many retired batches with one manifest a freeze steps past (`freeze`).
MAX_REFREEZES = 64

# Admission is bounded per integration lane (design/card-optimistic-cutover.md#admission-capacity-by-lane).
# `staging_config.capacity` (`set_capacity`, 2 to MAX_CAPACITY) bounds the packets the model lane integrates: a
# model round takes hours, so that bound is what keeps the merge backlog finite. Since whole-backlog batches
# (2026-10-21) a model batch can hold MAX_BATCH_PACKETS, and the bound may reach two of them, one integrating while
# the next is edited and reviewed; it was 64. Packets the
# cases-only lane integrates without a model turn, twelve in about an hour, are bounded separately by this
# constant. Until 2026-10-17 one bound held both: about fifty reviewed typed foundations kept it at 64 for days,
# every class cohort, compiled-card rider and conversion was held at `staging-capacity` although their lane was
# idle, and cards published a day fell from 217 to 13.
CASES_ONLY_CAPACITY = 192
MODEL_LANE, CASES_ONLY_LANE = 'model', 'cases-only'
LANES = (MODEL_LANE, CASES_ONLY_LANE)


def lane(job):
    """The integration lane a packet is expected to take, predicted from its kind at admission.

    The integrator chooses the path on the reviewed candidate's diff (card_agent_integrator_cases_only.classify:
    nothing outside `CASES_ONLY_PATHS` changed), which admission cannot see, so the job's kind stands in for it.
    The kinds whose editors run no model or write only cases are cases-only: class packets and compiled-card
    `-ev-` riders (card_agent_optimistic_capability.is_harvest) and `template` conversions. Typed foundations,
    open-grant capability packets, the other migration kinds and discovery fixes (whose proof case is under
    compliance/cases/foundation, outside the allowance) change compiler or engine files. A packet predicted
    cases-only whose candidate turns out to need the model, by its diff or because its cases-only lane batch fell
    back (card_agent_integrator_needs_model), still integrates there; it only counted against the larger bound.
    """
    kind = job.get('job_kind')
    if kind == contract.MIGRATION_KIND:
        return CASES_ONLY_LANE if (job.get('migration') or {}).get('kind') == 'template' else MODEL_LANE
    if kind == 'parsed-consumer':
        from card_agent_optimistic_capability import is_harvest
        return CASES_ONLY_LANE if is_harvest(job) else MODEL_LANE
    return MODEL_LANE


def capacities(cfg):
    """Each lane's admission bound: the configured one for the model lane, the constant for cases-only."""
    return {MODEL_LANE: cfg['capacity'], CASES_ONLY_LANE: CASES_ONLY_CAPACITY}


def retained(db):
    """Unreleased packets per lane: what each bound is held against."""
    counts = dict.fromkeys(LANES, 0)
    for row in db.execute("SELECT job FROM packets WHERE status!='released'"):
        counts[lane(json.loads(row[0]))] += 1
    return counts


def room(db, cfg=None):
    """How many more packets each lane admits now."""
    bounds, held = capacities(config(db) if cfg is None else cfg), retained(db)
    return {name: max(0, bounds[name] - held[name]) for name in LANES}


def occupancy(db, cfg=None):
    """Both bounds beside their counts, for `status`, the dashboard and hold reports."""
    bounds, held = capacities(config(db) if cfg is None else cfg), retained(db)
    return {name: {'retained': held[name], 'capacity': bounds[name]} for name in LANES}


def commit(repo, value):
    resolved = git(repo, 'rev-parse', '--verify', value+'^{commit}')
    if resolved != value:
        raise ValueError('use an exact full commit')
    return resolved


def connect(path):
    # With a rollback journal a writer waits for every reader, and ten seconds was too short on a loaded host: two
    # editor launches and a batch's prepare died 'database is locked' on 2026-09-20. A write-ahead log lets readers
    # and the writer proceed together, as the legacy coordinator's store always has. The mode is a property of the
    # file; changing it needs a moment with no other connection, so a busy file keeps its mode until a later connect.
    db = sqlite3.connect(path, timeout=60)
    try:
        db.execute('PRAGMA journal_mode=WAL')
    except sqlite3.OperationalError:
        pass
    db.row_factory = sqlite3.Row
    if db.execute("SELECT 1 FROM sqlite_master WHERE name='jobs'").fetchone():
        db.close()
        raise ValueError('optimistic staging must not use a legacy coordinator database')
    db.execute('PRAGMA foreign_keys=ON')
    return db


def initialize(path, repo, base, capacity=16):
    if not 2 <= capacity <= 32:
        raise ValueError('capacity must be 2–32 packets')
    commit(repo, base)
    with closing(connect(path)) as db, db:
        db.executescript('''
            CREATE TABLE IF NOT EXISTS staging_config(policy TEXT PRIMARY KEY,repo TEXT,base TEXT,capacity INTEGER,paused INTEGER);
            CREATE TABLE IF NOT EXISTS packets(id TEXT PRIMARY KEY,job TEXT NOT NULL,digest TEXT NOT NULL,status TEXT NOT NULL,candidate TEXT,attempt TEXT);
            CREATE TABLE IF NOT EXISTS reservations(key TEXT PRIMARY KEY,packet TEXT REFERENCES packets(id));
            CREATE TABLE IF NOT EXISTS batches(id TEXT PRIMARY KEY,manifest TEXT NOT NULL,status TEXT NOT NULL,worktree TEXT NOT NULL,receipt TEXT);
            CREATE TABLE IF NOT EXISTS history(id INTEGER PRIMARY KEY,at REAL,kind TEXT,payload TEXT);
        ''')
        expected = (POLICY, str(Path(repo).resolve()), base, capacity, 0)
        row = db.execute('SELECT * FROM staging_config').fetchone()
        if row and tuple(row) != expected:
            raise ValueError('staging configuration is immutable')
        db.execute('INSERT OR IGNORE INTO staging_config VALUES(?,?,?,?,?)', expected)


MAX_CAPACITY = 2 * MAX_BATCH_PACKETS


def set_capacity(path, capacity):
    """Change the model lane's retained-packet bound; packets already admitted are unaffected.

    The cases-only lane's bound is `CASES_ONLY_CAPACITY`."""
    if type(capacity) is not int or not 2 <= capacity <= MAX_CAPACITY:
        raise ValueError(f'capacity must be 2–{MAX_CAPACITY} packets')
    with closing(connect(path)) as db, db:
        db.execute('BEGIN IMMEDIATE')
        previous = config(db)['capacity']
        db.execute('UPDATE staging_config SET capacity=?', (capacity,))
        record(db, 'capacity-changed', {'previous': previous, 'capacity': capacity})
    return {'previous': previous, 'capacity': capacity}


def advance_base(path, target, legacy=None):
    """Admit future packets on a newer main commit; packets already admitted keep theirs.

    A campaign plans each cohort on the base its tick read and its intake
    refuses any other, so an intent still open when the base moves can never
    apply: cohorts 1 and 2 of the corpus campaign were stranded that way on
    2026-09-22. With the legacy coordinator given, the move is refused while
    any campaign holds an open intent; the tick finishes it or the owner
    withdraws it first. A tick that opens its intent after this check is
    still stranded, so hold `admit_cohorts` across the move as well.
    """
    with closing(connect(path)) as db, db:
        db.execute('BEGIN IMMEDIATE')
        cfg = config(db)
        commit(cfg['repo'], target)
        if legacy is not None:
            import card_agent_optimistic_campaign as campaign
            pending = campaign.open_intents(path, legacy)
            if pending:
                names = ', '.join(f"{p['prefix']} cohort {p['cohort']}" for p in pending)
                raise ValueError(f'campaign cohort intent open on the current base ({names}); '
                                 'let the tick finish it or withdraw it before advancing')
        git(cfg['repo'], 'merge-base', '--is-ancestor', cfg['base'], target)
        db.execute('UPDATE staging_config SET base=?', (target,))
        record(db, 'base-advanced', {'previous': cfg['base'], 'base': target})
    return {'previous': cfg['base'], 'base': target}


def config(db):
    row = db.execute('SELECT * FROM staging_config').fetchone()
    if not row or row['policy'] != POLICY:
        raise ValueError('unknown staging policy')
    return row


def record(db, kind, payload):
    db.execute('INSERT INTO history(at,kind,payload) VALUES(?,?,?)', (time.time(),kind,json.dumps(payload)))


def successor_job(original, successor, *, review_base=None, rebase=None):
    """Correct an assignment without silently changing its source authority.

    `rebase` (card_agent_optimistic_rebase) moves the same assignment to a new base: only the base and the
    contract note may change, and the base must be the rebase's.
    """
    import card_support
    contract.parse_job(successor)
    if successor['job_id'] == original['job_id']:
        raise ValueError('successor requires a new assignment identity')
    if {k: v for k, v in successor.items() if k != 'job_id'} == {
            k: v for k, v in original.items() if k != 'job_id'}:
        raise ValueError('successor requires a substantive assignment correction')
    if any(not set(values) <= set(successor['evidence'][key]) for key, values in original['evidence'].items()):
        raise ValueError('successor cannot remove any original evidence obligation')
    mutable = {'job_id', 'contract_spec', 'examples', 'evidence', 'path_grant', 'cards'}
    if review_base is not None:
        mutable |= {'base_ref', 'claims'}
    if rebase is not None:
        mutable = {'job_id', 'contract_spec', 'base_ref'}
        if successor['base_ref'] != rebase['base'] or successor['base_ref'] == original['base_ref']:
            raise ValueError('rebased successor must move to the rebase base')
    if {k: v for k, v in original.items() if k not in mutable} != {
            k: v for k, v in successor.items() if k not in mutable}:
        raise ValueError('successor must retain the original base, profile, semantics and claims')
    if review_base is not None:
        if successor['base_ref'] != review_base:
            raise ValueError('review successor must use its retained review base')
        old_claims, new_claims = original['claims'], successor['claims']
        if (new_claims['semantic'] != old_claims['semantic']
                or new_claims['source_domains'] != old_claims['source_domains']
                or not set(old_claims['serialized_boundaries'])
                < set(new_claims['serialized_boundaries'])):
            raise ValueError('review successor may only add serialization authority')
    if [{k: v for k, v in c.items() if k not in {'proof', 'blockers'}} for c in original['cards']] != [
            {k: v for k, v in c.items() if k not in {'proof', 'blockers'}} for c in successor['cards']]:
        raise ValueError('successor must retain exact card identities, source and set cases')
    # Each card's support shard and playtest evidence are in its own set.
    shards = {
        str(card_support.shard_path(
            c['oracle_id'], Path('fixtures/card-support') / contract.card_set(c) / 'cards'
        ))
        for c in original['cards']
    }
    shards.update(
        'fixtures/cardpacks/unlimited-playtest.evidence'
        if code == '2ED'
        else f"fixtures/cardpacks/sets/{code}-playtest.evidence"
        for code in contract.job_sets(original)
    )
    old, new = original['path_grant'], successor['path_grant']
    added = set(new['exact']) - set(old['exact'])
    # Opening a grant to whole directories is the other allowed correction: it
    # lets a blocked editor build the support its cards need.
    budget = (contract.OPEN_GRANT_MAX_FILES if new.get('roots')
              else old['max_changed_files'] + len(added))
    allowed_added = added <= shards
    if review_base is not None:
        # A stopped reviewer may discover one narrowly owned codec/schema file
        # that the original assignment omitted. Keep directory authority fixed:
        # only explicit paths and additive serialized-boundary claims move.
        allowed_added = len(added) <= 8 and new.get('roots') == old.get('roots')
    if (not set(old['exact']) <= set(new['exact']) or not allowed_added
            or not set(old['required']) <= set(new['required'])
            or not (set(new['required']) - set(old['required'])) <= (added if review_base is not None else shards)
            or not set(old.get('roots', ())) <= set(new.get('roots', ()))
            or not old['max_changed_files'] <= new['max_changed_files'] <= budget):
        if review_base is not None:
            raise ValueError('review successor may add only bounded explicit paths, not directory authority')
        raise ValueError('successor may add only assigned support/evidence shards within their file budget')
    return successor


# History that shows a dropped packet started again, so its dropped candidate is no longer the latest work.
RESTARTED = ('editor-dispatch-intended', 'editor-started', 'stage-retry', 'packet-superseded')


def dropped_candidate(db, identity):
    """The candidate an integrator dropped this parked packet with (`card_agent_integrator_drop`), or None.

    A drop parks the packet with its candidate cleared and keeps the candidate in the `packet-dropped` row. Only
    the latest drop counts, and only while nothing has started the packet since.
    """
    row = db.execute('SELECT status,candidate FROM packets WHERE id=?', (identity,)).fetchone()
    if not row or row['status'] != 'parked' or row['candidate'] is not None:
        return None
    drop = db.execute("SELECT id,payload FROM history WHERE kind='packet-dropped' "
                      "AND json_extract(payload,'$.job_id')=? ORDER BY id DESC LIMIT 1", (identity,)).fetchone()
    if drop is None:
        return None
    marks = ','.join('?' * len(RESTARTED))
    if db.execute(f'SELECT 1 FROM history WHERE id>? AND kind IN ({marks}) AND instr(payload, ?) > 0 LIMIT 1',
                  (drop[0], *RESTARTED, json.dumps(identity))).fetchone():
        return None
    value = json.loads(drop[1])
    candidate = value.get('candidate')
    if not isinstance(candidate, dict) or review.digest(candidate) != value.get('candidate_digest'):
        raise ValueError(f'{identity}: the dropped candidate does not match its recorded digest')
    return {'candidate': candidate, 'drop': {'history_id': drop[0], **{
        key: value.get(key) for key in ('batch', 'successor', 'round', 'reason', 'candidate_digest')}}}


def supersede_in_transaction(db, predecessor, successor, reason, *, candidate=None, review_base=None, rebase=None):
    if not isinstance(reason, str) or not reason.strip() or len(reason) > 2000:
        raise ValueError('supersession requires a bounded owner reason')
    cfg = config(db)
    row = db.execute('SELECT * FROM packets WHERE id=?', (predecessor,)).fetchone()
    review_continuation = candidate is not None or review_base is not None
    if review_continuation:
        if (candidate is None or review_base is None or not row
                or row['status'] != 'review-failed' or row['candidate'] is None):
            raise ValueError('review supersession requires one failed retained candidate and review base')
    elif rebase is not None:
        if row and row['status'] == 'reviewed' and row['candidate'] is not None:
            rebased = json.loads(row['candidate'])
        elif row and (dropped := dropped_candidate(db, predecessor)) is not None:
            rebased = dropped['candidate']
        else:
            raise ValueError('only a reviewed packet holding its candidate, or a packet an integrator dropped, '
                             'may be rebased')
        if rebased.get('commit') != rebase.get('predecessor_commit'):
            raise ValueError('rebase seed was built from another candidate')
    elif not row or row['status'] not in {'queued', 'parked'} or row['candidate'] is not None:
        raise ValueError('only queued or parked packets without a candidate may be superseded')
    # One assignment correction per lineage, and one rebase (card_agent_optimistic_rebase): a rebase moves the
    # same assignment to a new base, so a corrected packet may still be rebased, and a rebased one corrected.
    prior = db.execute("SELECT payload FROM history WHERE kind='packet-superseded' "
                       "AND json_extract(payload,'$.successor')=?", (predecessor,)).fetchone()
    if prior is not None:
        earlier = json.loads(prior[0]).get('rebase') is not None
        if earlier == (rebase is not None):
            raise ValueError('canary lineage has already been rebased once' if rebase is not None
                             else 'canary lineage has already used its one assignment correction')
    original = json.loads(row['job'])
    if row['digest'] != review.digest(original):
        raise ValueError('predecessor assignment binding changed')
    successor_job(original, successor, review_base=review_base, rebase=rebase)
    if review_continuation:
        if retained_review_base(db, predecessor) != review_base:
            raise ValueError('review successor base differs from retained review history')
        git(cfg['repo'], 'merge-base', '--is-ancestor', original['base_ref'], review_base)
        _validate_candidate(cfg, successor, successor['job_id'], candidate, require_complete=True)
    if db.execute('SELECT 1 FROM packets WHERE id=?', (successor['job_id'],)).fetchone():
        raise ValueError('successor identity already exists')
    keys = ['oracle:' + c['oracle_id'] for c in original['cards']]
    for key in keys:
        owner = db.execute('SELECT packet FROM reservations WHERE key=?', (key,)).fetchone()
        if not owner or owner[0] != predecessor:
            raise ValueError('predecessor lost its exact staging reservation')
    status = 'candidate' if review_continuation else 'queued'
    db.execute("INSERT INTO packets VALUES(?,?,?,?,?,NULL)",
               (successor['job_id'], json.dumps(successor), review.digest(successor), status,
                json.dumps(candidate) if review_continuation else None))
    db.executemany('UPDATE reservations SET packet=? WHERE key=?', [(successor['job_id'], key) for key in keys])
    db.execute("UPDATE packets SET status='released' WHERE id=?", (predecessor,))
    value = {'predecessor': predecessor, 'successor': successor['job_id'],
             'predecessor_digest': row['digest'], 'successor_digest': review.digest(successor),
             'reason': reason.strip(), 'previous': dict(row), 'job': successor}
    if review_continuation:
        value.update({'review_base': review_base,
                      'candidate_digest': review.digest(candidate)})
    if rebase is not None:
        value.update({'rebase': rebase, 'candidate_digest': review.digest(rebased)})
    record(db, 'packet-superseded', value)
    record(db, 'admitted', {'policy': POLICY, 'job_id': successor['job_id'],
                           'job_digest': review.digest(successor), 'predecessor': predecessor})
    return value


def supersede(path, predecessor, successor, reason, *, candidate=None, review_base=None, rebase=None):
    with closing(connect(path)) as db, db:
        db.execute('BEGIN IMMEDIATE')
        if db.execute("SELECT 1 FROM history WHERE kind='legacy-canary-fence'").fetchone():
            raise ValueError('live successors require the checked cutover supersede API')
        return supersede_in_transaction(
            db, predecessor, successor, reason, candidate=candidate, review_base=review_base, rebase=rebase)


def admit(path, job):
    with closing(connect(path)) as db, db:
        db.execute('BEGIN IMMEDIATE')
        return admit_in_transaction(db, job)


def admit_in_transaction(db, job):
    """Admit with the unchanged exact staging checks under a writer boundary."""
    if not db.in_transaction:
        raise ValueError('staging admission requires a writer transaction')
    contract.parse_job(job)
    if job['job_kind'] not in {'parsed-consumer','compiler-cluster','typed-foundation',*contract.CARDLESS_KINDS}:
        raise ValueError('staging requires an implementation assignment')
    # An open-grant editor builds any missing prerequisite itself and the
    # integrator deduplicates it, so only exact-grant jobs need their parents.
    if job['dependencies'] and not job['path_grant'].get('roots'):
        raise ValueError('v1 canary requires prerequisites already incorporated into its pinned base')
    cfg = config(db)
    if cfg['paused'] or job['base_ref'] != cfg['base']:
        raise ValueError('admission paused or wrong pinned base')
    old = db.execute('SELECT digest FROM packets WHERE id=?',(job['job_id'],)).fetchone()
    if old:
        if old[0] != review.digest(job):
            raise ValueError('assignment identity changed')
        return job['job_id']
    expected = lane(job)
    held, bound = retained(db)[expected], capacities(cfg)[expected]
    if held >= bound:
        # card_agent_migration_planner matches this message's prefix (WAIT); keep it.
        raise ValueError(f'consolidation backlog capacity reached ({expected} lane {held} of {bound})')
    # Paths, source domains, helpers and serialized schemas may overlap; the
    # integrator merges them and re-records hashes. Only a card stays exclusive.
    # A card-less packet (a discovery fix's cause class, a migration's kind and subject) reserves its marker's
    # key in place of cards (card_agent_discovery_planner, card_agent_migration_planner).
    keys = contract.exclusive_keys(job)
    for key in keys:
        if db.execute('SELECT 1 FROM reservations WHERE key=?',(key,)).fetchone():
            raise ValueError('exclusive identity/schema reservation: '+key)
    db.execute("INSERT INTO packets VALUES(?,?,?,'queued',NULL,NULL)",
               (job['job_id'],json.dumps(job),review.digest(job)))
    db.executemany('INSERT INTO reservations VALUES(?,?)', [(k,job['job_id']) for k in keys])
    record(db,'admitted',{'policy':POLICY,'job_id':job['job_id'],'job_digest':review.digest(job)})
    return job['job_id']


def candidate(path, identity, value):
    with closing(connect(path)) as db, db:
        db.execute('BEGIN IMMEDIATE')
        cfg = config(db)
        row = db.execute('SELECT * FROM packets WHERE id=?',(identity,)).fetchone()
        if row and row['status'] == 'reviewed' and row['candidate']:
            if json.loads(row['candidate']) != value:
                raise ValueError('candidate is immutable; create a recorded successor')
            return
        if not row or row['status'] not in {'queued','running','candidate'}:
            raise ValueError('packet is not accepting a candidate')
        if row['candidate']:
            if json.loads(row['candidate']) != value:
                raise ValueError('candidate is immutable; create a recorded successor')
            return
        job = json.loads(row['job'])
        _validate_candidate(cfg, job, identity, value, require_complete=True)
        db.execute("UPDATE packets SET status='candidate',candidate=? WHERE id=?",(json.dumps(value),identity))
        record(db,'candidate-retained',{'job_id':identity,'digest':review.digest(value),'verification':'unverified'})


def review_base(db, identity, job):
    """The commit this packet's review was pinned to when it first started, else its assignment base.

    A packet is assigned on the main of its admission day and may wait days for review. Its review then
    starts from the staging base of that moment, so the reviewer, who already holds the packet's context,
    carries it across what main did meanwhile, instead of the serial integrator doing so for four packets
    at once. The assignment (job, digest, fence) never changes: only the reviewed candidate's parent does.
    The first start that records a base pins it, so retries and restored drafts stay on one base.
    """
    return recorded_review_base(db, identity) or job['base_ref']


def recorded_review_base(db, identity):
    """The pinned base, or None while no review of this packet has recorded one."""
    row = db.execute("SELECT json_extract(payload,'$.review_base') FROM history WHERE kind='packet-review-started' "
                     "AND json_extract(payload,'$.job_id')=? AND json_extract(payload,'$.review_base') IS NOT NULL "
                     "ORDER BY id LIMIT 1", (identity,)).fetchone()
    return row[0] if row else None


def remote_review_base(db, identity):
    """The base a remote packet review ran on: its review job's own, since a remote start records no review_base.

    On 2026-10-01 the alpha review of corpus-ev-8f12a9d0 stopped needing a checkpoint codec file its grant lacked;
    a review supersession with the wider grant was refused for want of a recorded review base.
    """
    row = db.execute("SELECT payload FROM history WHERE kind='packet-review-started' "
                     "AND json_extract(payload,'$.job_id')=? ORDER BY id DESC LIMIT 1", (identity,)).fetchone()
    start = json.loads(row[0]) if row else {}
    base = (start.get('job') or {}).get('base_ref') if start.get('mode') == 'remote' else None
    return base if isinstance(base, str) and re.fullmatch(r'[0-9a-f]{40}', base) else None


def retained_review_base(db, identity):
    """The base a failed review's retained draft sits on, for supersession: recorded, else a remote review's own."""
    return recorded_review_base(db, identity) or remote_review_base(db, identity)


def _validate_candidate(cfg, job, identity, value, *, require_complete):
    """Check one direct packet proposal; Opus may receive an incomplete Luna draft."""
    if value['base_commit'] != job['base_ref'] or value['job_id'] != identity:
        raise ValueError('candidate assignment mismatch')
    bundle = Path(value['bundle'])
    if hashlib.sha256(bundle.read_bytes()).hexdigest() != value['bundle_sha256']:
        raise ValueError('candidate bundle digest mismatch')
    git(cfg['repo'],'bundle','verify',str(bundle))
    git(cfg['repo'],'fetch',str(bundle),value['commit'])
    commit(cfg['repo'],value['commit'])
    git(cfg['repo'],'merge-base','--is-ancestor',job['base_ref'],value['commit'])
    changed = set(git(cfg['repo'],'diff','--name-only',job['base_ref'],value['commit']).splitlines())
    if (not changed or not all(contract.grant_allows(job['path_grant'], path) for path in changed)
            or len(changed)>job['path_grant']['max_changed_files']
            or require_complete and not set(job['path_grant']['required'])<=changed):
        raise ValueError('candidate exceeds its exact write grant')
    if git(cfg['repo'],'rev-parse',value['commit']+'^{tree}') != value['tree']:
        raise ValueError('candidate tree mismatch')


def reviewable_draft(path, identity, value, source):
    """Hand a Luna review/foundation checkpoint to the Opus reviewer-editor."""
    required = {'decision', 'reason', 'attempt', 'checkpoint_sha256'}
    if (not isinstance(source, dict) or set(source) != required
            or source.get('decision') not in {'needs_review', 'needs_foundation', 'unfinished'}
            or not isinstance(source.get('reason'), str) or not source['reason'].strip()
            or len(source['reason'].encode()) > 4096
            or not isinstance(source.get('attempt'), str) or not source['attempt']
            or not isinstance(source.get('checkpoint_sha256'), str)
            or len(source['checkpoint_sha256']) != 64
            or any(char not in '0123456789abcdef' for char in source['checkpoint_sha256'])):
        raise ValueError('reviewable draft requires its exact bounded Luna stop')
    with closing(connect(path)) as db, db:
        db.execute('BEGIN IMMEDIATE')
        cfg = config(db)
        row = db.execute('SELECT * FROM packets WHERE id=?', (identity,)).fetchone()
        if (not row or row['status'] not in {'running', 'parked'} or row['candidate']
                or row['attempt'] != source['attempt']):
            raise ValueError('packet is not accepting its retained reviewable draft')
        job = json.loads(row['job'])
        if (value.get('contract') != 'card-edit-candidate-v1'
                or value.get('schema_version') != 1
                or value.get('verification') != 'unverified'
                or value.get('execution', {}).get('profile') != 'luna-edit'
                or not trusted_role_execution('luna-edit', value.get('execution'))):
            raise ValueError('reviewable draft lacks its Luna execution binding')
        _validate_candidate(cfg, job, identity, value, require_complete=False)
        event = {'job_id': identity, 'draft': source,
                 'candidate_digest': review.digest(value), 'verification': 'unverified'}
        db.execute("UPDATE packets SET status='candidate',candidate=? WHERE id=?",
                   (json.dumps(value), identity))
        record(db, 'editor-escalated-to-review', event)
        return event


def reviewed_candidate(path, identity, implementation, value, receipt):
    """Replace one retained Luna candidate with its exact Opus-finished packet."""
    with closing(connect(path)) as db, db:
        db.execute('BEGIN IMMEDIATE')
        cfg = config(db)
        row = db.execute('SELECT * FROM packets WHERE id=?', (identity,)).fetchone()
        if (not row or row['status'] != 'reviewing' or not row['candidate']
                or json.loads(row['candidate']) != implementation):
            raise ValueError('packet review lost its exact Luna candidate')
        job = json.loads(row['job'])
        base = review_base(db, identity, job)
        if (value.get('base_commit') != base or value.get('job_id') != identity
                or value.get('execution', {}).get('profile') != 'opus-packet-review'):
            raise ValueError('reviewed candidate differs from its packet assignment or role')
        git(cfg['repo'], 'merge-base', '--is-ancestor', job['base_ref'], base)
        if (not isinstance(receipt, dict) or receipt.get('contract') != 'card-packet-review-v1'
                or receipt.get('job_id') != identity
                or receipt.get('implementation_digest') != review.digest(implementation)
                or receipt.get('reviewed_digest') != review.digest(value)
                or receipt.get('result', {}).get('decision') != 'completed'
                or receipt.get('execution') != value.get('execution')
                or not trusted_role_execution('opus-packet-review', receipt.get('execution'))):
            raise ValueError('packet review receipt is incomplete or uses the wrong role')
        bundle = Path(value['bundle'])
        if hashlib.sha256(bundle.read_bytes()).hexdigest() != value['bundle_sha256']:
            raise ValueError('reviewed candidate bundle digest mismatch')
        git(cfg['repo'], 'bundle', 'verify', str(bundle))
        git(cfg['repo'], 'fetch', str(bundle), value['commit'])
        commit(cfg['repo'], value['commit'])
        if git(cfg['repo'], 'rev-parse', value['commit'] + '^') != base:
            raise ValueError('reviewed candidate must remain a direct child of its review base')
        changed = set(git(cfg['repo'], 'diff', '--name-only', base, value['commit']).splitlines())
        grant = job['path_grant']
        if (not changed or not all(contract.grant_allows(grant, item) for item in changed)
                or len(changed) > grant['max_changed_files'] or not set(grant['required']) <= changed
                or git(cfg['repo'], 'rev-parse', value['commit'] + '^{tree}') != value['tree']):
            raise ValueError('reviewed candidate exceeds the original packet grant')
        event = {
            'job_id': identity,
            'implementation_digest': review.digest(implementation),
            'reviewed_digest': review.digest(value),
            'review': receipt,
        }
        db.execute("UPDATE packets SET status='reviewed',candidate=? WHERE id=?",
                   (json.dumps(value), identity))
        record(db, 'packet-reviewed', event)
        return event


def template_reviewed(path, identity, implementation, receipt):
    """Mark one template candidate reviewed, unchanged, on its native review.

    `card_agent_class_review.review` read everything from Git before this
    transaction; the rows it relied on are rechecked here unchanged, so the
    writer lock is not held across that work. The event has the shape of a
    model review's, with the candidate as both implementation and result.
    """
    import card_agent_class_review as class_review
    return _native_reviewed(path, identity, implementation, receipt, class_review, 'a template packet')


def foundation_reviewed(path, identity, implementation, receipt):
    """Mark one foundation-role candidate reviewed, unchanged, on its no-model review.

    `card_agent_foundation_review.review` and the runner's certification ran
    before this transaction, as for a template packet's native review.
    """
    import card_agent_foundation_review as foundation_review
    return _native_reviewed(path, identity, implementation, receipt, foundation_review,
                            'a foundation-role packet')


def _native_reviewed(path, identity, implementation, receipt, native, kind):
    with closing(connect(path)) as db, db:
        db.execute('BEGIN IMMEDIATE')
        row = db.execute('SELECT * FROM packets WHERE id=?', (identity,)).fetchone()
        if (not row or row['status'] != 'reviewing' or not row['candidate']
                or json.loads(row['candidate']) != implementation):
            raise ValueError('packet review lost its exact candidate')
        job = json.loads(row['job'])
        if (not native.applies(job) or implementation.get('base_commit') != job['base_ref']
                or review_base(db, identity, job) != job['base_ref']):
            raise ValueError(f'a native review accepts only {kind} on its assignment base')
        native.require_receipt(identity, implementation, receipt)
        event = {
            'job_id': identity,
            'implementation_digest': review.digest(implementation),
            'reviewed_digest': review.digest(implementation),
            'review': receipt,
        }
        db.execute("UPDATE packets SET status='reviewed' WHERE id=?", (identity,))
        record(db, 'packet-reviewed', event)
        return event


# The review contract's scope bound (card_agent_review.parse_readonly_job). The scope names directories once the
# changed paths outnumber it, so a batch of any size fits; only a change to more top-level entries than this
# (the repository has about twenty) is refused.
REVIEW_SCOPE_PATHS = 32


def review_scope(changed, limit=REVIEW_SCOPE_PATHS):
    """Name what a consolidation changed in at most `limit` paths or directories."""
    scope = sorted(set(changed))
    depth = max((path.count('/') for path in scope), default=0)
    while len(scope) > limit and depth > 0:
        depth -= 1
        scope = sorted({'/'.join(path.split('/')[:depth + 1]) + ('/' if path.count('/') > depth else '')
                        for path in scope})
    if not scope or len(scope) > limit:
        raise ValueError('consolidation changed nothing or too many top-level paths')
    return scope


def overlap(jobs):
    groups = {}
    for job in jobs:
        keys = ['path:'+v for v in job['path_grant']['exact']]
        keys += ['semantic:'+v for v in job['claims']['semantic']]
        for key in keys:
            groups.setdefault(key,[]).append(job['job_id'])
    return {key:ids for key,ids in sorted(groups.items()) if len(ids)>1}


def freeze(path, identities, target, worktree):
    if not 1 <= len(identities) <= MAX_BATCH_PACKETS or len(set(identities)) != len(identities):
        raise ValueError(f'select 1–{MAX_BATCH_PACKETS} distinct packets')
    worktree = Path(worktree).resolve()
    if worktree.exists():
        raise ValueError('consolidation requires a new worktree')
    with closing(connect(path)) as db, db:
        db.execute('BEGIN IMMEDIATE')
        cfg = config(db)
        commit(cfg['repo'],target)
        rows = [db.execute('SELECT * FROM packets WHERE id=?',(i,)).fetchone() for i in identities]
        if any(not r or r['status']!='reviewed' for r in rows):
            raise ValueError('all selected packets must have Opus-reviewed candidates')
        jobs = [json.loads(r['job']) for r in rows]
        # Every candidate is merged onto the target whatever it was built from, so
        # packets need not share a base; each candidate names its own (its assignment
        # base, or the newer base its review was pinned to). A uniform batch still
        # names the one base, which leaves its manifest as it always was.
        bases = sorted({json.loads(r['candidate'])['base_commit'] for r in rows})
        for base in bases:
            git(cfg['repo'],'merge-base','--is-ancestor',base,target)
        manifest = {'policy':POLICY,'target':target,**({'base':bases[0]} if len(bases) == 1 else {'bases':bases}),
                    'packets':[{'job':json.loads(r['job']),'candidate':json.loads(r['candidate'])} for r in rows],
                    'overlaps':overlap(jobs),'obligations':{j['job_id']:j['evidence'] for j in jobs}}
        identity = review.digest(manifest)[:24]
        # A dissolution that keeps every member returns them to `reviewed` unchanged (a cases-only lane batch that
        # needs the model, card_agent_integrator_needs_model), so freezing them again onto the same target derives
        # the retired batch's manifest. The new batch names the batch it freezes again, which makes it its own.
        refrozen = 0
        while db.execute('SELECT 1 FROM batches WHERE id=?', (identity,)).fetchone():
            refrozen += 1
            if refrozen > MAX_REFREEZES:
                raise ValueError('these packets were frozen onto this target too many times')
            manifest['refreezes'] = identity
            identity = review.digest(manifest)[:24]
        db.execute("INSERT INTO batches VALUES(?,?,'frozen',?,NULL)",(identity,json.dumps(manifest),str(worktree)))
        db.executemany("UPDATE packets SET status='consolidating' WHERE id=?",[(i,) for i in identities])
        record(db,'batch-frozen',{'id':identity,'manifest_digest':review.digest(manifest)})
    return identity


def prepare(path, identity):
    with closing(connect(path)) as db:
        cfg = config(db)
        batch = db.execute('SELECT * FROM batches WHERE id=?',(identity,)).fetchone()
    if not batch or batch['status'] != 'frozen':
        raise ValueError('batch must be frozen')
    manifest = json.loads(batch['manifest'])
    from card_agent_optimistic_retarget import require_history, prior_commit
    with closing(connect(path)) as db:
        require_history(db,manifest)
        retained = prior_commit(db,manifest)
    root = Path(batch['worktree'])
    packet = root.parent/(identity+'-consolidation.json')
    if root.exists() or packet.exists():
        # The batch is still frozen, so an earlier prepare died before it could record anything (2026-09-20: its
        # last write found the database locked). Nobody has worked in that tree; start again from the target.
        git(cfg['repo'],'worktree','remove','--force',str(root))
        packet.unlink(missing_ok=True)
    git(cfg['repo'],'worktree','add','--detach',str(root),manifest['target'])
    # Record the complete merge obligations before a conflict can interrupt us.
    with packet.open('x') as out:
        json.dump(manifest,out,indent=2)
    status, error = 'merging', None
    commits = ([retained] if retained else []) + [p['candidate']['commit'] for p in manifest['packets']]
    for commit in commits:
        try:
            git(root,'merge','--no-ff','-m','Integrate isolated card candidate',commit)
        except subprocess.CalledProcessError as failure:
            status = 'conflict'
            error = (failure.stderr or str(failure))[:4000]
            break
    with closing(connect(path)) as db, db:
        db.execute('UPDATE batches SET status=? WHERE id=?',(status,identity))
        record(db,'merge-prepared',{'id':identity,'status':status,'packet':str(packet),'error':error})
    return {'id':identity,'status':status,'packet':str(packet),'worktree':str(root)}


def seal(path, identity, proposal, *, on_sealed=None):
    """Seal a consolidation proposal, never claim validation or publication."""
    with closing(connect(path)) as db, db:
        db.execute('BEGIN IMMEDIATE')
        row = db.execute('SELECT * FROM batches WHERE id=?',(identity,)).fetchone()
        if not row or row['status'] not in {'merging','conflict'}:
            raise ValueError('batch is not awaiting consolidation')
        manifest = json.loads(row['manifest'])
        root = Path(row['worktree'])
        head = git(root,'rev-parse','HEAD')
        from card_agent_optimistic_proposal import check
        from card_agent_optimistic_retarget import require_proposal
        require_proposal(db,manifest,root,head)
        check(root, manifest, proposal)
        # The integrator may edit the whole tree; review covers what it changed.
        changed = git(root,'diff','--name-only',manifest['target'],head).splitlines()
        receipt = {'contract':'card-consolidation-proposal-v1','batch_id':identity,
                   'manifest':manifest,'review':proposal,'commit':head,
                   'tree':git(root,'rev-parse','HEAD^{tree}'),'scope':review_scope(changed),
                   'status':'requires-combined-validation','publishable':False}
        db.execute("UPDATE batches SET status='review-required',receipt=? WHERE id=?",(json.dumps(receipt),identity))
        record(db,'consolidation-sealed',{'id':identity,'receipt_digest':review.digest(receipt)})
        if on_sealed is not None:
            on_sealed(db, receipt)
    return receipt
