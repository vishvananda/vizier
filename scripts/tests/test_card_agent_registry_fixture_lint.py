"""No test asserts a named family's proof state against the live feature registry.

A foundation batch registers families one at a time, and a test that pins one of them unbuilt, or pins the
exact set of built ones, fails on that batch's merged tree for a reason that is not a bug. Such a test states
the families' proof in a fixture registry (registry_fixture.install). This lint reads every test module's
syntax tree and refuses, in a test that reads the live registry and installs no fixture:

- a family's absence from a proof reader (`assertNotIn('dies-draw', shape_templates())`);
- an equality between a proof reader and a literal that names a family, which pins an exact built or unbuilt
  set (`assertEqual(unproven(card), {'dies-draw'})`, `assertEqual({...}, set(shape_templates()))`);
- an entry's `proof` compared with an empty list;
- an expectation that follows the live registry (`set() if built('x') else {'x'}`), which asserts nothing.

A proof reader is `features`, `proven`, `shape_templates`, `substitutable`, `unproven`, `ready`, a
`.referenced` set, or a helper in the same module that calls one, reading the default registry or the
checked-in `POLICY` path.
"""

import ast
import json
from pathlib import Path
import unittest

ROOT = Path(__file__).resolve().parents[2]
READERS = {'features', 'proven', 'shape_templates', 'substitutable', 'unproven', 'ready'}
EQUALITY = {'assertEqual', 'assertEquals', 'assertSetEqual', 'assertCountEqual', 'assertListEqual',
            'assertTupleEqual', 'assertDictEqual'}
WRAPPERS = {'set', 'frozenset', 'sorted', 'list', 'tuple', 'dict', 'next', 'any', 'all', 'len'}
PROOF_READERS = {'proven', 'unproven', 'ready', 'shape_templates', 'substitutable'}
FIXTURE_TARGETS = {'features', 'POLICY', 'shape_templates', 'substitutable', 'proven', 'named', 'unproven'}
MESSAGE = ('asserts the proof state of a named family against the live policy/proven-features.json; state it in a '
           'fixture registry instead: registry_fixture.install(self, built=(...), unbuilt=(...)) '
           '(scripts/tests/registry_fixture.py), so a foundation that registers the family does not turn this red')


def family_words():
    """Every family name, shape and keyword the registry declares: the strings a proof assertion names."""
    words = set()
    for entry in json.loads((ROOT / 'policy/proven-features.json').read_text())['features']:
        words.add(entry['name'])
        words.update(item for item in (entry.get('shape'),) if item)
        words.update(keyword.lower() for keyword in entry.get('keywords') or ())
    return words


def live_path(node, parameters=frozenset()):
    """Whether a registry path argument is the checked-in registry rather than a fixture."""
    if isinstance(node, ast.Name):
        return node.id == 'POLICY' or node.id in parameters
    if isinstance(node, ast.Attribute):
        return node.attr == 'POLICY'
    return any(isinstance(item, ast.Constant) and isinstance(item.value, str) and 'proven-features.json' in item.value
               for item in ast.walk(node))


def reader_call(node, helpers, parameters=frozenset()):
    if not isinstance(node, ast.Call):
        return False
    func = node.func
    name = func.attr if isinstance(func, ast.Attribute) else func.id if isinstance(func, ast.Name) else None
    if name in helpers and (isinstance(func, ast.Name) or isinstance(func.value, ast.Name)):
        return True
    if name not in READERS or not isinstance(func, ast.Attribute):
        return False
    # unproven/ready take the card first; the registry path comes after it or as `path=`.
    positional = node.args[1:] if name in ('unproven', 'ready') else node.args
    paths = [*positional, *(keyword.value for keyword in node.keywords if keyword.arg == 'path')]
    return not paths or any(live_path(path, parameters) for path in paths)


class Function:
    """One function's live-registry reads, with local names bound to them."""

    def __init__(self, node, helpers):
        self.node, self.helpers, self.names, self.constants = node, helpers, set(), {}
        # A parameter defaulting to the checked-in registry (`def built(name, path=POLICY)`) reads it.
        arguments = node.args
        positional = [*arguments.posonlyargs, *arguments.args]
        defaults = [*zip(positional[len(positional) - len(arguments.defaults):], arguments.defaults),
                    *((argument, default) for argument, default in zip(arguments.kwonlyargs, arguments.kw_defaults)
                      if default is not None)]
        self.parameters = frozenset(argument.arg for argument, default in defaults if live_path(default))
        for item in ast.walk(node):
            if not isinstance(item, (ast.Assign, ast.AnnAssign)) or item.value is None:
                continue
            targets = [target.id for target in (item.targets if isinstance(item, ast.Assign) else [item.target])
                       if isinstance(target, ast.Name)]
            if self.direct(item.value):
                self.names.update(targets)
            elif isinstance(item.value, ast.Constant) and isinstance(item.value.value, str):
                self.constants.update(dict.fromkeys(targets, item.value.value))

    def strings(self, node):
        """String constants in `node`, with local names bound to one (`other = 'enters-tapped-...'`)."""
        return strings(node) | {self.constants[item.id] for item in ast.walk(node)
                                if isinstance(item, ast.Name) and item.id in self.constants}

    def live(self, node):
        for item in ast.walk(node):
            if reader_call(item, self.helpers, self.parameters):
                return True
            if isinstance(item, ast.Name) and item.id in self.names:
                return True
            if isinstance(item, ast.Attribute) and item.attr == 'referenced':
                return True
        return False

    def direct(self, node):
        """Whether `node` is itself a proof reading: a reader or helper call, a name bound to one, a `.referenced`
        set, or one of those under set()/sorted()/next(), a subscript, an attribute, a comparison or a
        comprehension. A reading passed into another function (`declared(entries, ...)`) is that function's."""
        if isinstance(node, ast.Call):
            if reader_call(node, self.helpers, self.parameters):
                return True
            return (isinstance(node.func, ast.Name) and node.func.id in WRAPPERS
                    and any(self.direct(argument) for argument in node.args))
        if isinstance(node, ast.Name):
            return node.id in self.names
        if isinstance(node, ast.Attribute):
            return node.attr == 'referenced' or self.direct(node.value)
        if isinstance(node, ast.Subscript):
            return self.direct(node.value)
        if isinstance(node, ast.Compare):
            return any(self.direct(item) for item in (node.left, *node.comparators))
        if isinstance(node, ast.UnaryOp):
            return self.direct(node.operand)
        if isinstance(node, ast.BoolOp):
            return any(self.direct(item) for item in node.values)
        if isinstance(node, (ast.ListComp, ast.SetComp, ast.DictComp, ast.GeneratorExp)):
            return any(self.direct(generator.iter) for generator in node.generators)
        if isinstance(node, (ast.Tuple, ast.List, ast.Set)):
            return any(self.direct(item) for item in node.elts)
        return False

    def proof_question(self, node):
        """A condition that asks whether something is built: a helper, a proof reader or an entry's `proof`."""
        return self.direct(node) and (proof_subscript(node) or any(
            isinstance(item, ast.Call) and (
                (isinstance(item.func, ast.Name) and item.func.id in self.helpers)
                or (isinstance(item.func, ast.Attribute) and item.func.attr in PROOF_READERS))
            for item in ast.walk(node)))

    def reads(self):
        return self.live(self.node)


def installs_fixture(nodes):
    """Whether these functions or decorators install a registry fixture or patch the registry."""
    for node in nodes:
        for item in ast.walk(node):
            if not isinstance(item, ast.Call):
                continue
            func = item.func
            name = func.attr if isinstance(func, ast.Attribute) else func.id if isinstance(func, ast.Name) else ''
            if 'fixture' in ast.unparse(func):   # registry_fixture.install, install_fixture_policy
                return True
            if name == 'object' and len(item.args) >= 2 and isinstance(item.args[1], ast.Constant) \
                    and item.args[1].value in FIXTURE_TARGETS and 'feature' in ast.unparse(item.args[0]):
                return True
            if name == 'patch' and item.args and isinstance(item.args[0], ast.Constant) \
                    and 'proven_features' in str(item.args[0].value):
                return True
    return False


def strings(node):
    return {item.value for item in ast.walk(node) if isinstance(item, ast.Constant) and isinstance(item.value, str)}


def literal(node):
    """A literal collection, or set()/frozenset()/sorted() of one."""
    if isinstance(node, (ast.Set, ast.List, ast.Tuple, ast.Dict)):
        return True
    return (isinstance(node, ast.Call) and isinstance(node.func, ast.Name)
            and node.func.id in ('set', 'frozenset', 'sorted', 'tuple', 'list') and node.args and literal(node.args[0]))


def empty_list(node):
    return any(isinstance(item, ast.List) and not item.elts for item in ast.walk(node))


def proof_subscript(node):
    return any(isinstance(item, ast.Subscript) and isinstance(item.slice, ast.Constant) and item.slice.value == 'proof'
               for item in ast.walk(node))


def violations(function, words):
    found = []
    for item in ast.walk(function.node):
        if isinstance(item, (ast.IfExp, ast.If)) and function.proof_question(item.test) \
                and (isinstance(item, ast.If) or function.strings(item) & words):
            found.append((item.lineno, 'an expectation that follows the live registry'))
        if not isinstance(item, ast.Call) or not isinstance(item.func, ast.Attribute):
            continue
        method, args = item.func.attr, item.args
        if method == 'assertNotIn' and len(args) >= 2 and function.direct(args[1]) and function.strings(args[0]) & words:
            found.append((item.lineno, 'a family absent from a proof reader'))
        elif args and isinstance(args[0], ast.Compare) and len(args[0].ops) == 1 and (
                (method == 'assertFalse' and isinstance(args[0].ops[0], ast.In))
                or (method == 'assertTrue' and isinstance(args[0].ops[0], ast.NotIn))) \
                and function.direct(args[0].comparators[0]) and function.strings(args[0].left) & words:
            found.append((item.lineno, 'a family\'s absence from a proof reader'))
        elif method in EQUALITY and len(args) >= 2:
            for one, other in ((args[0], args[1]), (args[1], args[0])):
                if function.direct(one) and literal(other) and function.strings(other) & words:
                    found.append((item.lineno, 'an exact set of families from a proof reader'))
                    break
                if function.direct(one) and proof_subscript(one) and empty_list(other):
                    found.append((item.lineno, 'a family\'s proof compared with an empty list'))
                    break
                if function.direct(one) and function.direct(other) and any(
                        isinstance(node, ast.Call) and isinstance(node.func, ast.Name) and node.func.id in function.helpers
                        for node in ast.walk(other)):   # `name in referenced` against `built(name)`
                    found.append((item.lineno, 'an expectation that follows the live registry'))
                    break
    return found


def lint(path, words):
    tree = ast.parse(path.read_text())
    functions = {}
    for node in ast.walk(tree):
        if isinstance(node, ast.ClassDef):
            for item in node.body:
                if isinstance(item, (ast.FunctionDef, ast.AsyncFunctionDef)):
                    functions[item] = node
        elif isinstance(node, (ast.FunctionDef, ast.AsyncFunctionDef)) and node not in functions:
            functions[node] = None
    # A module helper that reads the live registry (a `built(name)`, a `self.waiting(text)`) is a reader too.
    helpers = set()
    for _ in range(2):
        helpers |= {node.name for node in functions if not node.name.startswith('test')
                    and Function(node, helpers).reads() and not installs_fixture([node])}
    found = []
    for node, owner in functions.items():
        if not node.name.startswith('test'):
            continue
        scope = [node, *node.decorator_list]
        if owner is not None:
            scope += [*owner.decorator_list, *(item for item in owner.body if isinstance(item, ast.FunctionDef)
                                              and item.name in ('setUp', 'setUpClass'))]
        if installs_fixture(scope):
            continue
        function = Function(node, helpers)
        if function.reads():
            found += [f'{path.relative_to(ROOT)}:{line}: {what} {MESSAGE}' for line, what in violations(function, words)]
    return found


class RegistryFixtureLint(unittest.TestCase):
    def test_no_test_pins_a_named_familys_proof_to_the_live_registry(self):
        words = family_words()
        found = [finding for path in sorted((ROOT / 'scripts/tests').glob('test_*.py')) for finding in lint(path, words)]
        self.assertEqual(found, [], '\n'.join(found))

    def test_the_lint_finds_each_pinned_form_and_passes_a_fixture(self):
        import tempfile
        pinned = '''
import card_agent_proven_features as proven_features
POLICY = 'policy/proven-features.json'

def built(name):
    return any(entry['name'] == name and entry['proof'] for entry in proven_features.features())

class T:
    def waiting(self, text):
        return proven_features.unproven({'oracle_text': text}, POLICY)

    def test_absent(self):
        self.assertNotIn('dies-draw', proven_features.shape_templates())

    def test_exact(self):
        self.assertEqual({'activated-pump'}, set(proven_features.shape_templates()))
        self.assertEqual(self.waiting('Trample over planeswalkers'), {'trample-over-planeswalkers'})

    def test_empty_proof(self):
        entries = {entry['name']: entry for entry in proven_features.features()}
        self.assertEqual(entries['dies-draw']['proof'], [])

    def test_follows(self):
        expected = set() if built('dies-draw') else {'dies-draw'}
        for name in ('menace',):
            self.assertEqual(name in referenced(proven_features.features()).referenced, built(name))

    def test_positive_and_template_data_are_allowed(self):
        self.assertEqual(self.waiting('Flying'), set())
        self.assertEqual(proven_features.substitutable()['first strike'][0].case_id, 'x')

class Fixture:
    def setUp(self):
        registry_fixture.install(self, unbuilt=('dies-draw',))

    def test_absent(self):
        self.assertNotIn('dies-draw', proven_features.shape_templates())

class ExplicitPath:
    def test_absent(self):
        self.assertNotIn('dies-draw', proven_features.proven(self.path))
'''
        with tempfile.TemporaryDirectory(dir=ROOT / 'scripts/tests') as directory:
            path = Path(directory) / 'test_pinned.py'
            path.write_text(pinned)
            found = lint(path, {'dies-draw', 'activated-pump', 'trample-over-planeswalkers', 'menace', 'first strike'})
        lines = sorted({int(item.split(':')[1]) for item in found})
        text = pinned.splitlines()
        self.assertEqual([text[line - 1].strip().split('(')[0] for line in lines],
                         ['self.assertNotIn', 'self.assertEqual', 'self.assertEqual', 'self.assertEqual',
                          'expected = set', 'self.assertEqual'])
        self.assertTrue(all('registry_fixture.install' in item for item in found))


if __name__ == '__main__':
    unittest.main()
