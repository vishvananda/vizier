"""A feature registry for tests that states the proof of the families they name.

A test about whether a family is built must not read that from the live `policy/proven-features.json`: a
foundation batch registers families one by one, and a test pinned to either state turns red on the merged
tree of the batch that changes it (UnprovenFamilyTests stopped batch 48f280fc on 2026-09-24 when it
registered enters-gain-life). The fixture is the live registry with each named family's proof stated:

    registry_fixture.install(self, unbuilt=('enters-gain-life', 'dies-draw'), built=('menace',))

`unbuilt` strips the family's proof, template rows and `substitutable`, as it stood before its foundation.
`built` keeps a family the registry already proves; one it does not yet prove gets a placeholder proof case,
which is proof for scheduling (`proven`, `unproven`, `referenced`) but no class template, and loses any
planning `hold`, which only an unbuilt family carries. `held` maps a family to the hold reason the fixture
gives it, or to None to lift the registry's hold. Every other entry, and every family's name, keywords and
text patterns, stay as the registry has them.

`install` points `card_agent_proven_features.POLICY` at the fixture for the test, so every reader of the
default registry sees it, and returns the fixture's path for callers that pass one.
"""

import json
from pathlib import Path
import tempfile
from unittest.mock import patch

import card_agent_proven_features as proven_features

PLACEHOLDER = 'fixture.{name}'


def value(*, built=(), unbuilt=(), held=None, source=None):
    """The fixture registry as a dict."""
    data = json.loads(Path(source or proven_features.POLICY).read_text(encoding='utf-8'))
    names = {entry['name'] for entry in data['features']}
    held = held or {}
    unknown = (set(built) | set(unbuilt) | set(held)) - names
    if unknown or set(built) & set(unbuilt):
        raise ValueError('a fixture states each registered family once: ' + ', '.join(sorted(unknown or set(built) & set(unbuilt))))
    for entry in data['features']:
        if entry['name'] in unbuilt:
            entry['proof'] = []
            entry.pop('substitutable', None)
            for key in proven_features.ENTRY_TEMPLATE_KEYS:
                entry.pop(key, None)
        elif entry['name'] in built:
            entry.pop('hold', None)
            if not entry['proof']:
                entry['proof'] = [PLACEHOLDER.format(name=entry['name'])]
        if entry['name'] in held:
            entry.pop('hold', None)
            if held[entry['name']] is not None:
                entry['hold'] = held[entry['name']]
    return data


def install(test, *, built=(), unbuilt=(), held=None):
    """Serve the fixture as the default registry for `test`; return its path."""
    directory = tempfile.TemporaryDirectory(prefix='registry-fixture-')
    test.addCleanup(directory.cleanup)
    path = Path(directory.name) / 'proven-features.json'
    path.write_text(json.dumps(value(built=built, unbuilt=unbuilt, held=held)), encoding='utf-8')
    patcher = patch.object(proven_features, 'POLICY', path)
    patcher.start()
    test.addCleanup(patcher.stop)
    return path
