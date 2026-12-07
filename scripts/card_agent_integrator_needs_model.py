"""A cases-only lane batch whose no-model path fell back is dissolved; its packets join the next model batch.

With `parallel_lanes` each lane holds at most one open batch (card_agent_integrator_lanes). A cases-only batch
whose no-model path failed (a merge clash, evidence rows that could not be carried, a failing narrow, full or final
check, a report `accept` refused, an interrupted round: `integration-no-model-fell-back` in
card_agent_integrator_cases_only) became a model round in the cases-only lane. The one model worker ran it for
hours, the lane's slot stayed taken and every newly reviewed cases-only packet waited. Cases-only batch 7f362b9e56,
retargeted as bde3c580b7 and then 302d275849, fell back on 2026-10-21/22 after a foundation published ("evidence
rows could not be carried into the merged aggregate: evidence profile changed") and held the lane with two reviewed
template conversions behind it. The model lane now takes the whole reviewed backlog (`batch_size` 128) with an
integrator that may edit anything and drop a packet, so the next model batch is where such packets belong.

The coordinator therefore dissolves the batch, in one transaction with its fallback rows (`dissolve`): the batch
becomes `dissolved` with cause `needs-model` through the ordinary dissolution
(card_agent_optimistic_release.dissolve_in), approved by the integrator; every member returns to `reviewed` with
its candidate and review; an open integration request is withdrawn (`integration-request-withdrawn`); and each
member gets a `packet-needs-model` row naming the job, the batch, the round, the stage that failed, the fallback
error and the candidate commit. When the fallback names the packets that caused it (`jobs`: the candidates the
merge left clashing, or the one whose evidence rows could not be carried), only those are marked; the rest return
unmarked and the cases-only lane composes them again. Cases-only batch 0a9ada9278 fell back on 2026-10-28 at one
corpus packet's playtest-evidence clash after three template conversions had merged cleanly, and all four joined
a model batch behind a running round. The lane composes again at its next tick. A worker request that a worker
already claimed is not withdrawn: it runs to its submission, as at a retarget, and the batch falls back as before.

A mark stands while the packet is reviewed with the candidate it names and no `packet-reviewed` row is newer
(`standing`): a new review or another candidate clears it, and integration releases the packet. With the lanes on,
the composer reads a standing mark as model work (`classify`), so the cases-only lane never composes the packet
again and the model lane takes it. The waiting-longest and passed-over counts read the same verdict. In the model
batch the packet counts toward `batch_size` like any model packet unless it is a harvest packet, which rides along.
Admission capacity still counts it toward the lane its kind predicts (card_agent_optimistic.lane). Without
`parallel_lanes`, and for a model-lane batch, a fallback still asks the model for a round.
design/card-optimistic-cutover.md#a-cases-only-batch-that-needs-the-model-joins-the-model-lane
"""

from contextlib import closing
import json

import card_agent_integrator_lanes as lanes
import card_agent_optimistic as staging
import card_agent_optimistic_integrator as integrator
import card_agent_optimistic_release as release

EVENT = 'packet-needs-model'
# The dissolution's cause, beside `landed` (card_agent_optimistic_release_landed) and `conversion-drift`.
CAUSE = 'needs-model'
APPROVER = 'staging-integrator'
# The statuses a batch has while its integration round is decided: where the no-model path runs and falls back.
INTEGRATING = ('merging', 'conflict')


def dissolve(config, batch, fallback, records=()):
    """Write `records` and dissolve cases-only lane `batch` for the model lane, in one transaction.

    `fallback` is the batch's `integration-no-model-fell-back` payload; its round, stage and error name the
    cause. `records` are the (kind, payload) rows the caller's fallback writes, the fallback row among them; they
    commit only with the dissolution. Returns the dissolution, or None, having written nothing, when the lanes
    are off, the batch is not an integrating cases-only lane batch, or a worker claimed its open request.
    """
    if not lanes.enabled(config):
        return None
    reason = (f"the no-model path of cases-only batch {batch} fell back at its {fallback['stage']} check: "
              f"{fallback.get('error') or 'no detail'}")[:2000]
    approval = release._approval(APPROVER, reason)
    extra = {'cause': CAUSE, 'lane': lanes.CASES_ONLY,
             'fallback': {'round': fallback.get('round'), 'stage': fallback['stage']}}
    with closing(staging.connect(config['database'])) as db, db:
        db.execute('BEGIN IMMEDIATE')
        row = db.execute('SELECT * FROM batches WHERE id=?', (batch,)).fetchone()
        if row is None or row['status'] not in INTEGRATING or lanes.lane_of(db, batch) != lanes.CASES_ONLY:
            return None
        if claimed(db, batch):
            return None
        for kind, payload in records:
            staging.record(db, kind, payload)
        # After the caller's rows, which close the coordinator's own round when it opened one.
        pending = integrator.open_request(db, batch)
        members = release.dissolve_in(db, batch, [], approval, lambda db, row: None, extra)
        if pending is not None:
            # `open_request` honours this, so the worker's `next` never offers the round again.
            staging.record(db, integrator.WITHDRAWN, {
                'batch': batch, 'round': pending['round'], 'head': pending['head'], 'cause': pending.get('cause'),
                'executor': pending.get('executor'), 'dissolution': CAUSE, 'reason': approval['reason']})
        packets = json.loads(row['manifest'])['packets']
        commits = {item['job']['job_id']: item['candidate']['commit'] for item in packets}
        named = set(fallback.get('jobs') or ())
        marked = sorted(named) if named and named <= set(members) else sorted(members)
        for member in marked:
            staging.record(db, EVENT, {'job_id': member, 'batch': batch, 'round': fallback.get('round'),
                                       'stage': fallback['stage'], 'reason': fallback.get('error'),
                                       'candidate': commits[member]})
    return {'status': 'dissolved', 'batch': batch, 'cause': CAUSE, 'lane': lanes.CASES_ONLY,
            'stage': fallback['stage'], 'round': fallback.get('round'), 'kept': sorted(members), 'marked': marked,
            'withdrawn_round': pending['round'] if pending is not None else None}


def claimed(db, batch):
    """Whether the batch's open request is a worker's round a worker has reserved: that round runs to its submission."""
    from card_agent_optimistic_retarget import claimed as reserved
    pending = integrator.open_request(db, batch)
    return (pending is not None and pending.get('executor') != integrator.COORDINATOR
            and reserved(db, batch, pending['round']))


def standing(db):
    """{job id: its newest needs-model mark} for each reviewed packet whose mark still holds.

    A mark holds while the packet is reviewed with the candidate the mark names and no `packet-reviewed`
    row is newer than the mark."""
    marks = {}
    rows = db.execute("SELECT h.id,h.payload,p.candidate FROM history h JOIN packets p "
                      "ON p.id=json_extract(h.payload,'$.job_id') WHERE h.kind=? AND p.status='reviewed' "
                      'ORDER BY h.id', (EVENT,))
    for identity, payload, candidate in rows:
        value = json.loads(payload)
        marks[value['job_id']] = (identity, value, json.loads(candidate) if candidate else {})
    if not marks:
        return {}
    jobs = sorted(marks)
    places = ','.join('?' for _ in jobs)
    reviewed = dict(db.execute(f"SELECT json_extract(payload,'$.job_id'),MAX(id) FROM history "
                               f"WHERE kind='packet-reviewed' AND json_extract(payload,'$.job_id') IN ({places}) "
                               'GROUP BY 1', jobs).fetchall())
    return {job: value for job, (identity, value, candidate) in marks.items()
            if candidate.get('commit') == value.get('candidate') and identity > (reviewed.get(job) or 0)}


def classify(db, ready):
    """Mark each of `ready` (the composer's reviewed packets, `cases_only` already set from its diff) whose
    needs-model mark stands as model work: `cases_only` false, and `needs_model` naming the batch and stage."""
    marks = standing(db)
    for value in ready:
        mark = marks.get(value['id'])
        if mark is not None:
            value['cases_only'] = False
            value['needs_model'] = {'batch': mark['batch'], 'stage': mark['stage']}
    return ready
