"""Let a narrow stage reuse its last pass when nothing it reads has changed since.

Narrow took about 25 minutes on Ralph and ran from scratch after every fix: batch fbcca4fd (2026-09-28) ran it
eight times in one round, three hours of its five, and several of those runs followed commits that touched
only tooling under `scripts/` the Rust build and tests never read. Each stage here names what it provably does
not read (or, for the few stages with a small known input set, what it does read). A stage whose last pass in
this round is at a commit from which HEAD differs only in paths it does not read is recorded as reused, with the
commit it passed at, instead of running again; any other change, a different target or a different executor
reruns it. Only passes are kept: a failing stage always runs again.

What each stage reads, from the tree on 2026-09-28:

- the Rust chain (clippy, the test build, the selection, the workspace and analysis tests) reads `crates/`,
  `Cargo.*`, the fixtures, cases and policy the tests open at runtime and `design/` (the structure crate's build
  script inspects it); nothing under `crates/` names `scripts/`, so a change
  under `scripts/` alone is the one it provably ignores. It is reused as one unit: its stages share the build.
- `format` reads the Rust sources and the formatter's configuration.
- `structure` reads `crates/`, `design/` and the Cargo manifests.
- the case stages (parse, changed cases, the whole corpus) run the tree's compliance runner, corpus preparation
  and adapter; they do not read `design/`, the integrator's own scripts or the Python tests.
- `card-sets` (normalization-0 and the card-sets check on a scratch copy, the fallback when narrow cannot
  normalize) and `card-sets-gate` (the gate's own check on the normalized tree) read everything but `design/`,
  the Python tests and CI configuration.
- `card-scale-architecture` reads everything but `design/`, the Python tests and CI configuration.

The changed-Python-tests and authority stages always run: their inputs are the tooling a fix most often touches.
"""

import ast
from dataclasses import dataclass
import hashlib
import json
from pathlib import Path
import re
import threading

import card_agent_optimistic as staging

RECORD = 'narrow-reuse.json'
CONTRACT = 'card-integrator-narrow-reuse-v1'
# A test stage's pass carries what the gate's own run would have recorded: the selected tests the publication
# inventory names, and the wall time and per-test measurements its budgets judge (`execution_evidence`).
EXECUTION_CONTRACT = 'card-integrator-narrow-test-pass-v1'


def imported(root, entries):
    """The `scripts/` Python files the entry scripts import, directly or through each other, as written in the
    tree (imports inside functions included): a stage that runs the tree's own tooling reads these."""
    scripts = Path(root) / 'scripts'
    found, pending = set(), [scripts / Path(entry).name for entry in entries]
    while pending:
        path = pending.pop()
        if path in found or not path.is_file():
            continue
        found.add(path)
        try:
            tree = ast.parse(path.read_text(encoding='utf-8', errors='replace'))
        except SyntaxError:
            continue
        for node in ast.walk(tree):
            names = ([alias.name for alias in node.names] if isinstance(node, ast.Import)
                     else [node.module] if isinstance(node, ast.ImportFrom) and node.level == 0 and node.module
                     else [])
            for name in names:
                head = name.split('.')[0]
                pending += [scripts / f'{head}.py', scripts / head / '__init__.py']
    return {str(path.relative_to(root)) for path in found}


def imported_at(root, commit, entries):
    """`imported` for the tree at `commit`, read through git: publication recomputes a reuse claim from the
    tested commit without checking it out.

    One `git ls-tree` names the scripts the commit holds and one `git cat-file --batch` process reads them, so
    the walk costs milliseconds; reading each candidate with its own `git show` (2026-10-11) spawned a process
    per import name, standard library included, and a submission reusing five stages outlived the worker's
    limit on every retry.
    """
    import subprocess
    listing = subprocess.run(('git', '-C', str(root), 'ls-tree', '-r', '--name-only', commit, '--', 'scripts'),
                             capture_output=True, text=True, check=True).stdout.split('\n')
    present = {path for path in listing if path}
    found, pending = set(), [f'scripts/{Path(entry).name}' for entry in entries]
    with subprocess.Popen(('git', '-C', str(root), 'cat-file', '--batch'), stdin=subprocess.PIPE,
                          stdout=subprocess.PIPE) as reader:
        while pending:
            path = pending.pop()
            if path in found or path not in present:
                continue
            found.add(path)
            reader.stdin.write(f'{commit}:{path}\n'.encode()); reader.stdin.flush()
            header = reader.stdout.readline().decode().split()
            if len(header) < 3 or header[1] == 'missing':
                continue
            blob = reader.stdout.read(int(header[2])); reader.stdout.read(1)
            try:
                tree = ast.parse(blob.decode('utf-8', errors='replace'))
            except SyntaxError:
                continue
            for node in ast.walk(tree):
                names = ([alias.name for alias in node.names] if isinstance(node, ast.Import)
                         else [node.module] if isinstance(node, ast.ImportFrom) and node.level == 0 and node.module
                         else [])
                for name in names:
                    head = name.split('.')[0]
                    pending += [f'scripts/{head}.py', f'scripts/{head}/__init__.py']
        reader.stdin.close()
    return found


@dataclass(frozen=True)
class Rule:
    """A stage's inputs: `reads` lists the only prefixes it reads when given; otherwise it reads every path not
    under an `ignores` prefix. With `entries`, a Python file under `scripts/` is read only when the entry scripts
    import it (`imported`); any other file under `scripts/` (a shell script it may run) is always read."""
    reads: tuple = ()
    ignores: tuple = ()
    entries: tuple = ()
    reads_patterns: tuple = ()   # whole-path regular expressions read beside the `reads` prefixes

    def reads_path(self, path, tooling=frozenset()):
        if self.entries and path.startswith('scripts/'):
            return not path.endswith('.py') or path in tooling
        if self.reads or self.reads_patterns:
            return path.startswith(self.reads) or any(re.fullmatch(pattern, path) for pattern in self.reads_patterns)
        return not path.startswith(self.ignores)


# The analysis lane is outside the chain: narrow runs it only once every other stage is clean, so inside the chain
# any unrelated finding kept the chain from ever being reusable (the validation run of 2026-09-28).
RUST_CHAIN = ('clippy-all-features', 'rust-test-build', 'test-selection', 'workspace-tests')
# The corpus and the adapter: the compile below, the cases, the corpus view (`prepare-compliance-corpus.py` reads
# fixtures/card-support) and the re-measure of cases over their CPU budget (`run-conformance.sh` runs it, 2026-10-18).
# Not the characterization baseline, which only the adapter crate's tests open, nor the bench board keys:
# normalization re-records both after narrow has passed (normalization commits of 2026-10-09).
CASES = Rule(ignores=('design/', '.github/', 'policy/card-scale-behavior.json', 'fixtures/bench/'),
             entries=('prepare-compliance-corpus.py', 'compliance_budget_remeasure.py'))
# What the Rust compile reads outside crates/, from the tree on 2026-10-09: the build scripts (proto/, design/,
# fixtures/cards) and the include! macros (compliance/cases, content/, fixtures/cardpacks/*.vzc,
# fixtures/tests, a few fixtures/*.json and *.vzc). Not the pipeline's records under
# fixtures/card-support, fixtures/bench and policy/: the tests open those at runtime, so the chain as a whole reads
# them and its two compile-only stages do not.
COMPILE = Rule(reads=('crates/', 'Cargo.toml', 'Cargo.lock', 'rust-toolchain.toml', 'clippy.toml', '.cargo/', 'proto/',
                      'design/', 'content/', 'compliance/', 'fixtures/cards/', 'fixtures/tests/'),
               reads_patterns=(r'fixtures/cardpacks/.*\.vzc', r'fixtures/[^/]+\.(?:json|vzc)'),
               entries=('run-rust-tests.py',))
RULES = {
    'format': Rule(reads=('crates/', 'Cargo.toml', 'rustfmt.toml', '.rustfmt.toml', 'scripts/'),
                   entries=('check-rust-format.py',)),
    'structure': Rule(reads=('crates/', 'design/', 'Cargo.toml', 'Cargo.lock')),
    'card-scale-architecture': Rule(ignores=('design/', 'scripts/tests/', '.github/')),
    **{name: Rule(ignores=('.github/',), entries=('run-rust-tests.py',))
       for name in ('test-selection', 'workspace-tests', 'required-analysis-tests')},
    'clippy-all-features': COMPILE, 'rust-test-build': COMPILE,
    'case-parse': CASES, 'changed-cases': CASES, 'conformance': CASES,
    'card-sets': Rule(ignores=('design/', 'scripts/tests/', '.github/')),
    'card-sets-gate': Rule(ignores=('design/', 'scripts/tests/', '.github/')),
}
# The gate stages a narrow pass may stand in for, by the narrow stage that ran the same command: the two
# compile-only stages, the corpus, two cheap checks and, since narrow normalizes the tree it checks (2026-10-16),
# the card-sets check it runs on that tree (`card-sets-gate`; the scratch-copy preview `card-sets` never stands
# in). On 2026-10-09 every full attempt ran clippy (115 s), the test build (194 s) and the corpus (536 s) again
# after a normalization that had touched only the characterization baseline; on 2026-10-16 (batch 02fb90ddb8) it
# ran them again (152, 281 and 139 s, with card-sets 221 s) because normalization had rewritten 51 paths the
# compile reads after narrow passed. Since 2026-10-27 workspace-tests too, when its pass carries its execution
# evidence (`TEST_STAGES`): batch 8c81724f's gate ran the 5,305 primary tests for 1,331 s at the very commit its
# narrow had passed them at. Not the analysis lane, whose report the gate itself must read.
GATE_STAGES = {'clippy-all-features': 'clippy-all-features', 'workspace-test-build': 'rust-test-build',
               'conformance': 'conformance', 'format': 'format', 'structure': 'structure',
               'card-sets': 'card-sets-gate', 'workspace-tests': 'workspace-tests'}
# Narrow stages whose pass stands in for a gate stage only with its execution evidence: publication requires the
# stage's selected-test inventory in its row, and the gate's budgets judge its wall time and per-test times.
TEST_STAGES = frozenset({'workspace-tests'})


def execution_evidence(output_parent, record):
    """A test stage's pass evidence, `{'selected_tests', 'wall_seconds', 'measurements'}`, or None when the pass
    names none or its file no longer matches the digest the pass recorded."""
    evidence = (record or {}).get('evidence')
    if not isinstance(evidence, dict) or not isinstance(evidence.get('path'), str):
        return None
    path = Path(output_parent) / evidence['path']
    try:
        data = path.read_bytes()
        value = json.loads(data)
    except (OSError, ValueError):
        return None
    if (hashlib.sha256(data).hexdigest() != evidence.get('sha256') or value.get('contract') != EXECUTION_CONTRACT
            or value.get('commit') != record.get('commit')
            or not isinstance(value.get('selected_tests'), list) or not value['selected_tests']
            or any(not isinstance(name, str) for name in value['selected_tests'])
            or type(value.get('wall_seconds')) not in (int, float) or value['wall_seconds'] < 0
            or not isinstance(value.get('measurements'), list)
            or any(not isinstance(item, dict) or type(item.get('elapsed_seconds')) not in (int, float)
                   for item in value['measurements'])):
        return None
    return value


def gate_reuse(output_parent, root, base, executor):
    """The gate stages the tree at `root`'s HEAD may take from this round's narrow passes, `{gate stage: commit}`.

    The gate checks each claim itself against the same record and rules (`verify.reused_stages`)."""
    passes = Passes(output_parent, root, base, executor)
    return {gate: commit for gate, narrow in GATE_STAGES.items() if (commit := passes.reusable(narrow))
            and (narrow not in TEST_STAGES or execution_evidence(output_parent, passes.passes.get(narrow)))}


class Passes:
    """The round's retained stage passes (in the narrow evidence directory) and the decision to reuse one."""

    def __init__(self, output_parent, root, base, executor):
        self.path = Path(output_parent) / RECORD
        self.root, self.base, self.executor = Path(root), base, executor
        self.head = staging.git(root, 'rev-parse', 'HEAD')
        try:
            value = json.loads(self.path.read_text())
            self.passes = value['passes'] if value.get('contract') == CONTRACT else {}
        except (OSError, ValueError, KeyError, TypeError):
            self.passes = {}
        self.reused = {}
        # Narrow's card-sets preview records its passes from its own thread.
        self.lock = threading.Lock()

    def rebind(self):
        """Read HEAD again: narrow's normalization commits move it before the stages that pass on that tree."""
        self.head = staging.git(self.root, 'rev-parse', 'HEAD')

    def reusable(self, name):
        """The commit a stage last passed at, when HEAD differs from it only in paths the stage does not read."""
        record, rule = self.passes.get(name), RULES.get(name)
        if not record or rule is None or record.get('base') != self.base or record.get('executor') != self.executor:
            return None
        if record['commit'] == self.head:
            return record['commit']
        try:
            changed = staging.git(self.root, 'diff', '--no-renames', '--name-only', record['commit'], self.head)
        except Exception:   # the commit left the object store: no evidence, no reuse
            return None
        tooling = frozenset(imported(self.root, rule.entries)) if rule.entries else frozenset()
        if any(rule.reads_path(path, tooling) for path in changed.splitlines() if path):
            return None
        return record['commit']

    def take(self, *names):
        """Reuse every named stage or none (a chain that shares a build): True when all were reusable."""
        found = {name: self.reusable(name) for name in names}
        if not all(found.values()):
            return False
        self.reused.update(found)
        return True

    def passed(self, name, execution=None):
        """Record a pass at HEAD; `execution` is a test stage's evidence (`execution_evidence`), kept beside the
        record so the record itself stays small."""
        with self.lock:
            self.passes[name] = {'commit': self.head, 'base': self.base, 'executor': self.executor}
            if execution is not None:
                evidence = self.path.with_name(f'narrow-{name}.pass.json')
                data = (json.dumps({'contract': EXECUTION_CONTRACT, 'commit': self.head, **execution}, sort_keys=True)
                        + '\n').encode()
                evidence.write_bytes(data)
                self.passes[name]['evidence'] = {'path': evidence.name, 'sha256': hashlib.sha256(data).hexdigest()}
            self.path.write_text(json.dumps({'contract': CONTRACT, 'passes': self.passes}, indent=2, sort_keys=True)
                                 + '\n')
