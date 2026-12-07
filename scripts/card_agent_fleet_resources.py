"""Shared, event-backed resource accounting in the legacy coordinator.

Mutators require the caller's BEGIN IMMEDIATE transaction. Tokens never expire:
only a trusted caller with owned-process quiescence evidence may release one.
This module records that evidence; it does not establish remote process death.
"""

import json

import card_agent_store as store

ENTITY = 'fleet-resource'
# Three packet reviewers each hold a large-model slot for hours on end, and the repair supervisor needs one to
# start a turn: with three slots it waited on "shared supervisor model capacity occupied" for as long as three
# reviews ran, which after 2026-09-20 was nearly always. Packet reviews now reserve as background work, which
# may fill all but the last slot, so four slots are three reviewers and one that stays free for critical work.
# No-model class editors at once, on either side of the fleet: the dispatcher's class bound and the `class`
# resource here are the same number. A class packet's editor runs no model, only template generation and then
# `check` and `gates` on its exact tree, so it is a cargo build like a validator's and it belongs next to the
# validators (up to three) and the one integration build on Ralph's 32 cores, not in the six model slots
# whose limit is the authority's `workers` setting. Until 2026-09-24 class packets reserved a model slot, so
# three of them running held a fourth ("shared fleet capacity is occupied") and the Luna editors and packet
# reviewers waited on them. Two kept a set's template packets flowing (each runs minutes, not hours) without
# doubling the build load beside the validators; four let the migration lane's deterministic template
# conversions (690 cards offered on 2026-10-16, each about ten minutes) drain beside them on alpha's 88 cores.
CLASS_EDITORS = 4
# The integrator's cases-only lane (`parallel_lanes`) runs one no-model batch beside the model lane's, whose
# worker turn holds the one `integration` slot. Its rounds hold this slot and a validator, never a model: the
# validator bound still counts both lanes' builds.
CASES_ONLY_LANES = 1
# The integrator's model turn holds a slot of its own, as the supervisor does. The authority's `workers` setting
# is the fleet's whole model budget, and until 2026-10-17 the turn reserved a `model` slot from it beside the
# editors and packet reviewers. On that day five editors and one packet review held all six, and the
# integrator's round sat `intended` for seventeen minutes behind a hold that named no resource. Now the turn holds
# `integration_model` and `model` is the rest of the budget (shared_model_slots): at `workers` 6, editors,
# reviews and every other model turn share five slots and the integrator always has the sixth. One is enough:
# every model turn of either integrator lane also holds the single `integration` slot.
INTEGRATOR_MODEL_SLOTS = 1
INTEGRATOR_MODEL = {'integration_model': 1}
LEGACY_INTEGRATOR_MODEL = {'model': 1}   # what an integrator turn reserved before 2026-10-17
DEFAULTS = {'model': 12, 'astra': 5, 'validator': 2, 'integration': 1, 'supervisor': 1, 'class': CLASS_EDITORS,
            'cases_only': CASES_ONLY_LANES, 'integration_model': INTEGRATOR_MODEL_SLOTS}
# `astra` holds one more than the reviewers a deep backlog may run (dispatch.MAX_REVIEWERS), because a packet
# review reserves it as background work, which may fill every slot but the last. That last slot is what a batch's
# own review reserves outright.
# The repair supervisor used to reserve a model and a large-model slot like a worker. Staging's editors and reviews
# could fill every `model` slot the authority's `workers` setting allowed (as three reviewers filled `astra`), so
# from 2026-09-20 it waited on "shared supervisor model capacity occupied" for hours while packets sat blocked.
# It runs one turn at a time on another host: that is what its own single slot says.
SUPERVISOR = {'supervisor': 1}
LEGACY_SUPERVISOR = {'model': 1, 'astra': 1}   # reservations made before 2026-09-21
MAXIMUM = {**DEFAULTS, 'validator': 3}


def shared_model_slots(workers):
    """The model slots all but the integrator's turn share: the budget less the integrator's own, at least one."""
    return max(1, workers - INTEGRATOR_MODEL_SLOTS)


def limits(db, authority=None):
    if authority is None:
        row = db.execute('SELECT lease_authority FROM queue_control WHERE singleton=1').fetchone()
        authority = row[0] if row else None
    row = db.execute('SELECT config_json FROM canary_runs WHERE id=?', (authority,)).fetchone()
    config = json.loads(row[0]) if row else {}
    result = {**DEFAULTS, 'model': shared_model_slots(min(12, config.get('workers', 12))),
              'validator': min(3, config.get('validators', 2))}
    overrides = config.get('fleet_limits', {})
    if not isinstance(overrides, dict) or set(overrides) - MAXIMUM.keys():
        raise ValueError('invalid fleet resource limits')
    if any(type(n) is not int or not 1 <= n <= MAXIMUM[k] for k, n in overrides.items()):
        raise ValueError('invalid fleet resource limits')
    result.update({key: min(result[key], count) for key, count in overrides.items()})
    if any(type(n) is not int or not 1 <= n <= MAXIMUM[k] for k, n in result.items()):
        raise ValueError('invalid fleet resource limits')
    return result


def records(db):
    result = {}
    for row in db.execute('SELECT entity_id,event_type,payload_json FROM events WHERE entity_type=? ORDER BY id', (ENTITY,)):
        token, kind, raw = row
        value = json.loads(raw)
        if kind == 'reserved':
            if token in result:
                raise ValueError('duplicate fleet resource token')
            result[token] = {'reservation': value, 'release': None}
        elif kind == 'released':
            if token not in result or result[token]['release'] is not None:
                raise ValueError('invalid fleet release history')
            result[token]['release'] = value
    return result


def active(db):
    return [v['reservation'] for v in records(db).values() if v['release'] is None]


def reserved_usage(db):
    result = {**dict.fromkeys(DEFAULTS, 0), 'background_astra': 0}
    for receipt in active(db):
        for key, count in receipt['resources'].items():
            # A newer executor may reserve a slot this one does not bound (`cases_only` did on 2026-09-24):
            # count it rather than fail every reservation until this executor is replaced.
            result[key] = result.get(key, 0) + count
        if receipt['background']:
            result['background_astra'] += receipt['resources'].get('astra', 0)
    return result


def usage(db):
    result = reserved_usage(db)
    for row in db.execute("SELECT job_json FROM jobs WHERE status='leased'"):
        result['model'] += 1
        if json.loads(row[0]).get('execution_profile', 'luna-edit').startswith('astra-'):
            result['astra'] += 1
    result['validator'] += db.execute("SELECT COUNT(*) FROM jobs WHERE status='validating'").fetchone()[0]
    result['integration'] += db.execute("SELECT COUNT(*) FROM epoch_builds WHERE status='building'").fetchone()[0]
    return result


def shortages(db, resources, *, authority=None, background=False):
    """Each requested resource the fleet cannot grant now, with its usage and limit; empty when all fit."""
    bound, occupied = limits(db, authority), usage(db)
    short = {key: {'used': occupied[key], 'limit': bound[key]}
             for key, count in resources.items() if occupied[key] + count > bound[key]}
    if background and resources.get('astra') and 'astra' not in short and (
            occupied['astra'] + resources['astra'] > bound['astra'] - 1):
        # Conservatively retain one critical slot even when legacy leased
        # Astra work cannot be classified by the new caller.
        short['astra'] = {'used': occupied['astra'], 'limit': bound['astra'] - 1, 'background': True}
    return short


def describe(short):
    """`model 5/5, astra 4/4 (background)`: which resources a hold waits on, for the operator reading it."""
    return ', '.join(f"{key} {value['used']}/{value['limit']}" + (' (background)' if value.get('background') else '')
                     for key, value in sorted(short.items()))


def available(db, resources, *, authority=None, background=False):
    return not shortages(db, resources, authority=authority, background=background)


def reserve(db, token, owner, resources, *, authority, background=False):
    if not db.in_transaction:
        raise ValueError('fleet reservation requires BEGIN IMMEDIATE')
    current = db.execute('SELECT lease_authority FROM queue_control WHERE singleton=1').fetchone()
    if (not authority or not current or current[0] != authority or not db.execute(
            'SELECT 1 FROM canary_runs WHERE id=?', (authority,)).fetchone()):
        raise ValueError('fleet reservation requires current coordinator authority')
    if (not isinstance(token, str) or not 1 <= len(token) <= 300 or
            not isinstance(owner, dict) or set(owner) != {'stage', 'attempt', 'executor', 'host'} or
            any(not isinstance(v, str) or not 1 <= len(v) <= 2000 for v in owner.values())):
        raise ValueError('fleet reservation needs an exact attempt owner')
    if (not isinstance(resources, dict) or not resources or set(resources) - DEFAULTS.keys() or
            any(type(n) is not int or n != 1 for n in resources.values()) or
            resources.get('astra', 0) > resources.get('model', 0) + resources.get('integration_model', 0)
            or type(background) is not bool):
        raise ValueError('invalid fleet resource request')
    value = {'token': token, 'owner': owner, 'resources': resources,
             'authority': authority, 'background': background}
    previous = records(db).get(token)
    if previous:
        if previous['reservation'] != value or previous['release'] is not None:
            raise ValueError('fleet token is bound or already released')
        return value
    if short := shortages(db, resources, authority=authority, background=background):
        raise ValueError('shared fleet capacity is occupied: ' + describe(short))
    store.record_event(db, ENTITY, token, 'reserved', value)
    return value


def release(db, token, owner, quiescence):
    if not db.in_transaction:
        raise ValueError('fleet release requires BEGIN IMMEDIATE')
    if (not isinstance(quiescence, dict) or set(quiescence) != {'stopped', 'evidence'} or
            quiescence['stopped'] is not True or not isinstance(quiescence['evidence'], str) or
            not quiescence['evidence'].strip()):
        raise ValueError('fleet release requires trusted owned-process quiescence evidence')
    previous = records(db).get(token)
    if not previous or previous['reservation']['owner'] != owner:
        raise ValueError('fleet release owner mismatch')
    value = {'token': token, 'owner': owner, 'quiescence': quiescence}
    if previous['release'] is not None:
        if previous['release'] != value:
            raise ValueError('fleet release evidence changed')
        return value
    store.record_event(db, ENTITY, token, 'released', value)
    return value
