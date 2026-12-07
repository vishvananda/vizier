"""Executor upgrades carry only unchanged, genuinely unspent continuations."""

from contextlib import closing
import json
from pathlib import Path
import unittest

import test_card_agent_candidate_continuation as continuation
from test_card_agent_canary import seed_frozen_review
from test_card_agent_draft_queue import coordinator, store
import card_agent_workflow_upgrade as upgrade
from card_agent_review import digest


def stopped_canary(test):
    seed_frozen_review(test.database, test.root, test.job['base_ref'])
    report = test.root / 'stopped-report.json'
    report.write_text('{"status":"failed"}')
    test.config = {'workflow_commit': test.git('rev-parse', 'HEAD').strip(), 'base_commit': test.job['base_ref']}
    with closing(store.connect(test.database)) as db, db:
        receipt = store.register_artifact(db, report, 'application/json')
        db.execute("INSERT INTO canary_runs(id,status,review_id,initial_base,current_base,target_epochs,completed_epochs,"
                   "config_json,report_digest,started_at,updated_at) VALUES('stopped','failed','arn-atq-review',?,?,2,1,?,?,?,?)",
                   (test.job['base_ref'], test.job['base_ref'], json.dumps(test.config), receipt, store.now(), store.now()))


def commit_upgrade(test, name='upgrade'):
    path = test.repo / 'scripts' / (name + '.py')
    path.parent.mkdir(exist_ok=True)
    path.write_text('# workflow-only fix\n')
    test.git('add', '.')
    test.git('commit', '-qm', 'Fix executor')
    return test.git('rev-parse', 'HEAD').strip()


class CandidateUpgradeTests(unittest.TestCase):
    git = continuation.CandidateContinuationTests.git
    lease = continuation.CandidateContinuationTests.lease
    events = continuation.CandidateContinuationTests.events
    authorize = continuation.CandidateContinuationTests.authorize
    claim = continuation.CandidateContinuationTests.claim
    history = continuation.CandidateContinuationTests.history
    mutate_required_claim = continuation.CandidateContinuationTests.mutate_required_claim

    def setUp(self):
        continuation.CandidateContinuationTests.setUp(self)
        self.authorize()
        stopped_canary(self)
        self.new = commit_upgrade(self)

    def approve(self, name='upgrade', **kwargs):
        return upgrade.approve(self.database, 'stopped', self.new, self.repo, self.root / (name + '.json'),
                               'owner', 'Upgrade the stopped workflow', **kwargs)

    def test_upgrade_bridges_exact_unspent_authorization_and_retains_source(self):
        before = self.history()
        old = self.events('candidate-retry-authorized')[0]
        result = self.approve()
        self.assertEqual(self.approve(), result)
        self.assertEqual(self.history(), before)
        approvals = self.events('candidate-retry-authorized')
        self.assertEqual(len(approvals), 2)
        new = approvals[-1]
        self.assertEqual({k: v for k, v in new.items() if k not in {'executor_commit', 'executor_bridge'}},
                         {k: v for k, v in old.items() if k != 'executor_commit'})
        link = new['executor_bridge']
        self.assertEqual(link['prior_authorization_digest'], digest(old))
        self.assertEqual((link['old_executor'], link['new_executor']), (old['executor_commit'], self.new))
        with closing(store.connect(self.database)) as db:
            event = db.execute('SELECT * FROM events WHERE id=?', (link['workflow_upgrade']['event_id'],)).fetchone()
            self.assertEqual(event['event_type'], 'workflow-upgrade-authorized')
            self.assertEqual(json.loads(event['payload_json'])['digest'], link['workflow_upgrade']['digest'])
            prior = db.execute('SELECT payload_json FROM events WHERE id=?', (link['prior_authorization'],)).fetchone()
            self.assertEqual(json.loads(prior[0]), old)
        envelope = self.claim()
        self.assertEqual(envelope['authorization']['parent_attempt_id'], 'attempt-parent')
        self.assertEqual(len(self.events('draft-continuation-issued')), 1)

    def test_repeated_explicit_upgrade_preserves_the_same_one_attempt_budget(self):
        self.approve()
        old = self.events('candidate-retry-authorized')[-1]
        first_pin = self.new
        self.new = commit_upgrade(self, 'second')
        self.approve('second', supersedes=first_pin)
        new = self.events('candidate-retry-authorized')[-1]
        self.assertEqual(new['parent_attempt'], old['parent_attempt'])
        self.assertEqual(new.get('next_attempt_number'), old.get('next_attempt_number'))
        self.assertEqual(new['executor_bridge']['prior_authorization_digest'], digest(old))
        self.assertEqual(len(self.events('candidate-retry-executor-bridged')), 2)
        self.claim()

    def test_blocked_base_stays_blocked_and_no_lease_or_budget_is_changed(self):
        with closing(store.connect(self.database)) as db, db:
            db.execute("UPDATE jobs SET status='blocked-base',failure_reason='retained dispatch scope closed'")
            before = dict(db.execute('SELECT * FROM jobs').fetchone())
        self.approve()
        with closing(store.connect(self.database)) as db:
            self.assertEqual(dict(db.execute('SELECT * FROM jobs').fetchone()), before)

    def test_begun_or_failed_attempt_is_not_reinterpreted_as_unused(self):
        store.set_leasing_paused(self.database, False, 'begin')
        self.lease('worker-retry', 'begun')
        coordinator.fail_job(self.database, self.job['job_id'], 'worker-retry', 'model failed', 'begun')
        store.set_leasing_paused(self.database, True, 'stop')
        self.approve()
        self.assertEqual(len(self.events('candidate-retry-authorized')), 1)
        # Even a generic operator requeue cannot make a begun attempt unused.
        with closing(store.connect(self.database)) as db, db:
            db.execute("UPDATE jobs SET status='queued'")
        old = self.new
        self.new = commit_upgrade(self, 'second')
        self.approve('second', supersedes=old)
        self.assertEqual(len(self.events('candidate-retry-authorized')), 1)

    def test_mutated_claims_roll_back_upgrade_and_every_bridge(self):
        self.mutate_required_claim('missing')
        before = self.history()
        with self.assertRaisesRegex(ValueError, 'every declared claim'):
            self.approve()
        self.assertEqual(self.history(), before)
        self.assertEqual(self.events('workflow-upgrade-authorized'), [])
        self.assertEqual(len(self.events('candidate-retry-authorized')), 1)

    def test_changed_validation_or_candidate_or_attempt_or_assignment_is_rejected(self):
        changes = [
            ("UPDATE validations SET status='passed' WHERE id=?", (self.validation_id,)),
            ("UPDATE candidates SET status='verified' WHERE id=?", (self.candidate_id,)),
            ("UPDATE attempts SET state_json='{}' WHERE id='attempt-parent'", ()),
            ("UPDATE jobs SET job_json=json_set(job_json,'$.contract_spec','Changed contract')", ()),
        ]
        for index, (sql, args) in enumerate(changes):
            with self.subTest(sql=sql), closing(store.connect(self.database)) as db:
                # The real upgrade transaction sees the change; restore the exact
                # snapshot afterward without weakening the production CAS.
                tables = {t: [dict(r) for r in db.execute('SELECT * FROM ' + t)]
                          for t in ('jobs', 'candidates', 'attempts', 'validations')}
                db.execute(sql, args)
                db.commit()
                with self.assertRaises(ValueError):
                    self.approve('bad-' + str(index))
                self.assertEqual(self.events('workflow-upgrade-authorized'), [])
                for table, rows in tables.items():
                    for row in rows:
                        columns = [key for key in row if key != 'id']
                        db.execute('UPDATE ' + table + ' SET ' + ','.join(key + '=?' for key in columns) + ' WHERE id=?',
                                   [row[key] for key in columns] + [row['id']])
                db.commit()

    def test_corrupt_checkpoint_aborts_before_a_new_authorization(self):
        path = Path(self.events('candidate-retry-authorized')[0]['checkpoint_path'])
        path.write_bytes(path.read_bytes() + b' ')
        with self.assertRaisesRegex(ValueError, 'corrupt'):
            self.approve()
        self.assertEqual(self.events('workflow-upgrade-authorized'), [])

    def test_issued_receipt_cannot_be_laundered_through_bridge(self):
        approval = self.events('candidate-retry-authorized')[0]
        with closing(store.connect(self.database)) as db, db:
            store.record_event(db, 'job', self.job['job_id'], 'draft-continuation-issued',
                               {'parent_attempt_id': approval['parent_attempt']['id'], 'authorization': {'event_id': 1}})
        with self.assertRaisesRegex(ValueError, 'issued'):
            self.approve()
        self.assertEqual(self.events('workflow-upgrade-authorized'), [])

    def test_legacy_maintenance_cannot_rebind_lane_owned_work(self):
        with closing(store.connect(self.database)) as db, db:
            # Replace today's initialized table with the historical membership
            # extension: legacy recovery must reject it without full lane code.
            db.execute('DROP TABLE lane_jobs')
            db.execute('CREATE TABLE lane_jobs(job_id TEXT PRIMARY KEY,lane_id TEXT,generation INTEGER)')
            db.execute('INSERT INTO lane_jobs VALUES(?,?,1)', (self.job['job_id'], 'hymn'))
        with self.assertRaisesRegex(ValueError, 'lane-bound'):
            self.approve()
        self.assertEqual(self.events('workflow-upgrade-authorized'), [])
        self.assertEqual(len(self.events('candidate-retry-authorized')), 1)


if __name__ == '__main__':
    unittest.main()
