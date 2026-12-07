"""Retarget an integration round nobody has started when main moves under its batch.

Observed 2026-10-17, twice on lineage a1f14cf324/ee6dbd18f3: the operator
advanced main (a landing) while a batch's integration request waited for the
worker. Nothing in the coordinator looked at main for a waiting request, so the
worker picked it up, ran the whole round against the old target and was
superseded at its submission (`current_target`: "main advanced from X before
the repair was submitted"), then a checkpoint, a retarget and a second round:
about an hour of worker time per lane for each landing.

A round that is running finishes, because superseding it costs the same at its
submission and the checkpoint keeps its work. A round nobody has claimed, and a
no-model round between its checks, are retargeted at the next tick instead.
The claim is the turn's fleet reservation (`integration-resource-reserved`,
recorded by `card_agent_integrator_resources.acquire` for the worker's turn
and for the unit's own cases-only round, and since this change for an
unmetered worker turn as well); a round without one is waiting. The retarget is the ordinary one
(`card_agent_optimistic_retarget.retarget`): the predecessor becomes
`target-superseded`, its request is withdrawn (`integration-request-withdrawn`,
which `open_request` honours; the worker's `next` offers only active batches),
and the successor carries whatever the predecessor carried (a checkpoint, a
sealed proposal, or nothing) under a `prior_request` amendment, then asks the
withdrawn request's cause and feedback again on its own prepared tree. The
conversion drift predictor runs first, as at every retarget, and a paused
staging holds this as it holds the submit-time retarget.

The check runs at the coordinator's tick rather than in `advance-base`: a batch
targets observed main, which moves without a base advance (the other lane's
publication; a landing whose base advance the operator runs later), and the
retarget needs this unit's configuration, its operation lock and
`staging.prepare`.
design/card-optimistic-cutover.md#a-cases-only-lane-beside-the-model-lane
"""

from contextlib import closing
import json
from pathlib import Path
import uuid

import card_agent_optimistic as staging
import card_agent_optimistic_integrator as integrator
import card_agent_optimistic_retarget as retarget

APPROVER = 'staging-integrator'


def unstarted(config, batch, pending):
    """Retarget `batch` when main moved and nobody has claimed its open round `pending`; None while it waits."""
    with closing(staging.connect(config['database'])) as db:
        if retarget.claimed(db, batch, pending['round']):
            return None
    main, row, _ = integrator.moved(config, batch)
    if not main:
        return None
    return advance(config, batch, main, row, pending)


def advance(config, batch, main, row, pending):
    """Withdraw the open round and continue the batch on `main`, or dissolve it for conversion drift."""
    import card_agent_conversion_drift as conversion_drift
    dissolved = conversion_drift.before_retarget(config, batch, main)
    if dissolved is not None:
        return {**dissolved, 'withdrawn_round': pending['round']}
    manifest = json.loads(row['manifest'])
    reason = f"main moved from {manifest['target']} to {main} before integration round {pending['round']} started"
    if config['parallel_lanes']:
        from card_agent_integrator_lanes import siblings
        if moved_by := siblings(config, batch, manifest['target'], main):
            reason += ', published by the other lane (batches ' + ', '.join(moved_by) + ')'
    value = {'expected_request': {'round': pending['round'], 'head': pending['head']}, 'expected_main': main,
             'approved_by': APPROVER, 'reason': reason}
    worktree = Path(config['state_dir']) / 'worktrees' / uuid.uuid4().hex
    result = retarget.retarget(config['database'], batch, value, worktree, config['remote'])
    staging.prepare(config['database'], result['batch'])
    return {**integrator.step_integrate(config, result['batch']), 'retargeted_from': batch,
            'withdrawn_round': pending['round']}


def reissue(config, batch, manifest):
    """The successor's first request: the withdrawn request's cause and feedback, on this batch's prepared tree.

    A withdrawn coordinator round is not asked of the worker: `integrate` ran
    before this and declined, so the batch takes the ordinary model round.
    """
    amendment = manifest[retarget.KEY]
    number = amendment[retarget.REQUEST]['round']
    with closing(staging.connect(config['database'])) as db:
        previous = [value for _, value in integrator.payloads(db, integrator.REQUESTED, amendment['prior_batch'])
                    if value['round'] == number]
    if len(previous) != 1:
        raise ValueError('withdrawn integration request is missing from the predecessor history')
    withdrawn = previous[0]
    if withdrawn.get('executor') == integrator.COORDINATOR:
        return integrator.request(config, batch, 'merge')
    feedback = withdrawn.get('feedback')
    if feedback:
        feedback = (f"The executor retargeted this batch from {amendment['previous_target']} onto main "
                    f"{amendment['target']} before round {number} started; HEAD is the retained work merged onto "
                    f'the new main.\n{feedback}')
    return integrator.request(config, batch, withdrawn['cause'], feedback, withdrawn.get('evidence') or None)
