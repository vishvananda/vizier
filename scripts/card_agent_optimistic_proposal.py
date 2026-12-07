"""The shared, side-effect-free consolidation report and source contract."""

import subprocess

import card_agent_foundation_family as foundation_family
import card_agent_foundation_template as foundation_template
import card_agent_optimistic as staging
from card_agent_optimistic_scope import report_scope


def check(root, manifest, report, *, ancestors=()):
    if not isinstance(report, dict):
        raise ValueError('reply with one JSON object')
    if staging.git(root, 'status', '--porcelain') or subprocess.run(
            ('git', 'rev-parse', '-q', '--verify', 'MERGE_HEAD'), cwd=root,
            stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL).returncode == 0:
        raise ValueError('consolidation worktree must be clean with no merge in progress')
    head = staging.git(root, 'rev-parse', 'HEAD')
    required = [*ancestors, manifest['target'], *[p['candidate']['commit'] for p in manifest['packets']]]
    for key in ('scope_amendment', 'target_reconciliation', 'packet_drop'):
        # A successor of a batch with no retained work (a round withdrawn before it started) carries None.
        if manifest.get(key) and manifest[key]['prior_commit']:
            required.append(manifest[key]['prior_commit'])
    for ancestor in dict.fromkeys(required):
        try:
            staging.git(root, 'merge-base', '--is-ancestor', ancestor, head)
        except subprocess.CalledProcessError as error:
            raise ValueError(f'HEAD must contain {ancestor}; merge it') from error
    if report.get('target') != head:
        raise ValueError(f'report target must be HEAD ({head})')
    if report.get('manifest_digest') != staging.digest(manifest):
        raise ValueError('manifest_digest must be copied from TASK')
    if report.get('obligations') != manifest['obligations']:
        raise ValueError('consolidation must preserve all original evidence obligations')
    resolutions = report.get('resolutions')
    if (not isinstance(resolutions, dict) or set(resolutions) != set(manifest['overlaps'])
            or any(not isinstance(value, str) or not value.strip() for value in resolutions.values())):
        raise ValueError('explain canonical ownership/removal for each overlap with non-empty resolution text')
    if report.get('remaining_duplication') != []:
        raise ValueError('temporary production duplication must be removed before handoff')
    # A foundation packet's registration is the obligation that releases its family's cards, and a keyword
    # family's class template releases its keyword-only creatures without a model.
    for packet in manifest['packets']:
        try:
            foundation_family.committed_proof(root, head, packet['job'])
            foundation_template.committed_templates(root, head, packet['job'])
        except ValueError as error:
            raise ValueError(f"consolidation dropped {packet['job']['job_id']}'s registration: {error}") from error
    report_scope(manifest, report, root, head)
    # The gate stays pinned, a changed test file keeps its tests unless the report names the removals, and
    # every file under scripts/ the integrator changed is listed with its reason (tooling_changes).
    from card_agent_integrator_authority import require_report
    require_report(root, manifest, report, head)
    return {'commit': head, 'tree': staging.git(root, 'rev-parse', 'HEAD^{tree}'),
            'manifest_digest': staging.digest(manifest)}
