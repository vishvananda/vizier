"""Durable worker-side resource intents, process journals and checked releases."""

from contextlib import contextmanager
import json
import os
from pathlib import Path
import platform
import uuid

from card_agent_integrator_resources import CONTRACT
from card_agent_process import OperationalFailure, defer_stop, journal_groups, observe_groups, stop_requested
from workflow_test_lane import binding
from card_agent_paths import ROOT

REQUEST_FIELDS = ('batch', 'round', 'head', 'target', 'manifest_digest', 'manifest')


def request_binding(request):
    return {key: request[key] for key in REQUEST_FIELDS}


class CapacityHeld(Exception):
    def __init__(self, resource):
        self.resource = resource
        super().__init__(resource['reason'])


def save(path, value):
    path.parent.mkdir(parents=True, exist_ok=True)
    temporary = path.with_name(path.name + '.tmp')
    with temporary.open('w') as stream:
        json.dump(value, stream, indent=2)
        stream.write('\n')
        stream.flush()
        os.fsync(stream.fileno())
    os.replace(temporary, path)
    parent = os.open(path.parent, os.O_RDONLY)
    try:
        os.fsync(parent)
    finally:
        os.close(parent)


def call(config, verb, value, *, remote_authority):
    if remote_authority:
        from card_agent_optimistic_integrator_worker import remote
        return remote(config, 'resource-' + verb, stdin=json.dumps(value))
    import card_agent_integrator_resources as resources
    return {'acquire': resources.acquire, 'check': resources.require_parent,
            'release': resources.release}[verb](config, value)


def recovery_instructions(phase, path):
    """What an operator runs for a record this worker may not release on its own."""
    command = ('python3 scripts/card-agent-optimistic-integrator-local.py recover --config WORKER_CONFIG '
               f'--record {path}')
    if phase == 'running':
        return (f"the wrapper that owns this record did not finish; once it is dead, on the owning host run "
                f"{command} from the record's exact executor pin or any descendant of it, then again with "
                "--apply --reason TEXT")
    return (f"on the owning host run {command} from the record's exact clean executor pin, then again with "
            "--apply")


def recover_finished(config, path, *, remote_authority=True):
    """A lost release response replays the identical proof, never a new token."""
    if not path.exists():
        return None
    state = json.loads(path.read_text())
    if state['phase'] == 'finished':
        call(config, 'release', {'resource': state['resource'], 'quiescence': state['quiescence']},
             remote_authority=remote_authority)
        state['phase'] = 'released'
        save(path, state)
    if state['phase'] in ('running', 'retained'):
        return {'status': 'held', 'reason': 'prior local process ownership needs checked recovery: '
                + recovery_instructions(state['phase'], path), 'phase': state['phase'], 'record': str(path)}
    return None


@contextmanager
def owned(config, request, path, *, stage='integrator', remote_authority=True, model=None):
    """Call under the worker/preflight lock; capacity holds create no attempt.

    `model` names what the reservation is for in the ledger; it defaults to
    the worker's configured model and a coordinator turn without a model
    names itself instead.
    """
    path = Path(path)
    held = recover_finished(config, path, remote_authority=remote_authority)
    if held:
        yield held
        return
    if stop := stop_requested():
        # A stopping worker reserves nothing more; the round waits for its restart.
        yield {'status': 'held', 'reason': 'stop requested; no new integration reservation', 'stop': stop,
               'record': str(path)}
        return
    state = json.loads(path.read_text()) if path.exists() else None
    selected = request_binding(request)
    if state is None or state['phase'] == 'released':
        tools = binding(ROOT)
        if not tools['clean_inputs']:
            raise ValueError('integrator reservation requires committed workflow inputs')
        intent = {'contract': CONTRACT, 'token': 'integrator-' + uuid.uuid4().hex,
                  'stage': stage, 'request': selected, 'host': platform.node(),
                  'executor': tools['commit'], 'tooling_input_digest': tools['input_digest'],
                  'backend': config.get('backend', 'codex'),
                  'model': model or config.get('model', 'gpt-6-astra')}
        state = {'phase': 'intended', 'intent': intent}
        # Persist before SSH: an interrupted response leaves this same nonce.
        save(path, state)
    if state['intent']['request'] != selected or state['intent']['stage'] != stage:
        raise ValueError('retained resource intent belongs to another request; preserve it for recovery')
    from card_agent_integrator_recovery import process_identity
    owner = process_identity()  # Refuse unavailable host identity before allocating capacity.
    resource = call(config, 'acquire', state['intent'], remote_authority=remote_authority)
    if resource['status'] == 'held':
        yield {**resource, 'record': str(path)}
        return
    if resource['status'] not in ('reserved', 'unmetered') or resource.get('intent') != state['intent']:
        raise ValueError('resource coordinator returned a different integration intent')
    state.update(phase='running', resource=resource, owner_process=owner)
    save(path, state)
    journal = path.with_suffix('.groups.jsonl')
    def event(value):
        with journal.open('a') as stream:
            stream.write(json.dumps({'token': state['intent']['token'], **value}) + '\n')
            stream.flush()
            os.fsync(stream.fileno())
    error = None
    with observe_groups() as observations, journal_groups(event):
        try:
            yield resource
        except BaseException as caught:
            error = caught
            raise
        finally:
            with defer_stop():
                # A stop (SIGTERM or SIGINT) ends the turn with the same final census as any other
                # end, and the record stays retained for checked recovery: the turn did not finish,
                # whatever the interrupting error was, and the supervisor may still be killing.
                stop = stop_requested()
                uncertain = (isinstance(error, (OperationalFailure, KeyboardInterrupt, SystemExit, OSError))
                             or stop is not None or any(not item['stopped'] for item in observations))
                proof = {'stopped': not uncertain, 'evidence': json.dumps({
                    'host': platform.node(), 'groups': observations, 'no_bounded_child_started': not observations,
                    'journal': str(journal), 'error': str(error) if error else None, 'stop_requested': stop},
                    sort_keys=True)}
                state.update(phase='retained' if uncertain else 'finished', quiescence=proof)
                save(path, state)
                if not uncertain:
                    recover_finished(config, path, remote_authority=remote_authority)


def require_parent(config, request, *, remote_authority):
    resource = request['integration_resource']
    if resource['intent']['request'] != request_binding(request):
        raise ValueError('in-turn preflight must share its exact request reservation')
    return call(config, 'check', resource, remote_authority=remote_authority)
