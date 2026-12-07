"""Say in narrow what full's publication preparation and the gate's card-sets check will make of HEAD.

Full's first normalization stage (`normalization-0`, `card_agent_publication_prepare.py`) promotes the batch's
proven cards and regenerates every derived card artifact: support records, set packs, trackers, the supported
catalog and the deck catalog. The gate's `card-sets` stage (`scripts/check-card-sets.sh`, in `verify.sh`) then
checks those artifacts. Neither can run on the batch tree, where the artifacts are not regenerated yet, so the
gate-parity table listed both with no predictor, and they cost the integrator most of a day on 2026-09-28:

- batch 6e3c76b1 met "C13 support record is stale: Grazing Gladehart" in the gate's card-sets check 45 minutes
  into its first full attempt;
- batch fbcca4fd's normalization-0 failed in the deck catalog generator ("runtime definition 891 does not match
  sorted source"), then its packet union refused four unpromoted Food cards; each cost a full attempt and two
  more narrow runs.

`preview` checks HEAD out into a scratch worktree, runs normalization-0 there exactly as full will (the command
comes from `card_agent_optimistic_execution.artifact_normalization_commands`, with the batch's promotions), then
the gate's whole card-sets check on what it wrote, and reports either failure as a narrow finding with its repair.
The scratch copy shares the batch's Cargo target, so it builds nothing narrow has not built; it takes the pinned
snapshots as full does (`card_agent_snapshots.materialize`); and it is removed with `git worktree remove`.
Nothing is written to the batch tree: what the preview regenerated is normalization's to write in full.

It runs only when the batch touches what the artifacts are generated from, and since 2026-10-16 only when narrow
could not normalize the batch tree itself (no frozen manifest, a vocabulary refresh in progress): a narrow that
normalizes runs the gate's check on the normalized HEAD instead (`card_agent_integrator_preflight.narrow`,
`card-sets-gate`), and that pass stands in for the gate's stage.
"""

from pathlib import Path
import re
import subprocess

CHECK = 'card-sets'
PREPARATION = 'publication-preparation'
RELEVANT = ('fixtures/', 'compliance/cases/', 'crates/', 'policy/', 'scripts/')
REFUSAL = re.compile(r'^(?P<set>[A-Z0-9]{3,5}) (?:support record is stale: (?P<card>.+)|collection is stale|'
                     r'has an unexpected support record: .+|import status is stale: .+|original-set provenance is stale)$',
                     re.MULTILINE)
SHOWN = 3000


def relevant(root, base):
    """Whether the batch changed anything the derived card artifacts are generated from."""
    paths = subprocess.run(('git', 'diff', '--name-only', base, 'HEAD'), cwd=root, capture_output=True, text=True,
                           check=True).stdout.splitlines()
    return any(path.startswith(RELEVANT) for path in paths)


def repair(set_code, line):
    """A refused support record's finding: the gate's refusal, why narrow sees it now, and what to do."""
    return (f'the gate\'s card-sets check will refuse this tree after normalization: "{line}". Normalization\'s '
            f'publication preparation, run on a scratch copy of HEAD, still leaves this. Run `scripts/update-card-set.sh '
            f'{set_code}` in the worktree (with the pinned snapshots in research/snapshots), commit the fixtures it '
            'changes, and rerun narrow. If the record is still refused after that update, the set update does not '
            'settle on this tree: that is a tooling defect, not the batch\'s. Do not edit support records by hand to '
            'pass it; stop and report the batch blocked with this message.')


NORMALIZED_TESTS = 'normalized-tests'
CARGO = ('cargo',)
# A Rust source that compiles a repository file in, as the tests that pin generated artifacts do.
INCLUDED = re.compile(r'include_(?:bytes|str)!\(\s*concat!\(\s*env!\("CARGO_MANIFEST_DIR"\)\s*,\s*"([^"]+)"', re.S)


def compiled_in(scratch):
    """Repository path -> the (crate, target, filter) test runs that compile it in: a library module's tests are
    filtered by the module's file stem, an integration test is its own target. Examples, benches and binaries
    compile no test that verify runs."""
    scratch = Path(scratch)
    runs = {}
    for source in sorted((scratch / 'crates').glob('*/**/*.rs')):
        parts = source.relative_to(scratch / 'crates').parts
        crate, area = parts[0], parts[1]
        if area not in ('src', 'tests') or (area == 'src' and 'bin' in parts[2:-1]):
            continue
        text = source.read_text(errors='replace')
        if 'include_' not in text:
            continue
        stem = source.stem
        if area == 'tests':
            run = (crate, '--test', parts[2].removesuffix('.rs'), None)
        elif stem in ('lib', 'main'):
            run = (crate, '--lib', None, None)
        else:
            name = source.parent.name if stem == 'mod' else stem
            run = (crate, '--lib', None, name.removesuffix('_tests'))
        for relative in INCLUDED.findall(text):
            path = (scratch / 'crates' / crate / relative.lstrip('/')).resolve()
            if path.is_relative_to(scratch.resolve()):
                runs.setdefault(str(path.relative_to(scratch.resolve())), set()).add(run)
    return runs


def normalized_test_findings(scratch, env, sink, timeout):
    """The Rust tests that compile in a file normalization rewrote, run on the normalized copy.

    Batches ae266d4d and a6df59f5 (2026-09-29) passed narrow and failed full's verify three times in such tests
    (the retained client transcript, the supported pack's ruleset pin): narrow tests the tree before full's
    normalization rewrites what they pin. Output goes to the preview's log through its own handle."""
    changed = subprocess.run(('git', 'status', '--porcelain', '--untracked-files=all'), cwd=scratch, text=True,
                             capture_output=True, check=True).stdout.splitlines()
    rewritten = {line[3:].split(' -> ')[-1] for line in changed}
    included = compiled_in(scratch)
    groups = {}
    for path in sorted(rewritten & set(included)):
        for crate, kind, target, name in included[path]:
            filters = groups.setdefault((crate, kind, target), set())
            filters.add(name)   # None: every test of the target
    findings = []
    for (crate, kind, target), filters in sorted(groups.items()):
        command = [*CARGO, 'test', '--locked', '-p', crate, kind, *([target] if target else [])]
        if None not in filters:
            command += ['--', *sorted(filters)]
        sink.write('\n--- normalized tests ---\n$ ' + ' '.join(command) + '\n')
        sink.flush()
        start = sink.tell()
        ran = subprocess.run(command, cwd=scratch, env=env, stdout=sink, stderr=subprocess.STDOUT, timeout=timeout)
        sink.flush()
        if ran.returncode:
            with open(sink.name, errors='replace') as log:
                log.seek(start)
                text = log.read()
            failed = re.findall(r'^test (\S+) \.\.\. FAILED', text, re.M)
            findings.append({'check': NORMALIZED_TESTS, 'message': (
                f'full\'s normalization rewrites {", ".join(sorted(path for path in rewritten if path in included and any(r[0] == crate for r in included[path])))}, '
                f'and `{" ".join(command)}` fails on the normalized copy'
                + (f' ({", ".join(failed[:6])})' if failed else '')
                + ', so full\'s verify will fail there too. Change the batch so these tests hold on the regenerated '
                'artifacts (their pinned expectations, or the change behind them), commit and rerun narrow; do not '
                'commit regenerated artifacts by hand. Tail: ' + text[-SHOWN:])})
    return findings


def preparation_failure(log):
    return {'check': PREPARATION, 'message': (
        'full\'s normalization-0 (publication preparation: promotions, then every derived card artifact) fails on a '
        'scratch copy of HEAD, so full will fail there too. The generator that stopped is named at the end of its log '
        f'({log}): fix what the batch changed that it rejects, commit, and rerun narrow. It is tooling the batch may '
        'edit only if the batch\'s grant covers it; otherwise report the batch blocked with this message. Tail: '
        + log.read_text(errors='replace')[-SHOWN:])}


def normalization_command(request, evidence, scratch):
    """Full's normalization-0 for this batch, as full will build it, pointed at the scratch copy."""
    import card_agent_optimistic_execution as execution
    return tuple(execution.artifact_normalization_commands({'manifest': request['manifest']}, evidence, scratch)[0])


def applies(root, base, request):
    """Whether `preview` normalizes a scratch copy for this batch, rather than skipping."""
    return bool(base and (request or {}).get('manifest') and relevant(Path(root).resolve(), base))


def preview(root, base, output_parent, *, request=None, environment=None, timeout=3600, after=None):
    """`(failures, record)`: normalization-0 and then the gate's card-sets check on a scratch copy of HEAD.

    `after(scratch, environment)`, when given, runs on the normalized scratch copy before the card-sets check:
    narrow parses there the cases that name cards only normalization's refreshed candidates know.
    """
    root, output_parent = Path(root).resolve(), Path(output_parent).resolve()
    if not base or not relevant(root, base):
        return [], {'status': 'skipped', 'reason': 'the batch changes nothing the derived card artifacts come from'}
    if not (request or {}).get('manifest'):
        return [], {'status': 'skipped', 'reason': 'no frozen manifest, so no promotions to prepare'}
    scratch = output_parent / 'card-sets-scratch'
    evidence = output_parent / 'card-sets-evidence'
    log = output_parent / 'narrow-card-sets.log'
    # Full's normalization runs under the trusted verifier environment; the promotions it prepares refuse
    # without its executor marker (batch d4851496, 2026-09-28: "cohort pending cases require the trusted
    # executor"). It also builds in its checkout's own `target/`, which generators that read build output by
    # path use whatever CARGO_TARGET_DIR says (d4851496's second narrow: "failed reading
    # card-sets-scratch/target/wasm32-unknown-unknown/release/vizier_client_core.wasm"). The scratch copy does
    # too: Ralph's worktree shim gives it a warm snapshot of one; without the shim it links the worktree's.
    from card_agent_resources import verification_environment
    target = scratch / 'target'
    env = {**verification_environment(base=environment), 'CARGO_TARGET_DIR': str(target)}
    record = {'status': 'passed', 'log': str(log)}
    subprocess.run(('git', 'worktree', 'remove', '--force', str(scratch)), cwd=root, capture_output=True)
    subprocess.run(('git', 'worktree', 'add', '--detach', '--quiet', str(scratch), 'HEAD'), cwd=root, check=True,
                   capture_output=True)
    try:
        if not target.exists():
            (root / 'target').mkdir(exist_ok=True)
            target.symlink_to(root / 'target', target_is_directory=True)
        from card_agent_paths import ROOT
        from card_agent_snapshots import materialize
        materialize(ROOT, scratch, 'narrow publication preview')
        evidence.mkdir(parents=True, exist_ok=True)
        report = evidence / 'publication-preparation.json'
        if report.exists():
            report.unlink()
        command = normalization_command(request, evidence, scratch)
        record['command'] = list(command)
        with log.open('w') as sink:
            sink.write('$ ' + ' '.join(command) + '\n')
            sink.flush()
            prepared = subprocess.run(command, cwd=scratch, env=env, stdout=sink, stderr=subprocess.STDOUT,
                                      timeout=timeout)
            if prepared.returncode:
                record['status'] = 'failed'
                return [preparation_failure(log)], record
            if after is not None:
                after(scratch, env)
            if found := normalized_test_findings(scratch, env, sink, timeout):
                record['status'] = 'failed'
                record['normalized_tests'] = 'failed'
                return found, record
            sink.write('\n--- check ---\n')
            sink.flush()
            check = subprocess.run((str(scratch / 'scripts/check-card-sets.sh'),), cwd=scratch, env=env,
                                   stdout=sink, stderr=subprocess.STDOUT, timeout=timeout)
        if not check.returncode:
            return [], record
        record['status'] = 'failed'
        text = log.read_text(errors='replace').split('\n--- check ---\n', 1)[-1]
        refusals = [(match['set'], match.group(0)) for match in REFUSAL.finditer(text)]
        if not refusals:
            return [{'check': CHECK, 'message': (
                'the gate\'s card-sets check fails after normalization\'s publication preparation on a scratch copy '
                f'of HEAD; its log is {log}. Tail: ' + text[-SHOWN:])}], record
        record['refusals'] = [line for _, line in refusals]
        return [{'check': CHECK, 'message': repair(set_code, line)} for set_code, line in refusals], record
    finally:
        subprocess.run(('git', 'worktree', 'remove', '--force', str(scratch)), cwd=root, capture_output=True)
