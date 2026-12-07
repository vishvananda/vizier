"""A migration packet's `check` runs its own acceptance, never the card increment gate with nothing to check, and
never deadlocks on the shared check lock.

migration-text-form-bbe13c15212f-302fb9d49-39888e7b (2026-10-16) reached model packet review twice. First its check
ran check-card-increment.sh --candidate-only --set-code XMG with no case or promotion, which the gate refuses. Then,
with that fixed, `check` held target/.card-agent-check.lock while text_form_check took the same non-reentrant lock
again and waited out the 1800-second timeout (exit 75).
"""

import json
from pathlib import Path
import sys
import tempfile
import unittest
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import card_agent_migration_planner as planner
import card_agent_resources as resources
import card_agent_tools as tools

FORM = 'static.modify_power_toughness_other_controlled_creatures'


def text_form_job():
    unit = {'unit': FORM, 'status': 'subsumed', 'uses': 7, 'examples': ['Other creatures you control get +0/+1.'],
            'owners': ['crates/vizier-content-magic-compiler/src/compiler_static_other_controlled.rs'],
            'exemplar_cards': [{'name': 'Benalish Marshal', 'oracle_id': '00000000-0000-4000-8000-000000000001',
                                'set': 'DOM'}], 'exemplar_cases': []}
    job = planner.text_form_job('a' * 40, unit, '/m.json', 'c' * 64)
    return {**job, 'base_commit': 'a' * 40}


class MigrationCheckTests(unittest.TestCase):
    def test_a_card_less_set_with_nothing_to_check_has_no_increment_gate_run(self):
        self.assertEqual(tools.parsed_gate_runs(Path('/root'), 'XMG', [], [], []), [])
        runs = tools.parsed_gate_runs(Path('/root'), 'DOM', [('o', ['set.DOM.card'])], ['set.DOM.card'], [])
        self.assertEqual([code for code, _, _ in runs], ['DOM'])

    def check(self, verdict, run=None):
        job = text_form_job()
        run = run or (lambda root, job: tools.check_job_locked(root, job, []))
        with mock.patch.object(tools, 'check_assigned_cases'), \
                mock.patch.object(tools, 'pending_cohort_cases', return_value=[]), \
                mock.patch.object(tools, 'check_environment', return_value={}), \
                mock.patch.object(tools, 'check_serialized_boundaries'), \
                mock.patch.object(tools, 'claim_agent_check'), \
                mock.patch.object(tools, 'check_exact_rust_tests'), \
                mock.patch.object(tools, 'check_assigned_cardpack') as cardpack, \
                mock.patch.object(tools, 'checked') as checked, \
                mock.patch.object(tools, 'text_form_check_locked', side_effect=verdict) as acceptance:
            try:
                run(Path('/root'), job)
            finally:
                commands = [call.args[0] for call in checked.call_args_list]
                self.assertFalse(any(str(tools.INCREMENT_GATE) in map(str, command) for command in commands),
                                 commands)
                cardpack.assert_not_called()
                acceptance.assert_called_once()

    def test_a_text_form_review_check_passes_on_a_good_candidate(self):
        self.check(lambda root, job, environment, target: {'form': FORM, 'catalog_hash': 'h', 'cards': 6747})

    def test_a_text_form_review_check_refuses_a_bad_candidate(self):
        def changed(root, job, environment, target):
            raise ValueError('the supported pack compiles to a different catalog with this tree')
        with self.assertRaisesRegex(ValueError, 'different catalog'):
            self.check(changed)

    def test_check_holds_the_lock_once_across_the_text_form_acceptance(self):
        """`check` and the acceptance share one lock acquisition; a second take would wait out the timeout."""
        job = text_form_job()
        verdicts = []

        def cardpack(command, root, environment):
            # The catalog-identity command writes the identity and its evidence where the acceptance reads them.
            if command[1] == 'catalog-identity':
                output = Path(command[-1])
                output.write_text(json.dumps({'catalog_hash': 'h'}))
                output.with_suffix('.evidence').write_text(json.dumps({'forms': {}}))
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            environment = {'CARGO_TARGET_DIR': str(root / 'target')}
            with mock.patch.object(resources, 'stage_timeout', return_value=2), \
                    mock.patch.object(tools, 'format_job'), \
                    mock.patch.object(tools, 'check_assigned_cases'), \
                    mock.patch.object(tools, 'pending_cohort_cases', return_value=[]), \
                    mock.patch.object(tools, 'check_environment', return_value=environment), \
                    mock.patch.object(tools, 'check_serialized_boundaries'), \
                    mock.patch.object(tools, 'claim_agent_check'), \
                    mock.patch.object(tools, 'check_exact_rust_tests'), \
                    mock.patch.object(tools, 'check_assigned_cardpack'), \
                    mock.patch.object(tools, 'checked', side_effect=cardpack), \
                    mock.patch.object(tools.check_status, 'note_stage'), \
                    mock.patch('card_agent_migration_acceptance.text_form_verdict',
                               side_effect=lambda job, identity, evidence: verdicts.append(identity) or {}):
                tools.check_job_with_lock(root, job, [])
                # Standalone, migration-check takes the lock itself and reaches the same verdict.
                tools.text_form_check(root, job)
        self.assertEqual(verdicts, [{'catalog_hash': 'h'}, {'catalog_hash': 'h'}])


if __name__ == '__main__':
    unittest.main()
