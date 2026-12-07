"""Find a frozen `template` conversion the integration target no longer derives, before any round runs.

A conversion packet (`card_agent_migration_conversion`) carries its exact outputs, the hashes of the generated
cases and the record's instances, frozen on its base and bound by the job digest. `check_outputs` holds them to
the byte through the editor, the review and integration. The class generator that renders them is the tree's
own: when main changes it, the committed bytes fail `test_committed_generated_cases_are_current` on the merged
tree, and bytes regenerated there fail `check_outputs`. Incident 3ea1c23d (2026-10-17): typed template bindings
landed on main 2026-10-16 and reworded the characteristics case title; a conversion batch retargeted onto that
main could neither keep its bytes nor regenerate them, sat in a model round, and was dissolved by hand.

This is the early predictor the gate-parity rule asks for (design/gate-parity.md). It re-derives every
conversion member on the target tree with the target's generator (`derive` of the target's own
`card_agent_migration_conversion`, in a child interpreter whose path is the target's scripts and compliance
runner only), in a temporary detached worktree of the staging repository, the way the checkpoint check reads a
commit. A member whose derivation differs from its frozen conversion, or that the target refuses, is released
for re-planning (`card_agent_optimistic_release.release_drifted`): at compose, before the batch is frozen; at a
retarget, by dissolving the batch, since a retarget successor is prepared from the retained proposal commit,
which carries the drifted member's bytes. The kept members return to reviewed and the next tick composes them
on the new main, through this predictor again. The frozen hashes stay the contract; nothing here regenerates a
conversion in place.

Why not compare the generator's inputs by tree hash between base and target: those inputs include
`policy/proven-features.json` and `compliance/cases/foundation`, which most model batches change, so that
predicate would release nearly every conversion at every cases-only-lane retarget. Deriving costs a worktree
and a few seconds of Python, and only when a conversion is among the members.

A refusal of one job on the target is drift and is recorded; a failure of the evaluation itself (the child
interpreter, the worktree) raises, so the step fails in the open and nothing is released for an operational
reason.
"""

from contextlib import closing
import json
from pathlib import Path
import subprocess
import sys
import tempfile

import card_agent_migration_conversion as conversion
import card_agent_optimistic as staging

CONTRACT = 'card-optimistic-conversion-drift-v1'
CAUSE = 'conversion-drift'
INTEGRATOR = 'staging-integrator'
TIMEOUT = 15 * 60
SENTINEL = '@@conversion-drift-result@@'
# The fields of a printing's conversion row: the two keyed by path or case id, and the four lists.
KEYED = ('files', 'instances')
LISTED = ('case_ids', 'foundation_cases', 'deleted', 'hand_cases')
CHILD = '''
import json, sys
request = json.loads(sys.stdin.read())
sys.path[:0] = request["path"]
import card_agent_migration_conversion as conversion
value = conversion.derive(request["root"], request["jobs"])
sys.stdout.write("\\n" + request["sentinel"] + json.dumps(value, sort_keys=True, default=str))
'''


def members(jobs):
    """The conversion jobs among `jobs`, in order."""
    return [job for job in jobs if conversion.applies(job)]


def evaluate(root, jobs):
    """`derive` of `root`'s own conversion module over `jobs`, in a child interpreter of that tree alone."""
    root = Path(root).resolve()
    request = {'root': str(root), 'path': [str(root / 'scripts'), str(root / 'compliance/runner')],
               'jobs': list(jobs), 'sentinel': SENTINEL}
    try:
        result = subprocess.run((sys.executable, '-I', '-c', CHILD), input=json.dumps(request), capture_output=True,
                                text=True, cwd=root, timeout=TIMEOUT)
    except subprocess.TimeoutExpired as error:
        raise RuntimeError(f'conversion drift evaluation of {root} exceeded {TIMEOUT} s') from error
    output = result.stdout.rpartition(SENTINEL)
    if result.returncode != 0 or not output[1]:
        raise RuntimeError('conversion drift evaluation failed: ' + (result.stderr or result.stdout)[-2000:])
    value = json.loads(output[2])
    expected = {job['job_id'] for job in jobs}
    if (not isinstance(value, dict) or set(value) != expected
            or any(not isinstance(found, dict) or set(found) not in ({'conversion'}, {'error'})
                   or not isinstance(found.get('conversion', {}), dict) or not isinstance(found.get('error', ''), str)
                   for found in value.values())):
        raise RuntimeError('conversion drift evaluation returned an incompatible result')
    return value


def derive_on(repo, target, jobs, state_dir):
    """{job id: the target tree's derivation or refusal} for `jobs`, read from a temporary worktree of `target`."""
    parent = Path(state_dir) / 'drift-checks'
    parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=parent) as directory:
        root = Path(directory) / 'source'
        staging.git(repo, 'worktree', 'add', '--quiet', '--detach', str(root), target)
        try:
            return evaluate(root, jobs)
        finally:
            staging.git(repo, 'worktree', 'remove', '--force', str(root))


def compare(job, result):
    """How the target's derivation differs from the job's frozen conversion, or None when it is the same.

    Per printing, the paths, case ids or items that changed, were added or were removed, per field; a target that
    refuses the job reports its error instead."""
    if 'error' in result:
        return {'error': result['error']}
    frozen, fresh = job['migration']['conversion'], result['conversion']
    if fresh == frozen:
        return None
    printings = {}
    for key in sorted(set(frozen) | set(fresh)):
        old, new = frozen.get(key) or {}, fresh.get(key) or {}
        if old == new:
            continue
        diff = {}
        for field in KEYED:
            before, after = old.get(field) or {}, new.get(field) or {}
            found = {'changed': sorted(name for name in before.keys() & after.keys() if before[name] != after[name]),
                     'added': sorted(after.keys() - before.keys()), 'removed': sorted(before.keys() - after.keys())}
            if any(found.values()):
                diff[field] = found
        for field in LISTED:
            before, after = set(old.get(field) or []), set(new.get(field) or [])
            if before != after:
                diff[field] = {'added': sorted(after - before), 'removed': sorted(before - after)}
        printings[key] = diff or {'changed': True}
    return {'printings': printings}


def record(job, found, target, *, batch=None, previous_target=None):
    """The journal's account of one drifted conversion: the packet, its base, the target, and what moved."""
    value = {'contract': CONTRACT, 'job_id': job['job_id'], 'subject': job['migration']['subject'],
             'base': job['base_ref'], 'target': target, 'batch': batch, 'previous_target': previous_target, **found}
    return value


def summary(value):
    """One bounded line naming the drift, for the release's reason."""
    if 'error' in value:
        return 'the target refuses it: ' + value['error']
    parts = []
    for key, diff in value['printings'].items():
        for field, found in diff.items():
            if found is True:
                parts.append(f'{key} {field}')
                continue
            parts.extend(f"{key} {field} {kind} {', '.join(names)}" for kind, names in found.items() if names)
    return '; '.join(parts)


def reason(value):
    text = (f"conversion {value['subject']} drifted: target {value['target'][:12]} derives it differently from "
            f"its base {value['base'][:12]} ({summary(value)})")
    return text[:2000]


def drifts(config, target, jobs, *, batch=None, previous_target=None):
    """{job id: drift record} for the conversion members of `jobs` that `target` no longer derives exactly."""
    found = members(jobs)
    if not found:
        return {}
    results = derive_on(config['repo'], target, found, config['state_dir'])
    moved = {}
    for job in found:
        diff = compare(job, results[job['job_id']])
        if diff is not None:
            moved[job['job_id']] = record(job, diff, target, batch=batch, previous_target=previous_target)
    return moved


def screen(config, target, chosen):
    """The composed packets a batch may freeze on `target`, and the drifted conversions released instead.

    `chosen` is the composer's selection (`card_agent_optimistic_integrator.candidates` rows)."""
    moved = drifts(config, target, [value['job'] for value in chosen])
    if not moved:
        return list(chosen), []
    import card_agent_optimistic_release as release
    for identity, value in moved.items():
        release.release_drifted(config['database'], identity, drift=value, approved_by=INTEGRATOR, reason=reason(value))
    return [value for value in chosen if value['id'] not in moved], list(moved.values())


def before_retarget(config, batch, target):
    """Dissolve `batch` instead of retargeting it when `target` no longer derives one of its conversions.

    Returns the dissolution, or None when the batch has no conversion member or every one still derives: the
    caller then retargets as usual."""
    with closing(staging.connect(config['database'])) as db:
        row = db.execute('SELECT * FROM batches WHERE id=?', (batch,)).fetchone()
        paused = staging.config(db)['paused']
    manifest = json.loads(row['manifest'])
    jobs = members(packet['job'] for packet in manifest['packets'])
    if not jobs:
        return None
    if paused:
        # The retarget itself holds under a pause; so does the release it may replace.
        from card_agent_optimistic_retarget import RetargetHeld
        raise RetargetHeld('owner pause blocks the conversion drift check before retarget')
    moved = drifts(config, target, jobs, batch=batch, previous_target=manifest['target'])
    if not moved:
        return None
    import card_agent_optimistic_release as release
    names = ', '.join(value['subject'] for value in moved.values())
    result = release.dissolve_drifted(config['database'], batch, moved, approved_by=INTEGRATOR,
                                      reason=f'conversion drift at retarget onto {target[:12]}: {names}'[:2000])
    return {'status': 'dissolved', 'batch': batch, 'cause': CAUSE, 'target': target,
            'released': [value['job_id'] for value in result['released']], 'kept': result['kept'], 'drift': moved}
