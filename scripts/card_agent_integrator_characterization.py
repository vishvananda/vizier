"""Pinned characterization for frozen-batch production repairs, without legacy proof churn."""

import argparse
from concurrent.futures import ThreadPoolExecutor
import json
from pathlib import Path

import card_agent_characterization as legacy
import card_agent_integrator_proof_sources as sources
import card_agent_integrator_probe as probes
import card_agent_reports as reports
from card_agent_resources import exclusive_check_lock
from card_agent_paths import ROOT
import lowering_reset

CONTRACT = 'card-integrator-characterization-refresh-v1'
BASE_CONTRACT = 'card-integrator-base-probe-v1'
PROOF_CONTRACT = 'card-integrator-characterization-proof-v1'
TOOLS = ('card_agent_integrator_characterization.py', 'card_agent_integrator_proof_sources.py',
         'card_agent_characterization.py', 'card-agent-characterization-probe.rs',
         'check-card-scale-architecture.py', 'card_agent_reports.py', 'card_agent_process.py',
         'card_agent_resources.py', 'card_agent_integrator_probe.py', 'card_agent_validation_slot.py',
         'card_agent_build_freshness.py', 'rust_build_inputs.py', 'rust_test_manifest.py',
         'rust_cargo_configuration.py', 'rust_configured_tools.py', 'card_agent_git_objects.py')


def key(root, base, source, manifest, *, workflow=None):
    workflow = workflow or legacy.git(ROOT, 'rev-parse', 'HEAD')
    legacy.git(ROOT, 'merge-base', '--is-ancestor', workflow, 'HEAD')
    tools = {}
    committed = sources.regular_many(ROOT, workflow, ('scripts/' + name for name in TOOLS), executable=True)
    for name in TOOLS:
        path = ROOT / 'scripts' / name
        data = path.read_bytes()
        if path.is_symlink() or committed['scripts/' + name] != data:
            raise ValueError('integration proof requires exact committed tooling: ' + name)
        tools[name] = legacy.digest(data)
    return {'contract': PROOF_CONTRACT, 'binding': sources.require_manifest(root, base, source, manifest),
            'base_tree': legacy.git(root, 'rev-parse', base + '^{tree}'),
            'source_tree': legacy.git(root, 'rev-parse', source + '^{tree}'),
            'baseline_sha256': legacy.digest(sources.regular(root, base, legacy.BASELINE)),
            'workflow_commit': workflow, 'tools': tools}


def base_key(proof_key):
    """The accepted base's probe depends on its tree, baseline and the probe tools only.

    A repair changes the candidate, never the accepted base: a rerun in the same
    turn, or another batch on the same base, reuses the checked base probe.
    """
    return {'contract': BASE_CONTRACT, 'base_tree': proof_key['base_tree'],
            'baseline_sha256': proof_key['baseline_sha256'], 'tools': proof_key['tools']}


def base_probe(root, base, output, baseline, proof_key, cache_root):
    key = base_key(proof_key)
    path = cache_root / ('base-' + legacy.digest(legacy.encoded(key)) + '.json')
    with exclusive_check_lock(path.with_suffix('.lock')):
        if path.exists():
            if path.is_symlink() or not path.is_file():
                raise ValueError('integration base probe cache is not a regular file')
            value = json.loads(path.read_bytes())
            if value.get('key') != key:
                raise ValueError('integration base probe cache binding changed')
            # The cached probe passed this anchor when stored; check it again.
            prove(baseline, value['probe'], value['probe'])
            return value['probe'], True
        probe = probes.probe(root, base, output, 'base')
        # A stale immutable anchor needs a checked target repair, not an
        # expensive candidate build followed by another implementation turn.
        prove(baseline, probe, probe)
        with path.open('xb') as handle:
            handle.write(legacy.encoded({'key': key, 'probe': probe}))
        return probe, False


def boundary(root, base, source, manifest):
    sources.require_manifest(root, base, source, manifest)
    baseline = legacy.baseline_value(sources.regular(root, base, legacy.BASELINE))
    current = legacy.baseline_value(sources.regular(root, source, legacy.BASELINE))
    if (baseline['schema'] != current['schema'] or baseline['hash_domains'] != current['hash_domains']
            or [[row[k] for k in legacy.IDENTITY] for row in baseline['cases']]
            != [[row[k] for k in legacy.IDENTITY] for row in current['cases']]):
        raise ValueError('integration must preserve retained characterization identities, order and domains')
    sources.require_sources(root, base, source, baseline)
    versions = sources.versions(root, base, source)
    return baseline, current, versions


def prove(baseline, base, source, reset=False):
    """Preserve commands; expose all other before/after state and event evidence to review. While the lowering
    reset is open (`lowering_reset`) a command trace is re-recorded like an event chain."""
    result = legacy.prove(baseline, base, source, rebaseline=True)
    changed = [old['case'] for old, new in zip(base['cases'], source['cases'], strict=True)
               if old['command_trace_hash'] != new['command_trace_hash']]
    if changed and not reset:
        raise ValueError('integration changed retained command traces; repair the behavior, do not re-record: '
                         + ', '.join(changed))
    return result


def refresh(root, output, *, base_commit, manifest, source_commit=None, cache_root=None):
    root, output = root.resolve(), output.resolve()
    base = legacy.git(root, 'rev-parse', base_commit + '^{commit}')
    source = legacy.git(root, 'rev-parse', (source_commit or 'HEAD') + '^{commit}')
    if legacy.git(root, 'rev-parse', 'HEAD') != source or legacy.git(root, 'status', '--porcelain'):
        raise ValueError('integration characterization requires a clean exact source commit')
    baseline, current, versions = boundary(root, base, source, manifest)
    proof_key = key(root, base, source, manifest)
    cache_key = legacy.digest(legacy.encoded(proof_key))
    if cache_root is None:
        cache_root = Path(legacy.git(root, 'rev-parse', '--path-format=absolute', '--git-common-dir')) / 'integrator-proof-cache'
    cache_root.mkdir(parents=True, exist_ok=True)
    output.mkdir(parents=True, exist_ok=False)
    cache = cache_root / (cache_key + '.json')
    with exclusive_check_lock(cache_root / (cache_key + '.lock')):
        cached = cache.exists()
        base_cached = cached
        if cached:
            if cache.is_symlink() or not cache.is_file():
                raise ValueError('integration proof cache is not a regular file')
            proof = json.loads(cache.read_bytes())
            if proof.get('key') != proof_key:
                raise ValueError('integration proof cache binding changed')
        else:
            # The two probes build in separate characterization slots and
            # share nothing, so the candidate need not wait for the base.
            with ThreadPoolExecutor(max_workers=2) as pool:
                accepted = pool.submit(base_probe, root, base, output, baseline, proof_key, cache_root)
                candidate = pool.submit(probes.probe, root, source, output, 'source')
                accepted_probe, base_cached = accepted.result()
                proof = {'key': proof_key, 'base': accepted_probe, 'source': candidate.result()}
        refreshed = prove(baseline, proof['base'], proof['source'], lowering_reset.open_at(root, base))
        for old, present, proven in zip(baseline['cases'], current['cases'], refreshed['cases'], strict=True):
            if any(present[k] not in {old[k], proven[k]} for k in legacy.HASHES):
                raise ValueError('integration source contains an unproven characterization hash')
        if not cached:
            with cache.open('xb') as handle:
                handle.write(legacy.encoded(proof))
    for label in ('base', 'source'):
        path = output / f'{label}-probe.json'
        if not path.exists():
            path.write_bytes(legacy.encoded(proof[label]))
    proof_path = output / 'paired-proof.json'
    proof_path.write_bytes(legacy.encoded(proof))
    if (legacy.git(root, 'rev-parse', 'HEAD') != source or legacy.git(root, 'status', '--porcelain')
            or key(root, base, source, manifest) != proof_key):
        raise ValueError('integration source or tooling changed during characterization')
    path = root / legacy.BASELINE
    if path.is_symlink() or path.stat().st_mode & 0o111:
        raise ValueError('integration baseline must be a non-executable regular file')
    changed = sum(any(a[k] != b[k] for k in legacy.HASHES)
                  for a, b in zip(current['cases'], refreshed['cases'], strict=True))
    if changed:
        path.write_text(json.dumps(refreshed, indent=2) + '\n')
    record = {'contract': CONTRACT, 'status': 'proven', 'base_commit': base, 'source_commit': source,
              'manifest_digest': proof_key['binding']['manifest_digest'], 'versions': versions,
              'cache_key': cache_key, 'cache_hit': cached, 'base_probe_reused': base_cached,
              'changed_state_hashes': changed,
              'proof': reports.describe(proof_path), 'base_probe': reports.describe(output / 'base-probe.json'),
              'source_probe': reports.describe(output / 'source-probe.json'),
              'baseline_sha256': legacy.digest(path.read_bytes()),
              'rebaselined_cases': [b['case'] for a, b in zip(baseline['cases'], refreshed['cases'], strict=True)
                                   if any(a[k] != b[k] for k in legacy.HASHES)]}
    record_path = output / 'characterization-refresh.json'
    record_path.write_bytes(legacy.encoded(record))
    return {**record, 'record': reports.describe(record_path)}


def require_refresh(root, record, manifest):
    if not record or record.get('contract') != CONTRACT or record.get('status') != 'proven':
        raise ValueError('integration characterization requires its explicit proof contract')
    base, source = record['base_commit'], record['source_commit']
    artifacts = {}
    for role in ('proof', 'base_probe', 'source_probe'):
        descriptor = record[role]
        if reports.describe(Path(descriptor['path'])) != descriptor:
            raise ValueError('retained integration characterization evidence changed')
        artifacts[role] = json.loads(Path(descriptor['path']).read_bytes())
    proof = artifacts['proof']
    expected_key = key(root, base, source, manifest, workflow=proof['key']['workflow_commit'])
    if (proof['key'] != expected_key or legacy.digest(legacy.encoded(expected_key)) != record['cache_key']
            or record['manifest_digest'] != expected_key['binding']['manifest_digest']
            or proof['base'] != artifacts['base_probe'] or proof['source'] != artifacts['source_probe']):
        raise ValueError('integration proof differs from its source, manifest or pinned tools')
    changed_paths = set()
    for args in (('diff', '--name-only', source, 'HEAD', '--'), ('diff', '--name-only', source, '--'),
                 ('diff', '--cached', '--name-only', source, '--'), ('ls-files', '--others', '--exclude-standard')):
        changed_paths.update(legacy.git(root, *args).splitlines())
    if changed_paths - {legacy.BASELINE}:
        raise ValueError('integration characterization is stale for the current source tree')
    baseline, current, versions = boundary(root, base, source, manifest)
    expected = prove(baseline, proof['base'], proof['source'])
    changed = sum(any(a[k] != b[k] for k in legacy.HASHES)
                  for a, b in zip(current['cases'], expected['cases'], strict=True))
    moved = [b['case'] for a, b in zip(baseline['cases'], expected['cases'], strict=True)
             if any(a[k] != b[k] for k in legacy.HASHES)]
    path = root / legacy.BASELINE
    if (record['versions'] != versions or record.get('rebaselined_cases') != moved or type(record['cache_hit']) is not bool
            or type(record['changed_state_hashes']) is not int or record['changed_state_hashes'] != changed
            or path.is_symlink() or path.stat().st_mode & 0o111
            or json.loads(path.read_bytes()) != expected or legacy.digest(path.read_bytes()) != record['baseline_sha256']):
        raise ValueError('integration refresh differs from the proven tree or version registrations')


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--root', type=Path, required=True)
    parser.add_argument('--output', type=Path, required=True)
    parser.add_argument('--base-commit', required=True)
    parser.add_argument('--source-commit')
    parser.add_argument('--manifest', type=Path, required=True)
    args = parser.parse_args()
    print(json.dumps(refresh(args.root, args.output, base_commit=args.base_commit,
        source_commit=args.source_commit, manifest=json.loads(args.manifest.read_text())), sort_keys=True))
