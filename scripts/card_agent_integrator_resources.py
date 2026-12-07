"""Coordinator-owned reservations for a remote model and its local build tools.

One integration turn holds model and deterministic capacity together. Its model
slot is the integrator's own (fleet.INTEGRATOR_MODEL), so editors and reviews
filling the shared `model` pool cannot hold it. Repeating an acquisition after a
lost SSH response returns the same token. No reservation expires and no
coordinator-host census can release a remote process's token.
"""

from contextlib import closing
import json
from pathlib import Path
import re

import card_agent_fleet_resources as fleet
import card_agent_integrator_preflight as preflight
import card_agent_optimistic as staging
import card_agent_optimistic_cutover as cutover
import card_agent_optimistic_integrator as integrator
import card_agent_optimistic_resources as resources
import card_agent_profiles as profiles
import card_agent_store as store
from workflow_test_lane import binding
from card_agent_paths import ROOT

CONTRACT = 'card-integrator-resource-v1'
# What a cases-only lane round's lease names (card_agent_integrator_lanes): it holds the `cases_only` slot in place
# of `integration`. The counts follow from the intent, so a reservation releases the way it was made whatever the
# configuration says later.
CASES_ONLY_LEASE = 'coordinator-cases-only-lane'


def identity(config, value):
    fields = {'contract', 'token', 'stage', 'request', 'host', 'executor', 'tooling_input_digest', 'backend', 'model'}
    if (not isinstance(value, dict) or set(value) != fields or value['contract'] != CONTRACT
            or value['stage'] not in ('integrator', 'preflight')
            or not isinstance(value['token'], str) or not re.fullmatch(r'integrator-[0-9a-f]{32}', value['token'])
            or not isinstance(value['executor'], str) or not re.fullmatch(r'[0-9a-f]{40}', value['executor'])
            or value['backend'] not in profiles.BACKENDS
            or any(not isinstance(value[key], str) or not 1 <= len(value[key]) <= 200 for key in ('host', 'model'))):
        raise ValueError('integrator resource intent needs an exact request, model, host and executor')
    request = value['request']
    if not isinstance(request, dict) or not isinstance(request.get('batch'), str) or type(request.get('round')) is not int:
        raise ValueError('integrator resource intent lacks its batch and round')
    database = str(Path(config['database']).resolve())
    owner = {'stage': f"optimistic-{value['stage']}:{database}:{request['batch']}:r{request['round']}",
             'attempt': value['token'], 'executor': value['executor'], 'host': value['host']}
    counts = {'validator': 1, 'integration': 1}
    if value['stage'] == 'preflight' and value['model'] == CASES_ONLY_LEASE:
        counts = {'validator': 1, 'cases_only': 1}
    if value['stage'] == 'integrator':
        counts.update(fleet.INTEGRATOR_MODEL)
        if value['backend'] == 'codex' and 'astra' in value['model'].lower():
            counts['astra'] = 1
    return owner, counts


def retained_shapes(counts):
    """The resources a retained reservation for these counts may carry.

    A turn reserved before the integrator had its own slot holds a shared
    `model` slot instead (fleet.LEGACY_INTEGRATOR_MODEL). It still parents its
    preflight and releases as it was made, so a pin switch never strands it.
    """
    if not fleet.INTEGRATOR_MODEL.keys() <= counts.keys():
        return [counts]
    legacy = {key: count for key, count in counts.items() if key not in fleet.INTEGRATOR_MODEL}
    return [counts, {**legacy, **fleet.LEGACY_INTEGRATOR_MODEL}]


def held(db, owner_db, value, owner, counts, authority):
    """Why this turn cannot reserve now, naming what holds it; None when it can.

    The reason used to be one sentence for every cause, so on 2026-10-17 a full
    `model` pool read like a stale lease to hunt for.
    """
    started = 'no model turn was started' if value['stage'] == 'integrator' else 'nothing was started'
    if staging.config(db)['paused']:
        return f'staging is paused; {started}'
    if store.leasing_paused(owner_db):
        return f'coordinator leasing is paused; {started}'
    prior = [item['token'] for item in fleet.active(owner_db) if item['owner']['stage'] == owner['stage']]
    if prior:
        return f"this round's earlier reservation {prior[0]} is still active; {started}"
    if short := fleet.shortages(owner_db, counts, authority=authority):
        return f'shared fleet capacity is short of {fleet.describe(short)} (in use/limit); {started}'
    return None


def acquire(config, value, *, existing_only=False):
    config = integrator.configuration(config)
    owner, counts = identity(config, value)
    tested = binding(ROOT)
    if not tested['clean_inputs'] or tested['input_digest'] != value['tooling_input_digest']:
        raise ValueError('resource request needs matching committed workflow inputs')
    request = value['request']
    with closing(staging.connect(config['database'])) as db:
        preflight.require_request(config, db, request)
        _, initial = resources.scope(db, value['stage'], request['batch'])
    if not initial:
        result = {'status': 'unmetered', 'intent': value, 'reason': 'offline staging has no live fleet fence'}
        if not existing_only and value['stage'] == 'integrator':
            # The worker's turn claims its round even without a fleet slot: the coordinator retargets only a
            # round nobody claimed when main moves under it (card_agent_integrator_pending_retarget). A
            # standalone preflight-stage lease (a full check outside a turn) still leaves offline staging
            # untouched; the unit's own round is guarded by its lease phases and its target checks.
            with closing(staging.connect(config['database'])) as db, db:
                db.execute('BEGIN IMMEDIATE')
                preflight.require_request(config, db, request)
                staging.record(db, 'integration-resource-reserved', result)
        return result
    legacy = str(Path(initial[0]['database']).resolve())
    if legacy != str(Path(config['legacy_database']).resolve()):
        raise ValueError('integrator resource authority differs from its configured coordinator')
    with closing(store.connect(Path(legacy))) as owner_db, owner_db:
        owner_db.execute('BEGIN IMMEDIATE')
        with closing(staging.connect(config['database'])) as db, db:
            db.execute('BEGIN IMMEDIATE')
            preflight.require_request(config, db, request)
            _, fences = resources.scope(db, value['stage'], request['batch'])
            if fences != initial:
                raise ValueError('integrator resource fence changed during acquisition')
            for fence in fences:
                cutover.require(owner_db, fence)
            authority = owner_db.execute('SELECT lease_authority FROM queue_control WHERE singleton=1').fetchone()[0]
            previous = fleet.records(owner_db).get(value['token'])
            expected = {'token': value['token'], 'owner': owner, 'resources': counts,
                        'authority': authority, 'background': False}
            if previous:
                if previous['release'] is not None or previous['reservation'] not in [
                        {**expected, 'resources': shape} for shape in retained_shapes(counts)]:
                    raise ValueError('integrator resource token changed or was already released')
                return {'status': 'reserved', 'intent': value, 'reservation': previous['reservation']}
            if existing_only:
                raise ValueError('preflight integration reservation is not active')
            if reason := held(db, owner_db, value, owner, counts, authority):
                return {'status': 'held', 'intent': value, 'reason': reason}
            receipt = fleet.reserve(owner_db, value['token'], owner, counts, authority=authority)
            result = {'status': 'reserved', 'intent': value, 'reservation': receipt}
            staging.record(db, 'integration-resource-reserved', result)
            return result


def require_parent(config, value):
    """A full preflight shares only its own still-active parent reservation.

    The parent is the worker's integration turn, or the coordinator's own
    preflight-stage lease when it integrates a cases-only batch without a
    model (card_agent_integrator_cases_only): that lease holds the validator
    and integration slots the checks use and no model slot, and it is the
    producer of the signed preflight the adoption step later verifies.
    """
    config = integrator.configuration(config)
    intent = value['intent']
    identity(config, intent)
    if intent['stage'] not in ('integrator', 'preflight'):
        raise ValueError('preflight requires its integration turn reservation')
    # Rechecks live request, exact tools and the retained token without allocating
    # another slot; the caller cannot turn a released token into a new turn.
    current = acquire(config, intent, existing_only=True)
    if current != value:
        raise ValueError('preflight integration reservation changed')
    return current


def release(config, value):
    config = integrator.configuration(config)
    retained, proof = value['resource'], value['quiescence']
    intent = retained['intent']
    owner, counts = identity(config, intent)
    if retained['status'] == 'unmetered':
        return {'status': 'released', 'token': intent['token']}
    with closing(store.connect(Path(config['legacy_database']))) as db, db:
        db.execute('BEGIN IMMEDIATE')
        prior = fleet.records(db).get(intent['token'])
        if (not prior or prior['reservation'] != retained['reservation']
                or prior['reservation']['owner'] != owner
                or prior['reservation']['resources'] not in retained_shapes(counts)):
            raise ValueError('integrator release differs from its exact reservation')
        fleet.release(db, intent['token'], owner, proof)
    return {'status': 'released', 'token': intent['token']}
