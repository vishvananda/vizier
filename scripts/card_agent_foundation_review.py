"""Review a foundation-role packet without a model: its exact candidate, checks and receipts.

On 2026-09-22 the owner gave foundation and pioneer packets the stronger
editor (`profiles.FOUNDATION_EDIT`) and dropped their model packet review:
they go from implementation to the integrator, which runs on the same model
and runs the full gates. Only the model review turn is dropped. Everything
that review stage checks deterministically still runs:

- here, from Git objects: the candidate is one commit directly on its
  assignment base, with its declared tree, bundle and changed paths, inside
  its grant and path bound, covering every required path, and carrying the
  foundation editor's lane receipt;
- in the runner (`certify_seeded`): the same seed checks, then `check`,
  `gates` and the authority audit on exactly that tree.

A family foundation (`card_agent_foundation_family`) must also register every
family it builds: the review refuses it unless `policy/proven-features.json` at
the candidate commit, decoded by the registry's own validator, references each
family with proof cases present in that tree, and the runner's `check` runs
them. Every family the registry names there declares its class template kind
(`"template"`, `card_agent_foundation_template`). A family declared `keyword`
or `shape` must also declare that template, with the other keywords its case
was checked against, and the runner's `check` runs it as written, without the
keyword on its generic subject, and with each covered exemplar in its place. A
family declared `none` (the world rule, a next-upkeep draw, bands with other)
says why in `template_reason`, and before the runner starts the review weighs
that against the pending cards the family holds
(`card_agent_foundation_opt_out`): mostly keyword-only or whole-text shape
cards fail it. The receipt names its own profile and the reason no model ran, so the
handoff, the integrator and the dashboard can tell it from a model review. The
handoff repeats the Git checks and rereads the retained runner state. If
certification fails on an editor mistake, a checked retry may exceptionally
seed the same retained draft into a metered packet reviewer; routine foundation
packets still use only this native check.
"""

import hashlib
import json
from pathlib import Path
import re

import card_agent_contract as contract
import card_agent_draft as draft
import card_agent_foundation_family as foundation_family
import card_agent_foundation_template as foundation_template
import card_agent_reports as reports
from card_agent_paths import ROOT
from card_agent_process import git
from card_agent_profiles import FOUNDATION_EDIT, trusted_role_execution

PROFILE = 'native-foundation-review'
CHECKS = 'card-foundation-review-v1'
RECEIPT = 'card-agent-native-receipt-v1'
# Why no model reviewed the packet: its editor was the foundation role.
REASON = 'foundation-editor'
# The evidence key for the families declared `"template": "none"` and their pending cards (`opt_outs`).
OPT_OUTS = 'template_opt_outs'
# Recorded when the review held shape template rows to composition (design/card-template-composition.md).
COMPOSITION = 'template_composition'
# What the runner's no-model review runs on the seeded tree (card-agent-runner.py NO_MODEL_REVIEW_CHECKS).
RUNNER_CHECKS = ('check', 'gates', 'audit')
# The executor files whose bytes decide this review.
TOOLS = {'review_sha256': 'card_agent_foundation_review.py',
         'runner_sha256': 'card-agent-runner.py',
         'tools_sha256': 'card_agent_tools.py'}
COMMIT = re.compile(r'[0-9a-f]{40}')
DIGEST = re.compile(r'[0-9a-f]{64}')


def applies(job):
    """Whether this packet's review is the no-model foundation check."""
    return job.get('execution_profile') == FOUNDATION_EDIT and 'template_generation' not in job


def renamed_listing(repo, base, commit):
    """The paths a runner before e87b360c3d recorded: Git's rename-detecting listing, a move's source left out.

    Its candidates are immutable, and the changeling foundation corpus-fnd-60c183c7 is one. `review` checks
    the grant on the full listing first, so accepting exactly this receipt admits no path the grant refuses.
    """
    listed = git(repo, 'diff', '--find-renames', '--name-only', '-z', base, commit, text=False, strip=False)
    return sorted(name.decode('utf-8') for name in listed.split(b'\0') if name)


def native(job):
    """Whether a packet's review runs no model: a template packet's or a foundation packet's."""
    import card_agent_class_review as class_review
    return applies(job) or class_review.applies(job)


def execution():
    """The review's execution receipt: its role, reason, check version and exact tooling."""
    scripts = ROOT / 'scripts'
    return {'contract': RECEIPT, 'profile': PROFILE, 'checks': CHECKS, 'reason': REASON,
            'executor': {'workflow_commit': git(ROOT, 'rev-parse', 'HEAD'),
                         **{key: hashlib.sha256((scripts / name).read_bytes()).hexdigest()
                            for key, name in TOOLS.items()}}}


def trusted_execution(value):
    """Validate a no-model foundation receipt's role facts without consulting this deployment."""
    if (not isinstance(value, dict) or set(value) != {'contract', 'profile', 'checks', 'reason', 'executor'}
            or value['contract'] != RECEIPT or value['profile'] != PROFILE or value['checks'] != CHECKS
            or value['reason'] != REASON):
        return False
    executor = value['executor']
    return (isinstance(executor, dict) and set(executor) == {'workflow_commit', *TOOLS}
            and isinstance(executor['workflow_commit'], str)
            and COMMIT.fullmatch(executor['workflow_commit']) is not None
            and all(isinstance(executor[key], str) and DIGEST.fullmatch(executor[key]) is not None
                    for key in TOOLS))


def review(repo, job, candidate, *, current_rules=True, composition=True):
    """Verify one foundation candidate against its assignment from Git objects; return the evidence."""
    if not applies(job):
        raise ValueError('a no-model foundation review needs a foundation-role packet')
    contract.parse_job(job)
    base, commit = job['base_ref'], candidate.get('commit')
    if (candidate.get('contract') != 'card-edit-candidate-v1' or candidate.get('job_id') != job['job_id']
            or candidate.get('base_commit') != base or candidate.get('claims') != job['claims']
            or not isinstance(commit, str) or COMMIT.fullmatch(commit) is None):
        raise ValueError('foundation candidate differs from its assignment')
    receipt = candidate.get('execution')
    if (not isinstance(receipt, dict) or receipt.get('profile') != FOUNDATION_EDIT
            or not trusted_role_execution(FOUNDATION_EDIT, receipt)):
        raise ValueError('foundation candidate lacks its foundation editor lane receipt')
    bundle = Path(str(candidate.get('bundle') or ''))
    if (not bundle.is_absolute() or bundle.is_symlink() or not bundle.is_file()
            or hashlib.sha256(bundle.read_bytes()).hexdigest() != candidate.get('bundle_sha256')):
        raise ValueError('foundation candidate bundle changed')
    git(repo, 'bundle', 'verify', str(bundle))
    if git(repo, 'rev-parse', '--verify', commit + '^{commit}') != commit:
        raise ValueError('foundation candidate commit is missing')
    tree = git(repo, 'rev-parse', commit + '^{tree}')
    if tree != candidate.get('tree') or git(repo, 'show', '-s', '--format=%P', commit).split() != [base]:
        raise ValueError('foundation candidate must be one commit directly on its assignment base')
    listed = git(repo, 'diff', '--no-renames', '--name-only', '-z', base, commit, text=False, strip=False)
    changed = sorted(name.decode('utf-8') for name in listed.split(b'\0') if name)
    grant = job['path_grant']
    if (not changed or len(changed) > grant['max_changed_files']
            or not all(contract.grant_allows(grant, path) for path in changed)
            or not set(grant['required']) <= set(changed)):
        raise ValueError('foundation candidate changes paths outside its grant or omits required paths')
    reported = sorted(candidate.get('changed_paths') or ())
    if reported != changed and reported != renamed_listing(repo, base, commit):
        raise ValueError('foundation candidate misreports its changed paths')
    # A family foundation is done only when the registry, read by its own validator at this exact commit,
    # references every family it builds with proof cases that exist here. The runner's `check` then runs
    # those cases on this tree, so the certification below covers them too.
    registered = foundation_family.committed_proof(repo, commit, job)
    # A keyword family is done only with its class template, which `check` then runs with its mutant and the
    # covered exemplars on this tree.
    # `current_rules=False` re-checks a review recorded before these rules asked for its families' templates;
    # the handoff then holds the consolidated proposal to them instead (`card_agent_optimistic_handoff`).
    templated = (foundation_template.committed_templates(repo, commit, job, composition=composition)
                 if current_rules else {})
    if current_rules:
        # A foundation may register families under new names; each needs its template classification too.
        foundation_template.committed_classification(repo, commit, job['base_ref'])
    return {'checks': CHECKS, 'reason': REASON, 'editor_profile': FOUNDATION_EDIT,
            'commit': commit, 'tree': tree, 'changed_paths': changed,
            'bundle_sha256': candidate['bundle_sha256'], **({'registered': registered} if registered else {}),
            **({'templates': templated} if templated else {}),
            **({COMPOSITION: True} if templated and composition else {})}


def opt_outs(repo, job, candidate):
    """Refuse a `"template": "none"` declaration the pending pool contradicts; return what was measured.

    It reads the whole pending pool, so it runs once before the runner starts and is recorded in the
    evidence, not repeated by `require_review`.
    """
    import card_agent_foundation_opt_out as opt_out
    return opt_out.check(opt_out.report(repo, candidate['commit'], job))


def certification(state_path, candidate):
    """The runner's retained record that `check`, `gates` and the audit passed on this exact tree."""
    try:
        state = json.loads(draft.read_bounded(Path(state_path)))
    except OSError as error:
        raise ValueError("the runner retained no certification for this foundation candidate") from error
    if (not isinstance(state, dict) or state.get('stage') != 'certified'
            or state.get('reviewed_without_model') is not True
            or state.get('certified_tree') != candidate.get('tree')
            or state.get('checks') != list(RUNNER_CHECKS)):
        raise ValueError("the runner did not certify this foundation candidate's exact tree")
    return {'checks': list(RUNNER_CHECKS), 'tree': candidate['tree'],
            'runner_state': reports.describe(Path(state_path))}


def receipt(identity, implementation, evidence, attestation=None):
    """A completed packet review that accepts the candidate unchanged, and says why no model ran.

    `attestation` is what the runner's retained state says its checks applied (`card_agent_review
    .runner_attestation`): the serialized-boundary rule, which the handoff repeats only under a review that saw it.
    """
    from card_agent_review import digest
    return {'contract': 'card-packet-review-v1', 'job_id': identity,
            'implementation_digest': digest(implementation), 'reviewed_digest': digest(implementation),
            'result': {'decision': 'completed',
                       'summary': ('No model review: the editor was the foundation role '
                                   f'({FOUNDATION_EDIT}). The runner passed check, gates and the '
                                   "authority audit on the candidate's exact tree.")},
            'execution': execution(), 'foundation_review': evidence, **(attestation or {})}


def require_receipt(identity, implementation, value):
    """The shape every recorded no-model foundation review has; `review` supplies the proof."""
    from card_agent_review import digest
    evidence = value.get('foundation_review') if isinstance(value, dict) else None
    if (not isinstance(evidence, dict) or value.get('contract') != 'card-packet-review-v1'
            or value.get('job_id') != identity
            or value.get('implementation_digest') != digest(implementation)
            or value.get('reviewed_digest') != digest(implementation)
            or value.get('result', {}).get('decision') != 'completed'
            or not trusted_execution(value.get('execution'))
            or evidence.get('checks') != CHECKS or evidence.get('reason') != REASON
            or evidence.get('commit') != implementation.get('commit')
            or evidence.get('tree') != implementation.get('tree')
            or not isinstance(evidence.get('certification'), dict)):
        raise ValueError('no-model foundation review receipt is incomplete or names another candidate')


def require_review(repo, job, candidate, value):
    """Accept recorded evidence only by repeating the Git review and rereading the runner's record."""
    require_receipt(job['job_id'], candidate, value)
    recorded = dict(value['foundation_review'])
    certified = recorded.pop('certification')
    recorded.pop(OPT_OUTS, None)   # measured once over the pending pool, before certification
    # The template rules tighten over time (registry-declared kinds, 2026-09-24): a review recorded without
    # templates is repeated without them, and every other fact must still match exactly. The enters-gain-life
    # foundation, reviewed before its family was declared a shape, blocked batch edd316af here although the
    # consolidated tree carried the template.
    # Shape rows had to compose from 2026-09-26 01:50: batch dd05377a froze the dies-draw and enters-pump-target
    # foundations reviewed just before, and blocked here although its merged tree declared the composition.
    if recorded != review(repo, job, candidate, current_rules='templates' in recorded,
                          composition=COMPOSITION in recorded):
        raise ValueError('no-model foundation review evidence differs from a fresh review')
    state = (certified.get('runner_state') or {}).get('path')
    if not isinstance(state, str) or certified != certification(Path(state), candidate):
        raise ValueError("no-model foundation review lost the runner's retained certification")
