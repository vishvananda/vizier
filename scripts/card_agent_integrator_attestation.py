"""Bind a successful in-turn full preflight to the report a worker submits.

This record alone provides no reuse or acceptance credit; it prevents submitting
a tree, manifest or tooling revision other than the one checked within the turn.
The optional producer adoption contract authenticates actual executor evidence
separately. Semantic review and publication checks still apply to that source.
"""

import json
from pathlib import Path
import re
import subprocess

import card_agent_baseline as baseline
import card_agent_optimistic as staging
import card_agent_reports as reports
from workflow_test_lane import binding as tooling_binding
from card_agent_paths import ROOT

CONTRACT = 'card-integrator-preflight-attestation-v1'
FIELDS = ('batch', 'round', 'head', 'target', 'manifest_digest')


def without_attestation(report):
    return {key: value for key, value in report.items() if key != 'preflight'}


def validation_source(root, commit, tree, receipt, vocabulary_refresh):
    """Keep the immutable proposal distinct from an admitted prepared tree."""
    if vocabulary_refresh is None:
        if receipt.get('vocabulary') is not None or receipt.get('commit') != commit or receipt.get('tree') != tree:
            raise ValueError('ordinary preflight must validate the submitted tree')
        return commit, tree
    from card_agent_optimistic_vocabulary_refresh import verify_refresh
    import card_agent_characterization as characterization
    authority = receipt['vocabulary']['authority']
    source = authority['plan']['evidence']['source']
    checked = receipt['commit']
    checked_tree = staging.git(root, 'rev-parse', checked + '^{tree}')
    encoded = characterization.blob(root, checked, characterization.BASELINE)
    if (receipt.get('proposal_commit') != commit or source['proposal_commit'] != commit
            or receipt.get('tree') != checked_tree
            or vocabulary_refresh['authority_digest'] != staging.digest(authority)
            or vocabulary_refresh['source_commit'] != source['source_commit']
            or vocabulary_refresh['base_commit'] != source['base_commit']
            or vocabulary_refresh['after_sha256'] != characterization.digest(encoded)):
        raise ValueError('prepared validation must bind the proposal and current vocabulary authority')
    verify_refresh(receipt, root, authority, encoded, vocabulary_refresh)
    return checked, checked_tree


def inspect(path, request, root, report, *, vocabulary_refresh=None):
    if path.is_symlink() or not path.is_file() or path.stat().st_size > 32 * 1024 * 1024:
        raise ValueError('final preflight needs a bounded regular result file')
    if staging.git(root, 'status', '--porcelain'):
        raise ValueError('final preflight requires the clean committed worktree')
    commit = staging.git(root, 'rev-parse', 'HEAD')
    return inspect_result(json.loads(path.read_text()), request, root, report, commit=commit,
                          tools=tooling_binding(ROOT), preflight_sha256=reports.describe(path)['sha256'],
                          vocabulary_refresh=vocabulary_refresh)


def inspect_result(value, request, root, report, *, commit, tools, preflight_sha256, vocabulary_refresh=None):
    """Recheck imported executor evidence against an explicit committed source.

    The caller authenticates the original result bytes before remapping retained
    evidence paths. This function alone does not establish producer authority.
    """
    binding, receipt = value.get('binding', {}), value.get('receipt', {})
    tree = staging.git(root, 'rev-parse', commit + '^{tree}')
    expected = {'batch': request['batch'], 'round': request['round'], 'head': request['head'], 'target': request['target'],
                'manifest_digest': request['manifest_digest'], 'commit': commit, 'tree': tree,
                'tooling_input_digest': tools['input_digest'], 'vocabulary_refresh': vocabulary_refresh}
    if (value.get('contract') != 'card-integrator-preflight-v1' or value.get('check') != 'full'
            or value.get('status') != 'passed' or value.get('submitted') is not False
            or value.get('failures') != [] or not tools['clean_inputs']
            or any(binding.get(key) != item for key, item in expected.items())
            or value.get('report') != without_attestation(report)
            or receipt.get('manifest') != request['manifest']):
        raise ValueError('full preflight does not bind this final report, tree, manifest and committed tooling')
    checked, checked_tree = validation_source(root, commit, tree, receipt, vocabulary_refresh)
    validation = receipt.get('validation', {})
    complete = 'final preflight requires complete normalization and validation for the submitted tree'
    if validation.get('commit') != checked or validation.get('tree') != checked_tree:
        raise ValueError(complete)
    # Exactly the stages the executor runs for this manifest and proposal: a fixed count of three refused every
    # fallback round, whose bench board refresh is a fourth (batch f880427655, 2026-10-19).
    import card_agent_optimistic_execution as execution
    try:
        execution.require_normalization(receipt.get('normalization'), request['manifest'], root,
                                        receipt.get('proposal_commit', commit))
    except ValueError as error:
        raise ValueError(f'{complete}: {error}') from error
    import card_agent_packet_union as union
    union.require_validation(validation, request['manifest'], root, checked, checked_tree)
    # A vocabulary preparation's logs (its artifact normalization: two stages, or
    # three on the fallback path) belong to the authority host. Its fresh
    # resolution revalidates them; verify_refresh binds their exact descriptors
    # and the refresh after them. Only the refresh and validation execute on
    # this worker.
    prepared = (receipt['vocabulary']['authority']['plan']['evidence']['source']['normalization']
                if vocabulary_refresh else [])
    local_normalization = receipt['normalization'][len(prepared):]
    for descriptor in [*value.get('logs', []), validation['gate'],
                       *[step['log'] for step in local_normalization + validation['checks']]]:
        if reports.describe(Path(descriptor['path'])) != descriptor:
            raise ValueError('final preflight evidence changed: ' + descriptor['path'])
    if baseline.gate_proof(root, checked, Path(validation['gate']['path']),
                           base=request['target']) != validation.get('gate_proof'):
        raise ValueError('final preflight gate differs from its retained proof')
    if vocabulary_refresh is None:
        # The evidence contract adoption and the handoff apply to this receipt after the turn: the
        # normalization chain from the proposal, the retained logs, the production gate command and its
        # exact-commit proof. A vocabulary refresh's first logs live on the authority host, which checks them.
        import card_agent_optimistic_handoff as handoff
        handoff.validation_proof(adoptable(receipt, commit), root)
    result = {'contract': CONTRACT, **{key: request[key] for key in FIELDS},
            'commit': commit, 'tree': tree, 'tooling_input_digest': tools['input_digest'],
            'report_digest': staging.digest(without_attestation(report)),
            'gate_sha256': validation['gate']['sha256'], 'preflight_sha256': preflight_sha256}
    if vocabulary_refresh is not None:
        result['vocabulary'] = {**vocabulary_refresh, 'validation_commit': checked, 'validation_tree': checked_tree}
    return result


def adoptable(receipt, commit):
    """The preflight receipt as adoption hands it to the handoff: normalization starts at the proposal it
    began from (`card_agent_preflight_adoption.adopt`)."""
    return {**receipt, 'proposal_commit': commit,
            'preflight_adoption': {'normalization_base': receipt.get('proposal_commit', commit)}}


def latest(directory, request, root, report, *, vocabulary_refresh=None):
    paths = list(Path(directory).glob('check-*/result.json'))
    if len(paths) > 512:
        raise ValueError('preflight result inventory exceeds its bound; retain evidence and use a fresh checked directory')
    failures = []
    for path in sorted(paths, key=lambda item: item.stat().st_mtime_ns, reverse=True):
        try:
            return inspect(path, request, root, report, vocabulary_refresh=vocabulary_refresh)
        except (ValueError, OSError, KeyError, TypeError, subprocess.SubprocessError) as error:
            failures.append(str(error))
    raise ValueError('run TASK.preflight with --checks full for this final report, then --checks final; '
                     + (failures[0] if failures else 'no successful full preflight is retained'))


def require(value, request, repo, commit, report, *, tooling_digest, vocabulary_refresh=None):
    expected = {'contract': CONTRACT, **{key: request[key] for key in FIELDS},
                'commit': commit, 'tree': staging.git(repo, 'rev-parse', commit + '^{tree}'),
                'tooling_input_digest': tooling_digest,
                'report_digest': staging.digest(without_attestation(report))}
    extra = set()
    if vocabulary_refresh is not None:
        vocabulary = value.get('vocabulary') if isinstance(value, dict) else None
        if (not isinstance(vocabulary, dict)
                or set(vocabulary) != set(vocabulary_refresh) | {'validation_commit', 'validation_tree'}
                or any(vocabulary.get(key) != item for key, item in vocabulary_refresh.items())
                or any(not isinstance(vocabulary.get(key), str) or not re.fullmatch('[0-9a-f]{40}', vocabulary[key])
                       for key in ('validation_commit', 'validation_tree'))):
            raise ValueError('submission requires its exact final preflight and current vocabulary authority')
        extra.add('vocabulary')
    if (not isinstance(value, dict) or set(value) != set(expected) | {'gate_sha256', 'preflight_sha256'} | extra
            or any(value.get(key) != item for key, item in expected.items())
            or any(not isinstance(value.get(key), str) or not re.fullmatch('[0-9a-f]{64}', value[key])
                   for key in ('gate_sha256', 'preflight_sha256'))):
        raise ValueError('submission requires its exact final preflight and the deployed tested tooling inputs')
    return value
