"""Main movement retains unfinished repairs without granting validation credit."""

from contextlib import closing
import json
from pathlib import Path
import subprocess
import unittest
from unittest.mock import patch

import card_agent_baseline as baseline
import card_agent_integrator_checkpoint as checkpoint
import card_agent_integrator_preflight as preflight
import card_agent_optimistic as staging
import card_agent_optimistic_cutover as cutover
import card_agent_optimistic_execution as execution
import card_agent_optimistic_integrator as integrator
import card_agent_optimistic_integrator_worker as worker
import card_agent_optimistic_retarget as retarget
import card_agent_store as store
import test_card_agent_integrator_preflight as fixtures
import test_card_agent_optimistic_cutover as cutover_fixtures


class CheckpointTests(unittest.TestCase):
    def setUp(self):
        self.case = fixtures.PreflightTests()
        self.case.setUp()
        self.addCleanup(self.case.doCleanups)
        self.f, self.request, self.root = self.case.f, self.case.request, self.case.root
        self.config = self.f.config

    def reply(self):
        return {'continue_on_main': self.f.advance_main(), 'reason': 'Retain the repair across the bot update.'}

    def retain(self, reply):
        return checkpoint.retain(self.config, self.request['batch'], self.request['round'],
                                 staging.git(self.root, 'rev-parse', 'HEAD'), reply)

    def row(self, batch):
        with closing(staging.connect(self.f.db)) as db:
            return dict(db.execute('SELECT * FROM batches WHERE id=?', (batch,)).fetchone())

    def test_main_movement_skips_old_target_builds_and_retains_exact_unverified_work(self):
        reply = self.reply()
        before = self.case.snapshot()
        with patch.object(preflight.execution, 'normalize_publication') as normalize:
            result = preflight.full(self.config, self.request, self.root, self.case.report,
                                    self.f.root / 'checks')
        self.assertEqual(result['status'], 'held', result)
        self.assertEqual(result['checkpoint_reply']['continue_on_main'], reply['continue_on_main'])
        normalize.assert_not_called()
        checked = preflight.checkpoint(self.config, self.request, self.root, reply)
        self.assertEqual(checked['status'], 'passed', checked)
        self.assertFalse(checked['validated'])
        self.assertEqual(self.case.snapshot(), before)
        retained = self.retain(reply)
        self.assertEqual(retained['status'], 'checkpointed')
        self.assertFalse(retained['validated'])
        self.assertEqual(self.f.events(integrator.SUBMITTED), [])
        self.assertEqual(self.f.events(integrator.REJECTED), [])
        self.assertEqual(integrator.next_request(self.config)['status'], 'checkpoint-retained')
        for table in ('batches', 'packets', 'reservations'):
            self.assertEqual(self.case.snapshot()[table], before[table])
        with self.assertRaisesRegex(ValueError, 'checkpoint already retained'):
            integrator.submit(self.config, self.request['batch'], self.request['round'],
                              self.case.commit, self.case.report)
        newest = self.f.advance_main('second bot update\n')
        result = integrator.tick(self.config)
        successor = integrator.next_request(self.config)
        self.assertEqual(result['retargeted_from'], self.request['batch'])
        self.assertEqual(successor['kind'], 'integrate')
        self.assertEqual(successor['target'], newest)
        self.assertEqual(successor['continuation_batches'], [self.request['batch']])
        self.assertEqual(successor['manifest']['packets'], self.request['manifest']['packets'])
        self.assertEqual(successor['manifest']['obligations'], self.request['manifest']['obligations'])
        self.assertEqual(successor['manifest'][retarget.KEY]['prior_checkpoint_digest'], retained['checkpoint_digest'])
        self.assertIsNone(self.row(successor['batch'])['receipt'])
        for commit in [self.case.commit, newest, *self.request['candidates']]:
            baseline.ancestor(self.f.repo, commit, successor['head'])
        self.assertEqual(self.retain(reply), retained)  # Lost acknowledgement after the successor exists.
        self.assertEqual(self.f.events('combined-validation-passed'), [])
        self.assertEqual(self.f.events('independent-review-passed'), [])
        self.assertEqual(self.f.events('consolidation-sealed'), [])

    def test_partial_candidate_merge_can_continue_but_cannot_drop_prior_repairs(self):
        reply = self.reply()
        staging.git(self.root, 'checkout', '--detach', self.request['head'])
        self.assertTrue(any(subprocess.run(('git', 'merge-base', '--is-ancestor', commit, 'HEAD'),
                                          cwd=self.root).returncode for commit in self.request['candidates']))
        self.retain(reply)
        integrator.tick(self.config)
        successor = integrator.next_request(self.config)
        commit, report = self.f.resolve(successor)
        for ancestor in [self.request['head'], *self.request['candidates'], successor['target']]:
            baseline.ancestor(self.f.repo, ancestor, commit)
        resolved = self.f.root / f"resolve-{successor['batch']}-{successor['round']}"
        self.assertEqual(worker.local_check(resolved, successor,
                                           {'continue_on_main': '1' * 40, 'reason': 'another update'}), None)
        bad_request = {**self.request, 'manifest': {**self.request['manifest'],
            retarget.KEY: {'prior_commit': self.case.commit}}}
        with self.assertRaises((ValueError, subprocess.CalledProcessError)):
            checkpoint.check(self.root, bad_request, reply)
        self.assertIsNone(self.row(successor['batch'])['receipt'])

    def test_lost_checkpoint_transport_response_replays_without_a_new_model(self):
        reply = self.reply()
        config = self.case.worker_config()
        rounds = Path(config['state_dir']) / 'batches' / self.request['batch'] / 'round-1'
        rounds.mkdir(parents=True)
        (rounds / 'ready.json').write_text(json.dumps({'commit': self.case.commit, 'report': reply}))
        calls = []
        def rpc(config, verb, batch, *arguments, stdin, timeout=None):
            self.assertEqual(verb, 'checkpoint')
            calls.append(verb)
            result = checkpoint.retain(self.config, batch, int(arguments[1]), arguments[3], json.loads(stdin))
            if len(calls) == 1:
                raise OSError('lost checkpoint acknowledgement')
            return result
        with patch.object(worker, 'remote', side_effect=rpc), patch.object(worker, 'run_agent') as model:
            with self.assertRaisesRegex(OSError, 'lost checkpoint acknowledgement'):
                worker.once(config)
            integrator.tick(self.config)
            result = worker.once(config)
            model.assert_not_called()
        self.assertEqual(result['status'], 'checkpointed')
        self.assertEqual(json.loads((rounds / 'submitted.json').read_text()), result)
        self.assertEqual(len(self.f.events(checkpoint.EVENT)), 1)
        self.assertEqual(self.f.events(integrator.SUBMITTED), [])

    def test_changed_report_round_or_digest_cannot_replace_a_retained_checkpoint(self):
        reply = self.reply()
        self.retain(reply)
        before = self.case.snapshot()
        for report, number in (({**reply, 'reason': 'changed'}, 1), (reply, 2)):
            with self.assertRaisesRegex(ValueError, 'another exact commit or report'):
                checkpoint.retain(self.config, self.request['batch'], number, self.case.commit, report)
        with closing(staging.connect(self.f.db)) as db:
            with self.assertRaisesRegex(ValueError, 'exact unverified checkpoint'):
                checkpoint.require_retained(db, self.request['batch'], '0' * 64)
        self.assertEqual(self.case.snapshot(), before)

    def test_checkpoint_after_review_repair_preserves_the_old_receipt_and_spent_retry(self):
        batch = self.request['batch']
        integrator.submit(self.config, batch, self.request['round'], self.case.commit, self.case.report)
        with closing(staging.connect(self.f.db)) as db, db:
            db.execute("UPDATE batches SET status='review-rejected' WHERE id=?", (batch,))
        execution.reopen(self.f.db, batch, 'Repair the independent review finding')
        integrator.request(integrator.configuration(self.config), batch, 'review', 'Fix the reported behavior')
        self.request = integrator.next_request(self.config)
        prior = self.row(batch)['receipt']
        self.retain(self.reply())
        integrator.tick(self.config)
        successor = integrator.next_request(self.config)
        self.assertEqual(self.row(batch)['receipt'], prior)
        self.assertEqual(self.row(batch)['status'], 'target-superseded')
        self.assertIsNone(self.row(successor['batch'])['receipt'])
        with closing(staging.connect(self.f.db)) as db:
            lineage = retarget.require_history(db, successor['manifest'])
        self.assertEqual(lineage, [successor['batch'], batch])
        self.assertEqual(len(self.f.events('consolidation-reopened')), 1)
        self.assertEqual(len(self.f.events(integrator.SUBMITTED)), 1)

    def test_main_movement_during_full_check_discards_validation_claim_and_preserves_logs(self):
        def checked(receipt, root, directory, **options):
            (directory / 'gate.log').write_text('gate completed before main advanced\n')
            self.f.advance_main()
        with patch('card_agent_snapshots.materialize'), \
                patch.object(preflight, 'admit_build'), \
                patch.object(preflight.execution, 'normalize_publication'), \
                patch.object(preflight.execution, 'check_normalized', side_effect=checked):
            result = preflight.full(self.config, self.request, self.root, self.case.report, self.f.root / 'checks')
        self.assertEqual(result['status'], 'held', result)
        self.assertIn('checkpoint_reply', result)
        self.assertTrue(any('gate completed' in Path(log['path']).read_text() for log in result['logs']))
        self.assertNotIn('attestation', result)
        self.assertEqual(self.f.events(integrator.SUBMITTED), [])

    def test_retention_rechecks_owner_pause_before_committing_history(self):
        reply = self.reply()
        original = checkpoint.check
        def paused(*args):
            result = original(*args)
            with closing(staging.connect(self.f.db)) as db, db:
                db.execute('UPDATE staging_config SET paused=1')
            return result
        with patch.object(checkpoint, 'check', side_effect=paused):
            with self.assertRaisesRegex(ValueError, 'changed before checkpoint retention'):
                self.retain(reply)
        self.assertEqual(self.f.events(checkpoint.EVENT), [])

    def test_live_process_ownership_is_an_operational_hold_without_spending_retries(self):
        reply = self.reply()
        legacy = cutover_fixtures.CutoverTests()
        legacy.setUp()
        self.addCleanup(legacy.doCleanups)
        jobs = [p['job'] for p in self.request['manifest']['packets']]
        fence = cutover.reserve(legacy.db, jobs, legacy.owner)
        with closing(staging.connect(self.f.db)) as db, db:
            staging.record(db, 'legacy-canary-fence', fence)
        with closing(store.connect(legacy.db)) as db, db:
            db.execute('CREATE TABLE queue_control(singleton INTEGER,leasing_paused INTEGER)')
            db.execute('INSERT INTO queue_control VALUES(1,0)')
            store.record_event(db, 'fleet-resource', 'retained', 'reserved', {
                'owner': {'stage': f"optimistic-integrator:{self.f.db.resolve()}:{self.request['batch']}:r1"}})
        self.retain(reply)
        for _ in range(4):
            result = integrator.tick(self.config)
            self.assertEqual(result['status'], 'held', result)
            self.assertIn('stopped prior stage owners', result['reason'])
        self.assertEqual(self.f.events(integrator.FAILED), [])
        self.assertEqual(self.f.events(integrator.BLOCKED), [])
        self.assertEqual(len(self.f.events(integrator.REQUESTED)), 1)
        with closing(store.connect(legacy.db)) as db, db:
            store.record_event(db, 'fleet-resource', 'retained', 'released', {})
        result = integrator.tick(self.config)
        self.assertEqual(result['retargeted_from'], self.request['batch'])


if __name__ == '__main__':
    unittest.main()
