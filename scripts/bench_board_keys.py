#!/usr/bin/env python3
"""Record the bench boards' rules keys when the supported pack alone moved them.

`fixtures/bench/board-keys.txt` holds the rules key of every bench board, and
`the_bench_boards_keys_are_what_they_were` in `vizier-magic` fails when the
engine computes anything else. That gate keeps a performance change to the
key honest: a rules change should move the key, a faster key should not. The
boards are built from the published supported cardpack, so every
verified card batch renumbers the definitions and moves every key as well,
and the integrator rewrote the record by hand in batches 0c3ab9e7 ("the added
rules vocabulary changes the pack identity used in those keys, so I'm updating
that baseline to the values the gate measured") and a1d40b98 ("the benchmark
boards' shared supported cardpack identity, which changed when the new
verified cards were added").

Publication preparation now asks this module. It rewrites the record only when
the current code, given the target's pack, computes the target's recorded keys:
then the code did not change what the key reads, and the pack alone moved it.
Keys that move for the target's pack too are the gate firing, and the refresh
refuses so that a person explains the change (`--record` writes the current
keys once they have). The record of a refresh goes into the preparation report,
which the normalization receipt carries to review.
"""

from __future__ import annotations

import argparse
import hashlib
import json
from pathlib import Path
import re
import subprocess
import sys
import tempfile

FIXTURE = 'fixtures/bench/board-keys.txt'
PACK = 'fixtures/cardpacks/supported-playtest.vzc'
COMMAND = ('cargo', 'run', '--locked', '--quiet', '-p', 'vizier-magic', '--features', 'bench-boards',
           '--example', 'bench_board_keys', '--')
LINE = re.compile(r'^([a-z0-9_]+) ([0-9a-f]{64})$')
TIMEOUT_SECONDS = 3600


def parse(text: str, source: str) -> dict[str, str]:
    """The keys by board name; a record that is not one key per board is refused."""
    keys: dict[str, str] = {}
    for number, line in enumerate(text.splitlines(), 1):
        found = LINE.match(line)
        if not found or found.group(1) in keys:
            raise ValueError(f'{source}:{number} is not a bench board key line')
        keys[found.group(1)] = found.group(2)
    if not keys:
        raise ValueError(f'{source} records no bench board keys')
    return keys


def render(keys: dict[str, str]) -> str:
    return ''.join(f'{name} {key}\n' for name, key in keys.items())


def measure(root: Path, pack: Path | None = None, *, environment: dict | None = None) -> dict[str, str]:
    """The keys the tree's code computes, for its compiled-in pack or for `pack`."""
    command = COMMAND + ((str(pack),) if pack is not None else ())
    done = subprocess.run(command, cwd=root, env=environment, stdout=subprocess.PIPE, stderr=subprocess.PIPE,
                          text=True, timeout=TIMEOUT_SECONDS)
    if done.returncode:
        raise ValueError(f'bench board keys could not be measured: {done.stderr.strip()[-2000:]}')
    return parse(done.stdout, ' '.join(command))


def shown(root: Path, commit: str, path: str) -> bytes | None:
    done = subprocess.run(('git', 'show', f'{commit}:{path}'), cwd=root, stdout=subprocess.PIPE,
                          stderr=subprocess.DEVNULL)
    return done.stdout if done.returncode == 0 else None


def digest(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def moved(before: dict[str, str], after: dict[str, str]) -> dict[str, dict[str, str | None]]:
    return {name: {'before': before.get(name), 'after': after.get(name)}
            for name in dict.fromkeys([*before, *after]) if before.get(name) != after.get(name)}


def refresh(root: Path, base: str, *, environment: dict | None = None, measured=measure) -> dict:
    """Rewrite the record when the pack alone moved the keys; refuse when the code did.

    `measured(root, pack)` computes the keys; tests substitute it. The result
    says what was found, and a refresh names every key that moved, both packs'
    digests and the base it was justified against.
    """
    root = Path(root)
    fixture = root / FIXTURE
    recorded_text = fixture.read_text(encoding='utf-8')
    recorded = parse(recorded_text, FIXTURE)
    current = measured(root, None)
    if current == recorded:
        return {'status': 'unchanged', 'keys': current}
    base_pack = shown(root, base, PACK)
    base_record = shown(root, base, FIXTURE)
    if base_pack is None or base_record is None:
        raise ValueError(f'bench board keys moved from {FIXTURE} and the target {base[:12]} has no recorded keys or '
                         f'pack to justify a refresh against; measured:\n{render(current)}')
    with tempfile.TemporaryDirectory(prefix='bench-board-keys-') as directory:
        pack = Path(directory) / 'base-supported-playtest.vzc'
        pack.write_bytes(base_pack)
        with_base_pack = measured(root, pack)
    expected = parse(base_record.decode('utf-8'), f'{base[:12]}:{FIXTURE}')
    if with_base_pack != expected:
        raise ValueError(
            "the bench boards' keys moved for the target's pack as well, so this tree changed what the key reads "
            '(a rules or hashing change), not only the supported pack. That is the gate '
            '`the_bench_boards_keys_are_what_they_were` firing: explain the change, then record the current keys '
            f'with `python3 scripts/bench_board_keys.py --record` in the same commit. Moved for the target pack: '
            + json.dumps(moved(expected, with_base_pack)) + '; measured for this pack:\n' + render(current))
    fixture.write_text(render(current), encoding='utf-8')
    return {'status': 'refreshed', 'base': base, 'moved': moved(recorded, current),
            'pack_sha256': {'base': digest(base_pack), 'current': digest((root / PACK).read_bytes())},
            'justification': "the current code computes the target's recorded keys for the target's pack; "
                             'the supported pack alone moved them'}


RECORD_COMMAND = 'python3 scripts/bench_board_keys.py --record'


def predict(root: Path, base: str, *, measured=measure) -> dict:
    """What publication preparation's `refresh` will do with this tree, from the target's pack alone.

    Narrow's `the_bench_boards_keys_are_what_they_were` fails when the tree computes keys other than the
    ones recorded, and the refresh at publication then either re-records them (the pack alone moved them)
    or refuses (the code changed what the key reads). Narrow cannot run the refresh: the pack it reads is
    grown by normalization. It can ask the refresh's own question, whether the current code computes the
    target's recorded keys for the target's pack, and that is the whole verdict. The result carries a
    `finding` only for the refusal. `measured(root, pack)` computes the keys, as in `refresh`.
    """
    root = Path(root)
    base_pack, base_record = shown(root, base, PACK), shown(root, base, FIXTURE)
    if base_pack is None or base_record is None:
        return {'status': 'unpredicted', 'reason': f'the target {base[:12]} records no bench board keys or pack'}
    with tempfile.TemporaryDirectory(prefix='bench-board-keys-') as directory:
        pack = Path(directory) / 'base-supported-playtest.vzc'
        pack.write_bytes(base_pack)
        with_base_pack = measured(root, pack)
    expected = parse(base_record.decode('utf-8'), f'{base[:12]}:{FIXTURE}')
    if with_base_pack == expected:
        return {'status': 'rerecorded', 'message': (
            f'the code computes the target\'s recorded keys for the target\'s pack, so the moved keys are the '
            f'supported pack\'s: publication preparation re-records {FIXTURE} (`bench_board_keys.refresh`). Leave '
            'the record as the target\'s.')}
    moved_keys = moved(expected, with_base_pack)
    return {'status': 'refused', 'moved_for_target_pack': moved_keys, 'finding': {
        'check': 'bench-board-keys', 'command': RECORD_COMMAND, 'message': (
            f'this tree computes other bench board keys for the target\'s pack ({", ".join(moved_keys)}), so it '
            'changed what the key reads: a rules or hashing change, not the supported pack. Publication '
            'preparation refuses to re-record that (`bench_board_keys.refresh`), and so does the gate\'s '
            '`the_bench_boards_keys_are_what_they_were`. If the change is intended, explain it in the commit '
            f'and record the keys with `{RECORD_COMMAND}` in the same commit; a batch that also adds verified '
            'cards then still meets the refresh, since the grown pack moves them again, and needs the owner.')}}


def summary(record: dict) -> str:
    if record['status'] == 'unchanged':
        return f'Bench board keys: unchanged ({len(record["keys"])} boards)'
    names = ', '.join(record['moved'])
    return (f'Bench board keys: refreshed {len(record["moved"])} boards ({names}) because the supported pack '
            f'changed from {record["base"][:12]}; {FIXTURE} rewritten')


def main(arguments=None) -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument('--root', type=Path, default=Path(__file__).resolve().parents[1])
    mode = parser.add_mutually_exclusive_group(required=True)
    mode.add_argument('--base', help='refresh the record when the supported pack alone moved the keys since this commit')
    mode.add_argument('--check', action='store_true', help='report whether the record matches the code, without writing')
    mode.add_argument('--record', action='store_true', help='write the current keys; for a change a person has explained')
    args = parser.parse_args(arguments)
    root = args.root.resolve()
    try:
        if args.base:
            record = refresh(root, args.base)
        else:
            recorded = parse((root / FIXTURE).read_text(encoding='utf-8'), FIXTURE)
            current = measure(root)
            record = {'status': 'unchanged' if current == recorded else 'moved', 'moved': moved(recorded, current)}
            if args.record and current != recorded:
                (root / FIXTURE).write_text(render(current), encoding='utf-8')
                record['status'] = 'recorded'
    except (OSError, ValueError, subprocess.SubprocessError) as error:
        print(f'bench board keys: {error}', file=sys.stderr)
        return 1
    print(json.dumps(record, indent=2))
    return int(record['status'] == 'moved')


if __name__ == '__main__':
    raise SystemExit(main())
