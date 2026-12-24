"""Checked conservative selection, shared by execution and publication.

This selects required work; it grants no computation reuse. The complete native
test inventory and required analysis still execute even for content-only changes.
"""

import fnmatch
import hashlib
import json
from pathlib import Path
import re
import subprocess
from card_agent_process import git
import card_agent_review as review
from card_agent_review import digest
from card_agent_paths import ROOT


POLICY = 'policy/card-validation-lanes.json'
CONTRACT = 'card-integration-selection-v2'
LANE = 'card-integration'
TRUSTED_INPUTS = (
    POLICY, 'scripts/verify.sh', 'scripts/verify.py', 'scripts/check-tools.sh',
    'scripts/card_agent_validation_plan.py',
    'scripts/card_agent_validation_scope.py',
    'scripts/card_agent_validation_slot.py', 'scripts/card_agent_build_freshness.py',
    'scripts/card_agent_cache_guard.py',
    'scripts/card_agent_publication_prepare.py', 'scripts/update-publication-artifacts.sh',
    'scripts/build-client-wasm.sh', 'scripts/card_agent_optimistic_scope_metadata.py',
    'scripts/run-rust-tests.py', 'scripts/rust_test_manifest.py', 'scripts/rust_test_lanes.py',
    'scripts/rust_bot_test_lane.py',
    'scripts/rust_test_object_store.py',
    'scripts/rust_build_inputs.py',
    'scripts/card_agent_packet_union.py', 'scripts/card_agent_tools.py', 'scripts/card-agent-epoch-build.py',
    'scripts/release_binding.py',
    'scripts/card_agent_git_objects.py',
    'scripts/card_agent_integrator_narrow_reuse.py',   # which narrow passes a gate stage may stand on
    'scripts/supported_pack.py',                       # which pack the gate's stages read
)
# What `verify.reused_result` adds to a stage's configuration when a narrow pass stood in for its run.
REUSE_CLAIM = ('reused_from_commit', 'narrow_stage', 'reuse_evidence')


def configuration(value=None):
    value = json.loads((ROOT / POLICY).read_text()) if value is None else value
    if not isinstance(value, dict) or not isinstance(value.get('card_integration'), dict):
        raise ValueError('card selection requires its checked stage/input ownership policy')
    rules = value.get('card_integration', {})
    if (not isinstance(value.get('stages'), dict)
            or rules.get('contract') != CONTRACT or not isinstance(rules.get('core_stages'), list)
            or any(not isinstance(name, str) for name in rules['core_stages'])
            or not rules['core_stages'] or len(set(rules['core_stages'])) != len(rules['core_stages'])
            or not isinstance(rules.get('deferred_stages'), dict)
            or set(rules['core_stages']) & set(rules['deferred_stages'])
            or set(rules['core_stages']) | set(rules['deferred_stages']) != set(value['stages'])
            or not isinstance(rules.get('core_input_groups'), dict)
            or not isinstance(rules.get('fallback'), str)):
        raise ValueError('card selection needs complete, disjoint stage ownership')
    for name, group in rules['core_input_groups'].items():
        if (not isinstance(group, dict) or set(group) != {'paths', 'except', 'reason', 'stages', 'source_check'}
                or not isinstance(group['paths'], list) or not group['paths']
                or not isinstance(group['except'], list) or not group['reason']
                or not isinstance(group['stages'], list)
                or any(not isinstance(stage, str) or stage not in value['stages'] for stage in group['stages'])
                or len(set(group['stages'])) != len(group['stages'])
                or group['source_check'] not in (None, 'portable-rust')
                or any(not isinstance(pattern, str) or not pattern for pattern in group['paths'] + group['except'])):
            raise ValueError('incomplete card input group: ' + name)
    return rules


def matches(name, patterns):
    return any(fnmatch.fnmatchcase(name, pattern) for pattern in patterns)


def classify(paths, rules):
    rows, triggered = [], set()
    for path in sorted(set(paths)):
        owners = [name for name, group in rules['core_input_groups'].items()
                  if matches(path, group['paths']) and not matches(path, group['except'])]
        # Ambiguity broadens rather than trusting ordering of overlapping globs.
        owner = owners[0] if len(owners) == 1 else None
        if owner:
            triggered.update(rules['core_input_groups'][owner]['stages'])
        rows.append({'path': path, 'group': owner,
                     'reason': rules['core_input_groups'][owner]['reason'] if owner else rules['fallback']})
    return {'mode': 'full' if any(row['group'] is None for row in rows) else 'native',
            'inputs': rows, 'triggered_stages': sorted(triggered)}


def required_stages(selection, policy):
    """Expand affected consumers through the same declared prerequisite graph."""
    rules = configuration(policy)
    required = set(rules['core_stages']) | set(selection['triggered_stages'])
    pending = list(required)
    while pending:
        name = pending.pop()
        if name not in policy['stages']:
            raise ValueError('selected card consumer has no stage owner: ' + name)
        for dependency in policy['stages'][name]['requires']:
            if dependency == '@compliance-adapter':
                dependency = 'compliance-fast-adapter'
            if dependency not in required:
                required.add(dependency)
                pending.append(dependency)
    return required


def expand_platform_changes(root, base, commit, selection, rules, *, working):
    """Target-specific Rust must retain product execution on both diff sides.

    This conservative source tripwire does not certify cross-target behavior;
    release validation owns that. It prevents a newly conditional implementation
    from inheriting a path-only native classification. Comments can broaden work.
    """
    names = [row['path'] for row in selection['inputs'] if row['group'] is not None
             and rules['core_input_groups'][row['group']]['source_check'] == 'portable-rust']
    if not names:
        return selection
    import card_agent_git_objects as objects
    contents = {name: [] for name in names}
    for version in dict.fromkeys((base, commit)):
        present = set(git(root, '--literal-pathspecs', 'ls-tree', '-r', '--name-only', '-z', version, '--', *names, text=False, strip=False).decode().split('\0')) - {''}
        for name, data in objects.regular_many(root, version, sorted(present), executable=True).items():
            contents[name].append(data)
    if working:
        for name in names:
            path = root / name
            if path.exists() or path.is_symlink():
                if path.resolve() != path.absolute() or not path.is_file():
                    raise ValueError('conditional Rust input must be a regular source file: ' + name)
                contents[name].append(path.read_bytes())
    pattern = rb'\b(?:target_(?:arch|os|env|family|endian|pointer_width|vendor|feature)|wasm_bindgen|wasm32|wasm64)\b|\b(?:std|core)::arch\b'
    for row in selection['inputs']:
        if any(re.search(pattern, data) for data in contents.get(row['path'], [])):
            row.update(group=None, reason='Changed Rust contains a target-specific boundary; retain full product execution.')
            selection['mode'] = 'full'
    return selection


def describe(root, base, *, commit=None, policy=None, working=False):
    if not base:
        raise ValueError('conditional card validation requires --base with the exact integration target')
    root = Path(root).resolve()
    policy = json.loads((ROOT / POLICY).read_text()) if policy is None else policy
    rules = configuration(policy)
    base = git(root, 'rev-parse', '--verify', base + '^{commit}', text=False, strip=False).decode().strip()
    commit = git(root, 'rev-parse', '--verify', (commit or 'HEAD') + '^{commit}', text=False, strip=False).decode().strip()
    if subprocess.run(('git', 'merge-base', '--is-ancestor', base, commit), cwd=root,
                      stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL).returncode:
        raise ValueError('card validation base must be an ancestor of the exact tested commit')
    args = ['diff', '--name-only', '--no-renames', '-z', base]
    if not working:
        args.append(commit)
    paths = set(git(root, *args, '--', text=False, strip=False).decode().split('\0')) - {''}
    if working:
        paths |= set(git(root, 'ls-files', '--others', '--exclude-standard', '-z', text=False, strip=False).decode().split('\0')) - {''}
    selection = expand_platform_changes(root, base, commit, classify(paths, rules), rules, working=working)
    return {'contract': CONTRACT, 'base': base,
            'base_tree': git(root, 'rev-parse', base + '^{tree}', text=False, strip=False).decode().strip(),
            'commit': commit, 'tree': git(root, 'rev-parse', commit + '^{tree}', text=False, strip=False).decode().strip(),
            'policy_sha256': review.digest(policy), **selection,
            'computation_reuse': False}


def select(stages, selection, policy):
    configuration(policy)
    if selection['mode'] == 'full':
        return tuple(stages)
    required = required_stages(selection, policy)
    if required - {stage.name for stage in stages}:
        raise ValueError('selected consumer cannot execute in this gate; expand to full validation')
    return tuple(stage for stage in stages if stage.name in required)


def decision(stages, selection, policy):
    chosen = select(stages, selection, policy)
    rules = configuration(policy)
    return {**selection, 'selected_stages': [stage.name for stage in chosen],
            'deferred_stages': {name: reason for name, reason in rules['deferred_stages'].items()
                                if name not in {stage.name for stage in chosen}}
                               if selection['mode'] == 'native' else {}}


def supported(root):
    """Older/different candidate tooling retains the existing full gate."""
    return all((root / name).is_file() and not (root / name).is_symlink()
               and (root / name).read_bytes() == (ROOT / name).read_bytes() for name in TRUSTED_INPUTS)


def require_tooling(root, commit):
    for name in TRUSTED_INPUTS:
        if git(root, 'show', commit + ':' + name, text=False, strip=False) != (ROOT / name).read_bytes():
            raise ValueError('conditional gate needs matching tested selector and release tooling: ' + name)


def supported_commit(root, commit):
    try:
        require_tooling(root, commit)
        return True
    except (OSError, ValueError, subprocess.SubprocessError):
        return False


def normalized_command(command, root):
    result = [str(item).replace(str(root) + '/', '<repo>/') for item in command]
    if result and Path(result[0]).name.startswith('python'):
        result[0] = '<python>'
    return result


def require_reuse(root, tested, name, claim):
    """A stage the gate recorded as a reused narrow pass (`verify.reused_stages`) counts only when publication can
    recompute the same decision from the commits: the claim names the narrow stage the gate may take it from, a
    commit that is an ancestor of the tested commit, and nothing the stage reads differs between the two."""
    import card_agent_integrator_narrow_reuse as narrow_reuse
    narrow_name = narrow_reuse.GATE_STAGES.get(name)
    commit = claim.get('reused_from_commit')
    if (narrow_name is None or claim.get('narrow_stage') != narrow_name or not isinstance(commit, str)
            or re.fullmatch(r'[0-9a-f]{40}', commit) is None or not isinstance(claim.get('reuse_evidence'), str)):
        raise ValueError('card gate reuses a narrow pass it may not take: ' + name)
    if commit == tested:
        return
    if subprocess.run(('git', '-C', str(root), 'merge-base', '--is-ancestor', commit, tested),
                      check=False, capture_output=True).returncode:
        raise ValueError(f'{name}: the reused narrow pass at {commit} is not an ancestor of the tested commit')
    rule = narrow_reuse.RULES[narrow_name]
    tooling = frozenset(narrow_reuse.imported_at(root, tested, rule.entries)) if rule.entries else frozenset()
    changed = git(root, 'diff', '--no-renames', '--name-only', commit, tested).splitlines()
    if read := [path for path in changed if path and rule.reads_path(path, tooling)]:
        raise ValueError(f'{name}: {read[0]} changed since the reused narrow pass and the stage reads it')


def require_report(root, tested, report, *, base):
    if not base:
        raise ValueError('conditional card gate requires the independently known integration target')
    require_tooling(root, tested)
    import verify
    policy = verify.validation_plan.policy()
    selection = describe(root, base, commit=tested, policy=policy)
    reference = report.get('reference_budgets_enforced')
    if type(reference) is not bool:
        raise ValueError('card gate must declare its enforced reference budget mode')
    stages = verify.stages(reference_budgets=reference, card=selection['mode'] == 'native')
    expected = decision(stages, selection, policy)
    if report.get('validation_selection') != expected:
        raise ValueError('card gate differs from the recomputed target, source and dependency selection')
    actual = report.get('stages')
    selected = select(stages, selection, policy)
    saved_root = report.get('validation_root')
    if (not isinstance(saved_root, str) or not Path(saved_root).is_absolute()
            or not isinstance(actual, list) or len(actual) != len(selected)
            or report.get('committed_source_checked') is not True):
        raise ValueError('card gate needs exact committed source and complete selected commands')
    for observed, stage in zip(actual, selected, strict=True):
        configuration = observed.get('configuration') if isinstance(observed, dict) else None
        claim = None
        if isinstance(configuration, dict) and any(key in configuration for key in REUSE_CLAIM):
            claim = {key: configuration.get(key) for key in REUSE_CLAIM}
            configuration = {key: value for key, value in configuration.items() if key not in REUSE_CLAIM}
        if (not isinstance(observed, dict) or observed.get('name') != stage.name
                or type(observed.get('result_code')) is not int or observed['result_code'] != 0
                or not isinstance(observed.get('command'), list)
                or any(not isinstance(item, str) for item in observed['command'])
                or not isinstance(observed.get('environment'), dict)
                or normalized_command(observed.get('command', []), saved_root)
                != normalized_command(stage.command, verify.ROOT)
                or configuration != stage.configuration
                or observed.get('test_execution') is not stage.test_execution
                or {key: str(value).replace(saved_root + '/', '<repo>/')
                    for key, value in observed.get('environment', {}).items()}
                != {key: str(value).replace(str(verify.ROOT) + '/', '<repo>/')
                    for key, value in stage.environment.items()}):
            raise ValueError('card gate lacks the exact selected command and outcome: ' + stage.name)
        if claim is not None:
            require_reuse(root, tested, stage.name, claim)
    canonical = json.loads(git(root, 'show', tested + ':policy/required-tests.json', text=False, strip=False))
    if any(not isinstance(row.get('selected_tests'), list)
           or any(not isinstance(name, str) for name in row['selected_tests']) for row in actual):
        raise ValueError('card gate must record each selected test inventory')
    names = [name for row in actual if row['name'] in ('workspace-tests', 'required-analysis-tests')
             for name in row.get('selected_tests', [])]
    import rust_bot_test_lane as bot_lane
    expected_names = sorted(set(canonical.get('selected_tests', [])) - bot_lane.names(canonical))
    if len(names) != len(set(names)) or sorted(names) != expected_names:
        raise ValueError('card gate must execute the complete canonical native and analysis inventory exactly once')
    return {'base_commit': expected['base'], 'selection_sha256': review.digest(expected)}
