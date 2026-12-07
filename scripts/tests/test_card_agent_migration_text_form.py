"""A `text-form` migration moves one legacy syntax form's clauses onto the selector grammar on Luna, accepted only
when the whole supported pack compiles to the base's identical catalog and the form reads no clause any more."""

from contextlib import closing
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import card_agent_class_assignment as assignment
import card_agent_contract as contract
import card_agent_draft as draft
import card_agent_foundation_review as foundation_review
import card_agent_migration_acceptance as acceptance
import card_agent_migration_planner as planner
import card_agent_migration_reports as reports
import card_agent_model_group_proof as model_groups
import card_agent_optimistic as staging
import card_agent_optimistic_dispatch as dispatch
import card_agent_optimistic_remote_editor as remote_editor
import card_agent_provenance as provenance

SUBSUMED, PORTABLE = 'static.modify_power_toughness_attacking', 'static.modify_power_toughness_subtype'
OWNER = 'crates/vizier-content-magic-compiler/src/compiler_static_power_toughness.rs'
TESTS = 'crates/vizier-content-magic-compiler/src/compiler_static_power_toughness_tests.rs'


def card(name, index, code='LEG'):
    return {'name': name, 'oracle_id': f'00000000-0000-4000-8000-{index:012d}', 'set': code}


def forms(base, compared=True):
    return {'base': base, 'compared': compared, 'schema': 1, 'forms': {
        SUBSUMED: {'status': 'subsumed', 'uses': 2, 'cards': 2, 'examples': ['Attacking creatures get -1/-0.'],
                   'owners': [OWNER, TESTS], 'exemplar_cards': [card('Orcish Oriflamme', 1)]},
        PORTABLE: {'status': 'portable', 'uses': 12, 'cards': 12, 'examples': ['All Sliver creatures get +1/+1.'],
                   'owners': [OWNER], 'exemplar_cards': [card('Muscle Sliver', 2, 'TMP')]},
        'static.other': {'status': 'spells-subject', 'uses': 99, 'cards': 99, 'examples': []}}}


def git(root, *arguments):
    return subprocess.run(('git', '-c', 'user.name=T', '-c', 'user.email=t@example.test', *arguments), cwd=root,
                          check=True, capture_output=True, text=True).stdout.strip()


class TextFormPlanningTests(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.home = Path(temporary.name)
        repo = self.home / 'repo'
        repo.mkdir()
        git(repo, 'init', '-q')
        (repo / 'README').write_text('x\n')
        git(repo, 'add', '-A')
        git(repo, 'commit', '-qm', 'base')
        self.base = git(repo, 'rev-parse', 'HEAD')
        self.database = self.home / 'staging.sqlite'
        staging.initialize(self.database, repo, self.base)
        self.intake = self.home / 'intake'
        self.intake.mkdir()
        self.root = self.home / 'checkout'
        (self.root / 'policy').mkdir(parents=True)

    def tick(self):
        return planner.tick(self.database, self.intake, {'text-form': 1}, manifests=self.home / 'manifests',
                            root=self.root)

    def job(self):
        with closing(staging.connect(self.database)) as db:
            return json.loads(db.execute('SELECT job FROM packets').fetchone()[0])

    def test_a_subsumed_form_becomes_one_luna_packet_under_an_exact_grant_over_its_owners(self):
        (self.intake / planner.FORMS).write_text(json.dumps(forms(self.base)))
        report = self.tick()
        self.assertEqual((report['status'], report['kind'], report['unit']), ('admitted', 'text-form', SUBSUMED))
        job = self.job()
        contract.parse_job(job)
        self.assertNotIn('execution_profile', job)   # Luna, the default editor
        self.assertEqual(job['path_grant'], {'exact': sorted([OWNER, TESTS, planner.DIALECT]), 'required': [OWNER],
                                             'max_changed_files': 3})
        self.assertEqual(provenance.prompt_kind(job), 'migration')
        # Not a no-model packet, and not the foundation role: a model edits it and a model reviews it.
        self.assertFalse(assignment.native(job))
        self.assertFalse(foundation_review.applies(job))
        # Lesson 2026-10-15: every host counts it in the migration slot, by its kind.
        self.assertEqual(dispatch.workload_class(json.dumps(job), 'implement'), 'migration')
        self.assertEqual(dispatch.workload_class(json.dumps(job), 'review'), 'review')
        self.assertEqual(remote_editor.slot_class(json.dumps(job)), 'migration')

    def test_a_report_written_without_the_comparison_waits_for_a_compiled_refresh(self):
        (self.intake / planner.FORMS).write_text(json.dumps(forms(self.base, compared=False)))
        with mock.patch.object(planner, '_spawn', return_value=os.getpid()) as spawn:
            held = self.tick()
        self.assertEqual((held['status'], held['refresh']), ('held', 'started'))
        self.assertIn('--compile', spawn.call_args.args[0])


class TextFormContractTests(unittest.TestCase):
    def job(self):
        unit = planner.text_forms(forms('a' * 40))[0]
        return planner.text_form_job('a' * 40, unit, '/m.json', 'c' * 64)

    def test_portable_forms_follow_the_subsumed_ones_and_others_are_not_offered(self):
        self.assertEqual([unit['unit'] for unit in planner.text_forms(forms('a' * 40))], [SUBSUMED, PORTABLE])

    def test_the_job_keeps_its_marker_through_the_draft_and_model_group_bindings(self):
        """Lesson 2026-10-15: a key draft.job_binding drops fails parse_job, and every editor parked."""
        job = self.job()
        bound = model_groups.binding({**job, 'base_commit': job['base_ref']}, 'attempt-1')
        self.assertEqual(bound['job_digest'], draft.job_binding(job)['job_digest'])

    def test_a_completed_result_reports_exactly_the_job_claims(self):
        """Lesson 2026-10-15: an exact-grant result must report exactly the job's claims."""
        job = self.job()
        result = {'contract': contract.RESULT_CONTRACT, 'schema_version': 1, 'job_id': job['job_id'],
                  'decision': 'completed', 'summary': 'Moved the form.', 'case_ids': [], 'test_filters': [],
                  'changed_semantics': list(job['claims']['semantic']), 'changed_serialization': [],
                  'remaining_clauses': [], 'commit_message': 'Read attacking-creature anthems with the selector',
                  'reason': ''}
        contract.parse_result(result, job)
        with self.assertRaisesRegex(ValueError, 'semantic claims differ'):
            contract.parse_result({**result, 'changed_semantics': []}, job)

    def test_a_text_form_runs_on_luna_under_an_exact_grant(self):
        contract.parse_job(self.job())
        for change in (lambda j: j.update(execution_profile='sol-foundation-edit'),
                       lambda j: j['path_grant'].update(roots=['crates/']),
                       lambda j: j['path_grant'].update(required=[], exact=[planner.DIALECT], max_changed_files=1)):
            job = self.job()
            change(job)
            with self.assertRaises(ValueError):
                contract.parse_job(job)


class TextFormAcceptanceTests(unittest.TestCase):
    def job(self):
        return TextFormContractTests.job(self)

    def evidence(self, form):
        return {'syntax': {'uses': [{'subject': {'oracle_id': 'x', 'binding': {'kind': 'ability', 'syntax_form': form}},
                                     'span': {'text': 'Attacking creatures get -1/-0.'}}]}}

    def test_an_identical_catalog_with_the_form_unused_is_accepted(self):
        identity = {'identical': True, 'candidate_catalog_hash': 'h', 'cards': 9}
        verdict = acceptance.text_form_verdict(self.job(), identity, self.evidence('static.selected_pt'))
        self.assertEqual(verdict, {'form': SUBSUMED, 'catalog_hash': 'h', 'cards': 9})

    def test_a_changed_program_or_a_form_still_in_use_is_refused(self):
        changed = {'identical': False, 'base_catalog_hash': 'a', 'candidate_catalog_hash': 'b',
                   'differing_cards': ['00000000-0000-4000-8000-000000000001']}
        with self.assertRaisesRegex(ValueError, 'different catalog.*000000000001'):
            acceptance.text_form_verdict(self.job(), changed, self.evidence('other'))
        # The alpha dry run (2026-10-15): with the legacy branch gone, a subtype anthem read "Attacking" as a
        # creature type, which renumbered every card's subtypes.
        with self.assertRaisesRegex(ValueError, 'registry entries changed: subtypes \+Attacking'):
            acceptance.text_form_verdict(self.job(), {**changed, 'registry_changes': ['subtypes +Attacking']},
                                         self.evidence('other'))
        with self.assertRaisesRegex(ValueError, '1 supported clause.*still read'):
            acceptance.text_form_verdict(self.job(), {'identical': True}, self.evidence(SUBSUMED))


class TextFormReportTests(unittest.TestCase):
    def test_migratable_forms_carry_their_owners_and_exemplar_cards(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            source = root / OWNER
            source.parent.mkdir(parents=True)
            source.write_text(f'fn f() -> &str {{ "{SUBSUMED}" }}\n')
            record = root / 'fixtures/card-support/LEG/cards/00/00000000-0000-4000-8000-000000000001.json'
            record.parent.mkdir(parents=True)
            record.write_text(json.dumps({'oracle_id': '00000000-0000-4000-8000-000000000001'}))
            uses = [{'oracle_id': '00000000-0000-4000-8000-000000000001', 'card': 'Orcish Oriflamme',
                     'form': SUBSUMED, 'clause': 'Attacking creatures get +1/+0.'}]
            report = {'forms': {SUBSUMED: {'status': 'subsumed'}, 'static.other': {'status': 'neutral'}}}
            found = reports.migratable_forms(root, uses, report)['forms']
        self.assertEqual(found[SUBSUMED]['owners'], [OWNER])
        self.assertEqual(found[SUBSUMED]['exemplar_cards'], [card('Orcish Oriflamme', 1)])
        self.assertNotIn('owners', found['static.other'])


if __name__ == '__main__':
    unittest.main()
