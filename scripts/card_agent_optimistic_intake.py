"""Explicit, bounded next-cohort intake; never dispatch or migrate old jobs.

The legacy approval/fence commits first. Staging admission then commits as one
transaction. A crash can retain a spent approval and fence without admission;
only replaying that exact manifest may complete it. No automatic refunds.
"""
from contextlib import closing
from dataclasses import dataclass
import copy
import json
from pathlib import Path
import sqlite3

from card_agent_lane_admission import PACKET as packets
import card_agent_optimistic as staging
import card_agent_legacy_release as release
import card_agent_optimistic_cutover as cutover
import card_agent_serialized_admission as serialized
import card_agent_store as store

CONTRACT = 'card-optimistic-intake-v1'
INTENDED = 'optimistic-intake-intended'
COMPLETED = 'optimistic-intake-completed'
PLANNERS = (None, 'capability')
_POOLS = {}


def _request_key(repo, base, snapshot, sets, excluded, planner):
    path = Path(snapshot).resolve()
    stat = path.stat()
    return (str(Path(repo).resolve()), base, str(path), stat.st_dev, stat.st_ino,
            stat.st_size, stat.st_mtime_ns, stat.st_ctime_ns,
            tuple(sets), tuple(sorted(excluded)), planner)


def catalog(repo, base, snapshot, sets, excluded, planner):
    """Cache immutable catalog inputs, never executable class decisions."""
    key = (*_request_key(repo, base, snapshot, sets, excluded, planner), store.sha256(Path(snapshot)))
    if key not in _POOLS:
        if len(_POOLS) >= 4:
            _POOLS.pop(next(iter(_POOLS)))
        if planner == 'capability':
            _POOLS[key] = packets.sources.catalog_sources(Path(repo), base, Path(snapshot), list(sets),
                                                         excluded_oracles=list(excluded), feature_policy=True)
        else:
            _POOLS[key] = packets.sources.catalog_pool(Path(repo), base, Path(snapshot), list(sets),
                                                       excluded_oracles=list(excluded))
    return copy.deepcopy(_POOLS[key])


@dataclass(frozen=True)
class PreparedCatalog:
    key: tuple
    value: tuple
    policy: object = None

    def read(self, repo, base, snapshot, sets, excluded, planner):
        if self.key != _request_key(repo, base, snapshot, sets, excluded, planner):
            raise ValueError('intake source or exclusions changed after preparation')
        return copy.deepcopy(self.value)


def prepare_catalog(repo, base, snapshot, sets, excluded, planner, *, retain_denials=False,
                    class_admission=True, max_cards=None):
    key = _request_key(repo, base, snapshot, sets, excluded, planner)
    raw = catalog(repo, base, snapshot, sets, excluded, planner)
    policy = None
    if planner == 'capability':
        from card_agent_capability_preparation import prepare
        # A class packet is no larger than the plan's card budget, which a campaign's tail shrinks.
        raw, policy = prepare(repo, base, raw, retain_denials=retain_denials,
                              class_admission=class_admission, max_cards=max_cards)
        if store.sha256(Path(snapshot)) != raw[0]['source_digest']:
            raise ValueError('intake source or exclusions changed after preparation')
    result = PreparedCatalog(key, raw, policy)
    result.read(repo, base, snapshot, sets, excluded, planner)
    return result


def staged_cards(target):
    """Cards any staging packet names, except a packet an owner retired (card_agent_optimistic_release)."""
    from card_agent_optimistic_release import retired
    gone = retired(target)
    return sorted({card['oracle_id'] for identity, raw in target.execute('SELECT id,job FROM packets')
                   if identity not in gone for card in json.loads(raw)['cards']})


def other_staged_cards(target, jobs):
    own = {card['oracle_id'] for job in jobs for card in job['cards']}
    return [identity for identity in staged_cards(target) if identity not in own]


def readonly(path):
    db = sqlite3.connect(Path(path).resolve().as_uri() + '?mode=ro', uri=True)
    db.row_factory = sqlite3.Row
    return db


def boundary(db, repo, base):
    cfg = dict(staging.config(db))
    if cfg['paused'] or cfg['base'] != base or cfg['repo'] != str(Path(repo).resolve()):
        raise ValueError('intake paused or staging repository/base changed')
    staging.commit(repo, base)
    return cfg


def require_room(db, jobs):
    missing = []
    for job in jobs:
        old = db.execute('SELECT job,digest FROM packets WHERE id=?', (job['job_id'],)).fetchone()
        if old:
            if json.loads(old['job']) != job or old['digest'] != staging.digest(job):
                raise ValueError('intake assignment identity changed')
        else:
            missing.append(job)
    # Each lane is bounded on its own (staging.lane): the slow integration the bound exists for is the model
    # lane's, and a cohort of class or compiled-card packets must not wait behind reviewed foundations.
    held, bounds = staging.retained(db), staging.capacities(staging.config(db))
    requested = dict.fromkeys(staging.LANES, 0)
    for job in missing:
        requested[staging.lane(job)] += 1
    for name in staging.LANES:
        if held[name] + requested[name] > bounds[name]:
            # Retained capacity bounding admission is the design, not a fault: it is
            # what stops an unlimited merge backlog while integration catches up.
            # Raised as a bare ValueError it reached the driver as a failed campaign
            # operation, so a full staging queue reported the driver itself as
            # needing repair and kept raising `optimistic:driver` incidents that no
            # repair could close. `Held` is a ValueError, so callers that must fail
            # hard still do; only the planning tick, which already reports Held as a
            # wait, tells them apart.
            raise packets.Held('staging-capacity',
                               f'retained staging capacity has no room for this cohort on the {name} lane',
                               lane=name, retained=held[name], requested=requested[name], capacity=bounds[name],
                               lanes={other: {'retained': held[other], 'requested': requested[other],
                                              'capacity': bounds[other]} for other in staging.LANES})
    for job in missing:
        for card in job['cards']:
            if db.execute('SELECT 1 FROM reservations WHERE key=?', ('oracle:'+card['oracle_id'],)).fetchone():
                raise ValueError('intake card already has a staging owner')


def selected(db, target, repo, snapshot, base, approval, planner=None, *, harvest_only=False, prepared=None,
             slots=None, admissions=(), lanes=None):
    packets._approval(approval)
    if planner not in PLANNERS:
        raise ValueError('unknown intake planner')
    if planner == 'capability':
        return capability_selected(db, target, repo, snapshot, base, approval,
                                   harvest_only=harvest_only, prepared=prepared, slots=slots,
                                   admissions=admissions, lanes=lanes)
    if slots is not None or lanes is not None:
        raise ValueError('only the capability planner reserves cohort slots or lane room')
    if not 2 <= approval['max_cards'] <= 16:
        raise ValueError('optimistic intake permits two to sixteen cards in two to four packets')
    value = packets.select_packets(db, repo, snapshot, base, approval, approval['max_cards'])
    prior_cards = {r[0] for r in target.execute(
        "SELECT json_extract(c.value,'$.oracle_id') FROM packets p,json_each(p.job,'$.cards') c")}
    jobs = [j for j in value['inputs']['jobs']
            if j['job_kind'] in {'parsed-consumer','compiler-cluster'}
            and not j['dependencies'] and not j['claims']['serialized_boundaries']
            and not any(c['oracle_id'] in prior_cards for c in j['cards'])][:4]
    if not 2 <= len(jobs) <= 4:
        raise ValueError('intake requires two to four unused current consumer/compiler packets')
    require_room(target, jobs)
    return {**value, 'inputs': {**value['inputs'], 'jobs': jobs}}


def capability_selected(db, target, repo, snapshot, base, approval, *, harvest_only=False, prepared=None,
                        slots=None, admissions=(), lanes=None):
    """Open-grant packets for parsed and unsupported cards alike; see capability.

    `lanes` is the staging room per integration lane when the cohort was planned (staging.room). Intake admits a
    cohort as one transaction, so a foundation chosen beside class or compiled-card packets while the model lane
    is full would hold them all; the planner leaves a full lane's packets out instead.
    """
    from card_agent_optimistic_capability import select
    if not 1 <= approval['max_cards'] <= 16:
        raise ValueError('optimistic intake permits one to sixteen cards in one to four packets')
    excluded = packets.excluded_oracles(db, approval['sets'])
    if prepared is None:
        raise ValueError('capability selection needs fresh preparation outside transactions')
    inputs, possible, _ = prepared.read(repo, base, snapshot, approval['sets'],
                                       set(excluded) | set(staged_cards(target)), 'capability')
    jobs = select(target, list(possible.values()), approval['max_cards'], harvest_only=harvest_only,
                  policy=prepared.policy, slots=slots, admissions=admissions, lanes=lanes)
    if not jobs:
        if lanes is not None and any(lanes[name] == 0 for name in staging.LANES):
            # Admissible packets may all wait on a full lane: report the queue, not an empty pool. Selecting
            # without the lane room says which; require_room raises the hold with both lanes' counts.
            require_room(target, select(target, list(possible.values()), approval['max_cards'],
                                        harvest_only=harvest_only, policy=prepared.policy, slots=slots,
                                        admissions=admissions))
        raise packets.Held('pool-empty', 'no capability packet is admissible now',
                           card_capacity=approval['max_cards'], blocked_packets=[],
                           class_candidates=inputs['class_candidates'])
    for job in jobs:
        conflicts = [key for key in packets.ownership_conflicts(db, job) if not key.startswith('oracle:')]
        if conflicts:
            raise ValueError('capability packet has a legacy ownership conflict: ' + conflicts[0])
    require_room(target, jobs)
    return {'excluded_oracles': excluded, 'inputs': {**inputs, 'jobs': jobs}, 'blocked_packets': []}


def plan(database, legacy, repo, snapshot, *, base, owner, approval, planner=None, harvest_only=False,
         retain_denials=False, class_admission=True, slots=None):
    database, legacy, repo, snapshot = map(Path, (database, legacy, repo, snapshot))
    if database.resolve() == legacy.resolve():
        raise ValueError('intake requires distinct staging and legacy databases')
    prepared = None
    if planner == 'capability':
        # Catalog preparation and proof must not block staging's rollback-journal
        # writers. Under the transactions below, changed exclusions reject this
        # operation instead of triggering another proof run while locks are held.
        packets._approval(approval)
        with closing(readonly(legacy)) as db, closing(readonly(database)) as target:
            boundary(target, repo, base)
            omitted = set(packets.excluded_oracles(db, approval['sets'])) | set(staged_cards(target))
        prepared = prepare_catalog(repo, base, snapshot, approval['sets'], omitted, planner,
                                   retain_denials=retain_denials, class_admission=class_admission,
                                   max_cards=approval['max_cards'])
    with closing(readonly(legacy)) as db, closing(readonly(database)) as target:
        db.execute('BEGIN')
        target.execute('BEGIN')
        cfg = boundary(target, repo, base)
        # Operator approvals of serialized boundary claims admit one packet each; the fence and selection
        # see the same unspent list (design/serialized-boundary-admission.md).
        admissions = serialized.approvals(target)
        # The room each integration lane has now; recorded below so apply() plans against the same room.
        lanes = staging.room(target, cfg) if planner == 'capability' else None
        value = selected(db, target, repo, snapshot, base, approval, planner,
                         harvest_only=harvest_only, prepared=prepared, slots=slots, admissions=admissions,
                         lanes=lanes)
        cutover.reservation(legacy, value['inputs']['jobs'], owner, admissions=admissions)
        if db.execute("SELECT 1 FROM events WHERE entity_type='optimistic-canary' AND entity_id=?", (owner,)).fetchone():
            raise ValueError('intake requires a fresh explicit cohort owner')
        return {'contract': CONTRACT, 'database': str(database.resolve()), 'legacy': str(legacy.resolve()),
                'repo': str(repo.resolve()), 'snapshot': str(snapshot.resolve()), 'base': base,
                'owner': owner, 'approval': approval, 'boundary': cfg, **({'planner': planner} if planner else {}),
                # apply() recomputes the selection; it must recompute the same one. Deployed without this on
                # 2026-09-20, every harvest-only admission failed 'intake plan changed before approval reservation'.
                **({'harvest_only': True} if harvest_only else {}),
                # And a rolling campaign's reserved slots, which split its free in-flight room between kinds.
                **({'slots': slots} if slots is not None else {}),
                # And the staging room per integration lane the capability planner left a full lane out by.
                **({'lanes': lanes} if lanes is not None else {}),
                # Likewise apply() must prove classes exactly when and as plan() did.
                **({'class_admission': class_admission}
                   if planner == 'capability' and class_admission is not True else {}),
                **value}


def prior(db, owner, kind):
    row = db.execute("SELECT payload_json FROM events WHERE entity_type='optimistic-canary' "
                     'AND entity_id=? AND event_type=? ORDER BY id DESC LIMIT 1', (owner, kind)).fetchone()
    return json.loads(row[0]) if row else None


def recheck_sources(db, manifest, staged=(), prepared=None):
    excluded = packets.excluded_oracles(db, manifest['approval']['sets'])
    if excluded != manifest['excluded_oracles']:
        raise ValueError('intake legacy Oracle history changed')
    planner = manifest.get('planner')
    omitted = set(excluded) | (set(staged) if planner else set())
    if planner == 'capability' and prepared is None:
        raise ValueError('capability recheck needs fresh preparation outside transactions')
    read = prepared.read if prepared is not None else catalog
    inputs, possible, _ = read(manifest['repo'], manifest['base'], manifest['snapshot'],
                               manifest['approval']['sets'], omitted, planner)
    if inputs != {k:v for k,v in manifest['inputs'].items() if k != 'jobs'}:
        raise ValueError('intake source snapshot/catalog/base changed')
    canonical = ({j['job_id']:j for j in possible.values()} if planner else
                 {j['job_id']:j for original in possible.values() for j in [packets.packet_identity(original)]})
    for job in manifest['inputs']['jobs']:
        if canonical.get(job['job_id']) != job:
            raise ValueError('intake packet differs from exact generated source grants')
        physical = {'oracle:'+card['oracle_id'] for card in job['cards']}
        if set(packets.ownership_conflicts(db,job)) - physical:
            raise ValueError('intake non-card ownership changed')
        kept, released = release.unreleased(db, 'j.id')
        for card in job['cards']:
            if db.execute("SELECT 1 FROM jobs j,json_each(j.job_json,'$.cards') c "
                          "WHERE json_extract(c.value,'$.oracle_id')=?" + kept, (card['oracle_id'], *released)).fetchone():
                raise ValueError('intake card acquired legacy job history')


def apply(database, manifest, *, retain_denials=False):
    if (not isinstance(manifest, dict) or manifest.get('contract') != CONTRACT
            or manifest.get('database') != str(Path(database).resolve())):
        raise ValueError('intake manifest belongs to another staging database or contract')
    legacy, repo = Path(manifest['legacy']), Path(manifest['repo'])
    if not legacy.is_file() or not Path(database).is_file() or legacy.resolve() == Path(database).resolve():
        raise ValueError('intake requires distinct existing coordinators')
    packets._approval(manifest['approval'])
    jobs, owner = manifest['inputs']['jobs'], manifest['owner']
    checksum = staging.digest(manifest)
    intent = {'manifest_digest': checksum, 'manifest': manifest}
    # The fence's value; whether a serialized boundary claim may enter is judged where the cohort is reserved.
    fence = cutover.reservation(legacy, jobs, owner, admissions=None)
    planner = manifest.get('planner')
    if planner not in PLANNERS:
        raise ValueError('unknown intake planner')
    if 'class_admission' in manifest and (manifest['class_admission'] not in (False, 'on-change')
                                          or planner != 'capability'):
        raise ValueError('intake manifest records class admission only when a capability plan skipped or swept it')
    with closing(readonly(database)) as target:
        staged = other_staged_cards(target, jobs)
        admissions = serialized.approvals(target)
    # Completed receipts need no new proof. Revalidate them under both locks
    # below; if completion disappeared, do not fall through to fresh admission.
    with closing(readonly(legacy)) as db, closing(readonly(database)) as target:
        was_completed = bool(prior(db, owner, COMPLETED) or target.execute(
            "SELECT 1 FROM history WHERE kind=? AND json_extract(payload,'$.manifest_digest')=?",
            (COMPLETED, checksum)).fetchone())
        if not was_completed and boundary(target, repo, manifest['base']) != manifest['boundary']:
            raise ValueError('intake staging boundary changed')
    prepared = None if was_completed else prepare_catalog(
        manifest['repo'], manifest['base'], manifest['snapshot'], manifest['approval']['sets'],
        set(manifest['excluded_oracles']) | (set(staged) if planner else set()), planner,
        retain_denials=retain_denials, class_admission=manifest.get('class_admission', True),
        max_cards=manifest['approval']['max_cards'])
    result = {'manifest_digest':checksum, 'owner':owner, 'jobs':fence['jobs'],
              'base':manifest['base'], 'source_digest':manifest['inputs']['source_digest']}
    # Lock order is always legacy, then staging. WAL does not offer a crash-
    # atomic two-database commit, hence the retained fence-first protocol.
    with closing(store.connect(legacy)) as db, closing(staging.connect(database)) as target:
        try:
            db.execute('BEGIN IMMEDIATE')
            target.execute('BEGIN IMMEDIATE')
            saved = prior(db, owner, INTENDED)
            if saved is not None and saved != intent:
                raise ValueError('cohort owner already spent a different intake approval')
            done = prior(db, owner, COMPLETED)
            if done:
                if saved != intent or done != result:
                    raise ValueError('intake completion differs from its original approval')
                require_admitted(target, jobs, checksum)
                return {'status':'already-admitted', **done}
            completed = target.execute("SELECT payload FROM history WHERE kind=? "
                                       "AND json_extract(payload,'$.manifest_digest')=?", (COMPLETED,checksum)).fetchone()
            if completed:
                if saved != intent or json.loads(completed[0]) != result:
                    raise ValueError('staging completion differs from spent intake approval')
                require_admitted(target, jobs, checksum)
                store.record_event(db, 'optimistic-canary', owner, COMPLETED, result)
                db.commit()
                return {'status':'already-admitted', **result}
            if was_completed:
                raise ValueError('intake completion changed before receipt recheck')
            if boundary(target, repo, manifest['base']) != manifest['boundary']:
                raise ValueError('intake staging boundary changed')
            require_room(target, jobs)
            recheck_sources(db, manifest, other_staged_cards(target, jobs), prepared)
            if saved is None:
                if manifest.get('harvest_only', True) is not True:
                    raise ValueError('intake manifest harvest_only is True or absent')
                current = selected(db, target, repo, Path(manifest['snapshot']), manifest['base'],
                                   manifest['approval'], planner,
                                   harvest_only=manifest.get('harvest_only', False), prepared=prepared,
                                   slots=manifest.get('slots'), admissions=admissions,
                                   lanes=manifest.get('lanes'))
                if current != {k:manifest[k] for k in ('excluded_oracles','inputs','blocked_packets')}:
                    raise ValueError('intake plan changed before approval reservation')
                cutover.reserve_in_transaction(db, legacy, jobs, owner, admissions=admissions)
                store.record_event(db, 'optimistic-canary', owner, INTENDED, intent)
            else:
                cutover.require(db, fence)
            db.commit()  # This immutable spent approval survives any later failure.
            target.rollback()
            # Reacquire in the same legacy-then-staging order, and recheck the
            # staging boundary: another cohort can consume capacity in this gap.
            db.execute('BEGIN IMMEDIATE')
            target.execute('BEGIN IMMEDIATE')
            if boundary(target, repo, manifest['base']) != manifest['boundary']:
                raise ValueError('spent intake approval retained; staging boundary changed')
            require_room(target, jobs)
            cutover.require(db, fence)
            recheck_sources(db, manifest, other_staged_cards(target, jobs), prepared)
            for job in jobs:
                staging.admit_in_transaction(target, job)
                serialized.spend(target, job, admissions)
            staging.record(target, 'legacy-canary-fence', fence)
            staging.record(target, COMPLETED, result)
            target.commit()
            store.record_event(db, 'optimistic-canary', owner, COMPLETED, result)
            db.commit()
            return {'status':'admitted', **result}
        finally:
            target.rollback()
            db.rollback()


def require_admitted(db, jobs, checksum):
    saved = db.execute("SELECT payload FROM history WHERE kind=? AND json_extract(payload,'$.manifest_digest')=?",
                       (COMPLETED,checksum)).fetchone()
    if not saved or json.loads(saved[0]).get('jobs') != {j['job_id']:staging.digest(j) for j in jobs}:
        raise ValueError('intake completion lost its exact staging receipt')
    for job in jobs:
        row = db.execute('SELECT job,digest FROM packets WHERE id=?', (job['job_id'],)).fetchone()
        if not row or row['digest'] != staging.digest(job) or json.loads(row['job']) != job:
            raise ValueError('intake completion lost an immutable assignment')
