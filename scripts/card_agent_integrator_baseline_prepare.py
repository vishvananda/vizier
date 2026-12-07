"""Prepare the target's isolated baseline child under its live integration owner."""

from contextlib import ExitStack, redirect_stdout
import json
from pathlib import Path
import subprocess
import uuid

import card_agent_integrator_baseline as baseline
import card_agent_integrator_preflight as preflight
import card_agent_reports as reports
from card_agent_integrator_lease import CapacityHeld, owned, require_parent
from card_agent_resources import exclusive_check_lock


def run(config, request, root, _report, output_parent, *, remote_authority=False):
    parent = Path(output_parent).resolve()
    if parent.is_relative_to(root.resolve()):
        raise ValueError('target repair evidence must be outside the card worktree')
    parent.mkdir(parents=True, exist_ok=True)
    directory = parent / ('target-baseline-' + uuid.uuid4().hex)
    log_path = parent / (directory.name + '.log')
    value = {'contract': preflight.CONTRACT, 'check': 'target-baseline', 'submitted': False,
             'validated': False, 'directory': str(directory)}
    try:
        with log_path.open('x') as log, redirect_stdout(log), exclusive_check_lock(parent / 'preflight.lock'), ExitStack() as stack:
            live = preflight.authority(config, request, remote_authority)
            preflight.current_target(request, live)
            if request.get('integration_resource'):
                resource = require_parent(config, request, remote_authority=remote_authority)
            else:
                resource = stack.enter_context(owned(config, request, parent / 'baseline-resource.json',
                    stage='preflight', remote_authority=remote_authority))
            if resource['status'] == 'held':
                raise CapacityHeld(resource)
            value['resource'] = resource
            proof = baseline.prepare(root, request['target'], directory)
            value.update(proposal_commit=proof['commit'], proposal=str(directory / 'prepared.json'),
                         worktree=str(directory / 'source'), changes=proof['changes'])
            preflight.current_target(request, preflight.authority(config, request, remote_authority))
            value.update(status='prepared', failures=[], next_action=
                'Retain this separate baseline child and its complete probe evidence. It still requires '
                'the full engine gate on this exact child and independent semantic review before the '
                'trusted coordinator may publish it. Keep the card worktree and immutable request unchanged.')
    except preflight.MainAdvanced as error:
        value.update(preflight.continuation(error))
    except CapacityHeld as error:
        value.update(status='held', failures=[], resource=error.resource,
                     next_action='Retain work and retry after shared capacity or owned-process recovery is available.')
    except (ValueError, RuntimeError, OSError, subprocess.SubprocessError) as error:
        value.update(status='failed', failures=[{'check': 'target-baseline', 'message': str(error)}],
                     next_action='Read the retained target diagnostic. Repair the reported cause within this turn; '
                                 'this operation cannot waive an immutable-target mismatch or alter command traces.')
    value['logs'] = [reports.describe(path) for path in [log_path, *sorted(directory.rglob('*.log'))] if path.is_file()]
    (parent / (directory.name + '.result.json')).write_text(json.dumps(value, indent=2) + '\n')
    return value
