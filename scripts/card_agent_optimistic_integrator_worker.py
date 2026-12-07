"""Run the staging integrator with a deployment-selected model and host.

The trusted unit next to the staging database decides what happens; this
worker only asks it for the next request over SSH. An integration request
runs the integrator agent in a local worktree of the published refs, resumes
the same session with every rejection or failure, pushes the commit back and
submits the report. Packet review already happened before integration.
The worker never writes the staging database itself.
"""

from contextlib import contextmanager
import hashlib
import json
import os
from pathlib import Path
import re
import shlex
import subprocess
import sys
import time

import card_agent_backend as backend
import card_agent_profiles as profiles
import card_agent_integrator_session as sessions
from card_agent_process import OperationalFailure, bounded_run, flock, observe_groups, stop_requested, stop_signals
from card_agent_sandbox import require_sandbox, tool_path
from card_agent_process import git
from card_agent_paths import ROOT

PROMPT = ROOT / 'scripts' / 'card-agent-consolidation-prompt-v2.txt'
REF = 'refs/vizier/integration'
REQUIRED = ('ssh', 'remote_executor', 'remote_config', 'remote_repo', 'remote_database', 'state_dir')
DEFAULTS = {'backend': 'codex', 'model': 'gpt-6.1-sol', 'effort': 'high', 'timeout_seconds': 7200,
            'attempts_per_round': 3, 'interval_seconds': 120, 'roles': ['integrate'],
            'execution_mode': 'sandboxed', 'adopt_preflight': False,
            'discovery_intake': None, 'discovery_max_fixes': 4}
ROLES = ('integrate',)
MODEL_ENVIRONMENT = {'PATH', 'HOME', 'TMPDIR', 'LANG', 'CARGO_HOME', 'RUSTUP_HOME',
                     'CARGO_BUILD_JOBS', 'CARGO_INCREMENTAL', 'VIZIER_CARD_BUILD_JOBS',
                     'VIZIER_RUST_TEST_JOBS', *backend.PASSTHROUGH_ENVIRONMENT}
IDENTITY = ('-c', 'user.name=Vizier Card Integrator', '-c', 'user.email=card-agent@vizier.invalid')
# The longest model turn a deployment may set: a whole-backlog batch's turn runs up to twelve hours (owner,
# 2026-10-21; it was six).
MAX_TURN_SECONDS = 12 * 3600


def configuration(value):
    if not isinstance(value, dict) or set(value) - set(REQUIRED) - set(DEFAULTS) or not set(REQUIRED) <= set(value):
        raise ValueError('integrator worker config needs exactly ' + ', '.join(REQUIRED) + ' plus optional settings')
    config = {**DEFAULTS, **value}
    if config['discovery_intake'] is not None and (
            not isinstance(config['discovery_intake'], str) or not config['discovery_intake'].startswith('/')
            or config['execution_mode'] != 'trusted-integrator'):
        raise ValueError('discovery intake requires an absolute path on a trusted integrator host')
    if type(config['discovery_max_fixes']) is not int or not 1 <= config['discovery_max_fixes'] <= 16:
        raise ValueError('discovery_max_fixes must be an integer in [1,16]')
    if type(config['adopt_preflight']) is not bool or (config['adopt_preflight']
            and config['execution_mode'] != 'trusted-integrator'):
        raise ValueError('preflight adoption requires the trusted integration worker')
    if not isinstance(config['ssh'], str) or not re.fullmatch(r'[A-Za-z0-9][A-Za-z0-9_.@-]{0,200}', config['ssh']):
        raise ValueError('integrator worker needs a named SSH host')
    for key in REQUIRED[1:]:
        if not isinstance(config[key], str) or not config[key].startswith('/'):
            raise ValueError(f'integrator worker {key} must be an absolute path')
    if config['backend'] not in profiles.BACKENDS:
        raise ValueError('integrator worker backend is not a supported backend')
    if not profiles.valid_model(config['model']) or config['effort'] not in profiles.EFFORTS:
        raise ValueError('integrator worker model or reasoning effort is invalid')
    if config['execution_mode'] not in ('sandboxed', 'trusted-integrator'):
        raise ValueError('integrator execution_mode is sandboxed or trusted-integrator')
    roles = config['roles']
    if config['execution_mode'] == 'trusted-integrator' and roles != ['integrate']:
        raise ValueError('trusted-integrator requires the integration role only')
    if not isinstance(roles, list) or not roles or len(set(roles)) != len(roles) or not set(roles) <= set(ROLES):
        raise ValueError('integrator worker roles are a non-empty subset of ' + ', '.join(ROLES))
    for key, (low, high) in {'timeout_seconds': (600, MAX_TURN_SECONDS), 'attempts_per_round': (1, 6),
                             'interval_seconds': (10, 3600)}.items():
        if type(config[key]) is not int or not low <= config[key] <= high:
            raise ValueError(f'integrator worker {key} must be an integer in [{low}, {high}]')
    return config


def succeeds(cwd, *args):
    return subprocess.run(('git', *args), cwd=cwd, stdout=subprocess.DEVNULL,
                          stderr=subprocess.DEVNULL).returncode == 0


# The worker may also run on the unit's own host, where no SSH hop is needed.
LOCAL = 'local'


def remote_url(config):
    return config['remote_repo'] if config['ssh'] == LOCAL else f"ssh://{config['ssh']}{config['remote_repo']}"


def ssh(config, program, *arguments, stdin=None, timeout=180):
    argv = ['python3', f"{config['remote_executor']}/scripts/{program}", *arguments]
    if config['ssh'] != LOCAL:
        argv = ['ssh', '-o', 'BatchMode=yes', '-o', 'ConnectTimeout=10', config['ssh'], shlex.join(argv)]
    result = subprocess.run(argv, input=stdin, text=True, capture_output=True, timeout=timeout)
    if result.returncode:
        raise RuntimeError(f'remote {program} {arguments[:3]} failed: {result.stderr[-2000:]}')
    return json.loads(result.stdout)


def remote(config, *arguments, stdin=None, timeout=180):
    return ssh(config, 'card-agent-optimistic-integrator.py', '--config', config['remote_config'],
               *arguments, stdin=stdin, timeout=timeout)


# A submission seals the batch after publication validation of the worker's report, which recomputes every
# reused narrow stage's claim from the commits; batch 4a04ac50 (2026-10-11) reused five stages and the worker's
# 180 s limit killed the submit mid-validation on every retry, so the round could never seal.
SUBMIT_TIMEOUT_SECONDS = 1800
# `next` returns the open request with its whole manifest, every packet's job and candidate.
NEXT_TIMEOUT_SECONDS = 600
# `preflight-context` repeats the handoff's proof of every frozen candidate (its bundle, review history and
# certification), seconds a packet; a whole-backlog batch of 128 took longer than the 180 s every other call has.
CONTEXT_TIMEOUT_SECONDS = 180
CONTEXT_TIMEOUT_PER_PACKET_SECONDS = 20


def context_timeout(request):
    """How long `preflight-context` may take for this request: the base, and more for every frozen packet."""
    packets = (request.get('manifest') or {}).get('packets') or ()
    return CONTEXT_TIMEOUT_SECONDS + CONTEXT_TIMEOUT_PER_PACKET_SECONDS * len(packets)


def repository(config):
    """A private clone keeps the agent's commits away from the operator's checkout."""
    repo = Path(config['state_dir']) / 'repo'
    if not (repo / '.git').is_dir():
        repo.parent.mkdir(parents=True, exist_ok=True)
        subprocess.run(('git', 'clone', '--quiet', '--no-checkout', str(ROOT), str(repo)), check=True)
    return repo


def fetch(config, repo, batch):
    git(repo, 'fetch', '--quiet', remote_url(config), f'+{REF}/{batch}/*:{REF}/{batch}/*')


def worktree(repo, directory, head):
    """Keep the agent's local state across rounds unless the unit moved elsewhere."""
    path = directory / 'worktree'
    if not path.exists():
        git(repo, 'worktree', 'add', '--quiet', '--detach', str(path), head)
    elif not succeeds(path, 'merge-base', '--is-ancestor', head, 'HEAD'):
        if succeeds(path, 'rev-parse', '-q', '--verify', 'MERGE_HEAD'):
            git(path, 'merge', '--abort')
        git(path, 'checkout', '--quiet', '--force', '--detach', head)
        git(path, 'clean', '-fdq')
    return path


def thread(directory, selected_backend):
    value = sessions.read(directory, selected_backend)
    return value['thread_id'] if value else None


def task(request, *, full):
    manifest = request['manifest']
    value = {key: request[key] for key in ('batch', 'round', 'cause', 'head', 'target', 'candidates',
                                           'manifest_digest', 'feedback')}
    if full or request.get('handoff') or any(key in manifest for key in ('scope_amendment', 'target_reconciliation',
                                                                          'packet_drop')):
        # A resumed provider may know an older batch, including when startup
        # saved its session before an interruption. Supply the new authority.
        value['manifest'] = manifest
    else:
        value['obligations'] = manifest['obligations']
        value['overlap_keys'] = sorted(manifest['overlaps'])
    if request.get('preflight'):
        value['preflight'] = request['preflight']
    if request.get('handoff'):
        value['handoff'] = request['handoff']
    if request.get('preparation'):
        value['preparation'] = request['preparation']
    if request.get('initial_merge'):
        value['initial_merge'] = request['initial_merge']
    if request.get('initial_checks'):
        value['initial_checks'] = request['initial_checks']
    if request.get('discovery_intake'):
        value['discovery_intake'] = request['discovery_intake']
    return value


REPAIR_SELF_REVIEW = (
    'Before editing, use each reported counterexample to identify the defect, but validate any '
    'suggested repair against Oracle text and the engine contract; the suggestion is not the '
    'specification. Recheck adjacent serialized boundaries, object lifecycles, optional choices, '
    'repeated activations and retained payment restrictions, and add focused coverage in this turn '
    'when the packet evidence did not exercise the shared behavior.\n'
)


def prompt(request, resumed, correction=None, *, selected='claude'):
    """The turn's prompt; a Codex turn is first told how to wait for a long command."""
    return (('' if profiles.uses_claude_harness(selected) else backend.CODEX_WAIT_GUIDANCE)
            + turn_prompt(request, resumed, correction))


def turn_prompt(request, resumed, correction=None):
    if correction:
        return (correction + '\n' + REPAIR_SELF_REVIEW
                + 'Fix it, commit, and reply with only the report JSON.\nTASK\n'
                + json.dumps(task(request, full=not resumed), indent=1))
    if not resumed:
        return PROMPT.read_text() + '\nTASK\n' + json.dumps(task(request, full=True), indent=1)
    return (f"The executor returned your integration (now round {request['round']}, after "
            f"{request['cause']}):\n{request['feedback'] or 'Continue the integration.'}\n"
            + REPAIR_SELF_REVIEW
            + 'Fix the cause yourself, rerun the relevant checks, commit, and reply with only the '
            'report JSON again.\nTASK\n' + json.dumps(task(request, full=False), indent=1))


def command(config, output, thread_path, session, writable, *, environment=None, root=None):
    if profiles.uses_claude_harness(config['backend']):
        # Both harnesses give a trusted integrator the same authority; a
        # sandboxed one may additionally write its shared git directory.
        trusted = config['execution_mode'] == 'trusted-integrator'
        value = [sys.executable, str(ROOT / 'scripts' / 'card-agent-claude.py'), 'exec',
                 '--model', config['model'], '--effort', config['effort'],
                 '--mode', 'trusted' if trusted else 'workspace-write', '--backend', config['backend'],
                 '--output', str(output), '--thread', str(thread_path)]
        for path in () if trusted else writable:
            value += ['--writable', str(path)]
        return value + (['--resume', session] if session else []) + ['-']
    environment = environment or {'PATH': tool_path()}
    settings = 'shell_environment_policy.set={' + ','.join(
        key + '=' + json.dumps(value) for key, value in sorted(environment.items())) + '}'
    mode = 'danger-full-access' if config['execution_mode'] == 'trusted-integrator' else 'workspace-write'
    value = ['codex', 'exec', '--model', config['model'],
             '--config', f"model_reasoning_effort={config['effort']}",
             '--sandbox', mode, '--ignore-user-config', '--skip-git-repo-check',
             '--config', 'approval_policy="never"', '--json', '--config', backend.CODEX_WAIT_CONFIG,
             '--config', 'shell_environment_policy.inherit=none', '--config', settings,
             '--config', 'sandbox_workspace_write.writable_roots=' + json.dumps([str(p) for p in writable]),
             '--output-last-message', str(output), '--color', 'never']
    if root is not None:
        value += ['--cd', str(root)]
    return value + (['resume', session, '-'] if session else ['-'])


def model_environment(config, directory):
    result = {key: value for key, value in os.environ.items() if key in MODEL_ENVIRONMENT}
    result['PATH'] = tool_path()
    if config['execution_mode'] == 'trusted-integrator':
        from card_agent_integrator_environment import environment
        result = environment(directory, result)
    return result


def run_agent(config, directory, root, text, attempt):
    """One bounded agent turn; returns (exit code, output text, log path)."""
    if stop := stop_requested():
        raise OperationalFailure('interrupted', ['agent'], f"stop requested by {stop['signal']}; no new model turn")
    attempt.mkdir(parents=True, exist_ok=False)
    output, log = attempt / 'output.json', attempt / 'agent.log'
    (attempt / 'prompt.txt').write_text(text)
    session = thread(directory, config['backend'])
    thread_path = sessions.path(directory, config['backend'])
    thread_path.parent.mkdir(parents=True, exist_ok=True)
    common = git(root, 'rev-parse', '--path-format=absolute', '--git-common-dir')
    environment = model_environment(config, directory)
    if config['execution_mode'] == 'sandboxed':
        require_sandbox(root, 'workspace-write', backend=config['backend'])
    argv = command(config, output, thread_path, session, (Path(common),), environment=environment, root=root)
    started = time.time()
    code, failure = None, None
    observations = []
    try:
        with observe_groups() as observations, log.open('w') as stream, (attempt / 'prompt.txt').open() as source:
            code = bounded_run(argv, cwd=root, stdin=source, stdout=stream, stderr=subprocess.STDOUT,
                               text=True, env=environment, timeout=config['timeout_seconds']).returncode
        if any(not item['stopped'] for item in observations):
            raise OperationalFailure('cleanup', argv, 'owned model groups are not proven stopped; retain the turn')
    except BaseException as caught:
        failure = caught
        # A deadline is the agent's to recover from; isolation or login is not.
        if (not isinstance(caught, OperationalFailure) or caught.kind != 'timeout'
                or any(not item['stopped'] for item in observations)):
            raise
        code = 124
    finally:
        record_execution(config, directory, attempt, log, session, started, code, failure)
    return code, output.read_text() if output.is_file() else '', log


def record_execution(config, directory, attempt, log, session, started, code, failure):
    """Retain a resumable provider session even when process cleanup interrupts the turn."""
    usage = None
    metadata_error = None
    try:
        if config['backend'] == 'codex' and log.is_file():
            retained = sessions.codex_events(log, session)
            if retained['thread_id']:
                sessions.save(directory, 'codex', {'thread_id': retained['thread_id']})
            usage = retained['usage']
    except (ValueError, OSError) as error:
        metadata_error = error
    (attempt / 'execution.json').write_text(json.dumps({
        'backend': config['backend'], 'model': config['model'], 'effort': config['effort'],
        'thread_id': thread(directory, config['backend']), 'resumed': session is not None,
        'started_at': started, 'seconds': time.time() - started, 'returncode': code, 'usage': usage,
        'error': str(failure) if failure else None,
        'session_evidence_error': str(metadata_error) if metadata_error else None,
    }, indent=2))
    if metadata_error is not None and failure is None:
        raise metadata_error


def local_check(root, request, report):
    """Use the same source/report contract as seal and the in-turn tool."""
    if not isinstance(report, dict):
        return 'reply with one JSON object'
    if 'blocked' in report:
        return None if set(report) == {'blocked'} and isinstance(report['blocked'], str) and report['blocked'].strip() else \
            'a blocked reply carries only {"blocked": "reason"}'
    if 'continue_on_main' in report or 'dropped' in report:
        if 'dropped' in report:
            from card_agent_integrator_drop import check
        else:
            from card_agent_integrator_checkpoint import check
        try:
            check(root, request, report)
        except (ValueError, OSError, subprocess.SubprocessError) as error:
            return str(error)
        return None
    from card_agent_optimistic_proposal import check
    try:
        check(root, request['manifest'], report, ancestors=(request['head'],))
    except (ValueError, OSError, subprocess.CalledProcessError) as error:
        return str(error)
    return None


def integrate(config, request):
    batch, number = request['batch'], request['round']
    if request.get('preflight_adoption', False) != config.get('adopt_preflight', False):
        return {'status': 'held', 'batch': batch,
                'reason': 'worker and coordinator preflight adoption policies differ; match them before starting a turn'}
    directory = Path(config['state_dir']) / 'batches' / batch
    directory.mkdir(parents=True, exist_ok=True)
    rounds = directory / f'round-{number}'
    rounds.mkdir(exist_ok=True)
    from card_agent_integrator_lease import owned, recover_finished
    resource_path = rounds / 'turn-resource.json'
    if held := recover_finished(config, resource_path):
        return held
    if (rounds / 'ready.json').is_file() and not (rounds / 'submitted.json').is_file():
        # The agent finished and the commit was pushed; only the submit was lost.
        ready = json.loads((rounds / 'ready.json').read_text())
        return submit(config, rounds, batch, number, ready['commit'], ready['report'])
    if (rounds / 'proposed.json').is_file():
        proposed = json.loads((rounds / 'proposed.json').read_text())
        root = directory / 'worktree'
        if problem := local_check(root, request, proposed['report']):
            return {'status': 'held', 'reason': 'retained completed proposal changed: ' + problem}
        report = submission_report(config, rounds, request, root, proposed['report'])
        return publish_and_submit(config, rounds, batch, number, proposed['commit'], report,
                                  Path(config['state_dir']) / 'repo')
    channel = profiles.credential_channel(config['backend'])
    if channel and (hold := backend.capacity_hold(channel)):
        return {'status': 'held', 'reason': 'provider usage limit', 'until': hold.get('until')}
    with owned(config, request, resource_path) as resource:
        if resource['status'] == 'held':
            return resource
        return integrate_owned(config, {**request, 'integration_resource': resource}, directory, rounds)


def initial_merge(request, root, rounds):
    """Merge the batch's candidates mechanically before a round's first attempt.

    Only a clean worktree that has not spent an attempt is touched, and a fault
    leaves the worktree exactly as the model used to receive it.
    """
    if any(rounds.glob('attempt-*')) or subprocess.run(
            ('git', 'status', '--porcelain'), cwd=root, stdout=subprocess.PIPE, text=True).stdout.strip():
        return None
    from card_agent_integrator_premerge import describe, premerge
    labels = {packet['candidate']['commit']: packet['job']['job_id']
              for packet in request['manifest'].get('packets', []) if 'candidate' in packet and 'job' in packet}
    start = subprocess.run(('git', 'rev-parse', 'HEAD'), cwd=root, stdout=subprocess.PIPE, text=True).stdout.strip()
    continue_command = shlex.join([sys.executable, str(ROOT / 'scripts/card-agent-integrator-premerge.py'),
                                   '--request', str(rounds / 'request.json'), '--root', str(root)])
    try:
        return describe(premerge(root, request['candidates'], labels), continue_command)
    except (ValueError, RuntimeError, OSError, subprocess.SubprocessError):
        subprocess.run(('git', 'merge', '--abort'), cwd=root, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        subprocess.run(('git', 'reset', '--quiet', '--hard', start), cwd=root)
        return None


def initial_findings(config, request, directory, root, rounds):
    """Run the narrow checks before the model when the worktree already holds the whole batch.

    A returned round, a retarget or a resumed turn starts from a committed tree
    with every candidate merged. Its first question is what the deterministic
    checks say, and the executor can answer that for machine time alone. A
    first round whose merges are still the model's to make is skipped, and so
    is a round that already spent an attempt. A fault here is not the batch's.
    """
    if any(rounds.glob('attempt-*')) or subprocess.run(
            ('git', 'status', '--porcelain'), cwd=root, stdout=subprocess.PIPE, text=True).stdout.strip():
        return None
    if not all(succeeds(root, 'merge-base', '--is-ancestor', commit, 'HEAD') for commit in request['candidates']):
        return None
    from card_agent_integrator_preflight import live_context, narrow
    try:
        result = narrow(root, rounds / 'preflight', environment=model_environment(config, directory), request=request,
                        live=live_context(config, request, remote_authority=True))
    except (ValueError, OSError, subprocess.SubprocessError):
        return None
    return {'ran': '--checks narrow, by the executor, on the HEAD you start from',
            **{key: result[key] for key in ('status', 'failures', 'failed_tests', 'logs') if key in result},
            'note': ('It passed: --checks full will accept these Rust sources until you change them.'
                     if result['status'] == 'passed' else 'Start from these findings; they are every finding, not the first.')}


def integrate_owned(config, request, directory, rounds):
    batch, number = request['batch'], request['round']
    if handoff := sessions.inherit(directory, request, config['backend']):
        request = {**request, 'handoff': handoff}
    repo = repository(config)
    fetch(config, repo, batch)
    root = worktree(repo, directory, request['head'])
    for identity in IDENTITY[1::2]:
        key, value = identity.split('=', 1)
        git(repo, 'config', key, value)
    from card_agent_discovery_batch import attach
    request = attach(config, request, directory)
    pre_turn = []
    if config['execution_mode'] == 'trusted-integrator':
        from card_agent_integrator_environment import prepare
        request = {**request, 'preparation': prepare(root, directory, model_environment(config, directory))}
        if merged := initial_merge(request, root, rounds):
            request = {**request, 'initial_merge': merged}
        # The pre-turn narrow normalizes the tree; its process groups are the executor's own, so a later full
        # attempt adopts that normalization (card_agent_preflight_executor.Executor).
        with observe_groups() as pre_turn:
            found = initial_findings(config, request, directory, root, rounds)
        if found:
            request = {**request, 'initial_checks': found}
    if config['adopt_preflight']:
        from card_agent_preflight_executor import Executor, serve
        from card_agent_preflight_signing import generate
        private, public = generate()
        resource = request['integration_resource']
        producer = resource['intent']['token']
        registered = remote(config, 'preflight-producer-register',
                            stdin=json.dumps({'resource': resource, 'public_key': public}))
        if registered != {'status': 'registered', 'producer': producer, 'public_key': public}:
            raise ValueError('coordinator did not register this exact preflight producer')
        executor = Executor(config, request, root, rounds / 'preflight', producer, private, observed=pre_turn)
        with serve(executor) as endpoint:
            return integrate_turn(config, {**request, 'preflight_executor': endpoint}, directory, rounds, repo, root)
    return integrate_turn(config, request, directory, rounds, repo, root)


def integrate_turn(config, request, directory, rounds, repo, root):
    batch, number = request['batch'], request['round']
    request_path, config_path = rounds / 'request.json', rounds / 'worker-config.json'
    request_path.write_text(json.dumps(request, indent=2))
    config_path.write_text(json.dumps(config, indent=2))
    request = {**request, 'preflight': {
        'report_command': shlex.join([
            sys.executable, str(ROOT / 'scripts/card-agent-integrator-preflight.py'),
            '--worker-config', str(config_path), '--request', str(request_path), '--root', str(root),
        ]),
        'instructions': 'Append --checks KIND to report_command as the integrator steps describe, with '
                        '--report PATH (a file outside the worktree) for every kind except plan and lint. '
                        'After each repair, commit and run --checks lint before --checks narrow. Builds '
                        'run on THIS host; the coordinator only checks current authority over SSH. '
                        'Keep the default preflight output directory. No check submits or spends a round.'
                        + (' The live worker-owned executor can retain a completed gate after edits only to '
                           'summary or existing resolution explanations. Keep HEAD, obligations and all other '
                           'report fields unchanged, then use --checks full to bind the revised wording and '
                           '--checks final to verify its new signature. This does not reuse semantic review.'
                           if request.get('preflight_executor') else ''),
    }}
    done = len(list(rounds.glob('attempt-*')))
    correction = None
    while done < config['attempts_per_round']:
        if stop := stop_requested():
            # The turn's record is retained on the way out; the round resumes when the worker restarts.
            return {'status': 'held', 'reason': f"stop requested by {stop['signal']} before another attempt",
                    'batch': batch, 'round': number}
        text = prompt(request, thread(directory, config['backend']) is not None, correction,
                      selected=config['backend'])
        launched_at = time.time()
        code, output, log = run_agent(config, directory, root, text, rounds / f'attempt-{done + 1}')
        done += 1
        tail = log.read_text(errors='replace')[-4000:]
        if backend.CAPACITY_MARKER in tail:
            return {'status': 'held', 'reason': 'provider usage limit', 'batch': batch, 'round': number}
        if code and not profiles.uses_claude_harness(config['backend']) and (limit := backend.codex_capacity(tail)):
            # The provider ended this turn, not the work: hold the channel, and keep the attempt's
            # evidence under a name the attempt budget does not count. A turn refused only because the
            # shared login was replaced while it ran holds nothing: on 2026-10-25 a turn started at 13:13
            # died at 17:18 after a 16:48 login and held every Codex launch on the host for 15 minutes.
            # The next turn starts a fresh session on the new login.
            hold = (None if backend.codex_login_replaced(limit, launched_at) else
                    backend.record_capacity_hold(limit, profiles.credential_channel(config['backend']) or 'openai'))
            spent = rounds / f'attempt-{done}'
            spent.rename(rounds / f'capacity-{done}-{int(time.time())}')
            return {'status': 'held', 'reason': 'provider capacity: ' + limit['message'][:200],
                    'until': (hold or {}).get('until'), 'batch': batch, 'round': number}
        if code:
            correction = (f'Your previous turn ended without a result (exit {code}). Continue from the '
                          'current worktree state and finish the integration.')
            continue
        try:
            report = json.loads(backend.unfenced(output))
        except ValueError as error:
            correction = f'Your reply was not the report JSON ({error}).'
            continue
        problem = local_check(root, request, report)
        if problem:
            correction = f'Your report failed the executor check: {problem}.'
            continue
        try:
            report = submission_report(config, rounds, request, root, report)
        except ValueError as error:
            correction = f'Your final preflight is not ready: {error}.'
            continue
        commit = None if 'blocked' in report else git(root, 'rev-parse', 'HEAD')
        return publish_and_submit(config, rounds, batch, number, commit, report, repo)
    report = {'blocked': f'integrator agent produced no acceptable result in {done} turns; last: {correction}'}
    return publish_and_submit(config, rounds, batch, number, None, report, repo)


def submission_report(config, rounds, request, root, report):
    if ('blocked' in report or 'continue_on_main' in report or 'dropped' in report
            or config['execution_mode'] != 'trusted-integrator'):
        return report
    from card_agent_integrator_attestation import latest
    if config.get('adopt_preflight'):
        if request.get('preflight_executor'):
            from card_agent_preflight_executor import call
            result = call(request['preflight_executor'], report, checks='final')
        else:
            # A completed turn can recover transport after its endpoint exits.
            # Resolve live vocabulary/main authority without rerunning checks.
            from card_agent_integrator_preflight import final
            result = final(config, request, root, report, rounds / 'preflight', remote_authority=True)
        if result['status'] != 'passed':
            raise ValueError(json.dumps(result.get('failures', result)))
        proof = result['attestation']
    else:
        proof = latest(rounds / 'preflight', request, root, report)
    if config.get('adopt_preflight'):
        signed_evidence(rounds, proof)
    return {**report, 'preflight': proof}


def signed_evidence(rounds, proof):
    import card_agent_reports as reports
    for path in (rounds / 'preflight').glob('check-*/producer-evidence.json'):
        if path.is_symlink():
            continue
        value = json.loads(path.read_text())
        if value.get('attestation') == proof:
            if reports.describe(Path(value['archive']['path'])) != value['archive']:
                raise ValueError('signed preflight archive changed; retain it for diagnosis')
            return value
    raise ValueError('run --checks full through the worker-owned preflight executor before submitting')


def upload_preflight(config, evidence):
    argv = ['python3', f"{config['remote_executor']}/scripts/card-agent-optimistic-integrator.py",
            '--config', config['remote_config'], 'preflight-upload']
    if config['ssh'] != LOCAL:
        argv = ['ssh', '-o', 'BatchMode=yes', '-o', 'ConnectTimeout=10', config['ssh'], shlex.join(argv)]
    with Path(evidence['archive']['path']).open('rb') as stream:
        result = subprocess.run(argv, stdin=stream, capture_output=True, timeout=config['timeout_seconds'])
    if result.returncode:
        raise RuntimeError('preflight upload failed; retain completed evidence and retry transport: '
                           + result.stderr.decode(errors='replace')[-2000:])
    value = json.loads(result.stdout)
    if (value.get('status') != 'retained' or value.get('producer') != evidence['producer']
            or value.get('preflight_sha256') != evidence['attestation']['preflight_sha256']):
        raise ValueError('coordinator did not retain this exact signed preflight')
    return value


def publish_and_submit(config, rounds, batch, number, commit, report, repo):
    from card_agent_integrator_lease import save
    value = {'commit': commit, 'report': report}
    # A failed push or lost submit response must resume transport, not a model.
    save(rounds / 'proposed.json', value)
    if commit:
        refs = [f'+{commit}:{REF}/{batch}/r{number}']
        validated = report.get('preflight', {}).get('vocabulary', {}).get('validation_commit')
        if config.get('adopt_preflight') and validated:
            refs.append(f'+{validated}:{REF}/{batch}/preflight-r{number}')
        git(repo, 'push', '--quiet', remote_url(config), *refs)
        if config.get('adopt_preflight') and 'preflight' in report:
            upload_preflight(config, signed_evidence(rounds, report['preflight']))
    save(rounds / 'ready.json', value)
    return submit(config, rounds, batch, number, commit, report)


def submit(config, rounds, batch, number, commit, report):
    verb = 'checkpoint' if 'continue_on_main' in report else 'submit'
    result = remote(config, verb, batch, '--round', str(number), '--commit', commit or '0' * 40,
                    stdin=json.dumps(report), timeout=SUBMIT_TIMEOUT_SECONDS)
    from card_agent_integrator_lease import save
    save(rounds / 'submitted.json', result)
    return result


EVIDENCE_BYTES = 4 * 1024 * 1024
EVIDENCE_TOTAL = 64 * 1024 * 1024


def evidence_descriptors(prepared):
    """Every retained file the validation and normalization receipts name."""
    found = {}
    def collect(value):
        if isinstance(value, dict):
            path, digest = value.get('path'), value.get('sha256')
            if isinstance(path, str) and path.startswith('/') and isinstance(digest, str):
                found[path] = value
            for item in value.values():
                collect(item)
        elif isinstance(value, list):
            for item in value:
                collect(item)
    for item in (prepared.get('job') or {}).get('evidence', []):
        try:
            collect(json.loads(item.get('content', '')))
        except ValueError:
            continue
    return found


def fetch_evidence(config, prepared, directory):
    """Copy the executor host's retained evidence here, so the reviewer can read it.

    The reviewer runs sandboxed without network or keys; its wrapper has both.
    Paths in the receipts are on the executor host and unreadable there.
    """
    descriptors = evidence_descriptors(prepared)
    if not descriptors:
        return None
    directory.mkdir(parents=True, exist_ok=True)
    index, remaining = [], EVIDENCE_TOTAL
    for number, (path, descriptor) in enumerate(sorted(descriptors.items())):
        size = descriptor.get('size_bytes') or descriptor.get('bytes')
        local = directory / f"{number:03d}-{Path(path).name}"[:200]
        bounded = isinstance(size, int) and size > EVIDENCE_BYTES
        limit = min(EVIDENCE_BYTES, remaining)
        if limit <= 0:
            index.append({'remote': path, 'local': None, 'note': 'evidence budget spent'})
            continue
        argv = ['tail', '-c', str(limit), path] if bounded else ['cat', path]
        if config['ssh'] != LOCAL:
            argv = ['ssh', '-o', 'BatchMode=yes', '-o', 'ConnectTimeout=10', config['ssh'], shlex.join(argv)]
        result = subprocess.run(argv, capture_output=True, timeout=300)
        if result.returncode:
            index.append({'remote': path, 'local': None, 'note': 'unavailable: ' + result.stderr.decode(errors='replace')[-200:]})
            continue
        local.write_bytes(result.stdout)
        remaining -= len(result.stdout)
        entry = {'remote': path, 'local': str(local), 'bytes': len(result.stdout)}
        if not bounded:
            entry['sha256_matches'] = hashlib.sha256(result.stdout).hexdigest() == descriptor['sha256']
        else:
            entry['note'] = f"last {limit} bytes of {size}"
        index.append(entry)
    (directory / 'index.json').write_text(json.dumps(index, indent=2, sort_keys=True))
    return directory


def review(config, request):
    """Prepare a remote review attempt, run it here and send the receipt back."""
    batch = request['batch']
    git(ROOT, 'fetch', '--quiet', remote_url(config), f'+{REF}/{batch}/review:{REF}/{batch}/review')
    prepared = ssh(config, 'card-agent-optimistic.py', '--database', config['remote_database'],
                   'review-prepare', batch)
    if prepared.get('status') == 'held':
        return {'status': 'held', 'reason': prepared.get('reason'), 'batch': batch}
    directory = Path(config['state_dir']) / 'batches' / batch / f"review-{prepared['job_digest'][:12]}"
    directory.mkdir(parents=True, exist_ok=False)
    (directory / 'prepared.json').write_text(json.dumps(prepared, indent=2))
    fetch_evidence(config, prepared, directory / 'remote-evidence')
    return transport(config, batch, directory, 'run')


def transport(config, batch, directory, verb):
    argv = (sys.executable, str(ROOT / 'scripts' / 'card-agent-optimistic-review-local.py'), verb,
            str(directory / 'prepared.json'), '--state-dir', str(directory / 'transport'),
            '--repo', config['remote_executor'], '--database', config['remote_database'],
            '--ssh', config['ssh'], '--batch', batch)
    evidence = directory / 'remote-evidence'
    environment = {**os.environ, **({'VIZIER_REVIEW_LOCAL_EVIDENCE': str(evidence)} if evidence.is_dir() else {})}
    result = subprocess.run(argv, text=True, capture_output=True, env=environment,
                            timeout=config['timeout_seconds'] + 600)
    (directory / f'{verb}.log').write_text(result.stdout + result.stderr)
    if result.returncode:
        return {'status': 'review-transport-failed', 'batch': batch, 'error': result.stderr[-2000:]}
    (directory / 'delivered.json').write_text(result.stdout)
    return {'status': 'reviewed', 'batch': batch, 'result': json.loads(result.stdout)}


def reviewing(config, request):
    """Deliver a finished local review whose receipt never reached the unit."""
    batch = request['batch']
    root = Path(config['state_dir']) / 'batches' / batch
    pending = sorted((path for path in root.glob('review-*')
                      if (path / 'transport' / 'remote-transport.json').is_file()
                      and not (path / 'delivered.json').is_file()), key=lambda path: path.stat().st_mtime)
    if not pending:
        return {'status': 'review-in-flight-elsewhere', 'batch': batch}
    return transport(config, batch, pending[-1], 'send')


def once(config):
    config = configuration(config)
    if 'integrate' in config['roles']:
        pending = [path for path in (Path(config['state_dir']) / 'batches').glob('*/round-*/ready.json')
                   if not (path.parent / 'submitted.json').exists()]
        if len(pending) > 128:
            raise ValueError('pending submission inventory exceeds its bound; retain and reconcile transport')
        if pending:
            from card_agent_integrator_lease import recover_finished
            path = min(pending, key=lambda item: item.stat().st_mtime_ns)
            if held := recover_finished(config, path.parent / 'turn-resource.json'):
                return held
            value = json.loads(path.read_text())
            return submit(config, path.parent, path.parent.parent.name, int(path.parent.name.removeprefix('round-')),
                          value['commit'], value['report'])
    request = remote(config, 'next', timeout=NEXT_TIMEOUT_SECONDS)
    retired = retire_worktrees(config, request.get('retired') or [])
    kind = request.get('kind')
    if kind == 'integrate' and 'integrate' in config['roles']:
        return integrate(config, request)
    return {'status': 'idle', 'batch': request.get('batch'), 'batch_status': request.get('status'),
            **({'retired_worktrees': retired} if retired else {})}


def retire_worktrees(config, retired):
    """Remove the batch worktrees the coordinator says are finished.

    Each batch builds in its own copy-on-write tree, so a settled or superseded batch's tree kept its whole
    build as exclusive data: on 2026-09-23 sixty-two of them held 46 GB of the 100 GB volume and the build
    admission's free-space guard was about to refuse the live batch. The coordinator names the batches
    (`retired_batches`, keeping the newest settled ones); this removes whichever of their trees exist here.
    """
    repo = Path(config['state_dir']) / 'repo'
    removed = []
    for batch in retired:
        if not isinstance(batch, str) or not re.fullmatch(r'[0-9a-f]{24}', batch):
            continue
        path = Path(config['state_dir']) / 'batches' / batch / 'worktree'
        if not path.is_dir():
            continue
        try:
            git(repo, 'worktree', 'remove', '--force', str(path))
        except Exception as error:  # a stuck tree waits for the operator; the turn goes on
            print(f'retire {batch}: {str(error)[:200]}', file=sys.stderr)
            continue
        removed.append(batch)
    if removed:
        git(repo, 'worktree', 'prune')
    return removed


@contextmanager
def worker_lock(config):
    state = Path(config['state_dir'])
    state.mkdir(parents=True, exist_ok=True)
    with flock(state / 'worker.lock', blocking=False):
        yield


def run(config, *, sleep=time.sleep):
    """Poll until a stop: SIGTERM or SIGINT ends the current pass and starts nothing new.

    A pass a stop interrupts leaves its turn record retained with the final
    census of every owned process group, so a unit stop always leaves a record
    the checked recovery can release; the worker then exits with status
    `stopped` instead of reserving another attempt.
    """
    config = configuration(config)
    state = Path(config['state_dir'])

    def report(result, stop):
        if stop:
            result = {'status': 'stopped', 'stop': stop, 'last': result}
        (state / 'worker.json').write_text(json.dumps({'at': time.time(), 'result': result}, default=str))
        return result

    with worker_lock(config), stop_signals() as stopping:
        while True:
            try:
                result = once(config)
            except Exception as error:
                result = {'status': 'worker-failed', 'error': f'{type(error).__name__}: {error}'[:2000]}
            result = report(result, stopping())
            if result['status'] == 'stopped':
                return result
            if result.get('status') not in ('sealed', 'rejected', 'reviewed'):
                try:
                    sleep(config['interval_seconds'])
                except OperationalFailure as error:
                    if error.kind != 'interrupted':
                        raise
                if stopping():
                    return report(result, stopping())
