"""Merge a batch's candidates before the integrator model is paid to.

The integrator's first job was `git merge --no-ff COMMIT` for each reviewed
packet, resolving by hand what nobody disagrees about: generated cardpack
evidence, and two packets' insertions at one point of a shared list. Batch
53ecb6fc spent 28 of its 140 minutes and about 150 model calls there. The
executor now makes those merges itself with the same rules a carried review
candidate gets (`card_agent_seed_merge`): a generated file keeps the merged
side's copy for publication to regenerate, a set's aggregate evidence keeps
both sides' rows by row key, and a region where both sides only inserted
lines keeps both. Each clean result is a real two-parent merge, so every
candidate stays an ancestor of the proposal.

Candidates that settle completely are committed first, in whatever order
works. Then the first one with a real clash is left as a merge in progress,
its mechanical regions already settled and its markers carrying the common
ancestor's text, for the model to finish; the rest stay unmerged. A union is not a review:
nothing here checks that two kept insertions belong together, and the model is
told which files were settled this way.
"""
from pathlib import Path
import subprocess

import card_agent_seed_merge as seed_merge

IDENTITY = ('-c', 'user.name=Vizier Card Integrator', '-c', 'user.email=card-agent@vizier.invalid')


def git(root, *arguments, check=True):
    done = subprocess.run(('git', *IDENTITY, *arguments), cwd=root, text=True, errors='replace',
                          stdout=subprocess.PIPE, stderr=subprocess.PIPE)
    if check and done.returncode:
        raise RuntimeError(f"git {' '.join(arguments[:3])} failed: {done.stderr.strip()[:400]}")
    return done


def merged(root, commit):
    return git(root, 'merge-base', '--is-ancestor', commit, 'HEAD', check=False).returncode == 0


def attempt(root, commit, name):
    """Start the merge of `commit`, settle what is mechanical, and say what is left. The merge stays open."""
    ancestor = git(root, 'merge-base', 'HEAD', commit).stdout.strip()
    started = git(root, 'merge', '--no-ff', '--no-commit', commit, check=False)
    conflicts = git(root, 'diff', '--name-only', '--diff-filter=U').stdout.split()
    settled = {'generated': [], 'unioned': {}, 'evidence': {}, 'left': []}
    if conflicts:
        settled = seed_merge.resolve(root, root, ancestor, commit, conflicts)
        clean = [path for path in conflicts if path not in settled['left'] and path not in settled['generated']]
        if clean:
            git(root, 'add', '--', *clean)
    elif started.returncode:
        git(root, 'merge', '--abort', check=False)
        raise RuntimeError(f'merge of {name} failed without conflicts: {started.stderr.strip()[:300]}')
    return {'candidate': name, 'commit': commit, 'conflicted_before': len(conflicts),
            'generated_took_merged_side': settled['generated'], 'kept_both_insertions': settled['unioned'],
            'evidence_rows_unioned': settled['evidence']}, settled['left']


def premerge(root, candidates, labels=None):
    """Merge what merges mechanically, in any order, then open the first candidate with a real clash.

    Lineage needs every candidate to be an ancestor of the proposal, not an
    order. On the batches of 2026-09-19 the first candidate always had a real
    clash, so merging in the given order and stopping there merged nothing.
    Each pass commits every candidate that settles completely against the
    current HEAD; a candidate that clashed may settle after another landed, so
    passes repeat until one commits nothing.
    """
    root = Path(root)
    labels = labels or {}
    name = lambda commit: labels.get(commit, commit[:12])
    report = {'merged': [], 'in_progress': None, 'pending': [], 'already': []}
    if git(root, 'status', '--porcelain').stdout.strip():
        raise ValueError('pre-merge needs a clean worktree')
    waiting = []
    for commit in candidates:
        if merged(root, commit):
            report['already'].append(name(commit))
        else:
            waiting.append(commit)
    progressed = True
    while waiting and progressed:
        progressed = False
        for commit in list(waiting):
            if merged(root, commit):
                # A retargeted proposal merged first already holds every candidate it integrated.
                report['already'].append(name(commit))
                waiting.remove(commit)
                continue
            entry, left = attempt(root, commit, name(commit))
            if left:
                git(root, 'merge', '--abort')
                continue
            how = ('; generated files keep the merged side, evidence rows and inserted lines from both sides '
                   'were kept' if entry['conflicted_before'] else '')
            git(root, 'commit', '--no-edit', '-m',
                f"Merge packet {entry['candidate']}\n\nMerged by the executor before the model turn{how}.")
            report['merged'].append(entry)
            waiting.remove(commit)
            progressed = True
    if waiting:
        entry, left = attempt(root, waiting[0], name(waiting[0]))
        report['in_progress'] = {**entry, 'conflicted': left}
        report['pending'] = [name(commit) for commit in waiting[1:]]
    return report


def describe(report, continue_command=None):
    """The note that goes in the integrator's TASK."""
    if not (report['merged'] or report['in_progress']):
        return None
    note = {'by': 'the executor, before your first call', **report}
    if continue_command:
        note['continue_command'] = continue_command
    rest = ('then run `continue_command` (in `initial_merge`) to merge each candidate under `pending` the same '
            'way; it stops at the next real clash, if any, and a `git merge --no-ff` by hand gets none of these rules.'
            if continue_command else 'then merge each candidate under `pending` with `git merge --no-ff`.')
    note['instructions'] = (
        'Candidates under `merged` are already real merge commits in HEAD. Where `kept_both_insertions` names a '
        'file, main-side and packet-side insertions at one point were both kept without anyone checking they '
        'belong together: look there for duplicate definitions, arms or tags. Generated files kept the merged '
        "side's copy; step 7 regenerates them. Where `evidence_rows_unioned` names a set's aggregate evidence, "
        'both sides\' rows were kept by row key, so no candidate\'s rows need restoring. '
        + ('A merge of the candidate under `in_progress` is open in the worktree: its `conflicted` files have '
           'markers with the common ancestor between `|||||||` and `=======`. Resolve them, `git add`, and '
           '`git commit --no-edit`; ' + rest
           if report['in_progress'] else 'No merge is open.'))
    return note
