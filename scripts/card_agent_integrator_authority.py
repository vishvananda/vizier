"""What the integrator may change in its batch, checked inside its turn and again at submission.

Since 2026-09-24 the integrator repairs the tooling and tests it runs into, with no approval step: a bug in an
increment or index script, frozen template hashes, a unit test that pinned registry state. Three deterministic
checks keep that honest. The gate itself (card_agent_integrator_proof_sources.PROTECTED) may not change. A
changed test file may not lose test functions unless the whole file is deleted or the report names the removed
tests with a reason. And every file under scripts/ the integrator itself changed is listed in the report's
`tooling_changes` with a one-line reason, which the seal receipt and the settlement record carry for audit.

`--checks narrow` reports these as findings, `--checks full`, `--checks final` and the seal refuse them
(card_agent_optimistic_proposal.check), so a turn sees them early and cannot submit past them. The Python test
modules the batch changed or touched, including the modules that read a policy file it changed, are run by narrow
and again by full, after normalization: the batch gate runs only the engine lane, and the workflow lane otherwise
waits for the next runtime's receipt. Narrow selects the policy readers of both lanes, since it runs before the
gate's engine lane does; full selects the workflow lane's.
"""

import ast
from concurrent.futures import ThreadPoolExecutor
import os
from pathlib import Path
import re
import subprocess
import sys
import tempfile

import card_agent_integrator_proof_sources as sources
from card_agent_process import git, without_worktree_shims

TEST_ROOT = 'scripts/tests/'
MAX_REASON = 300
REPORT_KEY = 'tooling_changes'
ENTRY_KEYS = {'path', 'reason', 'removed_tests'}
RUST_TEST = re.compile(r'#\[(?:\w+::)*test\]\s*(?:#\[[^\]]*\]\s*|//[^\n]*\n\s*)*'
                       r'(?:pub(?:\([^)]*\))?\s+)?(?:async\s+)?(?:unsafe\s+)?fn\s+(\w+)')
NODE_TEST = re.compile(r'''^\s*(?:test|it)\(\s*(['"`])(.+?)\1''', re.MULTILINE)
MODULE_TIMEOUT_SECONDS = 1200
OUTPUT_SHOWN = 3000


def changed(root, base, head):
    return git(root, 'diff', '--no-renames', '--name-only', base, head, '--').splitlines()


def blobs(root, commit, paths):
    """{path: blob id} for the paths that exist at `commit`."""
    found = {}
    paths = sorted(paths)
    for start in range(0, len(paths), 256):
        listing = git(root, 'ls-tree', '-z', commit, '--', *paths[start:start + 256], text=False, strip=False)
        for row in listing.decode().split('\0'):
            if row:
                meta, path = row.split('\t', 1)
                found[path] = meta.split()[2]
    return found


def read_many(root, specs):
    """{(commit, path): bytes} in one `git cat-file --batch`: the seal runs this inside its transaction."""
    specs = list(dict.fromkeys(specs))
    if not specs:
        return {}
    request = ''.join(f'{commit}:{path}\n' for commit, path in specs).encode()
    output = subprocess.run(('git', 'cat-file', '--batch'), cwd=root, input=request, stdout=subprocess.PIPE,
                            check=True).stdout
    found, offset = {}, 0
    for spec in specs:
        end = output.index(b'\n', offset)
        header = output[offset:end].split()
        if len(header) != 3:
            raise ValueError(f'cannot read {spec[0]}:{spec[1]}')
        size = int(header[2])
        found[spec] = output[end + 1:end + 1 + size]
        offset = end + 2 + size
    return found


def test_kind(path):
    name = path.rsplit('/', 1)[-1]
    if path.startswith(TEST_ROOT) and name.startswith('test_') and name.endswith('.py'):
        return 'python'
    if path.startswith(TEST_ROOT) and name.startswith('test_') and name.endswith('.mjs'):
        return 'node'
    if path.startswith('crates/') and path.endswith('.rs'):
        return 'rust'
    return None


def test_names(kind, data, path):
    """The test functions a file defines: `Class.test_x` or `test_x` in Python, the function name in Rust."""
    text = data.decode('utf-8', errors='replace')
    if kind == 'rust':
        return set(RUST_TEST.findall(text))
    if kind == 'node':
        return {name for _, name in NODE_TEST.findall(text)}
    try:
        tree = ast.parse(text)
    except SyntaxError as error:
        raise ValueError(f'{path} does not parse at HEAD ({error.msg}, line {error.lineno}); fix it and rerun') from error
    names = set()
    for node in tree.body:
        if isinstance(node, (ast.FunctionDef, ast.AsyncFunctionDef)) and node.name.startswith('test'):
            names.add(node.name)
        elif isinstance(node, ast.ClassDef):
            names |= {f'{node.name}.{item.name}' for item in node.body
                      if isinstance(item, (ast.FunctionDef, ast.AsyncFunctionDef)) and item.name.startswith('test')}
    return names


def lost_tests(root, base, head, paths=None):
    """{path: [test]} for each changed test file that still exists and no longer defines a test it did.

    A test that moved to another changed file of the same kind is not lost. Deleting a whole file is allowed.
    """
    paths = changed(root, base, head) if paths is None else paths
    kinds = {path: test_kind(path) for path in paths}
    kinds = {path: kind for path, kind in kinds.items() if kind}
    before, after = blobs(root, base, kinds), blobs(root, head, kinds)
    data = read_many(root, [*((head, path) for path in after), *((base, path) for path in set(before) & set(after))])
    present = {path: test_names(kinds[path], data[head, path], path) for path in after}
    anywhere = {}
    for path, names in present.items():
        anywhere.setdefault(kinds[path], set()).update(names)
    lost = {}
    for path in sorted(set(before) & set(after)):
        removed = test_names(kinds[path], data[base, path], path) - present[path] - anywhere[kinds[path]]
        if removed:
            lost[path] = sorted(removed)
    return lost


def integrator_changes(root, manifest, head, paths=None):
    """Paths under scripts/ outside the gate this integration changed that no frozen candidate brought in as
    they are at HEAD. A gate path is refused on its own."""
    paths = changed(root, manifest['target'], head) if paths is None else paths
    tooling = [path for path in paths if path.startswith('scripts/') and not sources.gate_path(path)]
    if not tooling:
        return []
    at_head = blobs(root, head, tooling)
    brought = set()
    for packet in manifest['packets']:
        candidate = blobs(root, packet['candidate']['commit'], tooling)
        brought |= {path for path in tooling if candidate.get(path) == at_head.get(path)}
    return sorted(set(tooling) - brought)


def entries(report):
    """The report's tooling_changes, checked for shape."""
    value = report.get(REPORT_KEY, [])
    problem = None
    if not isinstance(value, list):
        problem = 'must be a list'
    else:
        for item in value:
            if (not isinstance(item, dict) or not {'path', 'reason'} <= set(item) <= ENTRY_KEYS
                    or not isinstance(item['path'], str) or not item['path']
                    or not isinstance(item['reason'], str) or not item['reason'].strip()
                    or len(item['reason']) > MAX_REASON or '\n' in item['reason'].strip()
                    or ('removed_tests' in item and (not isinstance(item['removed_tests'], list) or not item['removed_tests']
                                                     or any(not isinstance(name, str) or not name
                                                            for name in item['removed_tests'])))):
                problem = ('each entry is {"path": "...", "reason": "<one line, at most %d characters>"} plus, for '
                           'a test file that lost tests, "removed_tests": ["Class.test_name", ...]' % MAX_REASON)
                break
        else:
            if len({item['path'] for item in value}) != len(value):
                problem = 'name each path once'
    if problem:
        raise ValueError(f'report {REPORT_KEY} {problem}')
    return {item['path']: item for item in value}


def findings(root, manifest, head, report=None):
    """Every authority finding for this HEAD, as (check, message) pairs; the report's parts only when given."""
    base = manifest['target']
    paths = changed(root, base, head)
    found = []
    gate = [path for path in paths if sources.gate_path(path)] + sources.changed_keys(root, base, head)
    if gate:
        found.append(('gate', sources.gate_message(gate)))
    listed = {}
    if report is not None:
        try:
            listed = entries(report)
        except ValueError as error:
            found.append(('tooling-changes', str(error)))
    try:
        lost = lost_tests(root, base, head, paths)
    except ValueError as error:
        found.append(('test-loss', str(error)))
        lost = {}
    for path, names in lost.items():
        named = set(listed.get(path, {}).get('removed_tests', ()))
        if set(names) - named:
            found.append(('test-loss', (
                f'{path} no longer defines {", ".join(sorted(set(names) - named))}. Restore them, or, when removing '
                'them is right (the behavior is gone, the test was renamed, or it moved into a file this batch '
                'does not change), '
                f'name them in the report: {{"path": "{path}", "reason": "<why>", "removed_tests": [...]}} in '
                f'{REPORT_KEY}, and pass that report to this check. Never delete a test to get green.')))
    if report is not None:
        unlisted = [path for path in integrator_changes(root, manifest, head, paths) if path not in listed]
        if unlisted:
            found.append(('tooling-changes', (
                'list every file under scripts/ this integration changed in the report\'s ' + REPORT_KEY
                + ' with a one-line reason: ' + ', '.join(unlisted)
                + '. Keep the assertions meaningful: repair what is wrong, do not loosen a check to pass it.')))
        stale = sorted(set(listed) - set(paths))
        if stale:
            found.append(('tooling-changes', f'{REPORT_KEY} names paths this integration does not change: '
                                             + ', '.join(stale)))
    return found


def require_report(root, manifest, report, head):
    """The submission form: refuse on the first finding, with every finding in the message."""
    found = findings(root, manifest, head, report)
    if found:
        raise ValueError(' | '.join(message for _, message in found))


POLICY_ROOT = 'policy/'
# Policy files normalization rewrites on every batch, with their own checks: the characterization baseline
# (card_agent_integrator_characterization) and the generated census and test inventory (GENERATED_PATHS).
# After normalization they select nothing; before it (narrow), a change to one is the batch's own and selects
# its readers like any other policy file.
NORMALIZED_POLICY = ('policy/card-scale-behavior.json',)
# Test helpers that state a policy file's contents for the tests that would otherwise read it
# (design/agents/integrator.md): a change to one selects that policy file's readers as well.
POLICY_STAND_INS = (('scripts/tests/registry_fixture', 'policy/proven-features.json'),)


def literals(tree):
    """The string constants a module uses, without its docstrings."""
    documented = {id(node.body[0].value) for node in ast.walk(tree)
                  if isinstance(node, (ast.Module, ast.ClassDef, ast.FunctionDef, ast.AsyncFunctionDef))
                  and node.body and isinstance(node.body[0], ast.Expr)
                  and isinstance(node.body[0].value, ast.Constant)}
    return {node.value for node in ast.walk(tree)
            if isinstance(node, ast.Constant) and isinstance(node.value, str) and id(node) not in documented}


def imported(tree):
    """The top-level module names a module imports, reading `scripts` as the package that holds them:
    `from scripts import card_class_mutation` and `import scripts.card_class_mutation` import that module."""
    names = set()
    for node in ast.walk(tree):
        if isinstance(node, ast.Import):
            for alias in node.names:
                parts = alias.name.split('.')
                names.add(parts[1] if parts[0] == 'scripts' and len(parts) > 1 else parts[0])
        elif isinstance(node, ast.ImportFrom) and node.module and not node.level:
            parts = node.module.split('.')
            if parts[0] != 'scripts':
                names.add(parts[0])
            elif len(parts) > 1:
                names.add(parts[1])
            else:
                names |= {alias.name for alias in node.names}
    return names


def parsed(data):
    try:
        return ast.parse(data.decode('utf-8', errors='replace'))
    except SyntaxError:
        return None


def changed_policy(paths, *, normalized=True):
    """The policy files this batch changed, or changed through a stand-in (POLICY_STAND_INS).

    On a normalized tree (`normalized`), normalization's own outputs are left out: every batch changes them.
    """
    from card_agent_validation_publication import GENERATED_PATHS
    found = {path for path in paths if path.startswith(POLICY_ROOT)
             and not (normalized and (path in NORMALIZED_POLICY
                                      or any(re.fullmatch(pattern, path) for pattern in GENERATED_PATHS)))}
    found |= {policy for path in paths for prefix, policy in POLICY_STAND_INS
              if path.startswith(prefix) and path.endswith('.py')}
    return sorted(found)


def workflow_lane(root, modules):
    """The modules the workflow lane owns; the batch gate already runs the engine lane's."""
    import fnmatch
    import json
    try:
        patterns = json.loads((Path(root) / 'policy/python-test-lanes.json').read_text())['workflow']
    except (OSError, ValueError, KeyError):
        return list(modules)
    return [path for path in modules if any(fnmatch.fnmatchcase(path.rsplit('/', 1)[-1], item) for item in patterns)]


def card_lanes(root, modules):
    """The modules the card gate owns: all but a tree's meta lane (the hosted service's art, product and hosting
    tooling, which needed dependencies the card hosts do not install; later trees have none)."""
    import fnmatch
    import json
    try:
        patterns = json.loads((Path(root) / 'policy/python-test-lanes.json').read_text()).get('meta', [])
    except (OSError, ValueError, AttributeError):
        return list(modules)
    return [path for path in modules if not any(fnmatch.fnmatchcase(path.rsplit('/', 1)[-1], item) for item in patterns)]


def policy_readers(root, head, policies, modules):
    """Workflow test modules that read a changed policy file, directly or through a script that names it.

    Batch edd316af (2026-09-25) moved a landwalk keyword in policy/proven-features.json; the gate runs only the
    engine lane, so the registry and foundation-template tests it broke failed on main after publication. A
    script reads a policy file when one of its string constants (not a docstring) names the file; a test module
    is selected when it imports such a script or names the file itself.
    """
    names = {path.rsplit('/', 1)[-1] for path in policies} | set(policies)
    scripts = [path for path in git(root, 'ls-tree', '-r', '--name-only', head, '--', 'scripts/').splitlines()
               if path.endswith('.py') and not path.startswith(TEST_ROOT)]
    sources = read_many(root, [(head, path) for path in scripts + modules])
    encoded = [name.encode() for name in names]

    def names_a_policy(data):
        # Only a module whose bytes name the file can name it in a constant; the rest skip the parse.
        if not any(name in data for name in encoded):
            return False
        tree = parsed(data)
        return tree is not None and any(name in value for value in literals(tree) for name in names)
    readers = {path.rsplit('/', 1)[-1][:-3] for path in scripts if names_a_policy(sources[(head, path)])}
    pattern = re.compile(rb'\b(?:' + b'|'.join(re.escape(name.encode()) for name in sorted(readers)) + rb')\b') \
        if readers else None
    found = set()
    for path in modules:
        data = sources[(head, path)]
        if pattern is not None and pattern.search(data) and (tree := parsed(data)) is not None \
                and imported(tree) & readers:
            found.add(path)
        elif names_a_policy(data):
            found.add(path)
    return found


def affected_tests(root, base, head, paths=None, *, before_gate=False):
    """Test modules at HEAD that changed, that name a script this batch changed, or that read a policy file it
    changed (`policy_readers`).

    Full runs these on the normalized tree beside the gate, which runs the engine lane itself, so it selects
    the workflow lane's policy readers. Narrow (`before_gate`) runs before any gate: it selects the readers of
    both lanes, and counts a change to normalization's own policy outputs, which on its tree are the batch's.
    Batch a9a5978c (2026-09-26) registered a family in policy/proven-features.json; the engine-lane composition
    module that reads it failed in the full gate 29 minutes in, after a narrow run that selected nothing.
    """
    paths = changed(root, base, head) if paths is None else paths
    listing = git(root, 'ls-tree', '-r', '--name-only', head, '--', TEST_ROOT).splitlines()
    modules = [path for path in listing if test_kind(path) in ('python', 'node')]
    selected = {path for path in paths if path in modules}
    if policies := changed_policy(paths, normalized=not before_gate):
        python = [path for path in modules if test_kind(path) == 'python' and path not in selected]
        selected |= policy_readers(root, head, policies, python if before_gate else workflow_lane(root, python))
    words = set()
    for path in paths:
        if path.startswith('scripts/') and not path.startswith(TEST_ROOT) and path.endswith(('.py', '.sh', '.mjs')):
            name = path.rsplit('/', 1)[-1]
            stem = name.rsplit('.', 1)[0]
            words.add(re.escape(stem) if path.endswith('.py') and stem.isidentifier() else re.escape(name))
    helpers = [path for path in paths if path.startswith(TEST_ROOT) and path not in modules and path.endswith('.py')]
    words |= {re.escape(path.rsplit('/', 1)[-1][:-3]) for path in helpers}
    if words:
        pattern = re.compile(r'\b(?:' + '|'.join(sorted(words)) + r')\b')
        sources = read_many(root, [(head, path) for path in modules if path not in selected])
        selected |= {path for (_, path), data in sources.items()
                     if pattern.search(data.decode('utf-8', errors='replace'))}
    return sorted(card_lanes(root, selected))


def module_command(root, path):
    """The command run-python-tests.py uses for one module."""
    if path.endswith('.mjs'):
        return ('node', '--test', str(root / path))
    source = (root / path).read_text(encoding='utf-8', errors='replace')
    if '__main__' not in source and 'unittest' in source:
        return (sys.executable, '-m', 'unittest', Path(path).stem)
    return (sys.executable, str(root / path))


def run_module(root, path, timeout):
    environment = without_worktree_shims(os.environ)   # a test's throwaway worktree is not a snapshot of the base
    environment['PYTHONPATH'] = os.pathsep.join([str(root), str(root / 'scripts'), str(root / TEST_ROOT),
                                                 *([environment['PYTHONPATH']] if environment.get('PYTHONPATH') else [])])
    with tempfile.TemporaryDirectory(prefix='vizier-python-test-') as directory:
        # The runner's private capacity markers, so a live hold on this host cannot change an outcome.
        environment['VIZIER_CLAUDE_CAPACITY_HOLD'] = str(Path(directory) / 'claude-capacity-hold.json')
        for channel in ('OPENAI', 'OPENROUTER'):
            environment[f'VIZIER_{channel}_CAPACITY_HOLD'] = str(Path(directory) / f'{channel.lower()}-capacity-hold.json')
        try:
            process = subprocess.run(module_command(root, path), cwd=root, env=environment, stdout=subprocess.PIPE,
                                     stderr=subprocess.STDOUT, text=True, errors='replace', timeout=timeout)
        except subprocess.TimeoutExpired as error:
            return path, 124, f'timed out after {timeout} s\n' + str(error.output or '')
    return path, process.returncode, process.stdout


def run_tests(root, paths, log, *, jobs=None, timeout=MODULE_TIMEOUT_SECONDS):
    """Run the modules; return one failure per failing module with its output's tail. The log keeps it all."""
    root = Path(root)
    jobs = jobs or min(8, os.cpu_count() or 1)
    with ThreadPoolExecutor(max_workers=jobs) as pool:
        results = list(pool.map(lambda path: run_module(root, path, timeout), paths))
    failures = []
    with Path(log).open('w') as sink:
        for path, code, output in results:
            sink.write(f'==> {path} (exit {code})\n{output}\n')
            if code:
                failures.append({'check': 'changed-python-tests',
                                 'message': f'{path} failed (exit {code}):\n{output[-OUTPUT_SHOWN:]}'})
    return failures
