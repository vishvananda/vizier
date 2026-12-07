"""Durable submission responses; replay transport without spending another round."""

from contextlib import closing

import card_agent_optimistic as staging

EVENT = 'integration-submission-result'


def identity(batch, number, commit, report):
    return {'batch': batch, 'round': number, 'commit': None if 'blocked' in report else commit,
            'report_digest': staging.digest(report)}


def prior(db, expected):
    from card_agent_optimistic_integrator import payloads
    found = [value for _, value in payloads(db, EVENT, expected['batch'])
             if value.get('round') == expected['round']]
    if not found:
        return None
    if len(found) != 1 or {key: found[0].get(key) for key in expected} != expected:
        raise ValueError('completed submission is bound to another exact commit or report')
    return found[0]['result']


def save(db, expected, result):
    previous = prior(db, expected)
    if previous is not None:
        if previous != result:
            raise ValueError('retained submission result changed')
        return previous
    staging.record(db, EVENT, {**expected, 'result': result})
    return result


def rejected(config, expected):
    """Recover the narrow crash window between rejecting and issuing feedback."""
    import card_agent_optimistic_integrator as integrator
    batch, number = expected['batch'], expected['round']
    with closing(staging.connect(config['database'])) as db:
        submissions = [(event, value) for event, value in integrator.payloads(db, integrator.SUBMITTED, batch)
                       if value.get('round') == number]
        if not submissions:
            return None
        if len(submissions) != 1 or any(submissions[0][1].get(key) != value for key, value in expected.items()):
            raise ValueError('interrupted submission is bound to another exact report')
        failures = [(event, value) for event, value in integrator.payloads(db, integrator.REJECTED, batch)
                    if value.get('round') == number and event > submissions[0][0]]
        if not failures:
            raise ValueError('legacy interrupted submission lacks an atomic result; retain it for checked recovery')
        if len(failures) != 1:
            raise ValueError('interrupted submission has ambiguous rejection history')
        event, failure = failures[0]
        requests = [(index, value) for index, value in integrator.payloads(db, integrator.REQUESTED, batch)
                    if index > event]
        blocks = [(index, value) for index, value in integrator.payloads(db, integrator.BLOCKED, batch)
                  if index > event and 'last_feedback' in value]
    following = sorted([(index, {'status': 'requested', **value}) for index, value in requests]
                       + [(index, {'status': 'blocked', **value}) for index, value in blocks])
    feedback = 'The executor rejected your submission: ' + failure['error']
    if following:
        next_request = following[0][1]
        if (next_request['status'] == 'requested' and (
                next_request.get('cause') != 'submission' or next_request.get('round') != number + 1
                or next_request.get('feedback') != integrator.bounded(feedback))
                or next_request['status'] == 'blocked'
                and next_request.get('last_feedback') != integrator.bounded(feedback, 2000)):
            raise ValueError('interrupted rejection has unrelated successor feedback; retain it for checked recovery')
    else:
        next_request = integrator.request(config, batch, 'submission', feedback)
    result = {'status': 'rejected', 'batch': batch, 'round': number,
              'error': failure['error'], 'next': next_request}
    with closing(staging.connect(config['database'])) as db, db:
        save(db, expected, result)
    return result
