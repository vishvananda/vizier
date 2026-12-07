"""A template packet's acceptance judges the candidate tree's class generator under the runtime's gates.

migration-template-unit-682e7f1cfcd3-ba5943c88-3a106c4f (2026-10-15) authored the shape
activated-tap-mana-choice in scripts/card_class_shapes.py. Its pinned helper imported the runtime's generator, so
template-check could not see the shape, and its grant refused the generator and test files it had to change.
"""

from pathlib import Path
import shutil
import sys
import tempfile
import unittest

SCRIPTS = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(SCRIPTS))
import card_agent_class_tree as class_tree
import card_agent_contract as contract
import card_agent_foundation_template as foundation_template
import card_agent_migration_planner as planner

AUTHORED = 'test-authored-tap-mana-choice'


def tree_with_authored_shape(home):
    """A candidate tree whose card_class_shapes defines one shape more than the runtime's."""
    scripts = home / 'scripts'
    scripts.mkdir()
    (home / 'compliance').symlink_to(SCRIPTS.parent / 'compliance')
    for name in class_tree.EDITABLE:
        if name != 'card_class_shapes':
            (scripts / f'{name}.py').symlink_to(SCRIPTS / f'{name}.py')
    source = (SCRIPTS / 'card_class_shapes.py').read_text()
    (scripts / 'card_class_shapes.py').write_text(
        source + f'\nSHAPES[{AUTHORED!r}] = next(iter(SHAPES.values()))\n')
    return home


class ClassTreeTests(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.tree = tree_with_authored_shape(Path(temporary.name))

    def test_the_tree_generator_defines_the_shape_the_runtime_does_not(self):
        self.assertFalse(foundation_template.defined_shape(AUTHORED))   # the parked packet's template-check
        self.assertTrue(class_tree.run(self.tree, 'card_agent_foundation_template', 'defined_shape', AUTHORED))

    def test_the_gates_stay_the_runtime_while_the_generator_is_the_tree(self):
        self.assertEqual(class_tree.run(self.tree, 'card_agent_class_tree', 'origins'),
                         {'card_class_shapes': str((self.tree / 'scripts/card_class_shapes.py').resolve()),
                          'card_agent_foundation_template': str(SCRIPTS / 'card_agent_foundation_template.py'),
                          'card_class_mutation': str(SCRIPTS / 'card_class_mutation.py')})

    def test_a_refusal_in_the_tree_is_a_value_error_here(self):
        with self.assertRaisesRegex(ValueError, 'must be an object'):
            class_tree.run(self.tree, 'card_agent_contract', 'parse_job', 'not a job')

    def test_a_template_unit_may_change_the_generator_modules_and_tests_a_family_template_may(self):
        unit = {'unit': '{M}: Add {M} or {M}.', 'completes_hand_cased': 1,
                'exemplar_cards': [{'name': 'Azorius Guildgate', 'oracle_id': '00000000-0000-4000-8000-000000000001',
                                    'set': 'RTR'}], 'exemplar_cases': []}
        job = planner.build_job('a' * 40, 'template-unit', unit, {}, '/m.json', 'c' * 64)
        contract.parse_job(job)
        refused = [path for path in foundation_template.PATHS if not contract.grant_allows(job['path_grant'], path)]
        self.assertEqual(refused, [])


if __name__ == '__main__':
    unittest.main()
