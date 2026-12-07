"""Two integration lanes: a cases-only batch beside a model batch (`parallel_lanes`).

The serial integrator holds one open batch, so a no-model cases-only batch of
about 40 minutes waited behind a model batch of two hours. With
`parallel_lanes` the model lane keeps today's path and the cases-only lane
holds batches the coordinator integrates itself, at most one open batch each.
Whichever publishes first moves main under the other, which then goes through
the ordinary retarget: another no-model round for a cases-only lineage, a
revalidation round with the prior reviewed report for a model lineage. The
model lane publishes first, so a model batch is retargeted about once.
design/card-optimistic-cutover.md#a-cases-only-lane-beside-the-model-lane
"""

from contextlib import closing, contextmanager
from contextvars import ContextVar
import errno
import json
from pathlib import Path

import card_agent_optimistic as staging
import card_agent_optimistic_integrator as integrator
from card_agent_process import flock

MODEL, CASES_ONLY = integrator.MODEL, integrator.CASES_ONLY
LANES = (MODEL, CASES_ONLY)
# A coordinator round that sees the other lane's publication before its full check seals for retarget only.
SEALED_FOR_RETARGET = 'integration-sealed-for-retarget'
REVALIDATION = 'revalidation'
PAST_SEAL = ('review-required', 'validating', 'validated-handoff')
# Ticks of the two lanes wait this long for each other's short steps before reporting busy.
LOCK_WAIT_SECONDS = 600
# A preflight-context read waits this long for a publishing lane to record its publication.
VIEW_WAIT_SECONDS = 120
MAX_SIBLING_PUBLICATIONS = 32
CURRENT = ContextVar('card_agent_integrator_lane', default=None)


def enabled(config):
    return config.get('parallel_lanes') is True


def root_of(db, batch):
    """The first batch of a lineage, following recorded successor events.

    Scheduling reads this, not a proof: `require_history` still checks every
    transition wherever a proof needs the lineage.
    """
    from card_agent_optimistic_retarget import MAX_LINEAGE_BATCHES
    from card_agent_integrator_drop import EVENT as DROPPED
    fields = {'consolidation-retargeted': 'reconciliation', 'consolidation-scope-amended': 'amendment',
              DROPPED: 'drop'}
    seen = []
    while batch not in seen and len(seen) < MAX_LINEAGE_BATCHES:
        seen.append(batch)
        row = db.execute("SELECT kind,payload FROM history WHERE kind IN (?,?,?) "
                         "AND json_extract(payload,'$.batch')=? ORDER BY id LIMIT 1", (*fields, batch)).fetchone()
        if row is None:
            return batch
        batch = json.loads(row[1])[fields[row[0]]]['prior_batch']
    raise ValueError('batch lineage is cyclic or exceeds its bound')


def lane_of(db, batch):
    """The lane `batch-composed` recorded for the lineage; a batch composed without one is the model lane's."""
    row = db.execute("SELECT payload FROM history WHERE kind=? AND json_extract(payload,'$.batch')=? "
                     'ORDER BY id DESC LIMIT 1', (integrator.COMPOSED, root_of(db, batch))).fetchone()
    lane = json.loads(row[0]).get('lane') if row else None
    return lane if lane in LANES else MODEL


def rows(db):
    """Each lane's active batch, or None."""
    found = dict.fromkeys(LANES)
    marks = ','.join('?' for _ in integrator.ACTIVE)
    for row in db.execute(f'SELECT * FROM batches WHERE status IN ({marks}) ORDER BY rowid', integrator.ACTIVE):
        lane = lane_of(db, row['id'])
        if found[lane] is not None:
            raise ValueError(f"integrator found more than one active {lane} batch: {found[lane]['id']}, {row['id']}")
        found[lane] = row
    return found


def past_seal(db, row):
    """A model-lane batch whose remaining work is revalidation and publication, which the other lane must not move."""
    if row is None or integrator.blocked(db, row['id']):
        return False
    if row['status'] in PAST_SEAL:
        return True
    if row['status'] not in ('frozen', 'merging', 'conflict') or not continues_sealed(json.loads(row['manifest'])):
        return False
    return all(value.get('executor') == integrator.COORDINATOR
               for _, value in integrator.payloads(db, integrator.REQUESTED, row['id']))


def model_lane_first(config, batch):
    """Why a cases-only lane batch must wait for the model lane, or None."""
    if not enabled(config):
        return None
    with closing(staging.connect(config['database'])) as db:
        if lane_of(db, batch) != CASES_ONLY:
            return None
        model = rows(db)[MODEL]
        if past_seal(db, model):
            return f"model lane batch {model['id']} is past its seal and publishes first"
    return None


def publication_hold(config, batch):
    """Why `batch` may not publish yet, or None."""
    if not enabled(config):
        return None
    with closing(staging.connect(config['database'])) as db:
        unsettled = db.execute("SELECT b.id FROM history h JOIN batches b ON b.id=json_extract(h.payload,'$.batch') "
                               "WHERE h.kind IN ('publication-intended','publication-completed') "
                               "AND b.status!='settled' AND b.id!=? LIMIT 1", (batch,)).fetchone()
    if unsettled:
        return f'batch {unsettled[0]} has published but not settled; settlement needs its delivery at main'
    return model_lane_first(config, batch)


def moved_by_siblings(db, batch, target, observed):
    """The other lane's publications that carried main from `target` to `observed`, oldest first, or None.

    Each published batch carried main from its manifest target to its receipt
    commit. Only publications recorded after this batch was frozen can have
    moved its target.
    """
    if target == observed:
        return None
    frozen = db.execute("SELECT MAX(id) FROM history WHERE kind='batch-frozen' AND json_extract(payload,'$.id')=?",
                        (batch,)).fetchone()[0]
    edges = {}
    for (payload,) in db.execute("SELECT payload FROM history WHERE kind='publication-completed' AND id>? "
                                 'ORDER BY id', (frozen or 0,)):
        published = json.loads(payload).get('batch')
        row = db.execute('SELECT manifest,receipt FROM batches WHERE id=?', (published,)).fetchone()
        if row is None or not row['receipt']:
            continue
        edges.setdefault(json.loads(row['manifest'])['target'], (published, json.loads(row['receipt'])['commit']))
    chain, current = [], target
    while current != observed:
        if current not in edges or len(chain) >= MAX_SIBLING_PUBLICATIONS:
            return None
        published, current = edges[current]
        chain.append(published)
    lane = lane_of(db, batch)
    if any(lane_of(db, published) == lane for published in chain):
        return None
    return chain


def siblings(config, batch, target, observed):
    if not enabled(config) or target == observed:
        return None
    with closing(staging.connect(config['database'])) as db:
        return moved_by_siblings(db, batch, target, observed)


def lease_model(config, batch, default):
    """What a coordinator round's fleet lease names: the cases-only lane holds its own slot."""
    if not enabled(config):
        return default
    from card_agent_integrator_resources import CASES_ONLY_LEASE
    with closing(staging.connect(config['database'])) as db:
        return CASES_ONLY_LEASE if lane_of(db, batch) == CASES_ONLY else default


def continues_sealed(manifest):
    """Whether this lineage's next round revalidates a sealed proposal it carries.

    A sealed proposal carried through a withdrawn round revalidates only when
    that round was itself the revalidation; a withdrawn repair round (after a
    failed validation or review) is asked again instead, since its proposal
    is known to fail.
    """
    import card_agent_optimistic_retarget as retarget
    reconciliation = manifest.get(retarget.KEY) or {}
    return ('prior_receipt_digest' in reconciliation
            and (reconciliation.get(retarget.REQUEST) or {}).get('cause', REVALIDATION) == REVALIDATION)


def revalidates(config, manifest):
    """A model lineage sealed on an older main takes a no-model revalidation round instead of `auto_seal`."""
    return enabled(config) and continues_sealed(manifest)


def prior_commit(config, manifest):
    """The retargeted proposal the pre-merge merges first, or None."""
    import card_agent_optimistic_retarget as retarget
    reconciliation = manifest.get(retarget.KEY) or {}
    if not enabled(config) or 'prior_checkpoint_digest' in reconciliation:
        return None
    return reconciliation.get('prior_commit')


def prior_report(config, manifest):
    """The prior reviewed report with its preflight removed; the round rebinds target and manifest digest.

    The receipt is the sealed batch's, which a withdrawn-round successor's predecessor need not be."""
    import card_agent_optimistic_retarget as retarget
    with closing(staging.connect(config['database'])) as db:
        prior = db.execute('SELECT receipt FROM batches WHERE id=?', (retarget.retained_batch(manifest),)).fetchone()
    report = dict(json.loads(prior[0])['review'])
    # The prior pass belongs to the old tree; the round runs the whole gate on this one.
    report.pop('preflight', None)
    return report


def compose(ready, config, now, passed_over, lane):
    """A lane fills from its own kind; the model lane keeps the anti-starvation rule for cases-only packets.

    `cases_only` is false for a packet whose cases-only lane batch fell back, whatever its diff
    (card_agent_integrator_needs_model.classify): `needs_model` lists those, which the model lane takes."""
    waiting = integrator.waiting_longest(ready, now, passed_over or {})
    light = [value for value in ready if value.get('cases_only')]
    heavy = [value for value in ready if not value.get('cases_only')]
    limit, oldest = config['max_kind_wait_seconds'], waiting[CASES_ONLY]
    kind, chosen = None, []
    if lane == CASES_ONLY:
        if len(light) >= config['min_cases_only_batch']:
            kind, reason = CASES_ONLY, (f"{len(light)} cases-only packets are reviewed, at least "
                                        f"min_cases_only_batch {config['min_cases_only_batch']}")
        elif light and oldest['wait_seconds'] > limit:
            kind, reason = CASES_ONLY, (f"cases-only packet {oldest['job_id']} has waited {oldest['wait_seconds']} s, "
                                        f"over max_kind_wait_seconds {limit}")
        else:
            reason = (f"{len(light)} cases-only packets are reviewed, fewer than min_cases_only_batch "
                      f"{config['min_cases_only_batch']}")
    elif oldest and oldest['wait_seconds'] > limit and oldest['passed_over'] > 0:
        kind, reason = CASES_ONLY, (f"cases-only packet {oldest['job_id']} has waited {oldest['wait_seconds']} s, over "
                                    f"max_kind_wait_seconds {limit}, while {oldest['passed_over']} batch(es) froze "
                                    'without it')
    elif heavy:
        kind, reason = MODEL, f'{len(heavy)} model packets are reviewed; cases-only packets have their own lane'
    else:
        reason = 'no model packet is reviewed'
    if kind == CASES_ONLY:
        chosen = light[:config['cases_only_batch_size']]
    elif kind == MODEL:
        chosen = integrator.batch_members(heavy, config['batch_size'])
    return {'kind': kind, 'lane': lane, 'reason': reason, 'packets': chosen, 'waiting': waiting,
            'cases_only_ready': len(light), 'model_ready': len(heavy),
            'needs_model': [value['id'] for value in heavy if value.get('needs_model')],
            'cases_only_chosen': sum(bool(value.get('cases_only')) for value in chosen),
            'limits': {key: config[key] for key in ('batch_size', 'min_cases_only_batch', 'cases_only_batch_size',
                                                     'max_kind_wait_seconds')}}


@contextmanager
def lane_lock(config, lane):
    """One tick of a lane at a time, across the service's thread and a manual `tick`."""
    state = Path(config['state_dir'])
    state.mkdir(parents=True, exist_ok=True)
    try:
        with flock(state / f'lane-{lane}.lock', blocking=False):
            yield
    except OSError as error:
        if error.errno not in (errno.EAGAIN, errno.EACCES):
            raise
        raise ValueError(f'the {lane} lane is busy with another tick') from error


def tick(config, now, lane):
    """Advance one lane's batch by one step, or both lanes' in turn."""
    if lane is None:
        return {'lanes': {name: tick(config, now, name) for name in LANES}}
    if lane not in LANES:
        raise ValueError('unknown integration lane: ' + str(lane))
    token = CURRENT.set(lane)
    try:
        with lane_lock(config, lane), integrator.operation_lock(config, wait_seconds=LOCK_WAIT_SECONDS):
            with closing(staging.connect(config['database'])) as db:
                integrator.require_repository(config, db)
                row = rows(db)[lane]
                if row is not None and integrator.blocked(db, row['id']):
                    return {'status': 'blocked', 'batch': row['id'], 'lane': lane}
            if row is None:
                return {**integrator.start(config, now, lane=lane), 'lane': lane}
            return {**integrator.step(config, row), 'lane': lane}
    finally:
        CURRENT.reset(token)


def summary(db, row):
    if row is None:
        return None
    return {'batch': row['id'], 'status': row['status'], 'blocked': integrator.blocked(db, row['id']),
            'rounds': len(integrator.payloads(db, integrator.REQUESTED, row['id'])),
            'open_request': integrator.open_request(db, row['id']) is not None}


def next_request(config):
    """The oldest open request of either lane that the model worker answers."""
    from card_agent_integrator_checkpoint import retained
    with closing(staging.connect(config['database'])) as db:
        found, idle = [], {}
        for lane, row in rows(db).items():
            idle[lane] = summary(db, row)
            if (row is None or integrator.blocked(db, row['id']) or row['status'] not in ('merging', 'conflict')
                    or retained(db, row['id'])):
                continue
            pending = integrator.open_request(db, row['id'])
            if pending is None or pending.get('executor') == integrator.COORDINATOR:
                continue
            number = integrator.payloads(db, integrator.REQUESTED, row['id'])[-1][0]
            found.append((number, lane, row, pending))
        if not found:
            return {'kind': 'idle', 'lanes': idle}
        _, lane, row, pending = min(found, key=lambda item: item[0])
        return {**integrator.worker_request(config, db, row, pending), 'lane': lane}


def status_path(config, lane):
    return Path(config['state_dir']) / ('integrator.json' if lane in (None, MODEL) else f'integrator-{lane}.json')
