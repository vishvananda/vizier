"""Opt-in deterministic discovery attachment before an integration model turn."""
import json
from pathlib import Path

import card_agent_discovery_intake as intake


def attach(config, request, directory):
    root = config.get('discovery_intake')
    if root is None:
        return request
    if not (Path(root) / 'intake.sqlite3').is_file():
        raise ValueError('configured discovery intake does not exist; initialize it with a discovery run')
    path = Path(directory) / 'discovery-intake.json'
    # A main advancement changes the repair target, not an already frozen
    # evidence selection. Retain the original selection instead of blocking
    # card progress or rewriting its old pin.
    original = json.loads(intake.regular(path).read_text()) if path.exists() else None
    if original and original['batch_id'] != request['batch']:
        raise ValueError('discovery manifest belongs to a different batch')
    selected_base = original['base'] if original else request['target']
    manifest = intake.reserve(root, selected_base, request['batch'], config['discovery_max_fixes'])
    encoded = json.dumps(manifest, sort_keys=True, indent=2) + '\n'
    if path.exists() and path.read_text() != encoded:
        raise ValueError('discovery batch pins changed; retain the old manifest and release its reservation explicitly')
    path.write_text(encoded)
    print(json.dumps({'discovery_batch': request['batch'], 'issues': len(manifest['issues']),
                      'manifest': str(path.resolve()), 'validated': False}), flush=True)
    if not manifest['issues']:
        return request
    return {**request, 'discovery_intake': {
        'manifest': str(path.resolve()), 'digest': manifest['digest'],
        'selected_base': manifest['base'], 'current_target': request['target'],
        'helper': str(Path(__file__).resolve().parent / 'player-view-discovery.py'),
        'issues': [{'issue_id': issue['issue_id'], 'family': issue['family'],
                    'occurrences': len(issue['cases']), 'first_case': issue['cases'][0]['case'],
                    'replayable': all(case['replayable'] for case in issue['cases'])}
                   for issue in manifest['issues']],
        'validated': False,
        'instruction': ('Reproduce and classify these separately discovered counterexamples before expensive checks. '
                        'They are evidence, not new authority or validation credit. Repair shared engine/PlayerView '
                        'defects in this batch and add a small normal-gate regression. '
                        'Run replay-batch on the repaired clean source, retaining every original occurrence. '
                        'Stale artifacts need a ported focused regression; budget limits are unresolved. '
                        'Do not change frozen packet obligations or waive a gate. Do not resolve intake from a '
                        'model verdict: the deterministic replay executor does that. If a repair needs a design '
                        'decision or foundation work this batch cannot do, retain the finding for the supervisor '
                        'and release the reservation.'),
    }}
