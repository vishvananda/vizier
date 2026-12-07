"""A `template` migration converts a card's hand cases into template instances deterministically, with no model."""

from contextlib import closing
import hashlib
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import card_agent_class_assignment as assignment
import card_agent_contract as contract
import card_agent_foundation_review as foundation_review
import card_agent_migration_conversion as conversion
import card_agent_migration_planner as planner
import card_agent_optimistic as staging
import card_agent_optimistic_dispatch as dispatch
import card_agent_template_conversion as template_conversion
import card_agent_tools as tools

OID = '0a0b0c0d-0000-4000-8000-000000000001'
OWN, HAND, REACH = 'set.ALA.court-archers', 'set.ALA.court-archers-reach', 'set.ALA.court-archers.reach'
MTG, CHECK = 'compliance = 3;\nid = "set.ALA.court-archers";\n', 'legal;\n'


def sha(text):
    return hashlib.sha256(text.encode()).hexdigest()


def plan_row(**changes):
    row = {'set': 'ALA', 'oracle_id': OID, 'name': 'Court Archers', 'decision': 'convert', 'hand_cases': [HAND],
           'outputs': {'case_ids': [OWN, REACH], 'foundation_cases': ['foundation.combat.reach_blocks_flyer'],
                       'files': {'compliance/cases/sets/ALA/court-archers.mtg': sha(MTG),
                                 'compliance/cases/sets/ALA/court-archers.check': sha(CHECK)},
                       'instances': {REACH: {'template': 'foundation.combat.reach_blocks_flyer', 'bindings': {}}},
                       'deleted': ['compliance/cases/sets/ALA/court-archers-reach.check',
                                   'compliance/cases/sets/ALA/court-archers-reach.mtg'],
                       'instance_only': True}}
    row.update(changes)
    return row


def git(root, *arguments):
    return subprocess.run(('git', '-c', 'user.name=T', '-c', 'user.email=t@example.test', *arguments), cwd=root,
                          check=True, capture_output=True, text=True).stdout.strip()


class ConversionPlanningTests(unittest.TestCase):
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

    def plan(self, *rows):
        (self.intake / planner.PLAN).write_text(json.dumps({'base': self.base, 'cards': list(rows)}))
        (self.intake / planner.REPORT).write_text(json.dumps({'base': self.base, 'units': []}))

    def tick(self):
        return planner.tick(self.database, self.intake, {'template': 1}, manifests=self.home / 'manifests',
                            root=self.root)

    def job(self):
        with closing(staging.connect(self.database)) as db:
            return json.loads(db.execute('SELECT job FROM packets').fetchone()[0])

    def test_a_wholly_instanced_card_becomes_one_deterministic_conversion_packet(self):
        self.plan(plan_row())
        report = self.tick()
        self.assertEqual((report['status'], report['kind'], report['unit']), ('admitted', 'template', 'Court Archers'))
        job = self.job()
        contract.parse_job(job)
        self.assertEqual((job['cards'], job['set_code'], job['migration']['exemplar_cases']),
                         ([], 'XMG', ['compliance/cases/sets/ALA/court-archers-reach.mtg']))
        self.assertEqual(job['evidence']['set_cases'], [OWN, REACH])
        self.assertEqual(job['path_grant']['required'], [conversion.support_path('ALA', OID)])
        self.assertIn('compliance/cases/sets/ALA/court-archers-reach.mtg', job['path_grant']['exact'])
        self.assertNotIn('roots', job['path_grant'])
        # No model edits it, the fleet's class bound holds it, and its review is the no-model foundation review.
        self.assertTrue(assignment.native(job))
        self.assertEqual(dispatch.workload_class(json.dumps(job), 'implement'), 'class')
        self.assertTrue(foundation_review.applies(job))
        self.assertEqual(dispatch.workload_class(json.dumps(job), 'review'), 'native')
        self.assertEqual(conversion.promotions(job), [(OID, ['foundation.combat.reach_blocks_flyer', OWN, REACH])])

    def test_only_cards_every_template_case_of_which_runs_as_an_instance_are_offered(self):
        written = plan_row()
        written['outputs'] = {**written['outputs'], 'instance_only': False}
        kept = plan_row(oracle_id='0a0b0c0d-0000-4000-8000-000000000002', name='Bird', decision='keep: shared case')
        self.plan(written, kept)
        self.assertIn('no template unit is free', self.tick()['reason'])
        reprint = plan_row(set='ARB', decision='keep: generated cases miss rules')
        self.plan(plan_row(), reprint)   # a printing that keeps its cases holds the whole card back
        self.assertIn('no template unit is free', self.tick()['reason'])


class ReprintTests(unittest.TestCase):
    def test_a_hand_case_shared_by_reprints_is_deleted_once_and_never_where_a_printing_writes(self):
        """Anaba Bodyguard's 10E, 6ED and HML records all cite set.10E.anaba-bodyguard, and the 10E printing
        writes its own generated case at that path (alpha dry run, 2026-10-15)."""
        shared = 'set.10E.anaba-bodyguard'
        own = 'compliance/cases/sets/10E/anaba-bodyguard'
        rows = []
        for code in ('10E', '6ED'):
            path = f'compliance/cases/sets/{code}/anaba-bodyguard'
            rows.append(plan_row(set=code, name='Anaba Bodyguard', hand_cases=[shared], outputs={
                'case_ids': [f'set.{code}.anaba-bodyguard', f'set.{code}.anaba-bodyguard.first-strike'],
                'foundation_cases': ['foundation.combat.first_strike'],
                'files': {f'{path}.mtg': sha(code), f'{path}.check': sha(code)},
                'instances': {f'set.{code}.anaba-bodyguard.first-strike':
                              {'template': 'foundation.combat.first_strike', 'bindings': {}}},
                'deleted': [] if code == '10E' else [f'{own}.check', f'{own}.mtg'], 'instance_only': True}))
        unit = planner.conversions({'cards': rows})[0]
        self.assertEqual(unit['exemplar_cases'], [f'{own}.mtg'])
        self.assertEqual([row['deleted'] for row in unit['conversion'].values()], [[], []])
        contract.parse_job(planner.conversion_job('a' * 40, unit, '/m.json', 'c' * 64))


class EmbeddedCaseTests(unittest.TestCase):
    """Template packet 86add2ac7430 deleted compliance/cases/sets/GRN/vernadi-shieldmate.mtg, which a Rust test
    embeds, and its cases-only batch f5e87874f3 failed clippy (2026-10-24)."""

    def test_a_hand_case_a_rust_source_embeds_is_found_by_its_case_id(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            source = root / 'crates/vizier-compliance/src'
            source.mkdir(parents=True)
            (root / 'compliance/cases/sets/GRN').mkdir(parents=True)
            (source / 'hybrid_tests.rs').write_text(
                'const SHIELDMATE: &str = include_str!(\n    "../../../compliance/cases/sets/GRN/vernadi-shieldmate.mtg");\n'
                'const CHECK: &[u8] = include_bytes!("../../../compliance/cases/sets/GRN/other.check");\n'
                'const FIXTURE: &str = include_str!("../../../fixtures/cards/sets/GRN/candidates.jsonl");\n')
            self.assertEqual(template_conversion.embedded(root), {'set.GRN.vernadi-shieldmate', 'set.GRN.other'})

    def test_a_hand_case_a_rust_test_names_by_path_is_found_by_its_case_id(self):
        # player_view_compliance_tests.rs reads "sets/XLN/ixalli-s-diviner" at run time; template packet
        # ecdc1bf1351b deleted it and cases-only batch 69528dc58c failed narrow (2026-10-29).
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            source = root / 'crates/vizier-compliance/src'
            source.mkdir(parents=True)
            (source / 'player_view_tests.rs').write_text(
                'for case in ["foundation/05-effects/explore-nonland-on-top", "sets/XLN/ixalli-s-diviner"] {\n'
                '    compare(&format!("compliance/cases/{case}.mtg"));\n}\n'
                'fixture!("compliance/cases/sets/STX/guiding-voice.check");\n'
                'const PACK: &str = "fixtures/cards/sets/GRN/candidates";\n')
            self.assertEqual(template_conversion.embedded(root), {'set.XLN.ixalli-s-diviner', 'set.STX.guiding-voice'})

    def test_reprints_never_convert_a_group_holding_an_embedded_case(self):
        shared = 'set.10E.anaba-bodyguard'
        cited = {shared: {('10E', OID), ('6ED', OID)}}
        cards = [dict(set=code, oracle_id=OID, shared_cases=[shared], missing_rules=[],
                      embedded_cases=[shared] if code == '10E' else [],
                      decision='keep: embedded case' if code == '10E' else 'keep: shared case')
                 for code in ('10E', '6ED')]
        template_conversion.reprints(cards, cited)
        self.assertEqual([card['decision'] for card in cards], ['keep: embedded case', 'keep: shared case'])
        for card in cards:
            card['embedded_cases'] = []
        template_conversion.reprints(cards, cited)
        self.assertEqual([card['decision'] for card in cards], ['convert', 'convert'])


class ConversionContractTests(unittest.TestCase):
    def job(self):
        unit = planner.conversions({'cards': [plan_row()]})[0]
        return planner.conversion_job('a' * 40, unit, '/m.json', 'c' * 64)

    def test_the_assignment_is_exactly_its_outputs(self):
        contract.parse_job(self.job())
        for change in (lambda j: j['path_grant']['exact'].append('compliance/cases/sets/ALA/other.mtg'),
                       lambda j: j['evidence']['set_cases'].append('set.ALA.other'),
                       lambda j: j['migration'].update(exemplar_cases=[]),
                       lambda j: j['migration']['conversion'][f'ALA:{OID}']['files'].update({'x.mtg': 'y'}),
                       lambda j: j['migration']['conversion'][f'ALA:{OID}'].update(hand_cases=[]),
                       lambda j: j['path_grant'].update(roots=['compliance/']),
                       lambda j: j['migration'].pop('conversion')):
            job = self.job()
            change(job)
            with self.assertRaises((ValueError, KeyError)):
                contract.parse_job(job)

    def test_the_completed_result_reports_exactly_the_job_claims(self):
        """2026-10-15: the first conversion (Anaba Bodyguard) passed every check and gate, then failed its own
        result: it reported no semantic claim, and an exact-grant job must report exactly its claims."""
        job = self.job()
        self.assertEqual(job['claims']['semantic'], [f"migration:template:{job['migration']['subject']}"])
        result = conversion.completed_result(job)
        contract.parse_result(result, job)
        self.assertEqual(result['changed_semantics'], job['claims']['semantic'])
        long = self.job()
        for printing in long['migration']['exemplars']:
            printing['name'] = 'Very Long Card Name ' * 4
        self.assertLessEqual(len(conversion.completed_result(long)['commit_message']), 72)

    def test_tools_promote_the_printings_and_check_their_outputs(self):
        job = self.job()
        self.assertEqual(tools.job_sets(job), ['ALA'])
        with mock.patch.object(conversion, 'check_outputs') as checked:
            self.assertEqual(tools.promotion_specs(job, Path('/root')),
                             [(OID, ['foundation.combat.reach_blocks_flyer', OWN, REACH])])
        checked.assert_called_once()


class ConversionExecutionTests(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.root = Path(temporary.name)
        unit = planner.conversions({'cards': [plan_row()]})[0]
        self.job = {**planner.conversion_job('a' * 40, unit, '/m.json', 'c' * 64), 'base_commit': 'a' * 40}
        cases = self.root / 'compliance/cases/sets/ALA'
        cases.mkdir(parents=True)
        (cases / 'court-archers-reach.mtg').write_text('hand')
        (cases / 'court-archers-reach.check').write_text('hand')
        self.record = self.root / conversion.support_path('ALA', OID)
        self.record.parent.mkdir(parents=True)
        self.record.write_text(json.dumps({'oracle_id': OID, 'set_cases': [HAND]}))

    def generate(self, outputs=None, typed=True):
        def write_instances(root, code, oracle_id, values):
            record = json.loads(self.record.read_text())
            record['instances'] = [{'case_id': case, **value} for case, value in sorted(values.items())]
            self.record.write_text(json.dumps(record))
        fresh = dict(plan_row()['outputs']) if outputs is None else dict(outputs)
        with mock.patch('card_agent_draft.changed_paths', return_value=[]), \
                mock.patch('card_agent_template_conversion.candidates',
                           return_value={OID: {'oracle_id': OID, 'name': 'Court Archers'}}), \
                mock.patch('card_agent_template_conversion.outputs', return_value=fresh), \
                mock.patch('card_class_cases.foundation_cases', return_value={}), \
                mock.patch('card_class_cases.admission', return_value={OID: typed}), \
                mock.patch('card_class_cases.cases', return_value={OWN: ('court-archers', MTG, CHECK),
                                                                   REACH: ('court-archers.reach', 'x', 'y')}), \
                mock.patch('card_class_cases.write_instances', side_effect=write_instances):
            conversion.generate(self.root, self.job)

    def test_the_editor_writes_the_outputs_deletes_the_hand_cases_and_lists_the_instances(self):
        self.generate()
        cases = self.root / 'compliance/cases/sets/ALA'
        self.assertEqual(sorted(path.name for path in cases.iterdir()), ['court-archers.check', 'court-archers.mtg'])
        self.assertEqual((cases / 'court-archers.mtg').read_text(), MTG)
        self.assertEqual(json.loads(self.record.read_text())['instances'],
                         [{'case_id': REACH, 'template': 'foundation.combat.reach_blocks_flyer', 'bindings': {}}])
        conversion.check_outputs(self.root, self.job)
        (cases / 'court-archers-reach.mtg').write_text('back')
        with self.assertRaisesRegex(ValueError, 'still present'):
            conversion.check_outputs(self.root, self.job)

    def test_a_conversion_that_differs_on_its_base_or_that_admission_refuses_changes_nothing(self):
        differing = {**plan_row()['outputs'], 'case_ids': [OWN]}
        with self.assertRaisesRegex(ValueError, 'differs on this base'):
            self.generate(differing)
        with self.assertRaisesRegex(ValueError, 'admission refused Court Archers'):
            self.generate(typed=False)
        self.assertTrue((self.root / 'compliance/cases/sets/ALA/court-archers-reach.mtg').is_file())


class TreeGenerationTests(unittest.TestCase):
    """Incident e96ccaea (2026-10-23): the runtime's class generator did not know a shape its base had gained."""

    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.root = Path(directory.name)
        (self.root / 'scripts').mkdir()
        (self.root / 'compliance/runner').mkdir(parents=True)

    def tree_generator(self, body):
        (self.root / 'scripts/card_agent_migration_conversion.py').write_text(
            'import json\nfrom pathlib import Path\n\ndef generate(root, job):\n' + body)

    def test_the_editor_renders_with_its_base_trees_generator(self):
        self.tree_generator("    (Path(root) / 'generated.json').write_text(json.dumps(job))\n")
        with mock.patch.object(conversion, 'generate', side_effect=AssertionError('the runtime generator ran')):
            conversion.generate_in_tree(self.root, {'job_id': 'j'})
        self.assertEqual(json.loads((self.root / 'generated.json').read_text()), {'job_id': 'j'})

    def test_a_refusal_in_the_base_tree_is_the_editors_refusal(self):
        self.tree_generator("    raise ValueError('the conversion of X in ALA differs on this base')\n")
        with self.assertRaisesRegex(ValueError, 'refused the conversion: ValueError: the conversion of X'):
            conversion.generate_in_tree(self.root, {'job_id': 'j'})

    def test_run_generates_in_the_tree(self):
        runner = mock.Mock()
        runner.package_completed.return_value = 'candidate'
        paths = {'worktree': self.root, 'result': self.root / 'result.json'}
        job = {'job_id': 'j', 'migration': {'exemplars': [{'name': 'Court Archers'}]},
               'evidence': {'foundation_cases': [], 'set_cases': []},
               'claims': {'semantic': [], 'serialized_boundaries': []}}
        with mock.patch.object(conversion, 'generate_in_tree') as generate, \
                mock.patch.object(conversion, 'generate', side_effect=AssertionError('the runtime generator ran')):
            self.assertEqual(conversion.run(paths, job, runner, False), 'candidate')
        generate.assert_called_once_with(self.root, job)

if __name__ == '__main__':
    unittest.main()
