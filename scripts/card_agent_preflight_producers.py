"""Coordinator registration of a worker's public preflight verification key."""

from contextlib import closing
import json

import card_agent_integrator_preflight as preflight
import card_agent_integrator_resources as resources
import card_agent_optimistic as staging
import card_agent_optimistic_integrator as integrator
import card_agent_preflight_signing as signing


REGISTERED = 'preflight-producer-registered'


def registered(db, producer):
    rows = db.execute("SELECT payload FROM history WHERE kind=? AND json_extract(payload,'$.producer')=?",
                      (REGISTERED, producer)).fetchall()
    if len(rows) != 1:
        raise ValueError('preflight evidence needs its unique registered executor producer')
    return json.loads(rows[0][0])


def register(config, value):
    config = integrator.configuration(config)
    if not config['adopt_preflight']:
        raise ValueError('enable matching preflight adoption policy on the coordinator before starting its worker')
    if not isinstance(value, dict) or set(value) != {'resource', 'public_key'}:
        raise ValueError('preflight producer registration needs its reservation and public key')
    signing.require_public(value['public_key'])
    resource = resources.require_parent(config, value['resource'])
    intent = resource['intent']
    record = {'producer': intent['token'], 'public_key': value['public_key'], 'resource': resource}
    with closing(staging.connect(config['database'])) as db, db:
        db.execute('BEGIN IMMEDIATE')
        preflight.require_request(config, db, intent['request'])
        rows = db.execute("SELECT payload FROM history WHERE kind=? AND json_extract(payload,'$.producer')=?",
                          (REGISTERED, intent['token'])).fetchall()
        if rows:
            if len(rows) != 1 or json.loads(rows[0][0]) != record:
                raise ValueError('preflight producer key or reservation changed; retain the existing producer')
        else:
            staging.record(db, REGISTERED, record)
    return {'status': 'registered', 'producer': record['producer'], 'public_key': record['public_key']}
