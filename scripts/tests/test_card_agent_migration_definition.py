"""A `definition` migration folds a family's single-consumer IR variants into their generic owner on Sol,
representation only: the report ranks the groups, the planner offers the representation-only ones, the contract
refuses an encoding-changing group, and the acceptance proves the fold by a static predictor, the supported
pack's identity and the paired full-state proof over the consumers' cases."""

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
import card_agent_definition_proof as proof
import card_agent_foundation_review as foundation_review
import card_agent_migration_acceptance as acceptance
import card_agent_migration_planner as planner
import card_agent_migration_reports as reports
import card_agent_optimistic as staging
import card_agent_optimistic_dispatch as dispatch
import card_agent_optimistic_remote_editor as remote_editor
import card_agent_provenance as provenance
import card_agent_resources as resources
import card_agent_tools as tools
import supported_pack

SPEC = reports.EFFECT_SPEC
HASH = 'crates/vizier-content-magic-compiler/src/hash_program.rs'
MOVEMENT = 'crates/vizier-content-magic-compiler/src/compiler_resolution_movement.rs'
WIRE = 'crates/vizier-magic-wire/src/wire/effects.rs'
MODEL = reports.ACTION_KIND
BIRD = '00000000-0000-4000-8000-000000000001'
UNIT = 'EffectSpec::MoveSourceThen -> EffectSpec::MoveSource'

ENUM_FOLDED = 'pub enum EffectSpec {\n    MoveSource { movement: SourceMovement, then: Vec<EffectSpec> },\n' \
              '    ScheduleEffect { effect: Box<EffectSpec> },\n    ScheduleEffectUnlessPaid { effect: Box<EffectSpec>, cost: u32 },\n' \
              '    WireThing(u8),\n    WireThingOther(u8),\n}\n'
ENUM_UNFOLDED = ENUM_FOLDED.replace('MoveSource { movement: SourceMovement, then: Vec<EffectSpec> },',
                                    'MoveSource { movement: SourceMovement },\n    MoveSourceThen { movement: SourceMovement, effects: Vec<EffectSpec> },')
CENSUS = {'schema_version': 1, 'cards': [
    {'name': 'Agoraphobia', 'oracle_id': '00000000-0000-4000-8000-000000000002', 'effect_spec': ['MoveSource'], 'action_kind': ['ShuffleLibrary']},
    {'name': 'Amugaba', 'oracle_id': '00000000-0000-4000-8000-000000000003', 'effect_spec': ['MoveSource'], 'action_kind': ['ShuffleLibrary']},
    {'name': 'Jeweled Bird', 'oracle_id': BIRD, 'effect_spec': ['MoveSourceThen'], 'action_kind': []},
    {'name': 'Balduvian Rage', 'oracle_id': '00000000-0000-4000-8000-000000000004', 'effect_spec': ['ScheduleEffect'], 'action_kind': []},
    {'name': 'Barbarian Guides', 'oracle_id': '00000000-0000-4000-8000-000000000005', 'effect_spec': ['ScheduleEffect'], 'action_kind': []},
    {'name': 'Nafs Asp', 'oracle_id': '00000000-0000-4000-8000-000000000006', 'effect_spec': ['ScheduleEffectUnlessPaid'], 'action_kind': []},
    {'name': 'Winds of Change', 'oracle_id': '00000000-0000-4000-8000-000000000007', 'effect_spec': [], 'action_kind': ['ShuffleHandIntoLibrary']},
    {'name': 'Wire One', 'oracle_id': '00000000-0000-4000-8000-000000000008', 'effect_spec': ['WireThing'], 'action_kind': []},
    {'name': 'Wire Two', 'oracle_id': '00000000-0000-4000-8000-000000000009', 'effect_spec': ['WireThingOther'], 'action_kind': []},
    {'name': 'Wire Three', 'oracle_id': '00000000-0000-4000-8000-000000000010', 'effect_spec': ['WireThingOther'], 'action_kind': []}]}
BIRD_CASE = ('compliance = 3;\nid = "set.ARN.jeweled_bird";\ncase = "x";\ntags = ["set:ARN", "Jeweled Bird"];\n'
             'covers = ["121.2"];\n\nstate {\n  card "Jeweled Bird" as $bird { owner = A; zone = battlefield; }\n}\n\nlegal;\n')
FOUNDATION_CASE = ('compliance = 3;\nid = "foundation.effects.source_move";\ncase = "x";\ntags = ["foundation:5"];\n'
                   'covers = ["121.2"];\n\nstate {\n  card "Jeweled Bird" as $bird { owner = A; zone = hand; }\n}\n\nlegal;\n')
TEMPLATE_CASE = ('compliance = 4;\nid = "foundation.effects.land_enters_tapped";\ncase = "x";\ntags = ["foundation:5"];\n'
                 'covers = ["305.1"];\n\ntemplate {\n  subject @tapland;\n}\n\ndefinitions {\n  card @tapland {\n'
                 '    name = "Generic Tapped Dual";\n    types = [land];\n  }\n}\n\nstate {\n'
                 '  card @tapland as $land { owner = A; zone = hand; }\n}\n\nactions {\n  A play $land;\n}\n\nlegal;\n')


def write(root, name, text):
    path = Path(root) / name
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(text, encoding='utf-8')


def git(root, *arguments):
    return subprocess.run(('git', '-c', 'user.name=T', '-c', 'user.email=t@example.test', *arguments), cwd=root,
                          check=True, capture_output=True, text=True).stdout.strip()


def tree(root, folded=False):
    """A small repository shaped like the one the report reads: the enum, its owners, the census, the records
    and the consumers' cases."""
    write(root, SPEC, ENUM_FOLDED if folded else ENUM_UNFOLDED)
    write(root, HASH, 'fn h(e: &EffectSpec) { match e { EffectSpec::MoveSource { .. } => 1, '
                      + ('' if folded else 'EffectSpec::MoveSourceThen { .. } => 2, ')
                      + 'EffectSpec::ScheduleEffect { .. } | EffectSpec::ScheduleEffectUnlessPaid { .. } => 3, '
                        'EffectSpec::WireThing(_) => 4 } }\n')
    write(root, MOVEMENT, 'use crate::EffectSpec::{MoveSource' + ('' if folded else ', MoveSourceThen') + '};\n')
    write(root, WIRE, 'fn w(e: &EffectSpec) { let _ = EffectSpec::WireThingOther(1); }\n')
    write(root, MODEL, 'pub enum ActionKind {\n    ShuffleLibrary,\n    ShuffleHandIntoLibrary,\n}\n')
    write(root, 'crates/vizier-magic/src/game/evaluator_action.rs', 'fn e() { ActionKind::ShuffleHandIntoLibrary; }\n')
    write(root, reports.CENSUS, json.dumps(CENSUS))
    write(root, reports.BOUNDARIES, json.dumps({'schema': 1, 'boundaries': {
        'state-schema': {'paths': ['crates/vizier-magic-wire/'], 'versions': [], 'may_move': []}}}))
    write(root, reports.PORTING, json.dumps({'schema_version': 1, 'families': [
        {'name': 'zone-moves', 'variants': ['MoveTarget', 'MoveSource', 'MoveSourceThen']}]}))
    for card in CENSUS['cards']:
        oracle = card['oracle_id']
        record = {'schema': 2, 'name': card['name'], 'oracle_id': oracle, 'set_cases': [], 'foundation_cases': []}
        if card['name'] == 'Jeweled Bird':
            record.update(set_cases=['set.ARN.jeweled_bird', 'set.ARN.jeweled_bird.tapped'],
                          foundation_cases=['foundation.effects.land_enters_tapped', 'foundation.missing'],
                          instances=[{'case_id': 'set.ARN.jeweled_bird.tapped',
                                      'template': 'foundation.effects.land_enters_tapped', 'bindings': {}}])
        write(root, f'fixtures/card-support/ARN/cards/{oracle[:2]}/{oracle}.json', json.dumps(record))
    write(root, 'compliance/cases/sets/ARN/jeweled-bird.mtg', BIRD_CASE)
    write(root, 'compliance/cases/foundation/05-effects/source-move.mtg', FOUNDATION_CASE)
    write(root, 'compliance/cases/foundation/05-effects/land-enters-tapped.mtg', TEMPLATE_CASE)
    write(root, 'compliance/cases/sets/ARN/unrelated.mtg', 'compliance = 3;\nid = "set.ARN.unrelated";\nlegal;\n')


def report_groups(root):
    return reports.definitions(Path(root), touch=lambda _root, paths: len(paths))['groups']


class DefinitionReportTests(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.root = Path(temporary.name)
        tree(self.root)

    def test_each_single_consumer_variant_folds_into_the_family_member_sharing_its_name(self):
        groups = report_groups(self.root)
        by_subject = {group['subject']: group for group in groups}
        bird = by_subject[UNIT]
        self.assertEqual(bird['kind'], 'effect_spec')
        self.assertEqual(bird['moved'], [{'variant': 'MoveSourceThen', 'consumers': ['Jeweled Bird'],
                                          'signature': 'SourceMovement, Vec<EffectSpec>'}])
        self.assertEqual((bird['target']['variant'], bird['target']['consumers'], bird['confidence']),
                         ('MoveSource', 2, 'strong'))
        # The report's exemplars: the moved variants' consumers first, then the owner's, each with its record's set.
        self.assertEqual([card['name'] for card in bird['exemplar_cards']], ['Jeweled Bird', 'Agoraphobia', 'Amugaba'])
        self.assertEqual(bird['exemplar_cards'][0], {'name': 'Jeweled Bird', 'oracle_id': BIRD, 'set': 'ARN'})
        self.assertEqual(bird['owners'], [SPEC, MOVEMENT, HASH])
        self.assertEqual(bird['owner_kinds']['hash_adapters'], [HASH])
        self.assertEqual(bird['owner_kinds']['shared'], [SPEC, HASH])
        # A file naming most of the enum is a walker every packet touches: shared, whatever its name.
        walker = 'crates/vizier-content-magic-compiler/src/effect_structure.rs'
        index = {'effect_spec': {f'V{i}': {walker, MOVEMENT} if i < 2 else {walker} for i in range(reports.SHARED_VARIANTS)}}
        self.assertEqual(reports.shared_owners(index, 'effect_spec'), {walker})
        self.assertEqual(reports.owner_kinds([walker, MOVEMENT, HASH], {walker})['shared'], [walker, HASH])
        self.assertEqual((bird['porting_family'], bird['rank']), ('zone-moves', {'porting': 4, 'touch': 3}))
        self.assertTrue(bird['encoding']['representation_only'])

    def stored_integer(self, *extra_cards, extra_variants=''):
        """Main's `ChooseStoredInteger` is an `EffectPrimitive` the census lists beside `EffectSpec` variants."""
        census = json.loads((self.root / reports.CENSUS).read_text())
        census['cards'] += [
            {'name': 'Shapeshifter', 'oracle_id': '00000000-0000-4000-8000-000000000011',
             'effect_spec': ['ChooseStoredInteger'], 'action_kind': []},
            *({'name': name, 'oracle_id': f'00000000-0000-4000-8000-0000000000{12 + i}', 'effect_spec': [variant],
               'action_kind': []} for i, (name, variant) in enumerate(
                [('The Weatherseed Treaty', 'EntersChooseStoredInteger'),
                 ('Treaty Two', 'EntersChooseStoredInteger'), *extra_cards]))]
        write(self.root, reports.CENSUS, json.dumps(census))
        write(self.root, SPEC, ENUM_UNFOLDED.replace(
            '    WireThing(u8),', '    EntersChooseStoredInteger { choice: u8 },\n' + extra_variants + '    WireThing(u8),'))
        return {group['subject']: group for group in report_groups(self.root)}

    def test_a_shared_primitive_is_never_moved_and_takes_the_variant_that_named_it(self):
        """Packet 2fed5095aebc (2026-10-24) was asked to fold the primitive into the `EffectSpec` variant."""
        by_subject = self.stored_integer()
        self.assertNotIn('EffectSpec::ChooseStoredInteger -> EffectSpec::EntersChooseStoredInteger', by_subject)
        group = by_subject['EffectSpec::EntersChooseStoredInteger -> EffectSpec::ChooseStoredInteger']
        self.assertEqual([row['variant'] for row in group['moved']], ['EntersChooseStoredInteger'])
        self.assertEqual((group['target']['variant'], group['confidence']), ('ChooseStoredInteger', 'strong'))
        self.assertEqual(group['consumers'], ['The Weatherseed Treaty', 'Treaty Two'])

    def test_a_primitive_whose_owner_takes_another_fold_is_dropped(self):
        by_subject = self.stored_integer(('Doubler', 'EntersChooseStoredIntegerTwice'),
                                         extra_variants='    EntersChooseStoredIntegerTwice { choice: u8 },\n')
        self.assertEqual([subject for subject in by_subject if 'StoredInteger' in subject],
                         ['EffectSpec::EntersChooseStoredIntegerTwice -> EffectSpec::EntersChooseStoredInteger'])

    def test_an_action_kind_or_a_boundary_owner_makes_a_group_encoding_changing(self):
        by_subject = {group['subject']: group for group in report_groups(self.root)}
        shuffle = by_subject['ActionKind::ShuffleHandIntoLibrary -> ActionKind::ShuffleLibrary']
        self.assertFalse(shuffle['encoding']['representation_only'])
        self.assertIn('runtime action vocabulary', shuffle['encoding']['reason'])
        wire = by_subject['EffectSpec::WireThing -> EffectSpec::WireThingOther']
        self.assertFalse(wire['encoding']['representation_only'])
        self.assertEqual(wire['encoding']['boundary_paths'], {WIRE: ['state-schema']})
        self.assertIn('state-schema', wire['encoding']['reason'])

    def test_groups_rank_representation_only_first_then_the_porting_order_then_the_most_touched(self):
        subjects = [group['subject'] for group in report_groups(self.root)]
        # Representation-only groups first; within each half the shared porting order (zone moves before the rest).
        self.assertEqual(subjects, [UNIT, 'EffectSpec::ScheduleEffectUnlessPaid -> EffectSpec::ScheduleEffect',
                                    'ActionKind::ShuffleHandIntoLibrary -> ActionKind::ShuffleLibrary',
                                    'EffectSpec::WireThing -> EffectSpec::WireThingOther'])
        # A family whose members are all one-offs has no generic owner, and the words decide confidence.
        table = {'A': {'x'}, 'B': {'y'}, 'AnimateObjectSet': {'z'}, 'MoveObjectSet': {'p', 'q'}}
        self.assertIsNone(reports.target_for('A', ['A', 'B'], table))
        self.assertEqual(reports.target_for('AnimateObjectSet', ['AnimateObjectSet', 'MoveObjectSet'], table),
                         'MoveObjectSet')
        self.assertEqual(reports.confidence(['AnimateObjectSet'], 'MoveObjectSet'), 'weak')
        self.assertEqual(reports.confidence(['MoveSourceThen'], 'MoveSource'), 'strong')
        self.assertEqual(reports.confidence(['PlotLibraryTop'], 'LibraryTop'), 'strong')
        self.assertEqual(reports.group_subject('effect_spec', ['A', 'B'], None), 'EffectSpec::A, EffectSpec::B -> (no generic owner)')

    def test_the_backlog_counts_the_groups_and_the_report_names_its_base(self):
        found = reports.definitions(self.root, touch=lambda _root, paths: 0)
        summary = reports.backlog({'forms': {}}, found, reports.NO_UNITS)['definitions']
        self.assertEqual((summary['groups'], summary['representation_only_groups'], summary['encoding_changing_groups']),
                         (4, 2, 2))
        self.assertEqual(reports.support_sets(self.root)[BIRD], 'ARN')
        index = reports.variant_index(self.root)
        self.assertEqual(index['effect_spec']['MoveSourceThen'], {HASH, MOVEMENT})
        self.assertEqual(index['action_kind']['ShuffleHandIntoLibrary'], {'crates/vizier-magic/src/game/evaluator_action.rs'})


class DefinitionPlanningTests(unittest.TestCase):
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
        self.source = self.home / 'source'
        tree(self.source)
        self.groups = report_groups(self.source)

    def write_report(self, groups):
        (self.intake / planner.DEFINITIONS).write_text(json.dumps({'base': self.base, 'schema': 1, 'groups': groups}))

    def tick(self):
        # Exercise the retained planner for bases that still offer definition packets.
        with mock.patch.object(planner, 'PLANNED', (*planner.PLANNED, 'definition')):
            return planner.tick(self.database, self.intake, {'definition': 1},
                                manifests=self.home / 'manifests', root=self.root)

    def test_lowering_reset_refuses_new_definition_work(self):
        with self.assertRaisesRegex(ValueError, 'nonzero only for'):
            planner.tick(self.database, self.intake, {'definition': 1},
                         manifests=self.home / 'manifests', root=self.root)

    def job(self):
        with closing(staging.connect(self.database)) as db:
            return json.loads(db.execute('SELECT job FROM packets').fetchone()[0])

    def test_a_representation_only_group_becomes_one_sol_packet_under_an_open_grant(self):
        self.write_report(self.groups)
        report = self.tick()
        self.assertEqual((report['status'], report['kind'], report['unit']), ('admitted', 'definition', UNIT))
        job = self.job()
        contract.parse_job(job)
        self.assertEqual(job['execution_profile'], 'sol-foundation-edit')
        self.assertEqual(job['path_grant']['required'], [SPEC])
        self.assertEqual(job['path_grant']['roots'], list(contract.OPEN_GRANT_ROOTS))
        self.assertEqual(set(job['path_grant']['exact']), {SPEC, MOVEMENT, HASH})
        self.assertEqual(job['migration']['group'], {
            'kind': 'effect_spec', 'moved': [{'variant': 'MoveSourceThen', 'consumers': ['Jeweled Bird']}],
            'target': 'MoveSource', 'owners': [SPEC, MOVEMENT, HASH], 'representation_only': True})
        self.assertEqual([card['name'] for card in job['migration']['exemplars']], ['Jeweled Bird', 'Agoraphobia', 'Amugaba'])
        self.assertEqual(job['claims']['semantic'], [f"migration:definition:{contract.migration_subject('definition', UNIT)}"])
        self.assertIn('representation only', job['contract_spec'])
        self.assertEqual(provenance.prompt_kind(job), 'migration')
        # The foundation role: a model edits it, the no-model foundation review checks it, in the migration slot.
        self.assertFalse(assignment.native(job))
        self.assertTrue(foundation_review.applies(job))
        self.assertEqual(dispatch.workload_class(json.dumps(job), 'implement'), 'migration')
        self.assertEqual(remote_editor.slot_class(json.dumps(job)), 'migration')

    def test_encoding_changing_and_ownerless_groups_are_never_offered(self):
        offered = [unit['unit'] for unit in planner.definition_groups({'groups': self.groups})]
        self.assertEqual(offered, [UNIT, 'EffectSpec::ScheduleEffectUnlessPaid -> EffectSpec::ScheduleEffect'])
        ownerless = {**self.groups[0], 'target': None}
        wide = {**self.groups[0], 'owners': [f'crates/x/src/{i}.rs' for i in range(contract.GRANT_PATHS + 1)]}
        self.assertEqual(planner.definition_groups({'groups': [ownerless, wide]}), [])
        self.write_report([group for group in self.groups if not group['encoding']['representation_only']])
        self.assertIn('no definition unit is free', self.tick()['reason'])

    def test_a_group_waits_only_for_a_moved_consumer_or_a_new_use_of_a_moved_variant(self):
        """2026-10-17, main 89e3ac9d93: every group waited forever behind sixty foundations touching the enum, the
        hash adapters and the compiler's walkers, and card packets holding one of its twelve exemplars. Files are
        the integrator's to merge; a new construction of a variant the fold removes is the one real conflict."""
        unit = planner.definition_groups({'groups': self.groups})[0]
        self.assertEqual(planner.touched(unit), set())
        # Changed owner files, shared or specific, never hold a definition.
        for path in (SPEC, HASH, MOVEMENT):
            self.assertIsNone(planner.overlap(unit, [({'job_id': 'p', 'cards': [], 'path_grant': {'exact': [path]}}, None)]))
            self.assertIsNone(planner.overlap(unit, [({'job_id': 'p', 'cards': []}, {'changed_paths': [path]})]))
        # Only a consumer of a moved variant is held, not the owner's consumers.
        bird = [({'job_id': 'r', 'cards': [{'oracle_id': BIRD}]}, None)]
        self.assertEqual(planner.overlap(unit, bird), 'r holds Jeweled Bird, a consumer of a moved variant')
        agoraphobia = [({'job_id': 's', 'cards': [{'oracle_id': '00000000-0000-4000-8000-000000000002'}]}, None)]
        self.assertIsNone(planner.overlap(unit, agoraphobia))
        # A candidate whose diff adds a construction or match of a moved variant holds the group; one that only
        # names the owner, or removes a line, or whose diff cannot be read, does not.
        repo = self.home / 'repo'
        git(repo, 'checkout', '-q', '-b', 'candidate')
        write(repo, 'crates/vizier-content-magic-compiler/src/compiler_new.rs',
              'fn f() -> EffectSpec { EffectSpec::MoveSourceThen { movement, effects: vec![] } }\n')
        git(repo, 'add', '-A')
        git(repo, 'commit', '-qm', 'constructs the moved variant')
        constructing = {'commit': git(repo, 'rev-parse', 'HEAD'), 'base_commit': self.base,
                        'changed_paths': ['crates/vizier-content-magic-compiler/src/compiler_new.rs']}
        write(repo, 'crates/vizier-content-magic-compiler/src/compiler_other.rs', 'fn g() { EffectSpec::MoveSource { movement } }\n')
        git(repo, 'add', '-A')
        git(repo, 'commit', '-qm', 'names the owner')
        owner_only = {**constructing, 'commit': git(repo, 'rev-parse', 'HEAD'), 'base_commit': constructing['commit']}
        held = planner.overlap(unit, [({'job_id': 'q', 'cards': []}, constructing)], repo)
        self.assertEqual(held, 'q constructs or matches EffectSpec::MoveSourceThen in '
                               'crates/vizier-content-magic-compiler/src/compiler_new.rs')
        self.assertIsNone(planner.overlap(unit, [({'job_id': 'q', 'cards': []}, owner_only)], repo))
        self.assertIsNone(planner.overlap(unit, [({'job_id': 'q', 'cards': []}, constructing)]))   # no repository
        self.assertIsNone(planner.overlap(unit, [({'job_id': 'q', 'cards': []}, {**constructing, 'commit': 'f' * 40})], repo))
        self.assertIsNone(planner.overlap(unit, [({'job_id': 'q', 'cards': []}, None)], repo))   # queued, no candidate
        self.assertEqual(planner.constructs(repo, constructing, 'EffectSpec', ['MoveSourceThen', 'Other']),
                         ('MoveSourceThen', 'crates/vizier-content-magic-compiler/src/compiler_new.rs'))

    def test_an_older_base_report_without_groups_is_waited_out_not_refused(self):
        """A base before the definition kind writes definitions.json without groups or base: the planner waits for
        a newer base instead of failing the driver's operation, and the refresh stamps the base it ran in."""
        (self.intake / planner.DEFINITIONS).write_text(json.dumps({'base': self.base, 'schema': 1, 'single_consumer': {}}))
        with mock.patch.object(planner, '_spawn', return_value=os.getpid()):
            held = self.tick()
        self.assertIn('no definitions.json in the migration intake yet', held['reason'])
        self.assertEqual(planner.report(self.intake, 'definition'), (None, None))
        source = self.home / 'old-source'
        (source / 'scripts').mkdir(parents=True)
        (source / 'scripts/migration-reports.py').write_text(
            'import json, subprocess, sys\nfrom pathlib import Path\n'
            'output = Path(sys.argv[sys.argv.index("--output") + 1]); output.mkdir(parents=True)\n'
            'base = subprocess.check_output(("git", "rev-parse", "HEAD"), text=True).strip()\n'
            '(output / "template-units.json").write_text(json.dumps({"base": base, "units": []}))\n'
            '(output / "text-forms.json").write_text(json.dumps({"base": base, "forms": {}, "compared": False}))\n'
            '(output / "definitions.json").write_text(json.dumps({"schema": 1, "single_consumer": {}}))\n')
        (source / 'scripts/migration-template-convert.py').write_text(
            'import json, subprocess, sys\nfrom pathlib import Path\n'
            'base = subprocess.check_output(("git", "rev-parse", "HEAD"), text=True).strip()\n'
            'Path(sys.argv[sys.argv.index("--output") + 1]).write_text(json.dumps({"base": base, "cards": []}))\n')
        git(source, 'init', '-q')
        git(source, 'add', '-A')
        git(source, 'commit', '-qm', 'old reports')
        base = git(source, 'rev-parse', 'HEAD')
        snapshots = self.home / 'snapshots'
        snapshots.mkdir()
        intake = self.home / 'fresh'
        intake.mkdir()
        self.assertEqual(planner.run_refresh(intake, source, base, snapshots), 0)
        written = json.loads((intake / planner.DEFINITIONS).read_text())
        self.assertEqual((written['base'], 'groups' in written), (base, False))
        self.assertEqual(planner.report(intake, 'definition'), (None, None))

    def test_the_refresh_needs_no_compile_for_definitions_alone(self):
        self.write_report([])
        (self.intake / planner.DEFINITIONS).write_text(json.dumps({'base': 'e' * 40, 'groups': []}))
        with mock.patch.object(planner, '_spawn', return_value=os.getpid()) as spawn:
            held = self.tick()
        self.assertEqual((held['status'], held['refresh']), ('held', 'started'))
        self.assertNotIn('--compile', spawn.call_args.args[0])


class DefinitionContractTests(unittest.TestCase):
    def job(self):
        with tempfile.TemporaryDirectory() as directory:
            tree(directory)
            unit = planner.definition_groups({'groups': report_groups(directory)})[0]
        return planner.definition_job('a' * 40, unit, '/m.json', 'c' * 64)

    def test_a_definition_runs_on_sol_with_an_open_grant_over_its_owners_and_a_representation_only_group(self):
        contract.parse_job(self.job())
        for change in (lambda j: j.update(execution_profile='luna-edit'),
                       lambda j: j['path_grant'].pop('roots'),
                       lambda j: j['path_grant'].update(required=[HASH]),
                       lambda j: j['path_grant'].update(exact=[SPEC]),
                       lambda j: j['migration'].pop('group'),
                       lambda j: j['migration']['group'].update(representation_only=False),
                       lambda j: j['migration']['group'].update(target='MoveSourceThen'),
                       lambda j: j['migration']['group'].update(kind='static_operation'),
                       lambda j: j['migration']['group'].update(owners=[HASH]),
                       lambda j: j['migration']['group'].update(moved=[]),
                       lambda j: j['migration']['group'].update(extra=1),
                       lambda j: j['claims'].update(serialized_boundaries=['artifact-codec'])):
            job = self.job()
            change(job)
            with self.assertRaises((ValueError, KeyError)):
                contract.parse_job(job)

    def test_an_encoding_changing_group_is_refused_by_name(self):
        job = self.job()
        job['migration']['group']['representation_only'] = False
        with self.assertRaisesRegex(ValueError, 'format step'):
            contract.parse_job(job)
        self.assertEqual(contract.exclusive_keys(job), [f"migration:definition:{job['migration']['subject']}"])


class DefinitionAcceptanceTests(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.root = Path(temporary.name)
        tree(self.root)
        unit = planner.definition_groups({'groups': report_groups(self.root)})[0]
        self.job = planner.definition_job('a' * 40, unit, '/m.json', 'c' * 64)
        self.job['base_commit'] = 'a' * 40

    def test_the_predictor_refuses_a_tree_that_has_not_folded_its_group(self):
        with self.assertRaisesRegex(ValueError, 'not folded yet.*MoveSourceThen'):
            acceptance.definition_predict(self.root, self.job, [])

    def test_the_predictor_accepts_a_fold_in_either_direction_and_refuses_a_lingering_match(self):
        tree(self.root, folded=True)
        found = acceptance.definition_predict(self.root, self.job, [SPEC, HASH, MOVEMENT])
        self.assertEqual((found['gone'], found['remaining']), (['MoveSourceThen'], ['MoveSource']))
        # Folding the owner into the one-off also consolidates: one of the two is gone and one remains.
        write(self.root, SPEC, ENUM_FOLDED.replace('MoveSource {', 'MoveSourceThen {'))
        write(self.root, HASH, 'fn h(e: &EffectSpec) { match e { EffectSpec::MoveSourceThen { .. } => 1 } }\n')
        write(self.root, MOVEMENT, 'use crate::EffectSpec::{MoveSourceThen};\n')
        self.assertEqual(acceptance.definition_predict(self.root, self.job, [SPEC])['gone'], ['MoveSource'])
        # A source that still names a folded variant is a constructor or match the fold missed.
        tree(self.root, folded=True)
        write(self.root, 'crates/vizier-content-magic-compiler/src/compiler_ante.rs', 'EffectSpec::MoveSourceThen { }\n')
        with self.assertRaisesRegex(ValueError, 'still construct or match.*compiler_ante'):
            acceptance.definition_predict(self.root, self.job, [SPEC])
        # Losing every variant of the group leaves nothing to own the consumers.
        write(self.root, SPEC, 'pub enum EffectSpec {\n    ScheduleEffect { effect: Box<EffectSpec> },\n}\n')
        write(self.root, HASH, 'fn h() {}\n')
        write(self.root, MOVEMENT, '\n')
        with self.assertRaisesRegex(ValueError, 'lost every variant'):
            acceptance.definition_predict(self.root, self.job, [SPEC])

    def test_a_fold_into_the_shared_primitive_keeps_its_owner(self):
        """Packet 4e40836e (2026-10-23): main's `MoveSource` is an `EffectPrimitive`, which `EffectSpec::Primitive`
        wraps; the editor folded `MoveSourceThen` into it as assigned, and the predictor said every variant was lost."""
        tree(self.root, folded=True)
        write(self.root, SPEC, 'pub enum EffectSpec {\n    Primitive(EffectPrimitive),\n'
                               '    ScheduleEffect { effect: Box<EffectSpec> },\n}\n')
        write(self.root, HASH, 'fn h() {}\n')
        write(self.root, MOVEMENT, '\n')
        with self.assertRaisesRegex(ValueError, 'lost every variant'):
            acceptance.definition_predict(self.root, self.job, [SPEC])
        write(self.root, acceptance.PRIMITIVE_SOURCE,
              'pub enum EffectPrimitive<G: EffectVocabulary<N>, const N: usize = 2> {\n'
              '    // a source moves, then its effects run\n'
              '    MoveSource(SourceMovement<G::MovementDestination>),\n    DealDamage { amount: u8 },\n}\n')
        found = acceptance.definition_predict(self.root, self.job, [SPEC])
        self.assertEqual((found['gone'], found['remaining']), (['MoveSourceThen'], ['MoveSource']))
        # The primitive owns the fold only: a moved variant still in `EffectSpec` is still not folded.
        write(self.root, SPEC, 'pub enum EffectSpec {\n    Primitive(EffectPrimitive),\n'
                               '    MoveSourceThen { movement: SourceMovement },\n}\n')
        with self.assertRaisesRegex(ValueError, 'not folded yet'):
            acceptance.definition_predict(self.root, self.job, [SPEC])

    def test_the_predictor_refuses_boundary_case_and_generated_changes(self):
        tree(self.root, folded=True)
        with self.assertRaisesRegex(ValueError, 'serialized boundary.*needs_foundation'):
            acceptance.definition_predict(self.root, self.job, [SPEC, 'crates/vizier-magic-wire/src/wire/mod.rs'])
        with self.assertRaisesRegex(ValueError, 'changes no compliance case'):
            acceptance.definition_predict(self.root, self.job, [SPEC, 'compliance/cases/sets/ARN/jeweled-bird.mtg'])
        with self.assertRaisesRegex(ValueError, 'publication regenerates'):
            acceptance.definition_predict(self.root, self.job, [SPEC, 'policy/card-scale-middle-tier-census.json'])

    def test_the_identity_verdict_requires_the_catalog_and_every_card_hash_unchanged(self):
        committed = {'cards': [{'oracle_id': BIRD, 'structured_import_hash': 'a', 'catalog_hash': 'b',
                                'semantic_catalog_hash': 'c'}]}
        identical = {'identical': True, 'candidate_catalog_hash': 'h'}
        self.assertEqual(acceptance.definition_identity_verdict(self.job, identical, committed, committed),
                         {'catalog_hash': 'h', 'cards': 1})
        with self.assertRaisesRegex(ValueError, 'different catalog'):
            acceptance.definition_identity_verdict(self.job, {'identical': False, 'differing_cards': [BIRD]},
                                                   committed, committed)
        moved = {'cards': [{**committed['cards'][0], 'structured_import_hash': 'z'}]}
        with self.assertRaisesRegex(ValueError, 'hash adapter dropped or renumbered a tag.*' + BIRD):
            acceptance.definition_identity_verdict(self.job, identical, moved, committed)
        with self.assertRaisesRegex(ValueError, 'lists 0 cards'):
            acceptance.definition_identity_verdict(self.job, identical, {'cards': []}, committed)

    def test_the_scope_is_every_case_touching_the_consumers_of_the_whole_group(self):
        scope = acceptance.definition_scope(self.root, self.job['migration']['group'])
        self.assertEqual(sorted(scope['cards'].values()), ['Agoraphobia', 'Amugaba', 'Jeweled Bird'])
        self.assertEqual(scope['cases'], {'foundation.effects.source_move': 'compliance/cases/foundation/05-effects/source-move.mtg',
                                          'set.ARN.jeweled_bird': 'compliance/cases/sets/ARN/jeweled-bird.mtg'})
        self.assertEqual(scope['templates'], {'foundation.effects.land_enters_tapped':
                                              'compliance/cases/foundation/05-effects/land-enters-tapped.mtg'})
        self.assertEqual(scope['instances']['set.ARN.jeweled_bird.tapped']['card'], 'Jeweled Bird')
        self.assertEqual(scope['unresolved'], ['foundation.missing'])
        with tempfile.TemporaryDirectory() as output:
            cases = acceptance.materialize(self.root, scope, output)
            self.assertEqual(set(cases), {'foundation.effects.source_move', 'set.ARN.jeweled_bird',
                                          'foundation.effects.land_enters_tapped', 'set.ARN.jeweled_bird.tapped'})
            instance = Path(cases['set.ARN.jeweled_bird.tapped']).read_text()
            self.assertIn('compliance = 3;', instance)
            self.assertIn('card "Jeweled Bird" as $land', instance)
            self.assertNotIn('@tapland', instance)
            self.assertIn('id = "set.ARN.jeweled_bird.tapped";', instance)
            self.assertIn('compliance = 3;', Path(cases['foundation.effects.land_enters_tapped']).read_text())
        self.assertEqual(cases['set.ARN.jeweled_bird'], 'compliance/cases/sets/ARN/jeweled-bird.mtg')

    def test_the_paired_proof_requires_identical_runs_and_reports_shared_failures(self):
        run = lambda case, boundary, **extra: {'case': case, 'case_id': case, 'boundary': boundary, 'ok': True,  # noqa: E731
                                              'category': 'Legal', 'command_trace_hash': 'c', 'event_chain_hash': 'e',
                                              'normalized_state_hash': 's', 'normalized_wire_state_sha256': 'w', **extra}
        refused = {'case': 'c', 'case_id': 'c', 'boundary': 'player-view', 'ok': True, 'category': 'RecipientRejected',
                   'rejection': 'InvalidAction; intent=Some(DeclareAttackers)'}
        base = {'cases': [run('a', 'native'), run('a', 'player-view'), run('b', 'native'),
                          run('b', 'player-view', ok=False, error='Graph(IncompleteKnowledge)'),
                          run('c', 'native', category='Illegal'), refused]}
        same = json.loads(json.dumps(base))
        verdict = proof.compare(base, same)
        self.assertEqual(verdict, {'cases': 3, 'runs': 6, 'boundaries': ['native', 'player-view'],
                                   'unchanged_failures': ['b']})
        changed = json.loads(json.dumps(base))
        changed['cases'][1]['normalized_wire_state_sha256'] = 'x'
        with self.assertRaisesRegex(ValueError, r'(?s)1 run\(s\).*differ.*a \(player-view\): normalized_wire_state_sha256'):
            proof.compare(base, changed)
        # A refusal is an outcome: the recipient must refuse the same way on both trees.
        changed = json.loads(json.dumps(base))
        changed['cases'][5]['rejection'] = 'InvalidAction; intent=None'
        with self.assertRaisesRegex(ValueError, r'(?s)c \(player-view\): rejection'):
            proof.compare(base, changed)
        with self.assertRaisesRegex(ValueError, 'different cases'):
            proof.compare(base, {'cases': base['cases'][:2]})
        with self.assertRaisesRegex(ValueError, 'no case to prove'):
            proof.prove(self.root, 'a' * 40, {}, self.root / 'out', {}, self.root / 'target')

    def test_the_base_probe_is_cached_by_tree_template_and_case_text(self):
        repo = self.root
        git(repo, 'init', '-q')
        git(repo, 'add', '-A')
        git(repo, 'commit', '-qm', 'base')
        base = git(repo, 'rev-parse', 'HEAD')
        cases = {'set.ARN.jeweled_bird': 'compliance/cases/sets/ARN/jeweled-bird.mtg'}
        key = proof.cases_key(repo, git(repo, 'rev-parse', 'HEAD^{tree}'), cases)
        write(repo, 'compliance/cases/sets/ARN/jeweled-bird.mtg', BIRD_CASE + '# changed\n')
        self.assertNotEqual(proof.cases_key(repo, git(repo, 'rev-parse', 'HEAD^{tree}'), cases), key)
        git(repo, 'checkout', '--', 'compliance/cases/sets/ARN/jeweled-bird.mtg')
        cache = repo / 'cache'
        cache.mkdir()
        (cache / f'{key}.json').write_text(json.dumps({'cases': []}))
        output = repo / 'out'
        output.mkdir()
        with mock.patch.object(proof, 'run_probe', side_effect=AssertionError('the base must come from the cache')):
            found, cached = proof.base_report(repo, base, cases, output, {}, repo / 'target', cache)
        self.assertEqual((found, cached), ({'cases': []}, True))
        with self.assertRaisesRegex(ValueError, 'proof source.*git checkout'):
            write(repo, proof.CHARACTERIZATION, 'mod x;\n')
            proof.require_unchanged_module(repo, base)

    def test_the_base_tree_and_cache_need_no_write_to_the_roots_git_directory(self):
        """An editor's sandbox writes its worktree and target, not the common Git directory: the cache there and
        `git worktree add` failed with Errno 30 (migration-definition-f72036a3, 2026-10-17)."""
        if os.geteuid() == 0:
            self.skipTest('root ignores directory permissions')
        main = self.root / 'main'
        main.mkdir()
        git(main, 'init', '-q')
        write(main, 'a.txt', 'one\n')
        git(main, 'add', '-A')
        git(main, 'commit', '-qm', 'base')
        first = git(main, 'rev-parse', 'HEAD')
        write(main, 'a.txt', 'two\n')
        git(main, 'commit', '-qam', 'next')
        second = git(main, 'rev-parse', 'HEAD')
        editor = self.root / 'editor'
        git(main, 'worktree', 'add', '-q', '--detach', str(editor), second)
        target = editor / 'target'
        stale = target / proof.BASE_TREE
        git(main, 'worktree', 'add', '-q', '--detach', str(stale), first)   # what the older helper left
        common = main / '.git'
        modes = {path: path.stat().st_mode for path in (common, *common.rglob('*')) if path.is_dir()}
        for path in modes:
            path.chmod(0o555)
        try:
            tree = proof.base_tree(editor, first, target)
            self.assertEqual((tree, (tree / 'a.txt').read_text()), (stale, 'one\n'))
            self.assertTrue((tree / '.git').is_dir())
            self.assertEqual(proof.base_tree(editor, second, target), tree)
            self.assertEqual((tree / 'a.txt').read_text(), 'two\n')
            (tree / 'a.txt').write_text('dirty\n')
            with self.assertRaisesRegex(ValueError, 'base proof tree is dirty'):   # forced only when it moves
                proof.base_tree(editor, second, target)
        finally:
            for path, mode in modes.items():
                path.chmod(mode)
        cases = {'set.ARN.jeweled_bird': str(main / 'a.txt')}
        with mock.patch.object(proof, 'run_probe', return_value={'cases': []}), \
                mock.patch.object(proof, 'base_tree', return_value=tree):
            for path in modes:
                path.chmod(0o555)
            try:
                found, cached = proof.base_report(editor, second, cases, self.root / 'out', {}, target)
            finally:
                for path, mode in modes.items():
                    path.chmod(mode)
        self.assertEqual((found, cached), ({'cases': []}, False))
        self.assertEqual(len(list((target / proof.CACHE).glob('*.json'))), 1)

    def test_the_base_builds_in_a_cargo_target_of_its_own(self):
        """Cargo names a path crate's artifacts by its workspace-relative path and judges them fresh by mtime, so
        a shared target let the candidate reuse the base's build of the crate it changed
        (migration-definition-4e40836e, 2026-10-23)."""
        repo = self.root
        git(repo, 'init', '-q')
        git(repo, 'add', '-A')
        git(repo, 'commit', '-qm', 'base')
        base = git(repo, 'rev-parse', 'HEAD')
        target = repo / 'target'
        tree = target / proof.BASE_TREE
        case = 'compliance/cases/sets/ARN/jeweled-bird.mtg'
        report = {'cases': [{'case': case, 'case_id': 'set.ARN.jeweled_bird', 'boundary': 'native', 'ok': True}]}
        targets = {}

        def probe(tree_, cases, output, label, environment, target_):
            targets[label] = (tree_, target_)
            return json.loads(json.dumps(report))
        with mock.patch.object(proof, 'run_probe', side_effect=probe), \
                mock.patch.object(proof, 'base_tree', return_value=tree):
            proof.prove(repo, base, {'set.ARN.jeweled_bird': case}, repo / 'out', {}, target)
        self.assertEqual(targets, {'base': (tree, target / proof.BASE_TARGET), 'candidate': (repo, target)})

    def test_a_run_that_died_mid_way_is_healed_before_the_module_is_judged(self):
        """`instrumented` restores the module on exit; a killed process leaves the probe appended, and the next run
        strips exactly those bytes instead of refusing the tree."""
        repo = self.root
        git(repo, 'init', '-q')
        write(repo, proof.CHARACTERIZATION, 'mod characterization;\n')
        git(repo, 'add', '-A')
        git(repo, 'commit', '-qm', 'base')
        base = git(repo, 'rev-parse', 'HEAD')
        module = repo / proof.CHARACTERIZATION
        module.write_bytes(b'mod characterization;\n\n' + proof.TEMPLATE.read_bytes())
        self.assertTrue(proof.heal_module(repo))
        self.assertEqual(module.read_bytes(), b'mod characterization;\n')
        proof.require_unchanged_module(repo, base)
        self.assertFalse(proof.heal_module(repo))   # nothing appended: nothing to heal
        module.write_bytes(b'mod other;\n\n' + proof.TEMPLATE.read_bytes())   # a real change under the probe
        self.assertTrue(proof.heal_module(repo))
        with self.assertRaisesRegex(ValueError, 'proof source'):
            proof.require_unchanged_module(repo, base)
        # The proof reports a healed module beside its verdict.
        write(repo, proof.CHARACTERIZATION, 'mod characterization;\n\n' + proof.TEMPLATE.read_text())
        cases = {'set.ARN.jeweled_bird': 'compliance/cases/sets/ARN/jeweled-bird.mtg'}
        report = {'cases': [{'case': cases['set.ARN.jeweled_bird'], 'case_id': 'set.ARN.jeweled_bird',
                             'boundary': 'native', 'ok': True}]}
        with mock.patch.object(proof, 'base_report', return_value=(report, True)), \
                mock.patch.object(proof, 'run_probe', return_value=json.loads(json.dumps(report))):
            verdict = proof.prove(repo, base, cases, repo / 'out', {}, repo / 'target')
        self.assertEqual((verdict['healed_module'], verdict['runs']), (proof.CHARACTERIZATION, 1))


class DefinitionToolsTests(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.root = Path(temporary.name)
        tree(self.root, folded=True)
        unit = planner.definition_groups({'groups': report_groups(self.root)})[0]
        job = planner.definition_job('a' * 40, unit, '/m.json', 'c' * 64)
        self.job = {**job, 'base_commit': 'a' * 40, 'allowed_roots': job['path_grant']['roots'],
                    'allowed_paths': job['path_grant']['exact']}

    def test_template_check_refuses_a_definition_and_migration_check_runs_its_acceptance(self):
        with self.assertRaisesRegex(ValueError, 'template-check belongs to a template-unit'):
            tools.template_check_job(self.root, self.job, [])
        with mock.patch.object(tools, 'definition_check', return_value={'proof': 'ok'}) as check:
            tools.migration_check_job(self.root, self.job, [])
        check.assert_called_once()

    def test_check_holds_the_lock_once_across_the_definition_acceptance(self):
        """`check` and the acceptance share one lock acquisition (the text-form lesson of 2026-10-16), and the
        predictor runs before a check is spent."""
        verdicts, stages = [], []
        committed = {'cards': [{'oracle_id': BIRD, 'structured_import_hash': 'a', 'catalog_hash': 'b',
                                'semantic_catalog_hash': 'c'}]}
        write(self.root, supported_pack.ARTIFACT_EVIDENCE, json.dumps(committed))

        def cardpack(command, root, environment):
            if command[1] == 'catalog-identity':
                output = Path(command[-1])
                output.write_text(json.dumps({'identical': True, 'candidate_catalog_hash': 'h'}))
                output.with_suffix('.evidence').write_text(json.dumps(committed))

        def implementation(root, job, registered, after_cases=None):
            stages.append('corpus')
            after_cases('/adapter', [])
        environment = {'CARGO_TARGET_DIR': str(self.root / 'target')}
        with mock.patch.object(resources, 'stage_timeout', return_value=2), \
                mock.patch.object(tools, 'format_job'), \
                mock.patch.object(tools, 'changed_paths', return_value=[SPEC, HASH, MOVEMENT]), \
                mock.patch.object(tools, 'check_environment', return_value=environment), \
                mock.patch.object(tools, 'check_serialized_boundaries'), \
                mock.patch.object(tools, 'claim_agent_check', side_effect=lambda job: stages.append('check spent')), \
                mock.patch.object(tools.foundation_family, 'worktree_proof', return_value={}), \
                mock.patch.object(tools.foundation_template, 'worktree_templates', return_value={}), \
                mock.patch.object(tools, 'check_implementation_job', side_effect=implementation), \
                mock.patch.object(tools, 'checked', side_effect=cardpack), \
                mock.patch.object(tools.check_status, 'note_stage'), \
                mock.patch.object(acceptance, 'definition_predict', side_effect=lambda *a: stages.append('predict') or {}), \
                mock.patch('card_agent_definition_proof.prove', side_effect=lambda *a, **k: verdicts.append(a[2]) or {'runs': 8}):
            tools.check_job_with_lock(self.root, self.job, [])
            # Standalone, migration-check takes the lock itself and reaches the same verdict.
            found = tools.definition_check(self.root, self.job)
        self.assertEqual(stages, ['predict', 'check spent', 'corpus', 'predict', 'predict', 'predict'])
        self.assertEqual(found['identity'], {'catalog_hash': 'h', 'cards': 1})
        self.assertEqual((found['scope']['cards'], found['scope']['cases'], found['proof']), (3, 4, {'runs': 8}))
        self.assertEqual([sorted(cases) for cases in verdicts],
                         [['foundation.effects.land_enters_tapped', 'foundation.effects.source_move',
                           'set.ARN.jeweled_bird', 'set.ARN.jeweled_bird.tapped']] * 2)


if __name__ == '__main__':
    unittest.main()
