"""Review a template packet natively: exact outputs and promotion, no model.

A template packet's cases are rendered from admitted foundation templates, and
its assignment fixes every output's SHA-256. Whether those cases express the
card was settled when the foundation and its template were admitted. What is
left for packet review is whether this candidate is exactly that assignment,
which Git objects answer without a model, a credential or a quota. The handoff
repeats the same check, so the review's own record is not the only evidence.

The review does not rerun accepted-base admission. The editor already ran it
in a fresh checkout of the same base and refused any inventory that differs
from the reserved descriptor; the descriptor is part of the admitted job's
digest, and the integrator's focused tests and gates execute the cases on the
combined tree. A second admission would cost minutes of build per packet to
re-derive bytes this check already compares.

Not covered here: the playtest evidence file the grant allows is derived, and
the integrator's publication normalization regenerates and gates it.
"""

import hashlib
import json
from pathlib import Path
import re

import card_agent_class_assignment as assignment
import card_agent_contract as contract
import card_agent_draft as draft
import card_agent_git_objects as objects
import card_agent_reports as reports
import card_promotion
import card_support
from card_agent_paths import ROOT
from card_agent_process import git

PROFILE = 'native-template-review'
CHECKS = 'card-template-review-v1'
RECEIPT = 'card-agent-native-receipt-v1'
# The executor files whose bytes decide this review, pinned the way an editor
# candidate's executor provenance pins its helpers.
TOOLS = {'review_sha256': 'card_agent_class_review.py',
         'assignment_sha256': 'card_agent_class_assignment.py',
         'promotion_sha256': 'card_promotion.py'}
COMMIT = re.compile(r'[0-9a-f]{40}')
DIGEST = re.compile(r'[0-9a-f]{64}')


def applies(job):
    """Whether this packet's review is the native check rather than a model."""
    return assignment.FIELD in job


def review_assignment(job):
    """The assignment a packet review of `job` retains, before any review-base pin.

    A model review runs the packet under the reviewer's profile. The native
    review starts no runner, so it keeps the packet's own assignment: no model
    profile applies, and one it named would not parse as a job. A foundation
    packet's no-model review also keeps its own (card_agent_foundation_review).
    """
    import card_agent_foundation_review as foundation_review
    return (dict(job) if applies(job) or foundation_review.applies(job)
            else {**job, 'execution_profile': 'opus-packet-review'})


def execution():
    """The review's execution receipt: its role, check version and exact tooling."""
    scripts = ROOT / 'scripts'
    return {'contract': RECEIPT, 'profile': PROFILE, 'checks': CHECKS,
            'executor': {'workflow_commit': git(ROOT, 'rev-parse', 'HEAD'),
                         **{key: hashlib.sha256((scripts / name).read_bytes()).hexdigest()
                            for key, name in TOOLS.items()}}}


def trusted_execution(value):
    """Validate the role facts of a native receipt without consulting this deployment.

    Like a model lane receipt, it must survive a later executor change, so the
    tooling digests are checked for shape here; the handoff's own rerun of
    `review` is what makes the verdict independent of them.
    """
    if (not isinstance(value, dict) or set(value) != {'contract', 'profile', 'checks', 'executor'}
            or value['contract'] != RECEIPT or value['profile'] != PROFILE or value['checks'] != CHECKS):
        return False
    executor = value['executor']
    return (isinstance(executor, dict) and set(executor) == {'workflow_commit', *TOOLS}
            and isinstance(executor['workflow_commit'], str)
            and COMMIT.fullmatch(executor['workflow_commit']) is not None
            and all(isinstance(executor[key], str) and DIGEST.fullmatch(executor[key]) is not None
                    for key in TOOLS))


def check_descriptor(repo, job, commit):
    """Every assigned output exists at `commit` with exactly its assigned bytes."""
    files = objects.regular_many(repo, commit, sorted({*assignment.generated_paths(job),
                                                       *assignment.instance_records(job)}))
    assignment.check_contents(job, files.__getitem__)


def editor_declaration(candidate):
    """The editor's retained state must say it generated this exact candidate without a model."""
    path = Path(candidate['bundle']).parent / 'state.json'
    try:
        state = json.loads(draft.read_bounded(path))
    except OSError as error:
        # A missing declaration is a rejection, not an operational fault that retains the review's capacity.
        raise ValueError("template candidate lacks its editor's generated-without-model declaration") from error
    if (not isinstance(state, dict) or state.get('stage') != 'candidate'
            or state.get('generated_without_model') is not True or state.get('candidate') != candidate):
        raise ValueError("template candidate lacks its editor's generated-without-model declaration")
    return reports.describe(path)


def support_path(code, oracle_id):
    return card_support.shard_path(oracle_id, Path('fixtures/card-support') / code / 'cards').as_posix()


def review(repo, job, candidate):
    """Verify one template candidate from Git objects; return the evidence.

    Nothing the editor reported is taken as given: ancestry, changed paths,
    output bytes and support records are all read from the repository.
    """
    assignment.validate(job)
    base, commit = job['base_ref'], candidate.get('commit')
    if (candidate.get('contract') != 'card-edit-candidate-v1' or candidate.get('job_id') != job['job_id']
            or candidate.get('base_commit') != base or candidate.get('claims') != job['claims']
            or not isinstance(commit, str) or COMMIT.fullmatch(commit) is None):
        raise ValueError('template candidate differs from its assignment')
    if git(repo, 'rev-parse', '--verify', commit + '^{commit}') != commit:
        raise ValueError('template candidate commit is missing')
    tree = git(repo, 'rev-parse', commit + '^{tree}')
    if tree != candidate.get('tree') or git(repo, 'show', '-s', '--format=%P', commit).split() != [base]:
        raise ValueError('template candidate must be one commit directly on its assignment base')
    listed = git(repo, 'diff', '--no-renames', '--name-only', '-z', base, commit, text=False, strip=False)
    changed = sorted(name.decode('utf-8') for name in listed.split(b'\0') if name)
    grant = job['path_grant']
    if (not changed or len(changed) > grant['max_changed_files']
            or not all(contract.grant_allows(grant, path) for path in changed)
            or not set(grant['required']) <= set(changed)):
        raise ValueError('template candidate changes paths outside its exact assignment')
    # Generated outputs are no serialized boundary; the receipt attests the rule ran (2026-09-26).
    contract.require_declared_boundaries(changed, job)
    if set(candidate.get('changed_paths') or ()) != set(changed):
        raise ValueError('template candidate misreports its changed paths')
    # Each card is promoted in its own set: a class packet may span several.
    sets = {card['oracle_id']: contract.card_set(card) for card in job['cards']}
    shards = {identity: support_path(sets[identity], identity) for identity, _ in assignment.promotions(job)}
    if sorted(shards.values()) != sorted(grant['required']):
        raise ValueError('template support records differ from the required promotion paths')
    # Every changed path must remain a regular file: a template packet deletes nothing.
    files = objects.regular_many(repo, commit, sorted({*changed, *assignment.generated_paths(job)}))
    assignment.check_contents(job, files.__getitem__)
    previous = objects.regular_many(repo, base, sorted(shards.values()))
    records = {}
    for identity, cases in assignment.promotions(job):
        code, path = sets[identity], shards[identity]
        record = json.loads(previous[path])
        card_support.validate_record(record, Path(path), Path('fixtures/card-support') / code / 'cards')
        foundation, set_cases = card_promotion.promotion_cases(
            code, card_promotion.Promotion(identity, tuple(cases)))
        # Generation lists the card's assigned instances in its record before promotion cites them.
        listed = job[assignment.FIELD]['cards'][identity].get('instances', {})
        record = card_promotion.with_instances(record, listed)
        if json.loads(files[path]) != card_promotion.promoted_record(record, foundation, set_cases):
            raise ValueError('template support record differs from its promotion: ' + path)
        records[path] = hashlib.sha256(files[path]).hexdigest()
    return {'checks': CHECKS, 'commit': commit, 'tree': tree, 'changed_paths': changed,
            'support_records': records, 'editor_state': editor_declaration(candidate)}


def receipt(identity, implementation, evidence):
    """A completed packet review that accepts the candidate unchanged."""
    from card_agent_review import digest
    return {'contract': 'card-packet-review-v1', 'job_id': identity,
            'implementation_digest': digest(implementation), 'reviewed_digest': digest(implementation),
            'result': {'decision': 'completed',
                       'summary': 'Native template review verified the candidate against its exact assignment.'},
            'execution': execution(), 'template_review': evidence, contract.BOUNDARY_CHECK: True}


def require_receipt(identity, implementation, value):
    """The shape every recorded native review has; `review` supplies the proof."""
    from card_agent_review import digest
    evidence = value.get('template_review') if isinstance(value, dict) else None
    if (not isinstance(evidence, dict) or value.get('contract') != 'card-packet-review-v1'
            or value.get('job_id') != identity
            or value.get('implementation_digest') != digest(implementation)
            or value.get('reviewed_digest') != digest(implementation)
            or value.get('result', {}).get('decision') != 'completed'
            or not trusted_execution(value.get('execution'))
            or evidence.get('checks') != CHECKS or evidence.get('commit') != implementation.get('commit')
            or evidence.get('tree') != implementation.get('tree')):
        raise ValueError('native template review receipt is incomplete or names another candidate')


def require_review(repo, job, candidate, value):
    """Accept recorded native evidence only by repeating its review now."""
    require_receipt(job['job_id'], candidate, value)
    if value['template_review'] != review(repo, job, candidate):
        raise ValueError('native template review evidence differs from a fresh review')
