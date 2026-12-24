"""Publication preparation regenerates card artifacts and records the selection the generated tree takes."""

from contextlib import redirect_stdout
import io
import json
from pathlib import Path
import shutil
import subprocess
import tempfile
import sys
import types
import unittest
from unittest.mock import patch

import card_agent_publication_prepare as preparation
import card_agent_validation_scope as scope
import card_agent_optimistic_execution as execution


class PreparationTests(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.root = Path(temporary.name).resolve() / 'source'
        self.root.mkdir()
        self.output = self.root.parent / 'evidence'
        self.output.mkdir()
        self.report = self.output / 'preparation.json'
        self.git('init', '-q')
        self.git('config', 'user.name', 'Fixture')
        self.git('config', 'user.email', 'test@example.invalid')
        for name in scope.TRUSTED_INPUTS:
            path = self.root / name
            path.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(scope.ROOT / name, path)
        self.base = self.commit('Known tooling')
        self.write('fixtures/card-support/FEM/card.json', '{}\n')
        self.source = self.commit('Add card')
        self.enterContext(redirect_stdout(io.StringIO()))

    def git(self, *args):
        return subprocess.check_output(('git', *args), cwd=self.root, stderr=subprocess.PIPE).decode().strip()

    def commit(self, message):
        self.git('add', '.')
        self.git('commit', '-qm', message)
        return self.git('rev-parse', 'HEAD')

    def write(self, name, data):
        path = self.root / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(data)

    def run_prepare(self, action=None, report=None):
        with patch.object(preparation, 'bounded_run', side_effect=action) as run:
            result = preparation.prepare(self.root, self.base, report or self.report)
        return result, [call.args[0] for call in run.call_args_list]

    def test_native_card_preparation_retains_generated_content(self):
        self.write('crates/vizier-magic/src/game/evaluator.rs', 'pub fn repair() {}\n')
        self.source = self.commit('Repair runtime')
        def generate(command, **_):
            self.assertEqual(command, preparation.PUBLICATION)
            self.write('fixtures/cardpacks/supported-playtest/release.bin', '{"pack":"new"}\n')
        result, commands = self.run_prepare(generate)
        self.assertEqual(commands, [preparation.PUBLICATION])
        self.assertEqual(result['status'], 'prepared')
        self.assertEqual(result['final']['mode'], 'native')
        self.assertFalse(result['validation_credit'])
        self.assertEqual(result, json.loads(self.report.read_text()))
        self.assertEqual(self.git('rev-parse', 'HEAD'), self.source)
        self.assertIn('new', (self.root / 'fixtures/cardpacks/supported-playtest/release.bin').read_text())

    def test_bench_board_keys_are_refreshed_against_the_target_and_recorded(self):
        import bench_board_keys
        self.write(bench_board_keys.FIXTURE, 'wide ' + '0' * 64 + '\n')
        self.source = self.commit('Record bench keys')
        refreshed = {'status': 'refreshed', 'base': self.base, 'moved': {'wide': {'before': '0' * 64, 'after': '1' * 64}}}
        with patch.object(bench_board_keys, 'refresh', return_value=refreshed) as refresh:
            result, commands = self.run_prepare(lambda command, **_: None)
        self.assertEqual(refresh.call_args.args, (self.root, self.base))
        self.assertEqual(commands, [preparation.PUBLICATION])
        self.assertEqual(result['bench_board_keys'], refreshed)
        self.assertEqual(json.loads(self.report.read_text())['bench_board_keys'], refreshed)
        # A tree recorded before the fixture existed is left to its constant.
        self.git('rm', '-q', bench_board_keys.FIXTURE)
        self.source = self.commit('Older tree')
        with patch.object(bench_board_keys, 'refresh') as refresh:
            result, _ = self.run_prepare(lambda command, **_: None, report=self.output / 'older.json')
        refresh.assert_not_called()
        self.assertNotIn('bench_board_keys', result)

    def test_wire_interface_change_uses_full_preparation(self):
        self.write('crates/vizier-magic-wire/src/runtime.rs', 'wire repair\n')
        self.commit('Repair wire interface')
        result, commands = self.run_prepare()
        self.assertEqual(commands, [preparation.PUBLICATION])
        self.assertEqual(result['initial']['mode'], 'full')

    def test_new_target_recomputes_preparation_scope(self):
        self.write('crates/vizier-magic-wire/src/runtime.rs', 'incoming main repair\n')
        new_base = self.commit('Incoming main')
        self.write('fixtures/card-support/FEM/card.json', '{"new":"card"}\n')
        self.commit('Card after main')
        self.assertEqual(preparation.plan(self.root, self.base)['mode'], 'full')
        plan = preparation.plan(self.root, new_base)
        self.assertEqual(plan['mode'], 'native')
        self.assertEqual(plan['target'], new_base)

    def test_changed_tooling_has_full_fallback_and_generation_cannot_mutate_trusted_tools(self):
        helper = 'scripts/update-publication-artifacts.sh'
        original = (self.root / helper).read_text()
        self.write(helper, original + '\n# changed\n')
        self.assertEqual(preparation.plan(self.root, self.base)['commands'], [list(preparation.PUBLICATION)])
        self.write(helper, original)
        def mutate(*_, **__):
            self.write(helper, original + '\n# changed during generation\n')
        with self.assertRaisesRegex(ValueError, 'tooling changed'):
            self.run_prepare(mutate)
        self.assertEqual(json.loads(self.report.read_text())['status'], 'failed')

    def test_failed_or_interrupted_generation_cannot_look_prepared_and_retry_works_in_turn(self):
        for index, error in enumerate((subprocess.CalledProcessError(1, preparation.PUBLICATION), KeyboardInterrupt())):
            report = self.output / f'failed-{index}.json'
            with self.assertRaises(type(error)):
                self.run_prepare(error, report)
            value = json.loads(report.read_text())
            self.assertEqual(value['status'], 'failed' if index == 0 else 'interrupted')
            self.assertFalse(value['validation_credit'])
        result, _ = self.run_prepare()
        self.assertEqual(result['status'], 'prepared')

    def test_commit_movement_fails_and_prior_evidence_is_never_overwritten(self):
        def commit_during_generation(*_, **__):
            self.write('fixtures/cardpacks/supported-playtest.manifest.json', 'generated\n')
            self.commit('Unexpected generator commit')
        with self.assertRaisesRegex(ValueError, 'commit moved'):
            self.run_prepare(commit_during_generation)
        retained = self.report.read_bytes()
        with self.assertRaisesRegex(ValueError, 'new evidence path'):
            self.run_prepare()
        self.assertEqual(self.report.read_bytes(), retained)

    def test_planning_does_not_execute_or_write_preparation_evidence(self):
        before = self.git('status', '--porcelain')
        with patch.object(preparation.Path, 'cwd', return_value=self.root), \
                patch.object(preparation, 'bounded_run', side_effect=AssertionError('planning executed')):
            self.assertEqual(preparation.main(['--base', self.base, '--plan']), 0)
        self.assertEqual(before, self.git('status', '--porcelain'))
        self.assertEqual(list(self.output.iterdir()), [])

    def test_integrator_selects_conditional_normalization_for_matching_trees(self):
        manifest = {'target': self.base, 'packets': [{'job': {'job_id': 'card'}}]}
        epoch = types.SimpleNamespace(publication_command=lambda: ('full-publication',),
                                      test_inventory_command=lambda *args: ('inventory',),
                                      focused_job=lambda context, *args, **kwargs: {'job_id': context['job']['job_id']})
        with patch.object(execution, 'module', return_value=epoch):
            commands = execution.artifact_normalization_commands({'manifest': manifest}, self.output, self.root)
            self.assertEqual(Path(commands[0][1]).name, 'card_agent_publication_prepare.py')
            self.assertEqual(commands[0][2:6], ('--base', self.base, '--report', str(self.output / 'publication-preparation.json')))
            # The packet union's promotions ride with preparation, on the inventory its validation reads.
            promotions = commands[0][commands[0].index('--promotions') + 1]
            self.assertEqual(Path(promotions).parent, self.output / 'packet-union')
            self.assertEqual(json.loads(Path(promotions).read_text())['jobs'], [{'job_id': 'card'}])
            self.assertEqual(commands[1], ('inventory',))
            (self.root / 'scripts/build-client-wasm.sh').unlink()
            self.assertEqual(execution.artifact_normalization_commands({'manifest': manifest}, self.output, self.root)[0],
                             ('full-publication',))


    def test_a_mismatched_tree_still_refreshes_its_bench_board_keys(self):
        """Batch f6b47743 (2026-10-16): runtime tooling differing from the tree selected the full publication
        command, which never refreshed fixtures/bench/board-keys.txt, so normalized tests failed on the record."""
        manifest = {'target': self.base, 'packets': [{'job': {'job_id': 'card'}}]}
        epoch = types.SimpleNamespace(publication_command=lambda: ('full-publication',),
                                      test_inventory_command=lambda *args: ('inventory',),
                                      focused_job=lambda context, *args, **kwargs: {'job_id': context['job']['job_id']})
        (self.root / 'scripts/build-client-wasm.sh').unlink()
        with patch.object(execution, 'module', return_value=epoch):
            self.assertEqual(execution.artifact_normalization_commands({'manifest': manifest}, self.output,
                                                                       self.root),
                             [('full-publication',), ('inventory',)])   # a tree without the record has none
            (self.root / 'scripts/bench_board_keys.py').write_text('')
            (self.root / 'fixtures/bench').mkdir(parents=True, exist_ok=True)
            (self.root / 'fixtures/bench/board-keys.txt').write_text('')
            self.assertEqual(execution.artifact_normalization_commands({'manifest': manifest}, self.output,
                                                                       self.root),
                             [('full-publication',), (sys.executable, 'scripts/bench_board_keys.py', '--base',
                                                      self.base), ('inventory',)])

    def test_the_checks_accept_exactly_the_stages_the_builder_runs_on_either_path(self):
        """The builder and every check of a receipt read one stage sequence (`execution.normalization_stages`).
        Final preflight counted three, so the fallback path's four (bench board refresh second) were refused at
        final after narrow and full passed (batch f880427655, 2026-10-19)."""
        manifest = {'target': self.base, 'packets': [{'job': {'job_id': 'card'}}]}
        epoch = types.SimpleNamespace(publication_command=lambda: ('full-publication',),
                                      test_inventory_command=lambda *args: ('inventory',),
                                      focused_job=lambda context, *args, **kwargs: {'job_id': context['job']['job_id']})
        (self.root / 'scripts/bench_board_keys.py').write_text('')
        self.write('fixtures/bench/board-keys.txt', '')
        recorded = self.commit('Record bench keys')
        characterization = (sys.executable, 'scripts/card_agent_integrator_characterization.py')

        def received(commands):
            return [{'command': list(command), 'commit': recorded} for command in [*commands, characterization]]

        with patch.object(execution, 'module', return_value=epoch):
            prepared = execution.artifact_normalization_commands({'manifest': manifest}, self.output, self.root)
            (self.root / 'scripts/build-client-wasm.sh').unlink()
            fallback = execution.artifact_normalization_commands({'manifest': manifest}, self.output, self.root)
        self.assertEqual(len(prepared), 2)   # preparation refreshes the record itself
        self.assertEqual(fallback[1], execution.bench_board_keys_command(manifest))
        self.assertEqual(execution.require_normalization(received(prepared), manifest, self.root, recorded),
                         (execution.PUBLICATION, execution.TEST_INVENTORY, execution.CHARACTERIZATION))
        self.assertEqual(execution.require_normalization(received(fallback), manifest, self.root, recorded),
                         (execution.PUBLICATION, execution.BENCH_BOARD_KEYS, execution.TEST_INVENTORY,
                          execution.CHARACTERIZATION))
        # A vocabulary preparation records the artifact stages alone.
        self.assertEqual(len(execution.require_normalization(received(fallback)[:-1], manifest, self.root, recorded,
                                                             final=False)), 3)
        refusals = {'prepared with a refresh': ([prepared[0], *fallback[1:]], '4 stages where this tree takes 3'),
                    'fallback without it': ([fallback[0], fallback[2]], '3 stages where this tree takes 4'),
                    'another extra stage': ([fallback[0], (sys.executable, 'scripts/other.py'), fallback[2]],
                                            'must be exactly'),
                    'the refresh run elsewhere': ([fallback[0], fallback[1], fallback[1]], 'as its test-inventory stage'),
                    'another base': ([fallback[0], (*fallback[1][:-1], self.source), fallback[2]], 'must be exactly')}
        for name, (commands, message) in refusals.items():
            with self.subTest(name), self.assertRaisesRegex(ValueError, message):
                execution.require_normalization(received(commands), manifest, self.root, recorded)
        # A base without the record takes three stages on either path.
        self.assertEqual(len(execution.require_normalization(received([fallback[0], fallback[2]]), manifest,
                                                             self.root, self.base)), 3)
        with self.assertRaisesRegex(ValueError, '4 stages where this tree takes 3'):
            execution.require_normalization(received(fallback), manifest, self.root, self.base)
        with self.assertRaisesRegex(ValueError, 'not a commit'):
            execution.require_normalization(received(fallback), manifest, self.root, '0' * 40)


class PromotionTests(unittest.TestCase):
    def run_promotion(self, changed):
        import card_agent_packet_union as union
        calls, reads = [], iter([b'before', b'after' if changed else b'before'])
        tools = types.SimpleNamespace(
            promotions_by_set=lambda code, promotions: {'BLB': [('o1', ['set.BLB.a', 'foundation.x'])], 'ELD': []}
            if promotions else {},
            checked=lambda command, root, environment: calls.append(('checked', command)),
            check_assigned_cardpack=lambda root, code, members, environment: calls.append(('cardpack', code, members)),
            say=lambda text: calls.append(('say', text)),
            run_ordered=lambda tasks, workers: calls.append(('footprints', [sorted(f) for f, _ in tasks]))
            or [action() for _, action in tasks])
        plan = {'groups': [{'set_code': 'BLB', 'promotions': [['o1', ['set.BLB.a', 'foundation.x']]]},
                           {'set_code': 'ELD', 'promotions': []}], 'packets': []}
        with patch.object(union, 'plan', return_value=plan), \
                patch.object(union, 'records', side_effect=lambda root, code, members: [next(reads)]):
            promoted = union.promote(Path('/tree'), [{'job_id': 'card'}], tools=tools, environment={})
        self.assertEqual(promoted, [{'set_code': 'BLB', 'oracle_ids': ['o1']}])
        self.assertEqual(calls[:2], [
            ('footprints', [['BLB']]),
            ('checked', ['python3', 'scripts/card_promotion.py', '--set-code', 'BLB', '--passed-case', 'foundation.x',
                         '--passed-case', 'set.BLB.a', '--promote', 'o1=set.BLB.a,foundation.x'])])
        return calls[2:]

    def test_promotion_writes_what_the_union_would_and_refreshes_each_changed_set_once(self):
        self.assertEqual(self.run_promotion(changed=True), [('cardpack', 'BLB', [('o1', ['set.BLB.a', 'foundation.x'])])])

    def test_a_set_whose_records_were_already_promoted_skips_the_cardpack_refresh(self):
        self.assertEqual(self.run_promotion(changed=False),
                         [('say', 'BLB: every promoted record was already promoted; no cardpack evidence to refresh')])

    def test_records_reads_the_shards_promotion_writes(self):
        import card_agent_packet_union as union
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            path = root / 'fixtures/card-support/BLB/cards/01/01234567-89ab-cdef-0123-456789abcdef.json'
            path.parent.mkdir(parents=True)
            path.write_text('{}\n')
            members = [('01234567-89ab-cdef-0123-456789abcdef', ['set.BLB.a']),
                       ('11234567-89ab-cdef-0123-456789abcdef', ['set.BLB.b'])]
            self.assertEqual(union.records(root, 'BLB', members), [b'{}\n', None])

if __name__ == '__main__':
    unittest.main()
