"""Fold the staging route into the card views, so its work isn't hidden.

Cards that staging owns take their phase from the staging record instead of
the legacy queue, where they only look unscheduled. Its editors appear under
running work, and its model spend joins the totals. Local integrator execution
is projected separately from its live ownership record.
A card counts as closed only when a settled batch delivered it.
"""

from __future__ import annotations

import copy
from datetime import datetime
import json
from pathlib import Path
import re

import card_agent_draft as draft
import card_agent_dashboard_roles as roles

# Where a staging packet's cards stand, by packet status and then batch status.
PACKET_PHASES = {'queued': 'Queued', 'running': 'Editing', 'parked': 'Blocked',
                 'candidate': 'Review', 'reviewing': 'Review', 'review-failed': 'Blocked',
                 'reviewed': 'Consolidation'}
BATCH_PHASES = {'frozen': 'Consolidation', 'merging': 'Consolidation', 'conflict': 'Consolidation',
                'review-required': 'Validation', 'validating': 'Validation', 'validation-failed': 'Validation',
                'validated-handoff': 'Validation'}
# The stages a native review records: a template packet's (card_agent_class_review.PROFILE) and a
# foundation packet's (card_agent_foundation_review.PROFILE). They run no model, so the reviewer entry
# must not read as a model reviewer whose model went unrecorded.
NATIVE_REVIEW_STAGE = 'native-template-review'
NATIVE_REVIEW_ROLES = {NATIVE_REVIEW_STAGE: roles.TEMPLATE_REVIEW, 'native-foundation-review': roles.FOUNDATION_REVIEW}
# Integration spend whose stream named no model at all. The reader otherwise charges a turn to the model its
# own record names, never to the model the configuration says it should have run.
INTEGRATOR_MODEL = 'Unrecorded model'
STATE_BYTES = 2 * 1024 * 1024
# A resumed reviewer's prepared.json carries its continuation envelope, which is
# bounded in checkpoint bytes rather than in JSON bytes, so it is far larger
# than an ordinary attempt's. Measuring it against the small state bound dropped
# exactly the reviewers this overlay exists to show: the run an operator watches
# for most closely is the one continuing work that already died once.
PREPARED_BYTES = draft.MAX_ENVELOPE_BYTES * 2
IDENTITY = re.compile(r'[A-Za-z0-9._-]{1,240}')
TELEMETRY = ('stage', 'model', 'reasoning_effort', 'profile', 'host')


def with_local_packet_reviews(staging, state_roots):
    """Overlay bounded live reviewer telemetry that has not reached Ralph yet."""
    if staging is None or not state_roots:
        return staging
    result = copy.deepcopy(staging)
    active = {packet.get('id'): packet for packet in result.get('packets', [])
              if packet.get('status') == 'reviewing'}
    for root in (Path(value) for value in state_roots):
        try:
            directories = list(root.iterdir())
        except OSError:
            continue
        for directory in directories:
            prepared = directory / 'prepared.json'
            delivered = directory / 'delivered.json'
            try:
                if (directory.is_symlink() or not directory.is_dir() or delivered.exists()
                        or prepared.is_symlink() or prepared.stat().st_size > PREPARED_BYTES):
                    continue
                identity = json.loads(prepared.read_text()).get('job_id')
                if not isinstance(identity, str) or IDENTITY.fullmatch(identity) is None or identity not in active:
                    continue
                state = directory / 'attempt' / 'jobs' / identity / 'state.json'
                if state.is_symlink() or state.stat().st_size > STATE_BYTES:
                    continue
                value = json.loads(state.read_text())
                if not isinstance(value, dict) or value.get('profile') != 'opus-packet-review':
                    continue
                # The model may carry a leading gateway marker; a pattern
                # narrower than the binding validator silently drops the very
                # reviewer this overlay exists to show.
                telemetry = {key: value[key] for key in TELEMETRY
                             if isinstance(value.get(key), str)
                             and re.fullmatch(r'[~A-Za-z0-9][A-Za-z0-9._:/-]{0,127}', value[key])}
                active[identity].update(telemetry)
            except (OSError, ValueError, TypeError):
                continue
    for packet in result.get('packets', []):
        for run in packet.get('executions') or []:
            if run.get('transport') and not run.get('recorded'):
                remote_review(packet, run, state_roots)
    return result


def remote_review(packet, run, state_roots):
    """Fill a remote packet review's attempt from the state it left on this host.

    A remote review runs here and leaves only its transport directory on the
    staging host, so the staging reader sees an attempt with no model and no
    usage. Its own state names both. It is found by the directory the remote
    reviewer names after the packet and transport, and confirmed by the
    transport its prepared request names.
    """
    from card_agent_dashboard_optimistic import COUNTS, state
    identity, transport = packet.get('id'), run['transport']
    if not isinstance(identity, str) or IDENTITY.fullmatch(identity) is None or not re.fullmatch(r'[0-9a-f]{32}', transport):
        return
    for root in (Path(value) for value in state_roots):
        directory = root / f'{identity}-{transport[:12]}'
        prepared = directory / 'prepared.json'
        try:
            if (directory.is_symlink() or not directory.is_dir() or prepared.is_symlink()
                    or prepared.stat().st_size > PREPARED_BYTES
                    or Path(str(json.loads(prepared.read_text()).get('attempt'))).name != transport):
                continue
        except (OSError, ValueError, TypeError, AttributeError):
            continue
        value, status = state(str(directory / 'attempt'), identity)
        if status != 'recorded':
            if status == 'not recorded' and not (directory / 'attempt' / 'jobs' / identity).exists():
                run['prepared'] = False  # its runner failed before it prepared, so no model started
            return
        run.update({key: value[key] for key in ('profile', 'stage', 'model', 'reasoning_effort') if key in value})
        usage = value.get('usage')
        if not usage:
            return
        run.update(recorded=True, usage=usage, usage_models=value.get('usage_models', []))
        totals = packet.setdefault('usage', {})
        for key in COUNTS:
            if key in usage:
                totals[key] = totals.get(key, 0) + usage[key]
        models = {(item.get('model'), bool(item.get('inherited'))): dict(item) for item in packet.get('usage_models', [])}
        for item in run['usage_models']:
            group = models.setdefault((item.get('model'), bool(item.get('inherited'))), {
                'model': item.get('model'), **({'inherited': True} if item.get('inherited') else {})})
            for key in COUNTS:
                if key in item:
                    group[key] = group.get(key, 0) + item[key]
        packet['usage_models'] = sorted(models.values(), key=lambda item: (item['model'] or '', 'inherited' in item))
        coverage = packet.setdefault('usage_coverage', {})
        coverage['recorded_attempts'] = coverage.get('recorded_attempts', 0) + 1
        coverage['missing_attempts'] = max(0, coverage.get('missing_attempts', 0) - 1)
        coverage['priced_attempts'] = coverage.get('priced_attempts', 0) + ('estimated_usd' in usage)
        return


def with_local_usage(staging, usage, remote=None):
    """Combine the staging host's Claude integration streams with Codex integrator usage.

    `usage` is this host's integrator worker; `remote` is the Codex worker on
    the staging host, whose rollouts the staging reader does not parse.
    """
    if staging is None or (usage is None and remote is None):
        return staging
    result = copy.deepcopy(staging)
    prior = result.get('integration_cost') or {}
    # The remote reader names a model only when the stream attributed the cost.
    models = [{**model, 'model': model.get('model') or INTEGRATOR_MODEL} for model in prior.get('models', [])]
    if not models and prior.get('estimated_usd') is not None:
        models.append({'model': INTEGRATOR_MODEL, 'estimated_usd': prior['estimated_usd'],
                       'input_tokens': 0, 'output_tokens': 0})
    value = {'estimated_usd': prior.get('estimated_usd') or 0, 'sessions': prior.get('sessions', 0),
             'partial': bool(prior.get('partial'))}
    for name, extra in (('local', usage), ('remote', remote)):
        if extra is None:
            continue
        value['estimated_usd'] += extra.get('estimated_usd') or 0
        value['sessions'] += extra['sessions']
        value['partial'] = value['partial'] or bool(extra['partial'])
        value[name] = extra
        models += extra['models']
    result['integration_cost'] = {**value, 'models': models}
    return result


def stamp(value):
    return datetime.fromisoformat(value).timestamp() if value else None


def packet_phase(packet, batches):
    if packet['status'] == 'released':
        return 'Closed' if packet.get('stage') == 'delivered' else None
    if packet['status'] == 'consolidating':
        batch = batches.get(packet.get('batch'))
        return BATCH_PHASES.get(batch['status'], 'Consolidation') if batch else 'Consolidation'
    return PACKET_PHASES.get(packet['status'])


def job_record(packet, phase, now):
    admitted, delivered = stamp(packet.get('admitted_at')), stamp(packet.get('delivered_at'))
    usd = (packet.get('usage') or {}).get('estimated_usd')
    attempts = packet.get('attempts') or 0
    return {
        # The card ledger names the packet's kind: every packet has an open grant now, so the grant no longer
        # tells a harvest or template packet from a capability.
        'id': packet['id'], 'kind': f"staging {packet.get('kind') or 'packet'}",
        'status': packet['status'], 'phase': phase, 'set_code': packet.get('set_code'), 'route': 'staging',
        'sets': packet_sets(packet),
        'cards': [{'name': name, 'oracle_id': oracle}
                  for name, oracle in zip(packet.get('cards', []), packet.get('oracle_ids', []))],
        'created_at': packet.get('admitted_at'), 'closed_at': packet.get('delivered_at'),
        'closure_seconds': delivered - admitted if admitted and delivered else None,
        'age_seconds': now - admitted if admitted else None,
        'phase_seconds': packet.get('elapsed_seconds') if packet['status'] in {'running','reviewing'} else None,
        'phase_durations': {}, 'validations': [], 'lane': None,
        'waiting_on': [f"batch {packet['batch'][:8]}"] if packet.get('batch') else [],
        'failure_reason': packet.get('parked_reason'), 'retry_count': max(0, attempts - 1),
        'attempts': roles.attempts(packet),
        'cost': {'estimated_usd': usd, 'unknown_attempts': (packet.get('usage_coverage') or {}).get('missing_attempts', 0),
                 'partial_attempts': 0},
        'cost_card_ids': list(packet.get('oracle_ids', [])),
    }


def with_generated_packets(staging: dict | None) -> dict | None:
    """Staging data plus one delivered template packet per class-promotion landing.

    The bulk class promotion verifies cards with generated cases and no packet,
    so the pipeline view's Delivered stage and its template count never saw
    them. Each landing reads as a delivered, model-free template packet.
    """
    if not staging:
        return staging
    from card_agent_dashboard import generated_cards
    landings = {}
    for oracle, value in sorted(generated_cards().items(), key=lambda item: item[1]['name']):
        landings.setdefault(value['closed_at'], []).append((oracle, value))
    packets = [{'id': f"class-promotion-{landed[:16].replace(':', '')}", 'status': 'released', 'stage': 'delivered',
                'kind': 'template', 'generated': True, 'set_code': None,
                'cards': [value['name'] for _, value in members], 'oracle_ids': [oracle for oracle, _ in members],
                'admitted_at': landed, 'delivered_at': landed, 'attempts': 0, 'model': None,
                'usage': {'estimated_usd': 0.0, 'input_tokens': 0, 'output_tokens': 0}}
               for landed, members in sorted(landings.items())]
    return {**staging, 'packets': [*staging.get('packets', []), *packets]}


def packet_sets(packet):
    """Every set a packet's cards update; a reader that predates per-card sets names only the packet's."""
    return sorted({code for code in card_sets(packet) if code})


def card_sets(packet):
    """Each card's set, in card order."""
    names = packet.get('card_sets')
    if isinstance(names, list) and len(names) == len(packet.get('oracle_ids', [])):
        return names
    return [packet.get('set_code')] * len(packet.get('oracle_ids', []))


def new_card(oracle, name, set_code):
    """A card the legacy snapshot does not list: nothing but its identity yet."""
    return {'id': oracle, 'name': name, 'sets': [set_code] if set_code else [], 'jobs': [],
            'inventory_status': None, 'phase': 'Unscheduled', 'job_id': None, 'closed_at': None,
            'closure_seconds': None, 'age_seconds': None, 'shared_batch': False,
            'cost': {'estimated_usd': None, 'unknown_attempts': 0, 'partial_attempts': 0}}


def overlay(data: dict | None, staging: dict | None) -> dict | None:
    """A copy of the legacy snapshot with staging's current work folded in."""
    if not data or not staging:
        return data
    result = copy.deepcopy(data)
    now = stamp(result.get('read_at')) or stamp(staging.get('read_at')) or 0
    batches = {batch['id']: batch for batch in staging.get('batches', [])}
    cards = {card['id']: card for card in result.get('cards', [])}
    jobs = {job['id']: job for job in result.get('jobs', [])}
    daily = {entry['day']: entry['cards'] for entry in result.get('daily', [])}
    editors, editor_models, staging_usd = [], {}, 0.0
    inherited = {'input_tokens': 0, 'output_tokens': 0, 'attempts': 0}
    # A card's staging spend includes superseded and parked attempts on it.
    spend = {}
    for packet in staging.get('packets', []):
        usd = (packet.get('usage') or {}).get('estimated_usd')
        if usd is not None and packet.get('oracle_ids'):
            for oracle in packet['oracle_ids']:
                spend[oracle] = spend.get(oracle, 0.0) + usd / len(packet['oracle_ids'])
    # Newest first: a successor supersedes what its predecessor said about a card. The delivered packets past
    # the reader's detail limit are older than every detailed one.
    for packet in [*staging.get('packets', []), *staging.get('delivered_packets', [])]:
        usage = packet.get('usage') or {}
        if usage.get('estimated_usd') is not None:
            staging_usd += usage['estimated_usd']
            # A packet's attempts ran different models (its editor, then its
            # reviewer). A reader that predates the split names only the
            # current attempt's model. An empty split is a template packet's
            # no-model editor: it has no model to charge, not an unnamed one.
            for item in (packet['usage_models'] if 'usage_models' in packet
                         else [{**usage, 'model': packet.get('model')}]):
                if item.get('inherited'):
                    # A forked session's parent total: its parent attempt already counts it.
                    inherited['attempts'] += 1
                    for key in ('input_tokens', 'output_tokens'):
                        inherited[key] += item.get(key, 0) or 0
                    continue
                group = editor_models.setdefault(item.get('model') or roles.UNRECORDED,
                                                 {'estimated_usd': 0.0, 'input_tokens': 0, 'output_tokens': 0})
                for key in group:
                    group[key] += item.get(key, 0) or 0
        phase = packet_phase(packet, batches)
        if phase is None:
            continue
        jobs[packet['id']] = job_record(packet, phase, now)
        for name, oracle, code in zip(packet.get('cards', []), packet.get('oracle_ids', []), card_sets(packet)):
            # The legacy snapshot lists only verified or legacy-assigned cards, so a staging card
            # may be new here; list it rather than lose its delivery.
            card = cards.setdefault(oracle, new_card(oracle, name, code))
            # The inventory reads a delivered card as verified, which the legacy pass calls Baseline;
            # staging's own record of the delivery wins over that.
            if card.get('route') == 'staging' or card['phase'] == 'Closed':
                continue
            job = jobs[packet['id']]
            prior = card.get('cost') or {}
            known = prior.get('estimated_usd')
            card.update(phase=phase, job_id=packet['id'], route='staging', shared_batch=len(packet['oracle_ids']) > 1,
                        jobs=sorted(set(card.get('jobs', [])) | {packet['id']}),
                        age_seconds=job['age_seconds'], closed_at=job['closed_at'], closure_seconds=job['closure_seconds'],
                        cost={'estimated_usd': (known or 0) + spend[oracle] if oracle in spend else known,
                              'unknown_attempts': prior.get('unknown_attempts', 0),
                              'partial_attempts': prior.get('partial_attempts', 0)})
            if phase == 'Closed' and job['closed_at']:
                day = job['closed_at'][:10]
                daily[day] = daily.get(day, 0) + 1
        if packet['status'] in {'running', 'reviewing'}:
            reviewing = packet['status'] == 'reviewing'
            # A foundation packet's review is native from its start, before the runner records its stage,
            # unless a checked retry sent it to a metered model reviewer.
            stage = ('native-foundation-review' if packet.get('editor_profile') == 'sol-foundation-edit'
                     and not packet.get('model_repair') else packet.get('stage'))
            native = reviewing and stage in NATIVE_REVIEW_ROLES
            editors.append({'id': f"staging-{'reviewer' if reviewing else 'editor'}-{packet['id']}",
                            'kind': 'staging-reviewer' if reviewing else 'staging-editor',
                            'role': (NATIVE_REVIEW_ROLES[stage] if native else
                                     'Packet reviewer-editor' if reviewing else
                                     roles.EDITOR_ROLES.get(packet.get('editor_profile'), 'Editor')),
                            'subject': ', '.join(packet.get('cards', [])) or packet['id'],
                            'model': None if native else packet.get('model'),
                            'effort': None if native else packet.get('reasoning_effort'),
                            'no_model': native,
                            'worker': packet.get('host') or 'ralph',
                            'started_at': packet.get('started_at'),
                            'stage': packet.get('stage') or 'editing', 'job': packet['id'], 'route': 'staging'})
    # Cards the bulk class promotion verified with generated cases were delivered to main without a
    # packet; they count as integrated when their cases landed, at no model cost.
    from card_agent_dashboard import generated_cards
    for oracle, value in generated_cards().items():
        card = cards.setdefault(oracle, new_card(oracle, value['name'], None))
        if card.get('route') == 'staging' or card['phase'] == 'Closed':
            continue
        card.update(phase='Closed', route='generated', closed_at=value['closed_at'], closure_seconds=None,
                    age_seconds=None, shared_batch=True,
                    sets=sorted(set(card.get('sets') or []) | value['sets']),
                    cost={'estimated_usd': 0.0, 'unknown_attempts': 0, 'partial_attempts': 0})
        day = value['closed_at'][:10]
        daily[day] = daily.get(day, 0) + 1
    result['cards'] = list(cards.values())
    result['jobs'] = list(jobs.values())
    # Put active packet reviewers ahead of Luna builders in Running now.
    editors.sort(key=lambda item: (item['kind'] != 'staging-reviewer', item['started_at'] or '', item['id']))
    result['executions'] = editors + list(result.get('executions', []))
    result['daily'] = [{'day': day, 'cards': count} for day, count in sorted(daily.items())]
    # Each staging role with the model it ran, next to the earlier route's roles.
    staged_roles = roles.summarize(staging.get('packets', []), now)
    result['worker_metrics'] = [
        *({key: row[key] for key in ('role', 'model', 'effort', 'route', 'attempts', 'failed', 'active', 'n', 'p50',
                                     'p95', 'total')} for row in staged_roles),
        *result.get('worker_metrics', [])]
    cost = result.get('cost')
    if cost is not None:
        integration = (staging.get('integration_cost') or {}).get('estimated_usd') or 0.0
        models = {model['model']: dict(model) for model in cost.get('models', [])}
        for name, value in editor_models.items():
            group = models.setdefault(name, {'model': name, 'estimated_usd': 0.0, 'input_tokens': 0, 'output_tokens': 0})
            for key in ('estimated_usd', 'input_tokens', 'output_tokens'):
                group[key] = (group.get(key) or 0) + value[key]
        integration_models = (staging.get('integration_cost') or {}).get('models')
        if integration_models is None and integration:
            integration_models = [{'model': INTEGRATOR_MODEL, 'estimated_usd': integration,
                                   'input_tokens': 0, 'output_tokens': 0}]
        for value in integration_models or []:
            name = value.get('model') or INTEGRATOR_MODEL
            group = models.setdefault(name, {'model': name, 'estimated_usd': 0.0,
                                            'input_tokens': 0, 'output_tokens': 0})
            for key in ('estimated_usd', 'input_tokens', 'output_tokens'):
                group[key] = (group.get(key) or 0) + value.get(key, 0)
        for model in models.values():
            # Tokens no price covers are unpriced, not free.
            model['unpriced'] = bool(model.get('input_tokens') and not model.get('estimated_usd'))
        cost['models'] = sorted(models.values(), key=lambda model: model['model'])
        cost['estimated_usd'] = (cost.get('estimated_usd') or 0) + staging_usd + integration
        cost['staging'] = {'editors_usd': round(staging_usd, 6), 'integration_usd': round(integration, 6),
                           'integration_sessions': (staging.get('integration_cost') or {}).get('sessions', 0)}
        cost['inherited'] = inherited
        integrators = {}
        for value in integration_models or []:
            name = value.get('model') or INTEGRATOR_MODEL
            row = integrators.setdefault(name, {'role': 'Integrator', 'model': name, 'effort': None, 'attempts': None,
                                                'route': 'staging',
                                                'estimated_usd': 0.0, 'input_tokens': 0, 'output_tokens': 0})
            for key in ('estimated_usd', 'input_tokens', 'output_tokens'):
                row[key] += value.get(key, 0) or 0
        cost['roles'] = [*staged_roles, *integrators.values(), *cost.get('roles', [])]
    # Staging has now claimed everything it delivered or is working on, so what publication says is verified
    # can be applied to the rest. It has to run here, after that claim: applied in the legacy pass it marked
    # delivered cards Baseline, the loop above skips a Baseline card, and 488 of them silently lost their
    # delivered phase, their closure time and their day in the integrated-per-day count (2026-09-21).
    from card_agent_dashboard import published_oracles
    published = published_oracles()
    for card in cards.values():
        if card.get('route') != 'staging' and card['phase'] not in ('Closed', 'Baseline') and card['id'] in published:
            card.update(phase='Baseline', closed_at=None, closure_seconds=None, age_seconds=None)
    # The overlaid view is the staging pipeline's. The notes describe that view, not the retired route's.
    result['notes'] = [
        'Integrated means a settled batch delivered the card to main. It does not mean production deployment.',
        'A card takes its stage from its packet: queued, editing, waiting for review, reviewing, waiting for a '
        'batch, integrating, delivered. Cards are deduplicated by Oracle identity.',
        '"In stage" is the time since the packet last changed stage. Lead time is admission to delivery and '
        'includes every wait and retry.',
        'Cards the retired pre-staging route left unfinished are inventory ("Legacy hold"), not live work. '
        'Baseline cards were already verified or historically delivered and are not new integrations.',
        'Costs are API list-price equivalents, not subscription charges. Each attempt is charged to the model '
        'that ran it and split evenly across its packet\'s cards. Failed and retried attempts are included; '
        'attempts without recorded usage are excluded, not counted as zero. A template packet\'s editor '
        'generates its cases without a model, so it costs nothing and is not missing usage. A foundation '
        'packet is edited by Sol and reviewed without a model: only its deterministic checks run.',
        'A draft continuation forks its parent\'s model session. The fork\'s record starts with the parent\'s '
        'total, which the parent attempt already counts, so it is listed apart and not counted again.',
        'Integration spend is each integrator turn\'s reported cost, counted once per retained session.',
    ]
    return result
