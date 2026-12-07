"""Class admission `on-change`: a published change to what decides class admission re-promotes the corpus.

The sweep proves each candidate once per class-input digest and admits no-model template packets for the
covered cards; the packets reach main through the integrator's gate and publication like any other.
"""
import json
from pathlib import Path
import shutil
import subprocess
import tempfile
import unittest
from unittest.mock import patch

import card_agent_capability_preparation as preparation
import card_agent_optimistic_campaign as campaign
import card_agent_optimistic_driver as driver
import card_agent_optimistic_intake as intake
import card_agent_repair_watch as watch
import test_card_agent_optimistic_capability as fixtures
import test_card_agent_optimistic_driver as driver_tests

ROOT = Path(__file__).resolve().parents[2]


def admit_card_one(repo, base, rows):
    return {card['oracle_id']: card['name'] == 'Card 1' for card in rows}


class SweepTests(unittest.TestCase):
    setUp = fixtures.CapabilityPlanTests.setUp

    def sweeping_plan(self, owner=None):
        return intake.plan(self.database, self.legacy, self.repo, self.snapshot, base=self.base,
                           owner=owner or self.owner, approval=self.approval, planner='capability',
                           retain_denials=True, class_admission='on-change')

    def setUp(self):
        fixtures.CapabilityPlanTests.setUp(self)
        preparation.forget_sweep()
        self.addCleanup(preparation.forget_sweep)
        self.digest = ['first']
        patcher = patch.object(preparation, 'class_inputs', side_effect=lambda repo, base: self.digest[0])
        patcher.start()
        self.addCleanup(patcher.stop)
        self.proof.side_effect = admit_card_one

    def test_a_sweep_proves_each_candidate_once_until_the_class_inputs_change(self):
        planned = self.sweeping_plan()
        self.assertEqual(planned['class_admission'], 'on-change')
        self.assertEqual(len(planned['inputs']['class_candidates']['TST']), 1)
        self.assertTrue(any('template_generation' in job for job in planned['inputs']['jobs']))
        self.assertEqual(self.proof.call_count, 1)
        swept = preparation.last_sweep()
        self.assertEqual((swept['digest'], swept['admitted']), ('first', 1))
        self.assertGreater(swept['proved'], 1)
        # The same inputs decide the same cards: later plans and the apply prove nothing again.
        self.assertEqual(self.sweeping_plan(), planned)
        self.assertEqual(intake.apply(self.database, planned, retain_denials=True)['status'], 'admitted')
        self.assertEqual(self.proof.call_count, 1)
        # A published batch that changes a template or the registry starts a new sweep.
        self.digest[0] = 'second'
        self.proof.side_effect = lambda repo, base, rows: {card['oracle_id']: True for card in rows}
        again = self.sweeping_plan(self.owner + '-2')
        self.assertEqual(self.proof.call_count, 2)
        admitted = {oid for oids in again['inputs']['class_candidates'].values() for oid in oids}
        self.assertEqual(len(admitted), preparation.last_sweep()['admitted'])
        self.assertEqual(preparation.last_sweep()['digest'], 'second')

    def test_a_sweep_proves_only_the_printings_it_has_not_seen(self):
        rows = [{'oracle_id': f'o{number}', 'set': 'TST', 'name': f'Card {number}'} for number in range(3)]
        decisions, generated = preparation._swept(self.repo, 'a' * 40, rows[:2])
        self.assertEqual(decisions, {('TST', 'o0'): False, ('TST', 'o1'): True})
        self.assertEqual(set(generated), {('TST', 'o1')})
        self.assertEqual(generated[('TST', 'o1')]['set_code'], 'TST')
        preparation._swept(self.repo, 'b' * 40, rows)   # another base, the same class inputs
        self.assertEqual([[card['oracle_id'] for card in call.args[2]] for call in self.proof.call_args_list],
                         [['o0', 'o1'], ['o2']])
        # A changed card row is a different printing to the sweep.
        preparation._swept(self.repo, 'b' * 40, [{**rows[0], 'name': 'Card 0 reprinted'}])
        self.assertEqual(self.proof.call_count, 3)
        with patch.object(preparation, 'SWEEP_ENTRIES', 2):
            preparation._swept(self.repo, 'b' * 40, rows)
        self.assertEqual([card['oracle_id'] for card in self.proof.call_args.args[2]], ['o0', 'o1', 'o2'])
        self.assertEqual(self.sessions.call_count, 4)

    def test_reprints_across_sets_share_one_checkout_and_one_request_and_render_per_set(self):
        """A sweep over 39 sets deep in reprints was 39 checkouts; the corpus is one request of printings."""
        rows = [{'oracle_id': 'o1', 'set': 'LEG', 'name': 'Card 1'}, {'oracle_id': 'o0', 'set': 'LEG', 'name': 'Card 0'},
                {'oracle_id': 'o1', 'set': 'ICE', 'name': 'Card 1'}, {'oracle_id': 'o1', 'set': '4ED', 'name': 'Card 1'}]
        decisions, generated = preparation._swept(self.repo, 'a' * 40, rows)
        self.assertEqual(self.sessions.call_count, 1)
        self.assertEqual(self.proof.call_count, 1)
        self.assertEqual(self.proof.call_args.args[2], rows)   # every printing, so the child proves o1 once
        self.assertEqual(decisions, {('LEG', 'o1'): True, ('LEG', 'o0'): False, ('ICE', 'o1'): True, ('4ED', 'o1'): True})
        self.assertEqual({pair: row['set_code'] for pair, row in generated.items()},
                         {('LEG', 'o1'): 'LEG', ('ICE', 'o1'): 'ICE', ('4ED', 'o1'): '4ED'})
        self.assertTrue(all(path.startswith(f'compliance/cases/sets/{code}/')
                            for (code, _), row in generated.items() for path in row['files']))
        self.assertEqual(preparation.last_sweep(), {'digest': 'first', 'proved': 2, 'admitted': 1, 'status': 'swept'})
        # A request bound below the corpus still costs one checkout.
        preparation.forget_sweep()
        with patch.object(preparation.admission, 'MAX_CARDS', 3):
            preparation._swept(self.repo, 'a' * 40, rows)
        self.assertEqual(self.sessions.call_count, 2)
        self.assertEqual([len(call.args[2]) for call in self.proof.call_args_list[1:]], [3, 1])

    def test_a_sweep_takes_no_decision_from_a_session_that_did_not_close(self):
        rows = [{'oracle_id': 'o1', 'set': 'LEG', 'name': 'Card 1'}]
        self.sessions.side_effect = RuntimeError('source changed during execution')
        with self.assertRaisesRegex(RuntimeError, 'source changed'):
            preparation._swept(self.repo, 'a' * 40, rows)
        self.assertEqual(preparation._SWEEP['decisions'], {})
        self.assertIsNone(preparation.last_sweep())

    def test_in_the_driver_loop_the_sweep_runs_aside_and_the_campaign_is_held_until_it_finishes(self):
        import threading
        release = threading.Event()
        proving = threading.Event()

        def slow(repo, base, rows):
            proving.set()
            release.wait(10)
            return admit_card_one(repo, base, rows)

        self.proof.side_effect = slow
        preparation.sweep_in_background(True)
        self.addCleanup(preparation.sweep_in_background, False)
        with self.assertRaises(intake.packets.Held) as held:
            self.sweeping_plan()
        self.assertEqual(held.exception.report['reason'], 'class-sweep')
        self.assertEqual(preparation.last_sweep()['status'], 'sweeping')
        self.assertTrue(proving.wait(10))
        with self.assertRaises(intake.packets.Held):   # still proving: the campaign stays held, dispatch goes on
            self.sweeping_plan()
        self.assertEqual(self.proof.call_count, 1)
        release.set()
        preparation._SWEEP['pending'][0].result(10)
        planned = self.sweeping_plan()
        self.assertEqual(len(planned['inputs']['class_candidates']['TST']), 1)
        self.assertEqual(self.proof.call_count, 1)
        self.assertEqual(preparation.last_sweep()['status'], 'swept')
        # A thread that failed reports once and the next plan proves again.
        preparation.forget_sweep()
        self.proof.side_effect = RuntimeError('adapter build failed')
        with self.assertRaises(intake.packets.Held):
            self.sweeping_plan()
        preparation._SWEEP['pending'][0].exception(10)
        with self.assertRaisesRegex(RuntimeError, 'adapter build failed'):
            self.sweeping_plan()
        self.proof.side_effect = admit_card_one
        with self.assertRaises(intake.packets.Held):
            self.sweeping_plan()
        preparation._SWEEP['pending'][0].result(10)
        self.assertEqual(len(self.sweeping_plan()['inputs']['class_candidates']['TST']), 1)

    def test_the_manifest_names_the_mode_and_apply_refuses_another(self):
        planned = self.sweeping_plan()
        for invalid in (True, 'always'):
            with self.subTest(invalid=invalid), self.assertRaisesRegex(ValueError, 'class admission'):
                intake.apply(self.database, {**planned, 'class_admission': invalid})
        with self.assertRaisesRegex(ValueError, 'on, off or on-change'):
            preparation.prepare(self.repo, self.base, (None, None, None, b'{}'), class_admission='sometimes')


class ClassInputTests(unittest.TestCase):
    """The digest follows the registry, template cases, generator and compiler, and nothing else."""

    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.repo = Path(temporary.name)
        for relative in ('policy/proven-features.json', 'scripts/card_class_cases.py',
                         'compliance/cases/foundation/03-combat/haste-attacks-immediately.mtg',
                         'compliance/cases/foundation/03-combat/haste-attacks-immediately.check',
                         'compliance/cases/foundation/03-combat/bear-damages-player.mtg',
                         'compliance/cases/foundation/03-combat/bear-damages-player.check',
                         'compliance/cases/foundation/03-combat/sirens-call-rejects-own-turn.mtg',
                         'compliance/cases/foundation/03-combat/sirens-call-rejects-own-turn.check'):
            (self.repo / relative).parent.mkdir(parents=True, exist_ok=True)
            shutil.copy(ROOT / relative, self.repo / relative)
        (self.repo / 'compliance/cases/sets/TST').mkdir(parents=True)
        (self.repo / 'compliance/cases/sets/TST/card.mtg').write_text('id = "set.TST.card";\n')
        self.git('init', '-q')
        self.commit()

    def git(self, *arguments):
        return subprocess.run(('git', '-c', 'user.name=T', '-c', 'user.email=t@example.invalid', *arguments),
                              cwd=self.repo, check=True, text=True, stdout=subprocess.PIPE).stdout.strip()

    def commit(self):
        self.git('add', '--all')
        self.git('commit', '-qm', 'change')
        return preparation.class_inputs(self.repo, self.git('rev-parse', 'HEAD'))

    def test_only_what_decides_class_admission_changes_the_digest(self):
        before = preparation.class_inputs(self.repo, self.git('rev-parse', 'HEAD'))
        for relative in ('compliance/cases/foundation/03-combat/sirens-call-rejects-own-turn.check',
                         'compliance/cases/sets/TST/card.mtg'):
            with (self.repo / relative).open('a') as stream:
                stream.write('# unrelated\n')
            self.assertEqual(self.commit(), before, relative)
        for relative in ('compliance/cases/foundation/03-combat/haste-attacks-immediately.check',
                         'compliance/cases/foundation/03-combat/bear-damages-player.mtg',
                         'scripts/card_class_cases.py'):
            with (self.repo / relative).open('a') as stream:
                stream.write('# template\n')
            after = self.commit()
            self.assertNotEqual(after, before, relative)
            before = after
        registry = self.repo / 'policy/proven-features.json'
        value = json.loads(registry.read_text())
        next(entry for entry in value['features'] if entry['name'] == 'lifelink')['proof'] = ['foundation.x']
        registry.write_text(json.dumps(value))
        self.assertNotEqual(self.commit(), before)


class DriverTests(unittest.TestCase):
    plan = driver_tests.DriverTests.plan
    admit = driver_tests.DriverTests.admit
    setUp = driver_tests.DriverTests.setUp

    def test_the_driver_passes_on_change_to_the_campaign_and_reports_the_sweep(self):
        config = {**self.config, 'class_admission': 'on-change'}
        driver.configuration(config)
        for invalid in ('always', 1, None):
            with self.subTest(invalid=invalid), self.assertRaises(ValueError):
                driver.configuration({**config, 'class_admission': invalid})
        sweep = {'digest': 'd', 'proved': 12, 'admitted': 3}
        with patch.object(driver, 'verify_pin'), \
                patch.object(driver.campaign, '_tick', return_value={'status': 'held', 'reason': 'room'}) as tick, \
                patch.object(preparation, 'last_sweep', return_value=sweep), \
                patch.object(driver, 'recover_then_dispatch', return_value={'status': 'ticked', 'launched': []}):
            report = driver.tick(config, 1)
        self.assertEqual(tick.call_args.kwargs['class_admission'], 'on-change')
        self.assertEqual(report['operations']['campaign']['result']['class_sweep'], sweep)

    def test_only_the_loop_sweeps_in_the_background(self):
        self.addCleanup(preparation.sweep_in_background, False)
        with patch.object(driver, 'verify_pin'), patch.object(driver, 'tick', return_value={}):
            driver.run(self.config, once=True)
            self.assertFalse(preparation._BACKGROUND['enabled'])
            with patch.object(driver.time, 'sleep', side_effect=KeyboardInterrupt), self.assertRaises(KeyboardInterrupt):
                driver.run(self.config)
            self.assertTrue(preparation._BACKGROUND['enabled'])

    def test_the_campaign_reports_no_sweep_in_the_other_modes(self):
        with patch.object(campaign, '_tick', return_value={'status': 'held'}), \
                patch.object(preparation, 'last_sweep', return_value={'digest': 'd'}):
            self.assertNotIn('class_sweep', campaign.tick('/db', '/legacy', 'p', class_admission=False))
            self.assertIn('class_sweep', campaign.tick('/db', '/legacy', 'p', class_admission='on-change'))

    def test_the_repair_watch_accepts_the_mode_its_driver_runs(self):
        """Its copy of the driver settings must validate whatever the driver runs, or it reads as repair."""
        for mode in (True, False, 'on-change'):
            value = {'optimistic': {**self.optimistic, 'driver': {**self.optimistic['driver'], 'class_admission': mode}}}
            self.assertEqual(watch.optimistic_config(value)['driver']['class_admission'], mode)
        for invalid in ('always', 1):
            value = {'optimistic': {**self.optimistic,
                                    'driver': {**self.optimistic['driver'], 'class_admission': invalid}}}
            with self.subTest(invalid=invalid), self.assertRaises(ValueError):
                watch.optimistic_config(value)


if __name__ == '__main__':
    unittest.main()
