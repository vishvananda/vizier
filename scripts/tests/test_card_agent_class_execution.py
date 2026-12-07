"""Native templates use fresh proof and the normal exit and packaging owners."""

import copy
import hashlib
import json
from pathlib import Path
import tempfile
from types import SimpleNamespace
import unittest
from unittest.mock import Mock, patch

import card_agent_class_assignment as assignment
import card_agent_class_execution as execution
import card_agent_class_review as class_review
import card_agent_contract as contract
import card_agent_coordinator as coordinator
import card_agent_draft as draft
import card_agent_profiles as profiles
import card_agent_review as review_contract
import card_class_generation as generation
import card_promotion
from card_agent_process import git
from test_card_agent_class_assignment import FILE_CARD, drake, gate, packet
from test_card_class_generation import BASE, CARD, OID, ROOT

SHARD = f'fixtures/card-support/TST/cards/aa/{OID}.json'
EVIDENCE = 'fixtures/cardpacks/sets/TST-playtest.evidence'


class TemplateRepository:
    """A real repository holding one template packet's base and editor candidates."""

    def __init__(self, root, card=FILE_CARD):
        self.card = card
        self.shard = f"fixtures/card-support/TST/cards/{card['oracle_id'][:2]}/{card['oracle_id']}.json"
        self.root = Path(root)
        self.repo = self.root / 'repo'
        self.repo.mkdir()
        for arguments in (('init', '-q'), ('config', 'user.name', 'Test'),
                          ('config', 'user.email', 'test@example.invalid')):
            git(self.repo, *arguments)
        identity = card['oracle_id']
        self.record = {'schema': 1, 'name': card['name'], 'oracle_id': identity, 'collector_numbers': [1],
                       'import_status': 'compiled', 'verification_status': 'pending',
                       'foundation_cases': [], 'set_cases': []}
        self.write(self.shard, json.dumps(self.record, indent=2) + '\n')
        self.write(EVIDENCE, 'base evidence\n')
        self.base = self.commit('base')
        self.generated = generation.render(ROOT, [card], {identity: True})['TST']
        cards = [coordinator.card_packet('TST', {'blockers': []}, card)]
        self.job = assignment.packet(self.base, cards, self.generated)
        self.count = 0

    def write(self, relative, text):
        path = self.repo / relative
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text)

    def commit(self, message):
        git(self.repo, 'add', '--all')
        git(self.repo, 'commit', '-qm', message)
        return git(self.repo, 'rev-parse', 'HEAD')

    def promoted(self):
        (identity, cases), = assignment.promotions(self.job)
        foundation, set_cases = card_promotion.promotion_cases('TST', card_promotion.Promotion(identity, tuple(cases)))
        listed = self.generated[identity].get('instances', {})
        return card_promotion.promoted_record(card_promotion.with_instances(self.record, listed), foundation,
                                              set_cases)

    def candidate(self, edit=None, *, declared=True):
        """Package an editor candidate the way the native editor does; `edit` changes its tree first."""
        def promote(fixture):
            for relative, text in self.generated[self.card['oracle_id']]['files'].items():
                fixture.write(relative, text)
            fixture.write(self.shard, json.dumps(self.promoted(), ensure_ascii=False, indent=2) + '\n')
            fixture.write(EVIDENCE, 'generated evidence\n')
            if edit is not None:
                edit(fixture)
        return self.package(promote, declared)

    def package(self, promote, declared):
        git(self.repo, 'checkout', '-q', '--detach', self.base)
        promote(self)
        commit = self.commit('Add generated card cases')
        self.count += 1
        output = self.root / f'editor-{self.count}' / 'jobs' / self.job['job_id']
        output.mkdir(parents=True)
        bundle = output / 'candidate.bundle'
        git(self.repo, 'bundle', 'create', str(bundle), 'HEAD', '^' + self.base)
        changed = git(self.repo, 'diff', '--name-only', self.base, commit).splitlines()
        value = {'contract': 'card-edit-candidate-v1', 'schema_version': 1, 'job_id': self.job['job_id'],
                 'base_commit': self.base, 'commit': commit, 'tree': git(self.repo, 'rev-parse', 'HEAD^{tree}'),
                 'bundle': str(bundle), 'bundle_sha256': hashlib.sha256(bundle.read_bytes()).hexdigest(),
                 'changed_paths': sorted(changed), 'claims': self.job['claims'], 'verification': 'unverified',
                 'executor_provenance': {},
                 'execution': profiles.lane_receipt('luna-edit', prompt='card-agent-consumer-prompt-v1.txt')}
        state = {'schema_version': 1, 'stage': 'candidate', 'candidate': value,
                 **({'generated_without_model': True} if declared else {})}
        (output / 'state.json').write_text(json.dumps(state))
        return value


def support_records(root, cards):
    """Each card's pending support record, as an accepted worktree holds it before generation."""
    for card in cards:
        code = card['set']
        path = Path(root) / f"fixtures/card-support/{code}/cards/{card['oracle_id'][:2]}/{card['oracle_id']}.json"
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(json.dumps({'schema': 1, 'name': card['name'], 'oracle_id': card['oracle_id'],
                                    'collector_numbers': [1], 'import_status': 'compiled',
                                    'verification_status': 'pending', 'foundation_cases': [],
                                    'set_cases': []}, indent=2) + '\n')


class NativeGenerationTests(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.root = Path(temporary.name)
        self.job = packet([FILE_CARD])
        self.job.update(base_commit=BASE, allowed_paths=self.job['path_grant']['exact'])
        self.generated = generation.render(ROOT, [FILE_CARD], {OID: True})['TST']
        self.put('fixtures/cards/sets/TST/candidates.jsonl', json.dumps(FILE_CARD) + '\n')
        support_records(self.root, [FILE_CARD])
        clean = patch.object(draft, 'changed_paths', return_value=[])
        self.clean = clean.start()
        self.addCleanup(clean.stop)
        proof = patch.object(execution.admission, 'generate_at_commit',
                             return_value={'generated': {'TST': self.generated}})
        self.proof = proof.start()
        self.addCleanup(proof.stop)
        select = patch.object(execution.foundation_selection, 'select')
        self.select = select.start()
        self.addCleanup(select.stop)

    def put(self, relative, text):
        path = self.root / relative
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text)
        return path

    def test_generation_reexecutes_admission_then_writes_only_exact_cases(self):
        execution.generate(self.root, self.job)
        self.proof.assert_called_once_with(self.root, BASE, [FILE_CARD])
        self.select.assert_called_once_with(self.root, self.job,
            [OID, *self.generated[OID]['foundation_cases']])
        for relative, text in self.generated[OID]['files'].items():
            self.assertEqual((self.root / relative).read_text(), text)
        assignment.check_files(self.root, self.job)
        self.assertEqual(self.clean.call_count, 2)

    def test_existing_generated_pairs_need_no_meaningless_case_edit(self):
        for relative, text in self.generated[OID]['files'].items():
            self.put(relative, text)
        execution.generate(self.root, self.job)
        for relative, text in self.generated[OID]['files'].items():
            self.assertEqual((self.root / relative).read_text(), text)
        self.assertTrue(all(path.startswith('fixtures/card-support/')
                            for path in self.job['path_grant']['required']))

    def test_refused_or_changed_admission_leaves_no_case_files(self):
        for generated in ({}, copy.deepcopy(self.generated)):
            if generated:
                relative = next(iter(generated[OID]['files']))
                generated[OID]['files'][relative] += '\nchanged\n'
            self.proof.return_value = {'generated': {'TST': generated} if generated else {}}
            with self.assertRaisesRegex(ValueError, 'reserved assignment'):
                execution.generate(self.root, self.job)
            self.assertFalse((self.root / 'compliance').exists())
        self.select.assert_not_called()

    def test_source_mismatch_or_changed_worktree_stops_before_writes(self):
        self.job['cards'][0]['source']['power'] = '3'
        with self.assertRaisesRegex(ValueError, 'accepted card source'):
            execution.generate(self.root, self.job)
        self.proof.assert_not_called()
        self.job['cards'][0]['source']['power'] = FILE_CARD['power']
        self.clean.side_effect = [[], ['unexpected']]
        with self.assertRaisesRegex(ValueError, 'changed during'):
            execution.generate(self.root, self.job)
        self.assertFalse((self.root / 'compliance').exists())

    def test_hand_authored_pair_and_symlink_fail_before_partial_output(self):
        paths = list(self.generated[OID]['files'])
        protected = next(path for path in reversed(paths) if path.endswith('.mtg'))
        path = self.put(protected, 'hand-authored case')
        with self.assertRaisesRegex(ValueError, 'hand-authored'):
            execution.generate(self.root, self.job)
        self.assertEqual(path.read_text(), 'hand-authored case')
        self.assertFalse(any((self.root / other).exists() for other in paths if other != protected))
        path.unlink()
        target = self.put('protected', 'untouched')
        path.symlink_to(target)
        with self.assertRaisesRegex(ValueError, 'symlinks'):
            execution.generate(self.root, self.job)
        self.assertEqual(target.read_text(), 'untouched')
        self.assertFalse(any((self.root / other).exists() for other in paths if other != protected))

    def test_post_generation_edits_fail_the_normal_promotion_preflight(self):
        import card_agent_tools as tools

        execution.generate(self.root, self.job)
        relative = next(path for path in self.generated[OID]['files'] if path.endswith('.check'))
        self.put(relative, 'legal;\n')
        with self.assertRaisesRegex(ValueError, 'assigned content'):
            tools.promotion_specs(self.job, self.root)

    def test_a_case_refreshed_from_the_trees_current_template_passes_and_nothing_else_does(self):
        """Batch 0c44f207 (2026-09-24): main trimmed the templates after its class packets were admitted, so
        the merged tree needed `card_class_cases.refresh`, and the assigned hashes refused the refreshed bytes."""
        import card_class_cases as classes

        execution.generate(self.root, self.job)
        relative = next(path for path in self.generated[OID]['files'] if path.endswith('.check'))
        current = {case: (stem, mtg, check) for case, (stem, mtg, check) in
                   (classes.cases(ROOT, 'TST', FILE_CARD) or {}).items()}
        stem = Path(relative).name[:-len('.check')]
        trimmed = {case: (s, mtg, 'legal;\n' if s == stem else check) for case, (s, mtg, check) in current.items()}
        self.assertIn(stem, {s for s, _, _ in trimmed.values()})
        with patch.object(classes, 'cases', return_value=trimmed):
            self.put(relative, 'legal;\n')
            assignment.check_files(self.root, self.job)         # what the current template makes of it
            self.put(relative, 'legal;\n$card.zone = battlefield;\n')
            with self.assertRaisesRegex(ValueError, 'assigned content'):
                assignment.check_files(self.root, self.job)     # anything else still differs

    def test_native_exit_sequence_and_packaging_are_not_model_shortcuts(self):
        events = []
        paths = {'worktree': self.root, 'result': self.root / 'result.json'}
        runner = SimpleNamespace(contract=contract, write_state=Mock(),
            agent_environment=Mock(return_value={'test': 'environment'}),
            run_tools=Mock(side_effect=lambda paths, env, cmd: events.append(cmd)),
            persist_tool_state=Mock(),
            package_completed=Mock(side_effect=lambda *args, **kwargs: events.append('package') or 'candidate'))
        with patch.object(execution.model_groups, 'prepare', return_value='journal'), \
                patch.object(execution.model_groups, 'no_model') as no_model:
            self.assertEqual(execution.run(paths, self.job, runner, False), 'candidate')
        no_model.assert_called_once_with('journal')
        self.assertEqual(events, ['check', 'gates', 'package'])
        result = json.loads(paths['result'].read_text())
        contract.parse_result(result, self.job)
        self.assertEqual(runner.package_completed.call_args.args[-1], {'generated_without_model': True})
        self.assertEqual(runner.package_completed.call_args.kwargs, {'executor_checked': True})

    def test_a_template_conversion_also_records_that_no_model_ran(self):
        """2026-10-15: conversion fc0a1e73 kept its candidate but its fleet slot was retained, because the release
        census read the bare model journal as an invocation that never finished."""
        import card_agent_migration_conversion as conversion
        runner = SimpleNamespace()
        with patch.object(conversion, 'applies', return_value=True), \
                patch.object(conversion, 'run', return_value='candidate') as convert, \
                patch.object(execution.model_groups, 'prepare', return_value='journal'), \
                patch.object(execution.model_groups, 'no_model') as no_model:
            self.assertEqual(execution.run({'worktree': self.root}, self.job, runner, False), 'candidate')
        no_model.assert_called_once_with('journal')
        convert.assert_called_once()

    def test_failed_normal_check_does_not_package_a_candidate(self):
        paths = {'worktree': self.root, 'result': self.root / 'result.json'}
        runner = Mock()
        runner.run_tools.side_effect = ValueError('check failed')
        with patch.object(execution.model_groups, 'prepare', return_value=None), \
                self.assertRaisesRegex(ValueError, 'check failed'):
            execution.run(paths, self.job, runner, False)
        runner.package_completed.assert_not_called()
        self.assertFalse(paths['result'].exists())

    def test_manifest_is_in_draft_binding_and_a_model_review_assignment_is_not_generated(self):
        before = draft.job_binding(self.job)
        changed = copy.deepcopy(self.job)
        files = changed[assignment.FIELD]['cards'][OID]['files']
        files[next(iter(files))] = '0' * 64
        self.assertNotEqual(draft.job_binding(changed)['job_digest'], before['job_digest'])
        self.assertTrue(assignment.native(self.job))
        self.assertFalse(assignment.native({**self.job, 'execution_profile': 'opus-packet-review'}))

    def test_runner_selects_native_generation_before_resolving_an_editor_agent(self):
        from test_card_agent_workflow import runner

        job_path = self.put('job.json', json.dumps(self.job))
        paths = {'job': job_path, 'worktree': self.root}
        with patch.object(runner, 'prepare', return_value=paths), \
                patch.object(runner, 'require_executor_tools'), \
                patch.object(runner.backend, 'editor_agent') as model, \
                patch.object(execution, 'run', return_value={'status': 'candidate'}) as native:
            result = runner.run_attempt(job_path, self.root, None)
        self.assertEqual(result, {'status': 'candidate'})
        model.assert_not_called()
        native.assert_called_once_with(paths, self.job, runner, False)

    def test_union_and_cohort_promotion_preserve_all_per_card_cases(self):
        import card_agent_packet_union as union
        import card_agent_tools as tools
        from test_card_agent_workflow import cohort_runner
        from test_card_agent_epoch_build import builder

        execution.generate(self.root, self.job)
        expected = [{'oracle_id': identity, 'case_ids': sorted(cases)}
                    for identity, cases in assignment.promotions(self.job)]
        self.assertEqual(builder.all_promotions([{'job': self.job}], 'TST', self.root), expected)
        cohort = cohort_runner.job_promotions(self.job, {})
        self.assertEqual(cohort, [{'oracle_id': OID, 'case_ids': assignment.promotions(self.job)[0][1]}])
        planned = union.plan(self.root, [self.job], tools)
        self.assertEqual(planned['groups'][0]['promotions'], [[OID, expected[0]['case_ids']]])
        self.assertEqual(planned['packets'][0]['required_cases'], expected[0]['case_ids'])
        with self.assertRaisesRegex(ValueError, 'template foundation repair'):
            builder.all_promotions([{'job': self.job}], 'TST', repaired={OID: ['foundation.wrong']})



SQUIRE = {**CARD, 'oracle_id': 'bbbbbbbb-bbbb-bbbb-bbbb-bbbbbbbbbbbb', 'name': 'Test Squire',
          'oracle_text': 'Exalted', 'keywords': ['Exalted']}
EXALTED = 'foundation.combat.exalted_strengthens_other_attacker'


class InstanceExecutionTests(unittest.TestCase):
    """A card whose template runs as an instance lists it in its support record; no case file is written."""

    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.fixture = TemplateRepository(temporary.name, SQUIRE)
        self.job = self.fixture.job
        self.case_id = 'set.TST.test-squire.exalted'

    def test_generation_lists_the_instance_in_the_record_and_writes_only_case_files(self):
        root = self.fixture.repo
        job = {**self.job, 'base_commit': self.fixture.base, 'allowed_paths': self.job['path_grant']['exact']}
        context = SimpleNamespace(cards=root / 'fixtures/card-support/TST/cards',
                                  candidates=root / 'fixtures/cards/sets/TST/candidates.jsonl')
        context.candidates.parent.mkdir(parents=True)
        context.candidates.write_text(json.dumps(SQUIRE) + '\n')
        with patch.object(draft, 'changed_paths', return_value=[]), \
                patch.object(execution.admission, 'generate_at_commit',
                             return_value={'generated': {'TST': self.fixture.generated}}), \
                patch.object(execution.foundation_selection, 'select'), \
                patch('card_set.set_context', return_value=context):
            execution.generate(root, job)
        record = json.loads((root / self.fixture.shard).read_text())
        self.assertEqual(record['instances'], [
            {'case_id': 'set.TST.test-squire', 'template': 'foundation.characteristics.printed_face',
             'bindings': {'card_types': '["Creature"]', 'colors': '[blue]', 'power': 2, 'subtypes': '["Drake"]',
                          'supertypes': 'none', 'toughness': 4}},
            {'case_id': self.case_id, 'template': EXALTED, 'bindings': {}}])
        self.assertFalse((root / 'compliance/cases/sets/TST/test-squire.exalted.mtg').exists())
        self.assertFalse((root / 'compliance/cases/sets/TST/test-squire.mtg').exists())
        self.assertFalse((root / 'compliance').exists())

    def test_native_review_requires_the_assigned_instances_in_the_record(self):
        candidate = self.fixture.candidate()
        evidence = class_review.review(self.fixture.repo, self.job, candidate)
        self.assertEqual(list(evidence['support_records']), [self.fixture.shard])

        def without(fixture):
            record = json.loads((fixture.repo / fixture.shard).read_text())
            del record['instances']
            fixture.write(fixture.shard, json.dumps(record, indent=2) + '\n')
        with self.assertRaisesRegex(ValueError, 'instances differ'):
            class_review.review(self.fixture.repo, self.job, self.fixture.candidate(without))


class NativeReviewTests(unittest.TestCase):
    """The native template review reads every obligation from Git, not from the editor's report."""

    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.fixture = TemplateRepository(temporary.name)
        self.job = self.fixture.job

    def review(self, candidate):
        return class_review.review(self.fixture.repo, self.job, candidate)

    def test_exact_candidate_passes_from_git_objects_alone(self):
        candidate = self.fixture.candidate()
        evidence = self.review(candidate)
        self.assertEqual((evidence['commit'], evidence['tree']), (candidate['commit'], candidate['tree']))
        self.assertEqual(evidence['changed_paths'], sorted(candidate['changed_paths']))
        self.assertEqual(list(evidence['support_records']), [SHARD])
        self.assertEqual(Path(evidence['editor_state']['path']).name, 'state.json')
        # The checkout is irrelevant: only committed objects are read.
        git(self.fixture.repo, 'checkout', '-q', '--detach', self.fixture.base)
        self.assertEqual(self.review(candidate), evidence)

    def test_each_departure_from_the_assignment_is_rejected(self):
        generated = next(path for path in self.fixture.generated[OID]['files'] if path.endswith('.check'))
        record = lambda fixture, **change: fixture.write(
            SHARD, json.dumps({**fixture.promoted(), **change}, indent=2) + '\n')
        edits = {
            'changed generated bytes': (lambda f: f.write(generated, 'legal;\n'), 'assigned content'),
            'path outside the grant': (lambda f: f.write('crates/vizier-magic/src/lib.rs', 'x\n'),
                                       'outside its exact assignment'),
            # The same, in place of a granted path, so the changed-path count alone cannot catch it.
            'path outside the grant within its count': (
                lambda f: (f.write(EVIDENCE, 'base evidence\n'), f.write('crates/vizier-magic/src/lib.rs', 'x\n')),
                'outside its exact assignment'),
            'support record left unpromoted': (
                lambda f: f.write(SHARD, json.dumps(f.record, indent=2) + '\n'), 'outside its exact assignment'),
            'support record promoted differently': (
                lambda f: record(f, verification_status='partial'), 'differs from its promotion'),
            'support record claims another case': (
                lambda f: record(f, set_cases=f.promoted()['set_cases'] + ['set.TST.other']),
                'differs from its promotion'),
            'granted file deleted': (lambda f: (f.repo / EVIDENCE).unlink(), 'existing regular file'),
            'generated file made executable': (lambda f: (f.repo / generated).chmod(0o755), 'existing regular file'),
        }
        for name, (edit, message) in edits.items():
            with self.subTest(name), self.assertRaisesRegex(ValueError, message):
                self.review(self.fixture.candidate(edit))

    def test_candidate_must_be_one_declared_commit_on_the_assignment_base(self):
        candidate = self.fixture.candidate()
        git(self.fixture.repo, 'commit', '-q', '--allow-empty', '-m', 'later')
        later = {**candidate, 'commit': git(self.fixture.repo, 'rev-parse', 'HEAD')}
        with self.assertRaisesRegex(ValueError, 'directly on its assignment base'):
            self.review(later)
        with self.assertRaisesRegex(ValueError, 'differs from its assignment'):
            self.review({**candidate, 'base_commit': later['commit']})
        with self.assertRaisesRegex(ValueError, 'misreports'):
            self.review({**candidate, 'changed_paths': candidate['changed_paths'][1:]})
        with self.assertRaisesRegex(ValueError, 'generated-without-model'):
            self.review(self.fixture.candidate(declared=False))
        # A declaration of another candidate does not cover this one.
        other = self.fixture.candidate()
        state = Path(other['bundle']).parent / 'state.json'
        state.write_text(json.dumps({**json.loads(state.read_text()), 'candidate': candidate}))
        with self.assertRaisesRegex(ValueError, 'generated-without-model'):
            self.review(other)

    def test_native_receipt_is_distinct_from_every_model_lane(self):
        candidate = self.fixture.candidate()
        evidence = self.review(candidate)
        receipt = class_review.receipt(self.job['job_id'], candidate, evidence)
        self.assertEqual(receipt['reviewed_digest'], review_contract.digest(candidate))
        self.assertTrue(class_review.trusted_execution(receipt['execution']))
        self.assertFalse(profiles.trusted_role_execution('opus-packet-review', receipt['execution']))
        self.assertFalse(class_review.trusted_execution(profiles.lane_receipt('opus-packet-review')))
        for change in ({'profile': 'opus-packet-review'}, {'checks': 'card-template-review-v0'},
                       {'executor': {**receipt['execution']['executor'], 'review_sha256': 'unpinned'}}):
            self.assertFalse(class_review.trusted_execution({**receipt['execution'], **change}))
        class_review.require_review(self.fixture.repo, self.job, candidate, receipt)
        with self.assertRaisesRegex(ValueError, 'incomplete'):
            class_review.require_receipt(self.job['job_id'], candidate, {**receipt, 'reviewed_digest': '0' * 64})
        tampered = {**receipt, 'template_review': {**evidence, 'support_records': {SHARD: '0' * 64}}}
        with self.assertRaisesRegex(ValueError, 'fresh review'):
            class_review.require_review(self.fixture.repo, self.job, candidate, tampered)


# Three cards over two sets: two printed in TST, one in TSU. The gates' tap-mana-choice cases are written files;
# every other case of the three runs as an instance.
SPREAD = [gate('TST', 1), gate('TSU', 1), drake('TST', 2)]


def spread_job(base, sources=SPREAD):
    generated = generation.render(ROOT, sources, {card['oracle_id']: True for card in sources})
    cards = [coordinator.card_packet(card['set'], {'blockers': []}, card) for card in sources]
    return generated, assignment.packet(base, cards, {identity: row for rows in generated.values()
                                                      for identity, row in rows.items()})


class MultiSetExecutionTests(unittest.TestCase):
    """A class packet over two sets generates, checks, promotes and reviews each card in its own set."""

    sources = SPREAD

    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.root = Path(temporary.name)
        self.generated, self.job = spread_job(BASE, self.sources)
        self.job.update(base_commit=BASE, allowed_paths=self.job['path_grant']['exact'])
        for code in ('TST', 'TSU'):
            path = self.root / f'fixtures/cards/sets/{code}/candidates.jsonl'
            path.parent.mkdir(parents=True)
            path.write_text(''.join(json.dumps(card) + '\n' for card in self.sources if card['set'] == code))
        support_records(self.root, self.sources)

    def test_generation_proves_once_and_writes_each_card_in_its_own_set(self):
        with patch.object(draft, 'changed_paths', return_value=[]), \
                patch.object(execution.admission, 'generate_at_commit',
                             return_value={'generated': self.generated}) as proof, \
                patch.object(execution.foundation_selection, 'select') as select:
            execution.generate(self.root, self.job)
        # One fresh admission for every card, each set's rows read from its own accepted source.
        proof.assert_called_once_with(self.root, BASE, [SPREAD[0], SPREAD[2], SPREAD[1]])
        self.assertEqual(select.call_count, 3)
        for code, rows in self.generated.items():
            for row in rows.values():
                for relative, text in row['files'].items():
                    self.assertTrue(relative.startswith(f'compliance/cases/sets/{code}/'))
                    self.assertEqual((self.root / relative).read_text(), text)
        assignment.check_files(self.root, self.job)

    def test_a_refreshed_case_passes_in_its_cards_own_set_and_nothing_else_does(self):
        """A template change refreshes a multi-set packet's cases the same way, each card from its own set."""
        import card_class_cases as classes

        with patch.object(draft, 'changed_paths', return_value=[]), \
                patch.object(execution.admission, 'generate_at_commit',
                             return_value={'generated': self.generated}), \
                patch.object(execution.foundation_selection, 'select'):
            execution.generate(self.root, self.job)
        other = SPREAD[1]   # the TSU card
        relative = next(path for path in self.generated['TSU'][other['oracle_id']]['files'] if path.endswith('.check'))
        stem = Path(relative).name[:-len('.check')]
        real = classes.cases

        def trimmed(root, code, card):
            rendered = real(ROOT, code, card)   # the fixture tree holds no templates of its own
            if card['oracle_id'] != other['oracle_id']:
                return rendered
            self.assertEqual(code, 'TSU')
            return {case: (s, mtg, 'legal;\n' if s == stem else check) for case, (s, mtg, check) in rendered.items()}

        with patch.object(classes, 'cases', side_effect=trimmed):
            (self.root / relative).write_text('legal;\n')
            assignment.check_files(self.root, self.job)
            (self.root / relative).write_text('legal;\n$card.zone = battlefield;\n')
            with self.assertRaisesRegex(ValueError, 'assigned content'):
                assignment.check_files(self.root, self.job)
            # A TST card's case is not refreshed by a template change that left it alone.
            (self.root / relative).write_text('legal;\n')
            tst = next(path for path in self.generated['TST'][SPREAD[0]['oracle_id']]['files'] if path.endswith('.check'))
            (self.root / tst).write_text('legal;\n')
            with self.assertRaisesRegex(ValueError, 'assigned content: ' + tst):
                assignment.check_files(self.root, self.job)

    def test_admission_that_renders_a_card_in_another_set_is_refused(self):
        moved = {'TST': {**self.generated['TST'], **self.generated['TSU']}}
        with patch.object(draft, 'changed_paths', return_value=[]), \
                patch.object(execution.admission, 'generate_at_commit', return_value={'generated': moved}), \
                self.assertRaisesRegex(ValueError, 'reserved assignment'):
            execution.generate(self.root, self.job)
        self.assertFalse((self.root / 'compliance').exists())

    def test_check_runs_the_increment_gate_once_per_set_with_only_that_sets_cards(self):
        import card_agent_tools as tools

        commands, packs = [], []
        promotions = assignment.promotions(self.job)
        with patch.object(tools, 'checked', side_effect=lambda command, *rest: commands.append(list(command))), \
                patch.object(tools, 'check_assigned_cardpack',
                             side_effect=lambda root, code, members, env: packs.append((code, members))), \
                patch.object(tools, 'case_is_indexed', return_value=False):
            tools.check_parsed_obligations(self.root, self.job['set_code'], promotions,
                                           tools.declared_cases(self.job), [], [], {})
        self.assertEqual([command[command.index('--set-code') + 1] for command in commands], ['TST', 'TSU'])
        by_set = {code: [identity for identity, _ in members] for code, members in packs}
        self.assertEqual(by_set, {'TST': [SPREAD[0]['oracle_id'], SPREAD[2]['oracle_id']],
                                  'TSU': [SPREAD[1]['oracle_id']]})
        tsu_cases = self.generated['TSU'][SPREAD[1]['oracle_id']]['case_ids']
        for command, code in zip(commands, ('TST', 'TSU')):
            values = lambda flag: [command[i + 1] for i, item in enumerate(command) if item == flag]
            promoted = {value.split('=')[0] for value in values('--promote')}
            self.assertEqual(promoted, set(by_set[code]))
            self.assertTrue(all(tools.contract.case_set(case) in (None, code) for case in values('--case')))
            # TST runs first, while TSU's new cases are still unindexed; TSU's own promotion declares its own.
            self.assertEqual(values('--pending-set-case'), tsu_cases if code == 'TST' else [])
        # Every declared case still runs in some set's gate.
        required = {case for command in commands for i, item in enumerate(command)
                    if item in ('--case', '--promote') for case in command[i + 1].split('=')[-1].split(',')}
        self.assertLessEqual(set(tools.declared_cases(self.job)), required)

    def test_native_review_reads_each_cards_support_record_in_its_own_set(self):
        fixture = SpreadRepository(self.root / 'review')
        candidate = fixture.candidate()
        evidence = class_review.review(fixture.repo, fixture.job, candidate)
        self.assertEqual(sorted(evidence['support_records']), sorted(fixture.shards.values()))
        self.assertEqual({path.split('/')[2] for path in evidence['support_records']}, {'TST', 'TSU'})
        with self.assertRaisesRegex(ValueError, 'outside its exact assignment'):
            class_review.review(fixture.repo, fixture.job, fixture.candidate(unpromoted=SPREAD[1]['oracle_id']))


class SixteenCardExecutionTests(unittest.TestCase):
    """A full native class packet, sixteen cards over two sets, generates and checks each card in its set."""

    sources = [drake(code, index) for code in ('TST', 'TSU') for index in range(1, 9)]
    setUp = MultiSetExecutionTests.setUp

    def test_a_sixteen_card_packet_generates_and_checks_per_set(self):
        import card_agent_tools as tools

        self.assertEqual(len(self.job['cards']), contract.CLASS_CARDS)
        with patch.object(draft, 'changed_paths', return_value=[]), \
                patch.object(execution.admission, 'generate_at_commit',
                             return_value={'generated': self.generated}) as proof, \
                patch.object(execution.foundation_selection, 'select') as select:
            execution.generate(self.root, self.job)
        self.assertEqual(len(proof.call_args.args[2]), 16)
        self.assertEqual(select.call_count, 16)
        assignment.check_files(self.root, self.job)
        commands = []
        with patch.object(tools, 'checked', side_effect=lambda command, *rest: commands.append(list(command))), \
                patch.object(tools, 'check_assigned_cardpack'), \
                patch.object(tools, 'case_is_indexed', return_value=False):
            tools.check_parsed_obligations(self.root, self.job['set_code'], assignment.promotions(self.job),
                                           tools.declared_cases(self.job), [], [], {})
        self.assertEqual([command[command.index('--set-code') + 1] for command in commands], ['TST', 'TSU'])
        self.assertEqual([command.count('--promote') for command in commands], [8, 8])
        result = {'contract': contract.RESULT_CONTRACT, 'schema_version': 1, 'job_id': self.job['job_id'],
                  'decision': 'completed', 'summary': 'Generated the admitted foundation templates.',
                  'case_ids': self.job['evidence']['foundation_cases'] + self.job['evidence']['set_cases'],
                  'test_filters': [], 'changed_semantics': [], 'changed_serialization': [],
                  'remaining_clauses': [], 'commit_message': 'Add generated card cases', 'reason': ''}
        contract.parse_result(result, self.job)

class ClassBatchCohortTests(unittest.TestCase):
    def test_a_batch_of_full_class_packets_fits_the_integration_cohort_bounds(self):
        """Three 16-card packets planned under one set: each focused job carries all 48 cards' promotions."""
        import card_agent_tools as tools
        from test_card_agent_epoch_build import builder

        contexts = []
        for block in range(3):
            sources = [drake(code, 16 * block + index) for code in ('TST', 'TSU') for index in range(1, 9)]
            _, job = spread_job(BASE, sources)
            contexts.append({'job': job, 'candidate': {'id': job['job_id']}})
        self.assertEqual({context['job']['set_code'] for context in contexts}, {'TST'})
        focused = builder.focused_job(contexts[0], BASE, contexts)
        self.assertEqual(len(focused['cohort_promotions']), 48)
        self.assertEqual(len(tools.promotion_specs(focused)), 48)
        self.assertGreater(len(focused['cohort_pending_set_cases']), 64)
        self.assertLessEqual(len(focused['cohort_pending_set_cases']), tools.MAX_COHORT_PENDING_SET_CASES)
        import card_agent_optimistic as staging
        self.assertEqual(tools.BATCH_PACKETS, staging.MAX_BATCH_PACKETS)
        over = focused['cohort_promotions'] * (tools.MAX_COHORT_PROMOTIONS // len(focused['cohort_promotions']) + 1)
        with self.assertRaisesRegex(ValueError, 'cohort promotions require'):
            tools.promotion_specs({**focused, 'cohort_promotions': over})

class SpreadRepository(TemplateRepository):
    """A real repository holding a two-set template packet's base and its candidates."""

    def __init__(self, root):
        self.root = Path(root)
        self.repo = self.root / 'repo'
        self.repo.mkdir(parents=True)
        for arguments in (('init', '-q'), ('config', 'user.name', 'Test'),
                          ('config', 'user.email', 'test@example.invalid')):
            git(self.repo, *arguments)
        self.records, self.shards = {}, {}
        for card in SPREAD:
            identity = card['oracle_id']
            self.shards[identity] = f"fixtures/card-support/{card['set']}/cards/{identity[:2]}/{identity}.json"
            self.records[identity] = {'schema': 1, 'name': card['name'], 'oracle_id': identity,
                                      'collector_numbers': [int(card['collector_number'])],
                                      'import_status': 'compiled', 'verification_status': 'pending',
                                      'foundation_cases': [], 'set_cases': []}
            self.write(self.shards[identity], json.dumps(self.records[identity], indent=2) + '\n')
        for code in ('TST', 'TSU'):
            self.write(f'fixtures/cardpacks/sets/{code}-playtest.evidence', 'base evidence\n')
        self.base = self.commit('base')
        self.generated, self.job = spread_job(self.base)
        self.count = 0

    def candidate(self, edit=None, *, declared=True, unpromoted=None):
        def promote(fixture):
            for code, rows in self.generated.items():
                for identity, row in rows.items():
                    for relative, text in row['files'].items():
                        fixture.write(relative, text)
            for identity, cases in assignment.promotions(self.job):
                if identity == unpromoted:
                    continue
                code = next(card['set'] for card in SPREAD if card['oracle_id'] == identity)
                foundation, set_cases = card_promotion.promotion_cases(
                    code, card_promotion.Promotion(identity, tuple(cases)))
                listed = self.job[assignment.FIELD]['cards'][identity].get('instances', {})
                record = card_promotion.promoted_record(
                    card_promotion.with_instances(self.records[identity], listed), foundation, set_cases)
                fixture.write(self.shards[identity], json.dumps(record, ensure_ascii=False, indent=2) + '\n')
            for code in ('TST', 'TSU'):
                fixture.write(f'fixtures/cardpacks/sets/{code}-playtest.evidence', 'generated evidence\n')
            if edit is not None:
                edit(fixture)
        return self.package(promote, declared)


if __name__ == '__main__':
    unittest.main()
