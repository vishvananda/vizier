"""Rebase source commits; regenerate only a verified publication tail on conflict."""
import re
import subprocess

from card_agent_semantic_gate import git
from card_agent_validation_publication import GENERATED_PATHS
from card_agent_characterization import BASELINE
from card_agent_process import bounded_run


def publication_tail(repo, frozen, target, primary_tree):
    commits = git(repo, 'rev-list', '--first-parent', f'{frozen}..{target}').splitlines()
    if not commits or len(commits) > 128:
        raise ValueError('publication tail requires bounded source history')
    tail = []
    for commit in commits:
        parents = git(repo, 'rev-list', '--parents', '-n', '1', commit).split()
        if len(parents) != 2:
            raise ValueError('publication tail cannot omit merges')
        if git(repo, 'rev-parse', f'{commit}^{{tree}}') == primary_tree:
            return {'target': target, 'source': commit, 'primary_tree': primary_tree,
                    'frozen': frozen, 'omitted': tail}
        names = git(repo, 'diff-tree', '--no-commit-id', '--name-only', '-r', commit).splitlines()
        if not names or any(name != BASELINE and not any(re.fullmatch(p, name) for p in GENERATED_PATHS)
                            for name in names):
            raise ValueError('publication tail contains non-generated edits')
        tail.append({'commit': commit, 'paths': names})
    raise ValueError('publication tail lost the exact candidate tree')


def rebase(repo, frozen, new_base, branch, primary_tree, log):
    target = git(repo, 'rev-parse', 'HEAD')
    if git(repo, 'status', '--porcelain'):
        raise ValueError('reconciliation requires a clean owned build checkout')
    try:
        plan = publication_tail(repo, frozen, target, primary_tree)
    except ValueError:
        plan = None  # Ordinary rebases retain support for non-generated corrections.
    command = ('git', 'rebase', '--onto', new_base, frozen, branch)
    try:
        bounded_run(command, cwd=repo, check=True, stdout=log, stderr=log)
        return {'strategy': 'ordinary', 'original_target': target}
    except subprocess.CalledProcessError:
        if plan is None or not git(repo, 'ls-files', '--unmerged'):
            raise
        stopped = git(repo, 'rev-parse', 'REBASE_HEAD')
        if stopped not in {entry['commit'] for entry in plan['omitted']}:
            raise  # Never resolve or discard a conflicting candidate/source commit.
    # Original objects and the coordinator's immutable checkpoint remain retained.
    git(repo, 'rebase', '--abort')
    if git(repo, 'rev-parse', 'HEAD') != target:
        raise ValueError('rebase abort changed the retained target')
    git(repo, 'reset', '--hard', plan['source'])
    bounded_run(command, cwd=repo, check=True, stdout=log, stderr=log)
    return {'strategy': 'regenerate-publication-tail', **plan,
            'new_base': new_base, 'rebased_source': git(repo, 'rev-parse', 'HEAD')}
