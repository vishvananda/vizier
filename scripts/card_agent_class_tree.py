"""Evaluate a candidate tree's class generator under the pinned runtime's trusted gates.

A packet that authors a class template may change the generator itself: the shapes, their matchers and their
numeric derivations (`card_agent_foundation_template.PATHS`). Its acceptance must judge the generator the
candidate carries, not the pinned runtime's: the first live template-unit migration (2026-10-15) authored a new
shape, and `template-check`, imported from the runtime, could not see it.

`run` starts a child Python process whose import path puts the tree's editable class modules first and the
runtime's scripts after them. The child imports the trusted harness (the acceptance, the template gate, the
mutation runner, the registry decoder) from the runtime before any class module runs, so a class module that
later adds its own directory to the path cannot replace them. The editable modules are exactly what the packet's
grant lets it change; everything else in the tree is its base's.
"""

import contextlib
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile

SCRIPTS = Path(__file__).resolve().parent
# The class generator modules a template packet may edit (card_agent_foundation_template.PATHS, without tests).
EDITABLE = ('card_class_cases', 'card_class_numeric', 'card_class_shapes', 'card_class_triggers',
            'card_class_equipment')
# Imported from the runtime before the tree's modules can run: the gates that judge them.
TRUSTED = ('card_agent_contract', 'card_agent_proven_features', 'card_agent_foundation_family',
           'card_agent_foundation_template', 'card_agent_migration_acceptance', 'card_class_mutation')
MARKER = 'VIZIER_CLASS_TREE'
TIMEOUT = 3 * 60 * 60

CHILD = '''
import importlib, json, os, sys
request = json.loads(sys.stdin.read())
for name in request["trusted"]:
    importlib.import_module(name)
module = importlib.import_module(request["module"])
try:
    value = {"ok": True, "value": getattr(module, request["function"])(*request["args"])}
except ValueError as error:
    value = {"ok": False, "error": str(error)}
sys.stdout.write("\\n" + request["sentinel"] + json.dumps(value, default=str))
'''
SENTINEL = '@@class-tree-result@@'


def inside(root):
    """Whether this process already evaluates `root`'s generator."""
    return os.environ.get(MARKER) == str(Path(root).resolve())


@contextlib.contextmanager
def overlay(root):
    """A directory linking the tree's editable class modules, to put before the runtime's scripts."""
    with tempfile.TemporaryDirectory(prefix='class-tree-') as directory:
        for name in EDITABLE:
            source = Path(root) / 'scripts' / f'{name}.py'
            if source.is_file():
                (Path(directory) / f'{name}.py').symlink_to(source.resolve())
        yield Path(directory)


def run(root, module, function, *args, timeout=TIMEOUT):
    """`module.function(*args)` evaluated against `root`'s class generator; ValueError carries a refusal."""
    root = Path(root).resolve()
    with overlay(root) as directory:
        environment = {**os.environ, MARKER: str(root),
                       # The class modules read cases through the tree's compliance runner, as its check does.
                       'PYTHONPATH': os.pathsep.join([str(directory), str(SCRIPTS), str(root / 'compliance/runner')])}
        request = {'trusted': list(TRUSTED), 'module': module, 'function': function, 'args': list(args),
                   'sentinel': SENTINEL}
        result = subprocess.run((sys.executable, '-c', CHILD), input=json.dumps(request), capture_output=True,
                                text=True, env=environment, timeout=timeout, cwd=root)
    output = result.stdout.rpartition(SENTINEL)
    if result.returncode != 0 or not output[1]:
        raise RuntimeError(f'class tree evaluation of {module}.{function} failed: '
                           + (result.stderr or result.stdout)[-2000:])
    value = json.loads(output[2])
    if not value['ok']:
        raise ValueError(value['error'])
    return value['value']


def origins():
    """Where the evaluating process took the generator and its gates from (a diagnostic, and the tests')."""
    import importlib
    return {name: str(Path(importlib.import_module(name).__file__).resolve())
            for name in ('card_class_shapes', 'card_agent_foundation_template', 'card_class_mutation')}
