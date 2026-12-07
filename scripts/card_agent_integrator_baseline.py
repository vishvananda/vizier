"""A separate exact-target baseline repair; never a card acceptance or proof waiver.

The accepted target can itself have stale recorded state/event hashes. Probe
that immutable target, retain the mismatch, and prepare a single-file child.
The child must reproduce the same complete probe before the ordinary full gate
and a fresh independent review can authorize its publication.
"""

import copy
import json
from pathlib import Path

import card_agent_baseline as baseline
import card_agent_characterization as characterization
import card_agent_integrator_probe as probes
import card_agent_optimistic as staging
import card_agent_publish as publisher
import card_agent_review as review
import card_agent_review_evidence as evidence
from workflow_test_lane import binding as workflow_binding
from card_agent_paths import ROOT

CONTRACT = 'card-integrator-target-baseline-repair-v1'
STATUS = 'requires-full-gate-and-independent-review'
FIELDS = ('event_chain_hash',)


def tooling():
    value = workflow_binding(ROOT)
    if not value['clean_inputs']:
        raise ValueError('target baseline repair requires clean committed executor tooling')
    return {'commit': value['commit'], 'input_digest': value['input_digest']}


def refresh(original, probe):
    """Validate the diagnostic and change only expected state/event hashes."""
    original = characterization.baseline_value(characterization.encoded(original))
    if (probe.get('schema') != original['schema'] or probe.get('hash_domains') != original['hash_domains']
            or not isinstance(probe.get('cases'), list) or len(probe['cases']) != len(original['cases'])):
        raise ValueError('target diagnostic changed its retained schema, domains or case count')
    result = copy.deepcopy(original)
    for old, actual, row in zip(original['cases'], probe['cases'], result['cases'], strict=True):
        if any(old[key] != actual.get(key) for key in (*characterization.IDENTITY, 'command_trace_hash')):
            raise ValueError('target baseline repair cannot change retained identities or command traces: ' + old['case'])
        row.update({key: actual.get(key) for key in FIELDS})
    characterization.baseline_value(characterization.encoded(result))
    # This validates the new expectations against the target diagnostic. The
    # original stale expectations remain separate evidence, never a claimed pass.
    characterization.prove(result, probe, probe)
    if original == result:
        raise ValueError('target already reproduces its retained baseline; no baseline repair is needed')
    return result


def differences(original, refreshed):
    return [{'case': old['case'], 'hashes': {key: {'before': old[key], 'after': new[key]}
            for key in FIELDS if old[key] != new[key]}}
            for old, new in zip(original['cases'], refreshed['cases'], strict=True)
            if any(old[key] != new[key] for key in FIELDS)]


def source(repo, target, commit):
    target_tree, tree = baseline.commit(repo, target), baseline.commit(repo, commit)
    if staging.git(repo, 'rev-list', '--parents', '-n', '1', commit).split() != [commit, target]:
        raise ValueError('target baseline repair must be one direct child of the exact target')
    if staging.git(repo, 'diff', '--no-renames', '--name-only', target, commit).splitlines() != [characterization.BASELINE]:
        raise ValueError('target baseline repair may change only its existing recorded hash file')
    values = [characterization.baseline_value(baseline.blob(repo, sha, characterization.BASELINE))
              for sha in (target, commit)]
    return target_tree, tree, *values


def require_proposal(repo, proof):
    """Recompute every portable binding and exact one-file source boundary."""
    fields = {'contract', 'status', 'publishable', 'target', 'target_tree', 'commit', 'tree',
              'tooling', 'original_baseline_sha256', 'baseline_sha256', 'target_probe', 'repair_probe', 'changes'}
    if (not isinstance(proof, dict) or set(proof) != fields or proof['contract'] != CONTRACT
            or proof['status'] != STATUS or proof['publishable'] is not False):
        raise ValueError('target baseline repair needs its explicit unapproved proof contract')
    tools = tooling()
    if (not isinstance(proof['tooling'], dict) or set(proof['tooling']) != {'commit', 'input_digest'}
            or proof['tooling']['input_digest'] != tools['input_digest']):
        raise ValueError('target baseline proof requires matching tested tooling inputs')
    baseline.ancestor(ROOT, proof['tooling']['commit'], tools['commit'])
    target, commit = proof['target'], proof['commit']
    target_tree, tree, original, current = source(repo, target, commit)
    expected = refresh(original, proof['target_probe'])
    if (target_tree != proof['target_tree'] or tree != proof['tree'] or current != expected
            or proof['changes'] != differences(original, expected)
            or characterization.digest(baseline.blob(repo, target, characterization.BASELINE)) != proof['original_baseline_sha256']
            or characterization.digest(baseline.blob(repo, commit, characterization.BASELINE)) != proof['baseline_sha256']):
        raise ValueError('target baseline repair differs from its exact recorded diagnostic and source')
    if proof['repair_probe'] != proof['target_probe']:
        raise ValueError('baseline-only child changed the target diagnostic behavior')
    characterization.prove(expected, proof['target_probe'], proof['repair_probe'])
    return proof


def prepare(repo, target, directory):
    """Caller holds the exact request's validator/integration resource and lock."""
    repo, directory = Path(repo).resolve(), Path(directory).resolve()
    tools = tooling()
    target_tree = baseline.commit(repo, target)
    if directory.is_relative_to(repo) or directory.exists():
        raise ValueError('target baseline repair needs a new evidence directory outside the candidate worktree')
    original_bytes = baseline.blob(repo, target, characterization.BASELINE)
    original = characterization.baseline_value(original_bytes)
    directory.mkdir(parents=True)
    (directory / 'original-baseline.json').write_bytes(original_bytes)
    target_probe = probes.probe(repo, target, directory, 'target')
    refreshed = refresh(original, target_probe)
    root = directory / 'source'
    staging.git(repo, 'worktree', 'add', '--detach', str(root), target)
    path = root / characterization.BASELINE
    if path.is_symlink() or not path.is_file() or path.stat().st_mode & 0o111:
        raise ValueError('baseline repair needs the existing non-executable regular hash file')
    path.write_text(json.dumps(refreshed, indent=2) + '\n')
    staging.git(root, 'add', '--', characterization.BASELINE)
    staging.git(root, '-c', 'user.name=Vizier integrator', '-c', 'user.email=integrator@vizier.invalid',
                'commit', '-m', 'Refresh target characterization state and event hashes')
    commit = staging.git(root, 'rev-parse', 'HEAD')
    # Keep the proposal reachable even if the operator later removes its local
    # worktree. This ref is not main and carries no publication authority.
    staging.git(repo, 'update-ref', f'refs/vizier/target-baseline/{commit}', commit)
    repair_probe = probes.probe(root, commit, directory, 'repair')
    proof = {'contract': CONTRACT, 'status': STATUS, 'publishable': False,
             'target': target, 'target_tree': target_tree, 'commit': commit,
             'tree': staging.git(root, 'rev-parse', 'HEAD^{tree}'), 'tooling': tools,
             'original_baseline_sha256': characterization.digest(original_bytes),
             'baseline_sha256': characterization.digest(path.read_bytes()),
             'target_probe': target_probe, 'repair_probe': repair_probe,
             'changes': differences(original, refreshed)}
    require_proposal(repo, proof)
    if staging.git(root, 'status', '--porcelain'):
        raise ValueError('target baseline repair worktree changed during its diagnostic')
    publisher.retain(directory / 'prepared.json', characterization.encoded(proof))
    return proof


def gate(repo, proof, path):
    require_proposal(repo, proof)
    value = baseline.gate_proof(repo, proof['commit'], Path(path))
    if value['tested_commit'] != proof['commit'] or value['documentation_paths']:
        raise ValueError('baseline repair requires a full gate on its exact child commit')
    # Only portable facts enter review identity; transport may move retained files.
    return {key: value[key] for key in ('sha256', 'tested_commit', 'tested_tree', 'target_tree')}


def review_job(repo, proof, gate_path):
    checked_gate = gate(repo, proof, gate_path)
    identity = staging.digest(proof)
    binding = {'target_commit': proof['commit'], 'target_tree': proof['tree']}
    summary = {key: value for key, value in proof.items() if key not in ('target_probe', 'repair_probe')}
    items = [evidence.item('baseline-repair', summary), evidence.item('exact-child-full-gate', checked_gate)]
    for key in ('target_probe', 'repair_probe'):
        items.append(evidence.attachment(key.replace('_', '-'), key.replace('_', '-') + '.json',
                                        characterization.encoded(proof[key]), binding))
    return review.parse_job({'contract': review.CONTRACT, 'job_id': 'target-baseline-' + identity[:24],
        'base_ref': proof['commit'], 'execution_profile': 'astra-review', 'job_kind': 'semantic-review',
        'subject': 'Review an isolated repair of stale expected hashes on the accepted main target',
        'scope': [characterization.BASELINE, characterization.CHARACTERIZATION, 'compliance/cases'],
        'questions': [
            'Verify this direct child changes only expected state/event hashes from the exact target probe. '
            'Reject changed case identities, command traces, assertions, production code or proof instrumentation.',
            'Compare both complete probes and every reported before/after hash. Confirm the ordinary full '
            'gate passed on this exact child. This grants no acceptance or validation credit to the card batch.'],
        'evidence': items, 'lineage_id': 'target-baseline-' + proof['target'][:24],
        'failure_fingerprint': identity})


def reviewed(repo, proof, gate_path, receipt):
    job = review_job(repo, proof, gate_path)
    review.gate(job, receipt, proof['commit'], proof['tree'])
    return {'contract': CONTRACT, 'target': proof['target'], 'commit': proof['commit'],
            'tree': proof['tree'], 'proposal_digest': staging.digest(proof),
            'gate': gate(repo, proof, gate_path), 'review_job_digest': review.digest(job),
            'review_digest': review.digest(receipt), 'card_acceptance': False}
