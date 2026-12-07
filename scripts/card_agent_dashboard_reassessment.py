"""Read-only historical decision projection, separate from card delivery metrics."""

from datetime import datetime
import math


def number(value):
    return value if type(value) in (int, float) and math.isfinite(value) and value >= 0 else None


def elapsed(start, end):
    try:
        return max(0, (datetime.fromisoformat(end.replace('Z', '+00:00')) -
                       datetime.fromisoformat(start.replace('Z', '+00:00'))).total_seconds())
    except (AttributeError, TypeError, ValueError):
        return None


def summarize(events, now):
    if events is None:
        return {'coverage': 'events unavailable', 'attempts': []}
    approvals, attempts, fleet = {}, {}, {}
    for event in sorted(events, key=lambda value: value.get('id', 0)):
        fact = event.get('decision_fact')
        if not isinstance(fact, dict):
            continue
        entity, owner, kind = event.get('entity_type'), event.get('entity_id'), event.get('event_type')
        if entity == 'fleet-resource':
            fleet.setdefault(owner, {})[kind] = fact
            continue
        if entity != 'optimistic-reassessment':
            continue
        if kind == 'approved':
            approvals[owner] = fact
        else:
            attempts.setdefault((owner, fact.get('attempt')), {})[kind] = {**fact, 'at': event.get('created_at')}
    rows = []
    for (owner, attempt), facts in attempts.items():
        start = facts.get('started')
        if not start:
            continue
        terminal, registered = facts.get('finished'), facts.get('registered')
        receipt = facts.get('resource-released')
        resource = fleet.get(start.get('token'), {})
        matches = lambda value: value is not None and start.get('token') is not None and start.get('owner_digest') is not None and all(
            value.get(k) == start.get(k) for k in ('token', 'owner_digest'))
        if not matches(resource.get('reserved')):
            cleanup = 'resource evidence unavailable or mismatched'
        elif matches(resource.get('released')):
            cleanup = 'released' if matches(receipt) else 'fleet released; stage release receipt missing'
        else:
            cleanup = 'retained after terminal decision' if terminal else 'reserved'
        status = terminal.get('status') if terminal else 'registered-completion-pending' if registered else 'prepared-awaiting-registration'
        usage = terminal.get('usage', {}) if terminal else {}
        approved = approvals.get(owner, {})
        rows.append({'owner': owner, 'attempt': attempt, 'number': start.get('number'),
            'max_attempts': approved.get('max_attempts'), 'cards': approved.get('cards', []),
            'stage': 'read-only historical reassessment', 'status': status,
            'terminal': terminal is not None, 'cleanup': cleanup,
            'profile': start.get('profile'),
            'model': terminal.get('model') if terminal and terminal.get('model') else
                     'gpt-6-astra' if start.get('profile') == 'astra-supervise' else None,
            'effort': terminal.get('effort') if terminal and terminal.get('effort') else
                      'low' if start.get('profile') == 'astra-supervise' else None,
            'model_basis': 'receipt' if terminal and terminal.get('model') else 'prepared profile',
            'host': registered.get('host') if registered else None,
            'started_at': start.get('at'), 'registered_at': registered.get('at') if registered else None,
            'finished_at': terminal.get('at') if terminal else None,
            'elapsed_seconds': elapsed((registered or start).get('at'), terminal.get('at') if terminal else now),
            'wall_seconds': number(terminal.get('wall_seconds')) if terminal else None,
            'usage': {k: number(usage.get(k)) for k in ('estimated_usd', 'input_tokens', 'output_tokens')},
            'usage_status': usage.get('status') or 'unrecorded',
            'implementation_credit': False})
    return {'coverage': 'retained events; no live process probe', 'attempts': rows}
