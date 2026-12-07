"""Carry a reviewed packet's work onto a new base when the integrator must not merge it there.

The PlayerView cutover (2026-10-03) moves the card lane's base across the unified branch's whole delta. A
reviewed packet left in staging would be merged across it by the serial integrator; released, its cards are
re-planned and its reviewed work is thrown away. This is the third way: supersede the reviewed packet with a
successor on the new base whose first editor attempt starts from the predecessor's own change set, rebased.

`rebase_reviewed` checks the packet as a release would (reviewed, in no batch, nothing still runs it), takes the
candidate's own diff from its review base, applies it three-way onto the new base in a scratch worktree and
keeps what results as the seed: a commit with any conflict markers left in place, bundled, plus the raw patch and
the list of files that conflicted. The successor is the same assignment on the new base, queued; the supersession
record carries the seed (`rebase`). When the successor's editor starts, `card_agent_optimistic_execution`
copies the patch into the attempt and hands the editor guidance naming the conflicts, so it resolves them on the
new base and finishes the assignment instead of rebuilding it. The predecessor's candidate stays as evidence.
"""

from contextlib import closing
import hashlib
import json
from pathlib import Path
import re
import subprocess
import time

import card_agent_optimistic as staging
import card_agent_optimistic_cutover as cutover
import card_agent_optimistic_release as release

SUFFIX = '-rebase'
PATCH = 'rebased-draft.patch'
BUNDLE = 'rebased-draft.bundle'
MAX_PATCH_BYTES = 8 * 1024 * 1024
MAX_GUIDANCE_CHARS = 3600   # the runner appends guidance from a file of at most 4096 bytes
CONTRACT_NOTE = (' Rebased continuation ({date}): this assignment\'s reviewed candidate {commit} was rebased onto '
                 'base {base}; start from the seeded draft the guidance names and finish on this base.')


def _git(repo, *args, check=True, env=None):
    return subprocess.run(('git', *args), cwd=repo, check=check, capture_output=True, text=True, env=env)


def seed(repo, base, review_base, commit, directory):
    """Apply the candidate's own change set three-way onto `base` in `directory`; the seed's description."""
    directory = Path(directory)
    directory.mkdir(parents=True, exist_ok=False)
    patch = subprocess.run(('git', 'diff', '--binary', review_base, commit), cwd=repo, check=True,
                           capture_output=True).stdout
    if not patch or len(patch) > MAX_PATCH_BYTES:
        raise ValueError('the reviewed candidate has no bounded change set from its review base')
    (directory / PATCH).write_bytes(patch)
    worktree = directory / 'worktree'
    _git(repo, 'worktree', 'add', '--detach', '--quiet', str(worktree), base)
    try:
        applied = subprocess.run(('git', 'apply', '--3way', '--index'), cwd=worktree, input=patch,
                                 capture_output=True)
        conflicts = _git(worktree, 'diff', '--name-only', '--diff-filter=U').stdout.split()
        if applied.returncode and not conflicts:
            raise ValueError('the candidate does not apply onto the new base: '
                             + applied.stderr.decode(errors='replace')[-600:])
        _git(worktree, 'add', '-A')
        _git(worktree, '-c', 'user.name=Vizier Card Agent', '-c', 'user.email=card-agent@vizier.invalid',
             'commit', '-q', '--allow-empty', '-m', f'Rebase {commit[:10]} onto {base[:10]}: seeded draft')
        seeded = _git(worktree, 'rev-parse', 'HEAD').stdout.strip()
        _git(worktree, 'bundle', 'create', '--quiet', str(directory / BUNDLE), 'HEAD', '^' + base)
    finally:
        _git(repo, 'worktree', 'remove', '--force', str(worktree), check=False)
    value = {'base': base, 'review_base': review_base, 'predecessor_commit': commit, 'seed_commit': seeded,
             'conflicts': conflicts, 'patch': str(directory / PATCH),
             'patch_sha256': hashlib.sha256(patch).hexdigest(), 'bundle': str(directory / BUNDLE)}
    (directory / 'rebased-draft.json').write_text(json.dumps(value, indent=1))
    return value


def rebase_reviewed(database, predecessor, base, reason, *, verdict, directory, approved_by='operator', date=None):
    """Supersede a reviewed packet with the same assignment on `base`, seeded with its rebased candidate."""
    database = Path(database).resolve()
    checked = release._verdict(verdict)
    with closing(staging.connect(database)) as db:
        cfg = _staging_base(db, base)
        row, job, kind, _ = release._releasable(db, predecessor, 'reviewed')
        candidate = json.loads(row['candidate'])
        review_base = staging.retained_review_base(db, predecessor) or candidate.get('base_commit')
    return _supersede_seeded(database, cfg, predecessor, job, candidate, review_base, base, reason, directory,
                             {'verdict': checked, 'approved_by': approved_by}, date)


def rebase_dropped(database, predecessor, base, reason, *, directory, approved_by='operator', date=None):
    """Supersede a packet an integrator dropped with the same assignment on `base`, seeded with its rebased candidate.

    A drop (`card_agent_integrator_drop`) parks the packet for an operator, its candidate cleared and kept in the
    `packet-dropped` row with the integrator's reason: the design or foundation work the packet needs and the batch
    could not do. `retry editor` starts that editor from nothing on its old base, and `release-parked` throws the
    reviewed work away. The backlog landing of 2026-10-21 dropped two such foundations (Aura paid exception, Guildless
    Commons) after main had moved 59 packets on. The successor here starts from the dropped candidate rebased onto
    the staging base, and its editor is told the integrator's reason, so it builds the missing support and finishes.
    """
    database = Path(database).resolve()
    with closing(staging.connect(database)) as db:
        cfg = _staging_base(db, base)
        row, job, kind, _ = release._releasable(db, predecessor, 'parked')
        dropped = staging.dropped_candidate(db, predecessor)
        if dropped is None:
            raise ValueError(f'{predecessor} was not dropped by an integrator, or has started since its drop')
        candidate = dropped['candidate']
        review_base = staging.retained_review_base(db, predecessor) or candidate.get('base_commit')
    return _supersede_seeded(database, cfg, predecessor, job, candidate, review_base, base, reason, directory,
                             {'dropped': dropped['drop'], 'approved_by': approved_by}, date)


def _staging_base(db, base):
    if not isinstance(base, str) or not re.fullmatch(r'[0-9a-f]{40}', base):
        raise ValueError('rebase needs the 40-hex base commit')
    cfg = staging.config(db)
    if cfg['base'] != base:
        raise ValueError(f"rebases land on the staging base {cfg['base'][:10]}, not {base[:10]}")
    return cfg


def _supersede_seeded(database, cfg, predecessor, job, candidate, review_base, base, reason, directory, evidence,
                      date):
    successor_id = predecessor + SUFFIX
    with closing(staging.connect(database)) as db:
        if db.execute('SELECT 1 FROM packets WHERE id=?', (successor_id,)).fetchone():
            raise ValueError(f'{successor_id} already exists')
    repo = cfg['repo']
    for sha in (review_base, candidate['commit']):
        if not isinstance(sha, str) or not re.fullmatch(r'[0-9a-f]{40}', sha):
            raise ValueError('the candidate lacks a 40-hex review base or commit')
    if _git(repo, 'cat-file', '-e', candidate['commit'] + '^{commit}', check=False).returncode:
        _git(repo, 'fetch', '--quiet', candidate['bundle'], candidate['commit'])
    note = CONTRACT_NOTE.format(date=date or time.strftime('%Y-%m-%d'), commit=candidate['commit'][:10],
                                base=base[:10])
    if len(job['contract_spec']) + len(note) > 4000:
        raise ValueError('the assignment\'s contract_spec leaves no room for the rebase note')
    seeded = seed(repo, base, review_base, candidate['commit'], directory)
    successor = {**job, 'job_id': successor_id, 'base_ref': base,
                 'contract_spec': job['contract_spec'] + note}
    rebase = {**seeded, **evidence}
    result = cutover.supersede(database, predecessor, successor, reason, rebase=rebase)
    return {**result, 'rebase': rebase}


def seed_for(db, identity):
    """The rebase seed a queued successor starts from, or None for an ordinary packet."""
    row = db.execute("SELECT payload FROM history WHERE kind='packet-superseded' "
                     "AND json_extract(payload,'$.successor')=? ORDER BY id DESC LIMIT 1", (identity,)).fetchone()
    value = json.loads(row[0]) if row else {}
    return value.get('rebase')


def read_patch(rebase):
    """The seed patch bytes, checked against the recorded digest."""
    data = Path(rebase['patch']).read_bytes()
    if hashlib.sha256(data).hexdigest() != rebase['patch_sha256']:
        raise ValueError('the rebase seed patch changed after the supersession recorded it')
    return data


def guidance_text(rebase):
    """What the successor's editor is told: start from the seed, resolve these files, finish on the new base."""
    conflicts = rebase['conflicts']
    listed = '\n'.join('  - ' + path for path in conflicts[:40])
    if len(conflicts) > 40:
        listed += f'\n  - ... and {len(conflicts) - 40} more'
    text = (
        f"Rebased continuation. The predecessor's reviewed candidate {rebase['predecessor_commit'][:10]} (built and "
        f"reviewed on {rebase['review_base'][:10]}) is this assignment's starting point on the new base "
        f"{rebase['base'][:10]}. Its exact change set is the file {PATCH} in your attempt directory, two levels "
        "above your worktree. From the worktree root run `git apply --3way --index ../../" + PATCH + "` first; "
        "everything that applies cleanly is already the predecessor's finished, reviewed work. "
        + (f"These {len(conflicts)} files conflicted with the new base and carry conflict markers after the apply; "
           "resolve each on the new base, keeping the predecessor's intent:\n" + listed + "\n"
           if conflicts else 'Nothing conflicted with the new base.\n')
        + "Then finish the assignment as written: the new base may define rules differently, so re-run the "
          "focused tests, the cases in both adapter modes where the assignment asks for them, check, gates and audit.")
    if dropped := rebase.get('dropped'):
        # The integrator's reason is why the predecessor did not land: the work this successor exists to add. It is
        # shortened, never the instructions around it.
        frame = (f"\nThe integrator dropped the predecessor from batch {str(dropped.get('batch'))[:10]} because it "
                 "needs support the batch could not build. Its reason:\n{reason}\nBuild that support at its shared "
                 "owner within this assignment's grant, with the PlayerView admission proof in "
                 "design/agents/card-worker.md, before you finish.")
        room = MAX_GUIDANCE_CHARS - len(text) - len(frame.format(reason=''))
        text += frame.format(reason=str(dropped.get('reason', ''))[:max(room, 0)])
    return text[:MAX_GUIDANCE_CHARS]
