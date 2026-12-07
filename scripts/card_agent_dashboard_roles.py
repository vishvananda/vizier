"""Staging work by the role that did it and the model that role ran.

Every staging attempt records its own role (an editor start or a review
start), its lane profile and, in its state, the model and effort it ran. A
packet's attempts are named from those records, never from the packet's
current attempt or from a configured default: one packet can be edited by
Luna, reviewed by Sol, and retried under another binding.
"""

from __future__ import annotations

from datetime import datetime

FOUNDATION_EDITOR = 'sol-foundation-edit'
EDITOR_ROLES = {'luna-edit': 'Luna editor', FOUNDATION_EDITOR: 'Sol foundation editor'}
REVIEWER = 'Packet reviewer'
# A foundation packet goes to the integrator without a model review; its review stage runs only the
# deterministic checks (card_agent_foundation_review). It is not a reviewer whose model went unrecorded.
FOUNDATION_REVIEW = 'Reviewed without a model (foundation editor)'
TEMPLATE_REVIEW = 'Native template review (no model)'
TEMPLATE_EDITOR = 'Template generator (no model)'
NO_MODEL = 'No model'
# The runner writes an attempt's state before any model starts; an ended attempt without it launched none.
NOT_LAUNCHED = 'No model (failed before launch)'
UNRECORDED = 'Unrecorded model'


def role_name(run: dict, packet: dict) -> str:
    """What an attempt was, from its own record and the role its packet was assigned."""
    profile = run.get('profile') or packet.get('editor_profile')
    if run.get('role') == 'review':
        if not run.get('no_model'):
            return REVIEWER
        foundation = profile == FOUNDATION_EDITOR or run.get('stage') == 'native-foundation-review'
        return FOUNDATION_REVIEW if foundation and packet.get('kind') != 'template' else TEMPLATE_REVIEW
    if run.get('no_model'):
        return TEMPLATE_EDITOR
    return EDITOR_ROLES.get(profile, f'Editor ({profile})' if profile else 'Editor')


def launched(run: dict) -> bool:
    return not (run.get('prepared') is False and run.get('finished_at') and not run.get('recorded'))


def model_name(run: dict) -> str:
    if run.get('no_model'):
        return NO_MODEL
    return run.get('model') or (UNRECORDED if launched(run) else NOT_LAUNCHED)


def stamp(value):
    try:
        return datetime.fromisoformat(value).timestamp() if value else None
    except ValueError:
        return None


def attempts(packet: dict) -> list[dict]:
    """The packet's attempts in the legacy job-record shape, each named by the model it ran."""
    runs = packet.get('executions')
    if runs is None:  # a reader from before attempts were recorded one by one
        return [{'id': f"{packet['id']}#{index + 1}", 'worker': packet.get('host') or 'ralph',
                 'stage': packet.get('stage') or packet['status'], 'started_at': None, 'finished_at': None,
                 'duration_seconds': None, 'timing_source': 'staging', 'observed_at': None,
                 'execution': {'profile': packet.get('profile') or 'staging editor', 'model': packet.get('model')}}
                for index in range((packet.get('attempts') or 0))]
    result = []
    for index, run in enumerate(runs):
        started, finished = stamp(run.get('started_at')), stamp(run.get('finished_at'))
        result.append({
            'id': f"{packet['id']}#{index + 1}", 'worker': packet.get('host') or 'ralph',
            'stage': run.get('stage') or ('failed' if run.get('failed') else run.get('role')),
            'started_at': run.get('started_at'), 'finished_at': run.get('finished_at'),
            'duration_seconds': finished - started if started is not None and finished is not None else None,
            'timing_source': 'staging', 'observed_at': None,
            'execution': {'profile': role_name(run, packet), 'lane': run.get('profile'),
                          'model': None if run.get('no_model') else run.get('model'),
                          'reasoning_effort': run.get('reasoning_effort'),
                          'no_model': bool(run.get('no_model')) or not launched(run),
                          **({} if launched(run) else {'not_launched': True})}})
    return result


def summarize(packets: list[dict], now: float) -> list[dict]:
    """Attempts, outcomes, wall time and spend for each staging role and the model it ran.

    A no-model role costs nothing and is listed as such. An attempt whose own
    record names no model reads as unrecorded, and its tokens stay with it
    rather than being folded into another model's price.
    """
    groups = {}
    for packet in packets:
        live = packet.get('status') in {'running', 'reviewing'}
        runs = packet.get('executions') or []
        for position, run in enumerate(runs):
            role, model = role_name(run, packet), model_name(run)
            effort = None if run.get('no_model') else run.get('reasoning_effort')
            group = groups.setdefault((role, model, effort), {
                'role': role, 'model': model, 'effort': effort, 'route': 'staging',
                'attempts': 0, 'failed': 0, 'active': 0,
                'durations': [], 'estimated_usd': 0.0, 'input_tokens': 0, 'output_tokens': 0,
                'unrecorded_attempts': 0})
            group['attempts'] += 1
            group['failed'] += bool(run.get('failed'))
            started, finished = stamp(run.get('started_at')), stamp(run.get('finished_at'))
            current = live and position == len(runs) - 1 and finished is None
            group['active'] += current
            if started is not None and (finished is not None or current):
                group['durations'].append(max(0.0, (finished or now) - started))
            if not run.get('recorded') and not run.get('no_model') and launched(run):
                group['unrecorded_attempts'] += 1
            for item in run.get('usage_models') or []:
                if item.get('inherited'):
                    continue  # the parent attempt counts a forked session's inherited total
                # Claude Code's own helper model is spend of this role, not a second model of it.
                for key in ('estimated_usd', 'input_tokens', 'output_tokens'):
                    group[key] += item.get(key, 0) or 0
    from card_agent_dashboard import stats
    rows = []
    for group in groups.values():
        durations = group.pop('durations')
        rows.append({**group, **stats(durations), 'estimated_usd': round(group['estimated_usd'], 6)})
    return sorted(rows, key=lambda row: (-row['estimated_usd'], row['role'], row['model']))
