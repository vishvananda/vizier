"""Issue a new report envelope for a live executor's unchanged completed work.

This helper has no signing key or disk-cache lookup. The caller must supply its
own in-memory result and observed process groups; imported JSON grants no credit.
"""

import copy
import json
import os
from pathlib import Path
import tempfile

import card_agent_integrator_attestation as attestation
import card_agent_optimistic as staging
import card_agent_preflight_bundle as bundle
import card_agent_reports as reports
import release_binding


CONTRACT = 'card-preflight-report-rebinding-v1'
NARRATIVE = frozenset(('summary', 'resolutions'))


def environment_digest():
    return staging.digest({key: value for key, value in os.environ.items()
                           if key != 'VIZIER_TIMING_FILE'})


def changed_fields(before, after):
    if not isinstance(before, dict) or not isinstance(after, dict):
        raise ValueError('report rebinding requires two complete report objects')
    if staging.digest({key: value for key, value in before.items() if key not in NARRATIVE}) != staging.digest({
            key: value for key, value in after.items() if key not in NARRATIVE}):
        raise ValueError('report rebinding cannot change source, obligations or other report fields')
    for report in (before, after):
        if 'summary' in report and not isinstance(report['summary'], str):
            raise ValueError('report summary must be text')
        resolutions = report.get('resolutions')
        if not isinstance(resolutions, dict) or any(not isinstance(value, str) or not value.strip()
                                                   for value in resolutions.values()):
            raise ValueError('report rebinding needs complete overlap explanations')
    if set(before['resolutions']) != set(after['resolutions']):
        raise ValueError('report rebinding cannot change overlap ownership keys')
    changed = sorted(key for key in NARRATIVE
                     if (key in before, before.get(key)) != (key in after, after.get(key)))
    if not changed:
        raise ValueError('report rebinding requires changed wording')
    return changed


def require_prior(prior, groups, binding, request, root):
    if staging.digest(prior['binding']) != staging.digest(binding):
        raise ValueError('completed validation authority changed before report rebinding')
    previous = Path(prior['directory']) / 'result.json'
    if staging.digest(json.loads(bundle.regular_bytes(previous))) != staging.digest(prior):
        raise ValueError('executor result changed after its successful execution')
    proof = attestation.inspect(previous, request, root, prior['report'],
                                vocabulary_refresh=binding.get('vocabulary_refresh'))
    bundle.require_groups(prior['receipt'], groups)
    source = release_binding.source(root)
    if (source['commit'], source['tree']) != (binding['commit'], binding['tree']):
        raise ValueError('report rebinding requires the exact validated source')
    return proof, source


def rebind(prior, groups, report, binding, request, root, output_parent):
    root, output_parent = Path(root).resolve(), Path(output_parent).resolve()
    if output_parent.is_relative_to(root):
        raise ValueError('rebound evidence must remain outside the validated worktree')
    changed = changed_fields(prior['report'], report)
    proof, source = require_prior(prior, groups, binding, request, root)
    previous = Path(prior['directory']) / 'result.json'
    value = copy.deepcopy(prior)
    value['report'] = copy.deepcopy(report)
    # Normalization may have moved HEAD after the initial report. Preserve its
    # original target while delivering the updated wording to all consumers.
    review = value['receipt'].get('review')
    if isinstance(review, dict):
        for key in changed:
            if key in report:
                review[key] = copy.deepcopy(report[key])
            else:
                review.pop(key, None)
    value['report_rebinding'] = {'contract': CONTRACT, 'parent_result': reports.describe(previous),
        'parent_attestation': proof, 'changed_fields': changed,
        'report_digest': staging.digest(report), 'reused_validation': True}
    directory = Path(tempfile.mkdtemp(prefix='check-', dir=output_parent))
    value['directory'] = str(directory)
    value['reused_completed_preflight'] = True
    # A failed transport retry reads the same new immutable result. Do not
    # rewrite its predecessor or manufacture new process observations.
    with (directory / 'result.json').open('x') as stream:
        json.dump(value, stream, indent=2)
        stream.write('\n')
    attestation.inspect(directory / 'result.json', request, root, report,
                        vocabulary_refresh=binding.get('vocabulary_refresh'))
    if release_binding.source(root) != source:
        raise ValueError('source changed during report rebinding')
    return value
