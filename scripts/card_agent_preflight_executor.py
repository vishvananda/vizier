"""Worker-owned preflight execution endpoint; the model can run, not sign.

The worker starts this endpoint with a fixed request, tree, tool revision and
output location. Successful evidence is signed only after those actual checks
and all their owned subprocesses finish. Private keys never cross this socket.
"""

from contextlib import contextmanager
from contextvars import copy_context
import copy
import hmac
import json
import os
from pathlib import Path
import secrets
import socket
import socketserver
import tempfile
import threading
import uuid

import card_agent_integrator_attestation as attestation
import card_agent_integrator_preflight as preflight
import card_agent_integrator_lease as lease
import card_agent_preflight_bundle as bundle
import card_agent_reports as reports
import card_agent_preflight_report_rebinding as rebinding
from card_agent_process import observe_groups


CONTRACT = 'card-integrator-preflight-executor-v1'


class Executor:
    def __init__(self, config, request, root, output_parent, producer, private, observed=None):
        self.config, self.request, self.root = config, request, root
        self.output_parent, self.producer, self.private = output_parent, producer, private
        self.completed = []
        self.prepared = []
        # The process groups this executor ran, the pre-turn narrow's included (`observed`): a full attempt adopts a
        # retained normalization stage only from among them, and narrow normalizes the tree first (2026-10-16).
        self.observed = list(observed or [])

    def narrow(self, report):
        """The model's narrow checks, run here so the normalization narrow commits is this executor's own."""
        with observe_groups() as observed:
            result = preflight.narrow(self.root, self.output_parent, request=self.request, report=report,
                                      live=preflight.live_context(self.config, self.request, remote_authority=True),
                                      owned_groups=list(self.observed))
        self.observed.extend(observed)
        return result

    def final(self, report):
        result = preflight.final(self.config, self.request, self.root, report, self.output_parent,
                                 remote_authority=True)
        if result['status'] == 'passed':
            for completed in reversed(self.completed):
                proof = completed['producer_evidence']
                if proof['attestation'] == result['attestation']:
                    try:
                        self.require_completed(completed, result['binding'])
                    except (ValueError, OSError, KeyError, TypeError) as error:
                        return {**result, 'status': 'failed', 'failures': [{'check': 'producer',
                            'message': str(error) + '; run --checks full in this turn.'}]}
                    if reports.describe(Path(proof['archive']['path'])) != proof['archive']:
                        raise ValueError('retained signed preflight archive changed')
                    return {**result, 'producer_evidence': proof}
            result.update(status='failed', failures=[{'check': 'producer',
                'message': 'Run --checks full through the worker-owned executor for this exact report.'}])
        return result

    def require_completed(self, completed, binding):
        for prior, groups, environment in reversed(self.prepared):
            if prior['directory'] != completed['directory']:
                continue
            if environment != rebinding.environment_digest():
                raise ValueError('completed preflight environment changed')
            rebinding.require_prior(prior, groups, binding, self.request, self.root)
            return
        raise ValueError('completed preflight lost its executor-owned result')

    def run(self, report):
        if not isinstance(report, dict):
            raise ValueError('preflight executor needs a report object')
        report = attestation.without_attestation(report)
        for prior, groups, environment in reversed(self.prepared):
            try:
                if environment != rebinding.environment_digest():
                    continue
                binding = preflight.check_report(self.config, self.request, self.root, report,
                                                 remote_authority=True)
                if prior['report'] == report:
                    rebinding.require_prior(prior, groups, binding, self.request, self.root)
                    result = prior
                else:
                    result = rebinding.rebind(prior, groups, report, binding, self.request,
                                             self.root, self.output_parent)
            except (ValueError, OSError, KeyError, TypeError):
                continue
            if result is not prior:
                self.remember(result, groups)
            for completed in reversed(self.completed):
                if completed['directory'] != result['directory']:
                    continue
                archive = completed['producer_evidence']['archive']
                try:
                    if reports.describe(Path(archive['path'])) == archive:
                        return {**copy.deepcopy(completed), 'reused_completed_preflight': True}
                except (ValueError, OSError):
                    pass  # Regenerate transport from the retained owned result.
            return self.export(result, groups)
        # Every attempt's owned groups, a failed attempt's included: a later attempt adopts a retained
        # normalization stage (`card_agent_normalization_reuse`) only from among them, and its receipt then
        # records the command that ran in the earlier one.
        with observe_groups() as observed:
            result = preflight.full(self.config, self.request, self.root, report, self.output_parent,
                                    remote_authority=True, owned_groups=list(self.observed))
        self.observed.extend(observed)
        groups = list(self.observed)
        if result['status'] != 'passed':
            return result
        self.remember(result, groups)
        return self.export(result, groups)

    def remember(self, result, groups):
        self.prepared.append((copy.deepcopy(result), copy.deepcopy(groups), rebinding.environment_digest()))

    def export(self, result, groups):
        directory = Path(result['directory'])
        proof = bundle.create(directory / 'result.json', self.request, self.root, result['report'],
                              self.producer, self.private, groups,
                              directory / ('completed-preflight-' + uuid.uuid4().hex + '.tar'))
        lease.save(directory / 'producer-evidence.json', proof)
        result = {**result, 'producer_evidence': proof}
        self.completed.append(copy.deepcopy(result))
        return result


class Handler(socketserver.StreamRequestHandler):
    def handle(self):
        try:
            value = json.loads(self.rfile.readline())
            if (not isinstance(value, dict) or set(value) != {'token', 'report', 'checks'}
                    or not isinstance(value['token'], str)
                    or value['checks'] not in ('full', 'final', 'narrow')
                    or not hmac.compare_digest(value['token'], self.server.access_token)):
                raise ValueError('preflight endpoint accepts only its report and access token')
            operation = {'full': self.server.executor.run, 'final': self.server.executor.final,
                         'narrow': self.server.executor.narrow}[value['checks']]
            reply = {'result': operation(value['report'])}
        except Exception as error:
            reply = {'error': {'type': type(error).__name__, 'message': str(error)}}
        try:
            self.wfile.write(json.dumps(reply).encode() + b'\n')
        except (BrokenPipeError, ConnectionResetError):
            # The model/tool may disconnect; the completed archive is durable.
            pass


@contextmanager
def serve(executor):
    # A short private pathname also fits macOS's Unix-domain socket limit.
    with tempfile.TemporaryDirectory(prefix='vz-preflight-', dir='/tmp') as directory:
        path = str(Path(directory).resolve() / 'executor.sock')
        with socketserver.UnixStreamServer(path, Handler) as server:
            os.chmod(path, 0o600)
            server.access_token = secrets.token_hex(32)
            server.executor = executor
            # Carry the worker's resource journal into the execution thread.
            context = copy_context()
            thread = threading.Thread(target=context.run, args=(server.serve_forever,),
                                      kwargs={'poll_interval': 0.1}, name='preflight-executor')
            thread.start()
            try:
                yield {'contract': CONTRACT, 'socket': path, 'token': server.access_token}
            finally:
                # Finish/reap owned work before releasing the turn reservation.
                server.shutdown()
                thread.join()


def call(endpoint, report, *, checks='full'):
    if (not isinstance(endpoint, dict) or set(endpoint) != {'contract', 'socket', 'token'}
            or endpoint['contract'] != CONTRACT or not Path(endpoint['socket']).is_absolute()):
        raise ValueError('unknown preflight executor endpoint')
    with socket.socket(socket.AF_UNIX, socket.SOCK_STREAM) as connection:
        connection.connect(endpoint['socket'])
        with connection.makefile('rwb') as stream:
            stream.write(json.dumps({'token': endpoint['token'], 'report': report, 'checks': checks}).encode() + b'\n')
            stream.flush()
            value = json.loads(stream.readline())
    if 'error' in value:
        raise ValueError('preflight executor: ' + value['error']['message'])
    return value['result']
