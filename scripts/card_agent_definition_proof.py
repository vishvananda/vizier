"""The paired full-state proof of a `definition` migration (design/migration-lane.md, "Definitions").

A definition packet folds single-consumer IR variants into a generic owner and must change no supported card's
behaviour. The proof runs every case the group's consumers touch on two trees, the packet's base and its
candidate, natively and through PlayerView, and requires each run's complete normalized state to be identical:
the same outcome category, command trace, event chain, canonical state hash and normalized wire bytes
(`scripts/card-agent-definition-probe.rs`, the characterization probe's sibling, appended to the unchanged
`characterization_tests.rs` module of each tree). A PlayerView run the recipient refuses (an illegal action the
native path reports as illegal; 37 of the 207 cases of the first measured group) records the refusal as its
outcome and must refuse identically on both trees. A case that fails identically on both trees is reported, not a
difference; `check`'s corpus run and the gate's PlayerView pass judge pass or fail.

The base is probed in a persistent detached checkout under the shared Cargo target (`BASE_TREE`), kept at the
base so its build stays warm, and built in a Cargo target of its own beside it (`BASE_TARGET`). Cargo names a
path crate's artifacts by its path relative to the workspace root and judges them fresh by mtime, so the two
trees sharing one target overwrite each other's crates: a candidate checked out before the base was built reused
the base's `vizier-content-text` and failed to compile against its own change (migration-definition-4e40836e,
2026-10-23), and a base checkout older than the candidate's build would have probed the candidate. The base
report is cached under the shared target by the base tree, the probe template, this helper and the exact case
texts, so a second `migration-check` on the same base skips it. The candidate is the editor's own worktree,
instrumented in place for the run and restored to the byte; the module it instruments is a characterization
proof source that a definition never changes. A run killed mid-way leaves the probe appended; the next run strips
exactly those bytes first (`heal_module`) and says so.

Both live under the target because an editor's sandbox writes its worktree and target but not the root's common
Git directory: a cache there and `git worktree add` failed with Errno 30 (migration-definition-f72036a3,
2026-10-17). The base checkout (`<target>/definition-proof-base`) is therefore a repository of its own that
borrows the root's objects through `objects/info/alternates`, not a registered worktree, and goes with the root's
`target/` when the root is retired. The base report cache (`<target>/card-definition-proof-cache/<key>.json`) is
small JSON, one file per base tree, probe and exact case texts.
"""

from contextlib import contextmanager
import hashlib
import json
from pathlib import Path
import shutil
import subprocess

from card_agent_process import bounded_run, git

SCRIPTS = Path(__file__).resolve().parent
TEMPLATE = SCRIPTS / 'card-agent-definition-probe.rs'
CHARACTERIZATION = 'crates/vizier-compliance/src/characterization_tests.rs'
CASES_ENV = 'VIZIER_CARD_DEFINITION_PROBE_CASES'
OUTPUT_ENV = 'VIZIER_CARD_DEFINITION_PROBE_OUTPUT'
TEST = 'characterization_tests::card_agent_definition_probe'
BASE_TREE = 'definition-proof-base'
BASE_TARGET = 'definition-proof-base-target'
CACHE = 'card-definition-proof-cache'
BOUNDARIES = ('native', 'player-view')
# What must agree between the two trees for every run of every case. A PlayerView run the recipient refused
# (an illegal action a native run reports as illegal) records its refusal as its outcome, `rejection`.
COMPARED = ('ok', 'category', 'command_trace_hash', 'event_chain_hash', 'normalized_state_hash',
            'normalized_wire_state_sha256', 'rejection', 'error')
SHOWN = 8


def sha256_bytes(value: bytes) -> str:
    return hashlib.sha256(value).hexdigest()


def cases_key(root: Path, base_tree: str, cases: dict[str, str]) -> str:
    """The cache key of a base probe: the base tree, the probe's template and helper, and the exact text of
    every case it runs (a relative case is read from the base worktree, an absolute one from where it is)."""
    texts = []
    for case_id, path in sorted(cases.items()):
        location = Path(path) if Path(path).is_absolute() else root / path
        texts.append([case_id, path, sha256_bytes(location.read_bytes())])
    key = {'contract': 'card-definition-proof-v1', 'base_tree': base_tree,
           'template_sha256': sha256_bytes(TEMPLATE.read_bytes()),
           'helper_sha256': sha256_bytes(Path(__file__).read_bytes()), 'cases': texts}
    return sha256_bytes(json.dumps(key, sort_keys=True, separators=(',', ':')).encode())


@contextmanager
def instrumented(tree: Path):
    """Append the probe to the tree's characterization test module for one run, and restore it exactly."""
    path = tree / CHARACTERIZATION
    if path.is_symlink() or not path.is_file():
        raise ValueError(f'{CHARACTERIZATION} must be a regular file in {tree}')
    original = path.read_bytes()
    with_probe = original + b'\n' + TEMPLATE.read_bytes()
    path.write_bytes(with_probe)
    try:
        yield
    finally:
        if path.is_symlink() or path.read_bytes() != with_probe:
            raise ValueError(f'the definition probe changed its trusted source; retained: {path}')
        path.write_bytes(original)


def run_probe(tree: Path, cases: dict[str, str], output: Path, label: str, environment: dict, target: Path) -> dict:
    """Run the probe in `tree` over `cases` ({case id: path, relative to the tree or absolute}); return its
    report, or raise ValueError with the log's tail."""
    output.mkdir(parents=True, exist_ok=True)
    destination = output / f'{label}-probe.json'
    listing = output / f'{label}-cases.json'
    if destination.exists():
        destination.unlink()
    listing.write_text(json.dumps([cases[case_id] for case_id in sorted(cases)], indent=1) + '\n')
    env = dict(environment)
    env.pop('VIZIER_UPDATE_CARD_SCALE_BEHAVIOR', None)
    env.update({'CARGO_TARGET_DIR': str(target), OUTPUT_ENV: str(destination), CASES_ENV: str(listing)})
    log = output / f'{label}-probe.log'
    with instrumented(tree):
        with log.open('ab') as handle:
            result = bounded_run(('cargo', 'test', '--locked', '--manifest-path', str(tree / 'Cargo.toml'),
                                 '-p', 'vizier-compliance', '--all-features', '--lib', TEST, '--', '--exact'),
                                cwd=tree, env=env, stdout=handle, stderr=subprocess.STDOUT)
    if result.returncode != 0 or destination.is_symlink() or not destination.is_file():
        tail = log.read_text(errors='replace')[-3000:]
        raise ValueError(f'the definition probe failed on the {label} tree (status {result.returncode}); '
                         f'log {log}:\n{tail}')
    report = json.loads(destination.read_bytes())
    by_id = {path: case_id for case_id, path in cases.items()}
    for record in report['cases']:
        record['case_id'] = by_id.get(record['case'], record['case'])
    return report


def base_tree(root: Path, base: str, target: Path) -> Path:
    """The persistent detached checkout of `base` under the shared target, moved to `base` when it is at
    another commit. One path per editor root, so Cargo's fingerprints of its build stay valid between runs.

    It is its own repository reading the root's objects, so nothing is written to the root's Git directory. A
    registered worktree an earlier helper left here keeps its metadata there and is replaced."""
    tree = target / BASE_TREE
    objects = Path(git(root, 'rev-parse', '--path-format=absolute', '--git-common-dir')) / 'objects'
    if not (tree / '.git').is_dir():
        if tree.is_symlink() or tree.is_file():
            tree.unlink()
        elif tree.exists():
            shutil.rmtree(tree)
        tree.mkdir(parents=True)
        git(tree, 'init', '--quiet')
    (tree / '.git' / 'objects' / 'info' / 'alternates').write_text(f'{objects}\n')
    head = bounded_run(('git', '-C', str(tree), 'rev-parse', '--verify', '--quiet', 'HEAD'), text=True,
                       stdout=subprocess.PIPE, stderr=subprocess.DEVNULL).stdout.strip()   # empty while unborn
    if head != base:
        git(tree, 'checkout', '--quiet', '--force', '--detach', base)
    git(tree, 'clean', '-fdq')   # ignored files stay: the target is elsewhere, snapshots are not needed
    dirty = git(tree, 'status', '--porcelain')
    if dirty:
        raise ValueError(f'the base proof tree is dirty: {dirty[:300]}')
    return tree


def heal_module(root: Path) -> bool:
    """Strip the probe a run that died mid-way left appended to the candidate's module, and say whether it did.

    `instrumented` restores the module on every exit it lives to see; a killed process (a stage timeout, a stopped
    worker) leaves the template appended, and the next run would refuse the tree as changed. The appended bytes
    are exactly the newline and the template, so the original is what precedes them."""
    path = root / CHARACTERIZATION
    if path.is_symlink() or not path.is_file():
        return False
    suffix = b'\n' + TEMPLATE.read_bytes()
    data = path.read_bytes()
    if not data.endswith(suffix) or len(data) == len(suffix):
        return False
    path.write_bytes(data[:-len(suffix)])
    return True


def require_unchanged_module(root: Path, base: str) -> None:
    """The candidate is instrumented in place, so its probe module must be the base's."""
    changed = git(root, 'diff', '--name-only', base, '--', CHARACTERIZATION)
    untracked = git(root, 'ls-files', '--others', '--exclude-standard', '--', CHARACTERIZATION)
    if changed or untracked:
        raise ValueError(f'{CHARACTERIZATION} is a characterization proof source; a definition migration '
                         f'changes nothing there. Restore it with `git checkout {base[:12]} -- {CHARACTERIZATION}` '
                         'and run migration-check again')


def base_report(root: Path, base: str, cases: dict[str, str], output: Path, environment: dict, target: Path,
                cache_root: Path | None = None) -> tuple[dict, bool]:
    """The base tree's probe report, from the cache when this base ran these exact cases before."""
    tree_sha = git(root, 'rev-parse', f'{base}^{{tree}}')
    key = cases_key(root, tree_sha, cases)
    if cache_root is None:
        cache_root = target / CACHE
    cache_root.mkdir(parents=True, exist_ok=True)
    cached = cache_root / f'{key}.json'
    if cached.is_file() and not cached.is_symlink():
        report = json.loads(cached.read_bytes())
        (output / 'base-probe.json').write_bytes(cached.read_bytes())
        return report, True
    tree = base_tree(root, base, target)
    report = run_probe(tree, cases, output, 'base', environment, target / BASE_TARGET)
    try:
        with cached.open('xb') as handle:
            handle.write((json.dumps(report, indent=1, sort_keys=True) + '\n').encode())
    except FileExistsError:
        pass
    return report, False


def compare(before: dict, after: dict) -> dict:
    """Every run of every case identical between the trees, or ValueError naming the differences."""
    index = lambda report: {(record['case_id'], record['boundary']): record for record in report['cases']}  # noqa: E731
    base, candidate = index(before), index(after)
    if set(base) != set(candidate):
        missing = sorted(set(base) ^ set(candidate))[:SHOWN]
        raise ValueError('the two trees ran different cases: ' + ', '.join(f'{c} ({b})' for c, b in missing))
    differences = []
    for key in sorted(base):
        old, new = base[key], candidate[key]
        changed = [name for name in COMPARED if old.get(name) != new.get(name)]
        if changed:
            differences.append((key, changed, old, new))
    if differences:
        lines = []
        for (case_id, boundary), changed, old, new in differences[:SHOWN]:
            detail = '; '.join(f'{name}: {str(old.get(name))[:60]} -> {str(new.get(name))[:60]}' for name in changed)
            lines.append(f'{case_id} ({boundary}): {detail}')
        raise ValueError(f'{len(differences)} run(s) of the consumers\' cases differ between the base and this '
                         'tree (full normalized state, natively and through PlayerView):\n' + '\n'.join(lines))
    failing = sorted({case_id for (case_id, _), record in base.items() if not record.get('ok')})
    return {'cases': len({case_id for case_id, _ in base}), 'runs': len(base), 'boundaries': list(BOUNDARIES),
            'unchanged_failures': failing}


def prove(root: Path, base: str, cases: dict[str, str], output: Path, environment: dict, target: Path,
          cache_root: Path | None = None) -> dict:
    """Run both probes and compare; return the verdict with where the evidence is."""
    if not cases:
        raise ValueError('the group\'s consumers have no case to prove the fold on')
    healed = heal_module(root)
    require_unchanged_module(root, base)
    before, cached = base_report(root, base, cases, output, environment, target, cache_root)
    after = run_probe(root, cases, output, 'candidate', environment, target)
    verdict = compare(before, after)
    return {**verdict, 'base': base, 'base_cached': cached, 'evidence': str(output),
            **({'healed_module': CHARACTERIZATION} if healed else {})}
