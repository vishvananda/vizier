"""Shared, conservative stage graph for the verifier and in-turn planner.

The manifest accounts for every existing stage. The separate scope module can
select audited native changes; this graph verifies their prerequisites. Neither
the plan nor a whole-tree identity grants computation reuse.
"""

import hashlib
import json
from pathlib import Path
import subprocess
from validation_limits import CHECK_TIMEOUT_SECONDS, PRIMARY_TEST_TIMEOUT_SECONDS
from card_agent_paths import ROOT


POLICY = 'policy/card-validation-lanes.json'
CONTRACT = 'card-validation-plan-v1'


def policy(root=ROOT):
    path = root / POLICY
    if path.is_symlink():
        raise ValueError('validation lane manifest must be a regular file')
    value = json.loads(path.read_text())
    if (value.get('schema') != 1 or value.get('selection_authority') != 'full-repository'
            or not isinstance(value.get('stages'), dict) or not isinstance(value.get('lanes'), dict)
            or not isinstance(value.get('early_order'), list)
            or len(set(value['early_order'])) != len(value['early_order'])):
        raise ValueError('unknown validation lane policy; retain full validation')
    for name, node in value['stages'].items():
        if (not isinstance(node, dict) or node.get('intended_lane') not in value['lanes']
                or not isinstance(node.get('owner'), str) or not node['owner'].strip()
                or not isinstance(node.get('requires'), list)
                or any(not isinstance(item, str) for item in node['requires'])
                or node.get('input_scope') != ['**'] or not node.get('outputs')):
            raise ValueError('incomplete stage ownership: ' + name)
    if not set(value['early_order']) <= set(value['stages']):
        raise ValueError('early validation order names an unknown stage')
    return value


def graph(stages, configuration):
    names = [stage.name for stage in stages]
    if len(names) != len(set(names)):
        raise ValueError('duplicate validation stage')
    unknown = set(names) - set(configuration['stages'])
    if unknown:
        raise ValueError('validation stage has no declared owner: ' + ', '.join(sorted(unknown)))
    dependencies = {}
    for name in names:
        required = []
        for dependency in configuration['stages'][name]['requires']:
            if dependency == '@compliance-adapter':
                adapters = set(names) & {'compliance-fast-adapter', 'compliance-release-adapter'}
                if len(adapters) != 1:
                    raise ValueError('conformance needs exactly one native adapter')
                dependency = next(iter(adapters))
            if dependency not in names:
                raise ValueError(f'{name} lacks prerequisite {dependency}; expand the selected graph')
            required.append(dependency)
        dependencies[name] = required
    return dependencies


def ordered(stages, *, configuration=None):
    configuration = policy() if configuration is None else configuration
    dependencies = graph(stages, configuration)
    priorities = {name: index for index, name in enumerate(configuration['early_order'])}
    original = {stage.name: index for index, stage in enumerate(stages)}
    pending = {stage.name: stage for stage in stages}
    result, done = [], set()
    while pending:
        ready = [name for name in pending if set(dependencies[name]) <= done]
        if not ready:
            raise ValueError('cycle in validation prerequisites: ' + ', '.join(sorted(pending)))
        name = min(ready, key=lambda name: (priorities.get(name, len(priorities)), original[name]))
        result.append(pending.pop(name))
        done.add(name)
    return tuple(result)


def source(root, base):
    def git(*arguments):
        return subprocess.check_output(('git', *arguments), cwd=root).decode().strip()
    current = git('rev-parse', '--verify', 'HEAD^{commit}')
    target = git('rev-parse', '--verify', base + '^{commit}') if base else current
    # --no-renames retains both sides of a moved fixture or policy boundary.
    changes = subprocess.check_output(
        ('git', 'diff', '--name-only', '--no-renames', '-z', target, '--'), cwd=root).decode().split('\0')
    untracked = subprocess.check_output(
        ('git', 'ls-files', '--others', '--exclude-standard', '-z'), cwd=root).decode().split('\0')
    return {'commit': current, 'tree': git('rev-parse', 'HEAD^{tree}'), 'base': target,
            'dirty': bool(git('status', '--porcelain')),
            'changed_paths': sorted(set(changes + untracked) - {''}),
            'computation_reuse': 'unavailable; whole-tree identity is not a complete executable input key'}


def describe(stages, *, root=ROOT, base=None, environment=None, configuration=None, selection=None):
    configuration = policy() if configuration is None else configuration
    stages = ordered(stages, configuration=configuration)
    dependencies = graph(stages, configuration)
    environment = environment or {}
    measurement_path = ROOT / 'design/card-build-validation-measurements.json'
    measurements = json.loads(measurement_path.read_text()) if measurement_path.is_file() else {'samples': []}
    observations = {}
    for sample in measurements['samples']:
        for stage in sample['stages']:
            observations.setdefault(stage['name'], []).append({
                'sample': sample['name'], 'report_sha256': sample['report_sha256'],
                'wall_seconds': stage['wall_seconds'], 'result_code': stage['result_code']})
    nodes = []
    for stage in stages:
        rule = configuration['stages'][stage.name]
        command = [argument.replace(str(ROOT) + '/', str(root) + '/') for argument in stage.command]
        nodes.append({'id': stage.name, 'owner': rule['owner'], 'intended_lane': rule['intended_lane'],
                      'required': True, 'reason': rule['trigger'], 'requires': dependencies[stage.name],
                      'input_scope': rule['input_scope'], 'outputs': rule['outputs'],
                      'command': command, 'cwd': str(root), 'configuration': stage.configuration,
                      'environment': {key: value.replace(str(ROOT) + '/', str(root) + '/')
                                      for key, value in stage.environment.items()},
                      'test_execution': stage.test_execution,
                      'observed_costs': observations.get(stage.name, []),
                      'repair': 'Read this stage log, repair its inputs, commit, and rerun full preflight. '
                                'A standalone stage pass does not yet replace the full receipt.',
                      'reusable_receipt': None})
    result = {'contract': CONTRACT, 'status': 'planned', 'validated': False,
            'selection_authority': selection['contract'] if selection else configuration['selection_authority'],
            'validation_selection': selection, 'source': source(root, base),
            'manifest_sha256': hashlib.sha256(json.dumps(configuration, sort_keys=True).encode()).hexdigest(),
            'policy': configuration['input_policy'], 'nodes': nodes,
            'job_limits': {key: environment.get(key) for key in ('CARGO_BUILD_JOBS', 'VIZIER_RUST_TEST_JOBS')},
            'native_test_environment': {
                'PWD': 'the actual validation checkout',
                'TMPDIR_TEMP_TMP': 'the owned Cargo target/.native-tmp directory',
                'removed': ['OLDPWD', 'SHLVL', '_', 'SSH_CLIENT', 'SSH_CONNECTION', 'SSH_TTY',
                            'VITE_VIZIER_BUILD_ID'],
                'binding': 'Compile and execution receive these values; all remaining environment inputs stay bound.',
            },
            'operational_limits_seconds': {'preflight_command': CHECK_TIMEOUT_SECONDS,
                                          'primary_per_test': PRIMARY_TEST_TIMEOUT_SECONDS},
            'cost_note': 'Historical observations on different source trees and hosts; not a prediction or a watchdog.',
            'workflow': 'A separate complete workflow receipt is required for changed tooling; '
                        'routine engine batches do not run the workflow suite.'}
    return result
