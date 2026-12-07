"""Say in narrow what full's characterization refresh will do with the hashes a batch moved.

`policy/card-scale-behavior.json` records a command trace hash and an event chain hash for each
retained case, and `characterization_tests::specialized_paths_preserve_production_hashes_NN`
fails when the tree computes anything else. Full's `normalization-2`
(`card_agent_integrator_characterization.refresh`) probes the target and the candidate and
re-records the event chain hashes it proves, but refuses a moved command trace ("integration
changed retained command traces; repair the behavior, do not re-record"). Narrow's
`workspace-tests` fail on either, fifteen minutes before full would say which, and a model that
re-records the baseline by hand to get past narrow meets the staleness refusal instead (batch
a9a5978c, 2026-09-26).

The failing shard prints the characterization it computed (`current characterization:` and a
JSON array) under its panic line, which names the shard. `classify` reads it from narrow's
`workspace-tests` log and compares each case with the target's baseline, the values the refresh
accepts as given. A moved command trace is the refresh's refusal, kept as a failure under
`characterization-preview`. A shard whose cases moved their event chain alone, or not at all, is
what the refresh re-records; `preview` removes those shards from narrow's failures and reports
them, so narrow passes on a tree full would pass and the model leaves the baseline as the target's.

The runner reports a failing shard more than once (its batched run, then each isolated rerun, and
the summary's `failures:` list), so the log holds the same shard's block and FAILED line several
times: batch 759bd079 (2026-09-27) printed 144 arrays for 156 shard failure lines, and a preview
that required one array per failure line stood aside and blocked the batch on a tree full would have
re-recorded. The evidence a shard failure needs is that the shard printed its characterization at
least once, so shards are matched by name and repeats are one shard.
"""

import json
import re

import card_agent_characterization as legacy
from card_agent_process import git

CHECK = 'characterization-preview'
SHARD = 'characterization_tests::specialized_paths_preserve_production_hashes_'
SHARD_NAME = re.compile(re.escape(SHARD) + r'\d+')
# The failing shard's panic line, which names the shard (`thread '...hashes_01' (tid) panicked at ...`), then its
# assertion and the JSON array it printed.
PRINTED = re.compile(r'^[^\n]*?(' + re.escape(SHARD) + r'\d+)[^\n]*\n[^\n]*current characterization:\n(\[\n.*?\n\])\n',
                     re.DOTALL | re.MULTILINE)
SHOWN = 8
LEAVE = ('Leave policy/card-scale-behavior.json as TASK.target\'s: full\'s characterization refresh '
         '(normalization-2) re-records the event chain hashes it proves on the normalized tree, and a baseline '
         'edited by hand is refused as an unproven hash.')


def printed(text):
    """Every case hash the failing shards printed, by (cluster, card, case), and the names of the shards that
    printed one (a shard reported several times is one name)."""
    found, shards = {}, set()
    for match in PRINTED.finditer(text):
        try:
            cases = json.loads(match.group(2))
        except ValueError:
            continue
        shards.add(match.group(1))
        for case in cases:
            if isinstance(case, dict) and all(isinstance(case.get(key), str) for key in legacy.CASE_KEYS):
                found[tuple(case[key] for key in legacy.IDENTITY)] = case
    return found, shards


def shard_names(messages):
    """The distinct shard names the failure messages name, in shard order."""
    return sorted({match.group(0) for message in messages for match in [SHARD_NAME.search(message)] if match})


def target_cases(root, base):
    if not git(root, 'ls-tree', base, '--', legacy.BASELINE):
        return None
    value = json.loads(legacy.blob(root, base, legacy.BASELINE))
    return {tuple(case[key] for key in legacy.IDENTITY): case for case in value.get('cases', [])}


def classify(root, base, text, shards=None):
    """`(refused, rerecorded)`: the cases whose command trace moved from the target's (or that the target's
    baseline does not retain), and the ones whose event chain alone moved. None when the log printed no
    characterization, some failing shard (`shards`, by name) printed none, or the target has no baseline."""
    computed, named_shards = printed(text)
    expected = target_cases(root, base)
    if not computed or expected is None or (shards is not None and not set(shards) <= named_shards):
        return None
    refused, rerecorded = [], []
    for identity, case in computed.items():
        before = expected.get(identity)
        if before is None or case['command_trace_hash'] != before['command_trace_hash']:
            refused.append(case['case'])
        elif case['event_chain_hash'] != before['event_chain_hash']:
            rerecorded.append(case['case'])
    return sorted(refused), sorted(rerecorded)


def named(cases):
    return ', '.join(cases[:SHOWN]) + (f', ... ({len(cases)} cases)' if len(cases) > SHOWN else '')


def preview(root, base, text, failures):
    """Rewrite narrow's failures: shard failures become the refresh's verdict. Returns the preview record, or None."""
    shards = [item for item in failures if item.get('check') == 'workspace-tests' and SHARD in item.get('message', '')]
    if not shards:
        return None
    verdict = classify(root, base, text, shard_names(item['message'] for item in shards))
    if verdict is None:
        return None
    refused, rerecorded = verdict
    for item in shards:
        failures.remove(item)
    record = {'check': CHECK, 'shards': sorted({item['message'] for item in shards}), 'refused': refused,
              'rerecorded': rerecorded}
    if refused:
        failures.append({'check': CHECK, 'message': (
            f'{len(refused)} retained case(s) changed their command trace: {named(refused)}. Full\'s characterization '
            'refresh refuses this ("integration changed retained command traces; repair the behavior, do not '
            're-record"), and so does every later stage. Repair the behavior until the shard passes. ' + LEAVE)})
        record['verdict'] = 'refused'
    else:
        record['verdict'] = 'rerecorded'
        record['message'] = (f'{len(rerecorded)} retained case(s) moved their event chain hash and no command trace '
                             f'moved: {named(rerecorded)}. The shard failures are not refusals: ' + LEAVE)
    return record
