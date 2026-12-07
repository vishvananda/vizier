"""Predict from Git alone that full's characterization refresh will refuse this tree's behavior baseline.

Full's third normalization step (card_agent_integrator_characterization.refresh) probes the target and the
normalized candidate, then accepts each hash in the candidate's `policy/card-scale-behavior.json` only when it
is the target's own or the one it just proved, and rewrites the file with the proved values. A baseline the
batch leaves as the target's therefore always passes, whatever the batch changed: the refresh re-records it.
What fails is a baseline the batch changed to values proved on some other tree. Batch a9a5978c (2026-09-26)
carried a baseline its previous round had re-recorded by hand, before main advanced and before normalization
regenerated the card catalogs the event chains hash; the refresh refused it 18 minutes into the full gate, and
the repair was to restore the target's baseline.

The prediction needs no probe. A changed baseline is trusted only when normalization itself wrote it (the
commit `execution.run_normalization` makes) on a descendant of the target, and no characterization input
changed since: the catalogs the compliance adapter compiles, the engine crates and Cargo files, and the
retained cases. Anything else gets a finding naming the restore, which costs nothing: the refresh proves and
re-records the baseline from the target's values in the same full run.
"""

import json
import subprocess

import card_agent_characterization as legacy
from card_agent_process import git

CHECK = 'characterization-baseline'
NORMALIZATION = ('Vizier Card Agent', 'Normalize optimistic consolidation artifacts')
# What the probe (`card_agent_integrator_probe`, `characterization_tests::card_agent_publication_probe`) reads:
# crates/vizier-compliance/build.rs concatenates these catalogs into the pack every case compiles against.
CATALOGS = ('fixtures/cards/vertical-slice.jsonl', 'fixtures/cards/unlimited-candidates.jsonl',
            ':(glob)fixtures/cards/sets/*/candidates.jsonl')
ENGINE = ('crates', 'Cargo.toml', 'Cargo.lock', 'rust-toolchain.toml')
SHOWN = 5


def rows(root, commit):
    """The baseline's identities and hashes at `commit`, or None when it has none."""
    if not git(root, 'ls-tree', commit, '--', legacy.BASELINE):
        return None, None
    value = json.loads(legacy.blob(root, commit, legacy.BASELINE))
    return value, [[case.get(key) for key in (*legacy.IDENTITY, *legacy.HASHES)] for case in value.get('cases', [])]


def writer(root, base, head):
    """The commit in base..head that wrote HEAD's baseline, or None when a merge resolved it.

    A merge that took one side's baseline unchanged is not a writer; Git's history simplification follows that
    side to the commit that wrote it.
    """
    blob = git(root, 'rev-parse', f'{head}:{legacy.BASELINE}')
    for line in git(root, 'log', '--format=%H %P', f'{base}..{head}', '--', legacy.BASELINE).splitlines():
        commit, *parents = line.split()
        if git(root, 'rev-parse', f'{commit}:{legacy.BASELINE}') == blob:
            return None if len(parents) > 1 else commit
    return None


def inputs(baseline):
    return (*CATALOGS, *ENGINE, *legacy.baseline_case_paths(baseline))


def restore_command(base):
    return (f'git restore --source={base} -- {legacy.BASELINE} && git add {legacy.BASELINE} && '
            "git commit -m 'Restore the target characterization baseline'")


def finding(root, base, head='HEAD'):
    """None, or the failure that says why the refresh will refuse HEAD's baseline and what to run."""
    head = git(root, 'rev-parse', head)
    _, before = rows(root, base)
    current, after = rows(root, head)
    if before is None or after is None or before == after:
        return None
    commit = writer(root, base, head)
    if commit is None:
        reason = 'a merge resolved it, so no normalization proved it on this tree'
    else:
        author, subject = git(root, 'log', '-1', '--format=%an%x00%s', commit).split('\0', 1)
        label = f'{commit[:12]} ("{subject}")'
        if (author, subject) != NORMALIZATION:
            reason = (f'{label} recorded it outside normalization, which regenerates the card catalogs the event '
                      'chains hash before the refresh proves them')
        elif subprocess.run(('git', 'merge-base', '--is-ancestor', base, commit), cwd=root,
                            stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL).returncode:
            reason = f'normalization recorded it at {label} on an earlier target'
        elif moved := git(root, 'diff', '--no-renames', '--name-only', commit, head, '--',
                          *inputs(current)).splitlines():
            reason = (f'{len(moved)} characterization input(s) changed since normalization recorded it at {label}: '
                      + ', '.join(moved[:SHOWN]) + (', ...' if len(moved) > SHOWN else ''))
        else:
            return None
    return {'check': CHECK, 'command': restore_command(base), 'message': (
        f'HEAD changes {legacy.BASELINE} from TASK.target, and {reason}. Full\'s characterization refresh '
        '(normalization-2, after about fifteen minutes of preparation) accepts only the target\'s hashes or the '
        'ones it proves on the normalized tree, and refuses the rest as "an unproven characterization hash". '
        'Restore the target\'s baseline and commit; the refresh proves and re-records it in the same full run: '
        + restore_command(base))}
