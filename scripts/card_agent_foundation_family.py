"""A family foundation packet builds one unbuilt shared rule and registers it.

The capability planner groups cards by scheduling family (`card_agent_optimistic_capability`). A family that
`policy/proven-features.json` does not reference with proof may be missing from the engine, so the planner
emits one foundation packet for it: a `typed-foundation` job with an open grant whose semantic claims name the
families it builds (`feature:<name>`). Its purpose is the rule, not its cards. It implements the rule once,
proves it with foundation cases, and registers the family with those cases as `proof`; the family's other
cards wait until that registration reaches the base, then group into ordinary consumer packets.

Registration is an exit condition, checked three times from the registry's own validator
(`card_agent_proven_features.decode`): `check` in the editor's worktree runs every registered proof case,
`audit` refuses a family the worktree does not register, and the no-model foundation review repeats the
registration check on the candidate commit before the runner certifies that tree.

A family the planner discovered from shared compiler gaps (`card_agent_gap_discovery`) is in no registry yet,
so its packet carries the entry to register (`registration`: the unproven entries and the exemplars). Every
check above also holds the landed entry to it (`require_registration`): each field the planner wrote must land
unchanged but the template classification, which the planner only proposes, and the editor may add only proof
and template fields.
"""

import json
from pathlib import Path
import re
import subprocess

import card_agent_proven_features as proven_features

REGISTRY = 'policy/proven-features.json'
# A foundation packet's semantic claim names each family it builds.
CLAIM = 'feature:'
CASES = 'compliance/cases/foundation'
CASE_ID = re.compile(r'^id = "([^"]+)";', re.M)


def families(job):
    """The families a family foundation packet builds; empty for every other job."""
    if (job.get('job_kind') != 'typed-foundation' or not job.get('path_grant', {}).get('roots')
            or not isinstance(job.get('claims'), dict)):
        return []
    return sorted(claim[len(CLAIM):] for claim in job['claims'].get('semantic', ()) if claim.startswith(CLAIM))


def applies(job):
    return bool(families(job))


REGISTRATION_KEYS = {'entries', 'exemplars'}
# The fields of a planned entry: its identity, matchers, proposed classification and discovery provenance.
PLANNED_KEYS = frozenset({'name', 'description', 'keywords', 'text_patterns', *proven_features.MATCHERS,
                          'shape', 'template', 'template_reason', 'proof', 'discovered'})
# The classification the planner proposes and the editor may change (to "none" with a reason, say).
CLASSIFICATION = frozenset({'template', 'template_reason', 'shape'})
# What a foundation editor adds to a discovered entry: its proof, why or how a class template expresses it.
LANDED_ADDITIONS = frozenset({'proof', *CLASSIFICATION, 'comment', 'substitutable',
                              *proven_features.ENTRY_TEMPLATE_KEYS})


def validate_registration(job):
    """Refuse a malformed `registration` on a family foundation job (the job contract calls this)."""
    value, names = job.get('registration'), families(job)
    if (not isinstance(value, dict) or set(value) != REGISTRATION_KEYS
            or not isinstance(value['entries'], list) or not 1 <= len(value['entries']) <= len(names)
            or value['exemplars'] != [card['oracle_id'] for card in job['cards']]):
        raise ValueError('a registration names its unproven entries and the job\'s exemplars')
    entries = proven_features.decode({'schema': 2, 'features': value['entries']})
    if any(entry['name'] not in names or entry['proof'] or 'discovered' not in entry or 'template' not in entry
           or not set(entry) <= PLANNED_KEYS for entry in entries):
        raise ValueError('a registration entry is an unproven, classified discovered entry for a family the job '
                         'builds')


def require_registration(entries, job):
    """Refuse a registry whose entries for the job's discovered families differ from the planned ones.

    An open-authority foundation (`card_agent_serialized_admission.open_authority`) also adds `boundaries`: its
    audit (`require_registered`) demands each boundary its diff opened in the needing family's entry. On
    2026-09-30 corpus-fnd-183e715e met that demand, and this check refused the very field it had added.
    """
    import card_agent_serialized_admission as serialized
    additions = LANDED_ADDITIONS | ({'boundaries'} if serialized.open_authority(job) else set())
    landed = {entry['name']: entry for entry in entries}
    for planned in (job.get('registration') or {}).get('entries', ()):
        actual = landed.get(planned['name'])
        if actual is None:
            continue   # `proof` names the missing family
        changed = sorted(key for key in set(planned) - {'proof'} - CLASSIFICATION if actual.get(key) != planned[key])
        added = sorted(set(actual) - set(planned) - additions)
        if changed or added:
            raise ValueError(f"{REGISTRY} registers {planned['name']} otherwise than its packet planned: "
                             f"{', '.join(changed + added)} differ; land the job's registration entry as written, "
                             'adding only proof and template fields (and, under open boundary authority, the '
                             'boundaries its diff opened) and changing only its template classification')


def proof(entries, names):
    """Each family's registered proof; refuse a family the registry does not reference with proof."""
    registered = {entry['name']: entry['proof'] for entry in entries}
    missing = [name for name in names if not registered.get(name)]
    if missing:
        raise ValueError(f'register {", ".join(missing)} in {REGISTRY}: a foundation packet is done when the '
                         "family's entry lists the foundation cases it adds as proof")
    return {name: list(registered[name]) for name in names}


def _require_cases(cited, available):
    absent = sorted({case for cases in cited.values() for case in cases} - set(available))
    if absent:
        raise ValueError(f'{REGISTRY} cites foundation cases that do not exist: ' + ', '.join(absent))
    return cited


def worktree_entries(root, base=None):
    """The registry in a worktree, decoded by its own validator; entries unchanged from `base`'s are inherited."""
    path = Path(root) / REGISTRY
    if path.is_symlink() or not path.is_file() or path.stat().st_size > proven_features.MAX_BYTES:
        raise ValueError(f'{REGISTRY} must be a bounded regular file')
    return proven_features.decode(json.loads(path.read_text(encoding='utf-8')),
                                  inherited=_raw_registry(root, base) if base else None)


def _raw_registry(repo, commit):
    """The registry at `commit` as JSON, not decoded: an older base need not meet today's rules.

    None when the base or its registry cannot be read: then nothing is inherited and every rule applies.
    """
    try:
        encoded = _git(repo, 'show', f'{commit}:{REGISTRY}')
    except subprocess.CalledProcessError:
        return None
    if len(encoded) > proven_features.MAX_BYTES:
        raise ValueError(f'{REGISTRY} exceeds its bound')
    return json.loads(encoded)


def worktree_cases(root):
    """Foundation case IDs with both halves present in a worktree."""
    available = set()
    for case in sorted((Path(root) / CASES).rglob('*.mtg')):
        match = CASE_ID.search(case.read_text(encoding='utf-8'))
        if match and case.with_suffix('.check').is_file():
            available.add(match.group(1))
    return available


def worktree_proof(root, job):
    """The registered proof of a foundation packet's families in a worktree ({} for any other job)."""
    names = families(job)
    if not names:
        return {}
    entries = worktree_entries(root, job['base_ref'])
    require_registration(entries, job)
    return _require_cases(proof(entries, names), worktree_cases(root))


def _git(repo, *arguments):
    return subprocess.run(('git', *arguments), cwd=repo, check=True, stdout=subprocess.PIPE,
                          stderr=subprocess.PIPE).stdout


def committed_entries(repo, commit, base=None):
    """The registry at `commit`, read from Git objects and decoded by its own validator; entries unchanged from
    `base`'s are inherited (`proven_features.decode`)."""
    entry = _git(repo, 'ls-tree', commit, '--', REGISTRY).decode()
    if not re.fullmatch(r'100644 blob [0-9a-f]{40}\t' + re.escape(REGISTRY) + r'\n', entry):
        raise ValueError(f'{REGISTRY} must be a regular file in the candidate')
    encoded = _git(repo, 'show', f'{commit}:{REGISTRY}')
    if len(encoded) > proven_features.MAX_BYTES:
        raise ValueError(f'{REGISTRY} exceeds its bound')
    return proven_features.decode(json.loads(encoded), inherited=_raw_registry(repo, base) if base else None)


def committed_cases(repo, commit):
    """Foundation case IDs with both halves present at `commit`."""
    paths = set(_git(repo, 'ls-tree', '-r', '--name-only', '-z', commit, '--', CASES).decode().split('\0')) - {''}
    found = subprocess.run(('git', 'grep', '-I', '--full-name', '-e', '^id = "', commit, '--', CASES), cwd=repo,
                           check=False, stdout=subprocess.PIPE, stderr=subprocess.PIPE)
    if found.returncode not in (0, 1):
        raise ValueError('could not read the candidate foundation cases')
    available = set()
    for line in found.stdout.decode().splitlines():
        _, path, text = line.split(':', 2)
        match = CASE_ID.match(text)
        if match and path.endswith('.mtg') and path[:-4] + '.check' in paths:
            available.add(match.group(1))
    return available


def committed_proof(repo, commit, job):
    """The same decision read from Git objects at `commit` ({} for any other job)."""
    names = families(job)
    if not names:
        return {}
    entries = committed_entries(repo, commit, job['base_ref'])
    require_registration(entries, job)
    return _require_cases(proof(entries, names), committed_cases(repo, commit))
