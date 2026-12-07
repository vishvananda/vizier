"""A review that runs out of room continues from its draft, and restarts elsewhere if it keeps getting stuck.

On 2026-09-20 four packet reviews were killed by a three-hour wrapper inside
which the runner had promised them six, and two of them were then retried from
the candidate although each had retained three hours of work as a draft.
"""
from contextlib import closing
import json
from pathlib import Path
import sqlite3
import sys
import tempfile
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import card_agent_optimistic_driver as driver
import card_agent_optimistic_execution as execution
import card_agent_profiles as profiles

TIMEOUT = "operational:timeout: deadline exceeded after 10800s (['/usr/bin/python3', ...])"
BUDGET = 'packet review returned needs_review: focused-test budget exhausted'
UNFINISHED = ('packet review returned needs_review: Architecture validation still reports five added inline '
              'full-clause compiler matches; no completed result can be claimed.; the runner then failed')
FAULT = "Command '['/usr/bin/python3', ...]' returned non-zero exit status -9."
VERDICT = 'packet review returned needs_foundation: needs proto/vizier/mtg/v2/private.proto, outside the granted roots'


class StuckReviewTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)
        self.database = self.root / 'staging.sqlite'
        with closing(sqlite3.connect(self.database)) as db, db:
            db.execute('CREATE TABLE history(id INTEGER PRIMARY KEY,at REAL,kind TEXT,payload TEXT)')
            db.execute('CREATE TABLE packets(id TEXT PRIMARY KEY,status TEXT)')

    def fail(self, identity, error, stage=None, provider_limit=None):
        attempt = self.root / f'attempt-{identity}-{len(list(self.root.iterdir()))}'
        (attempt / 'jobs' / identity).mkdir(parents=True)
        if stage or provider_limit:
            state = {'stage': stage or 'agent-failed'}
            if provider_limit:
                state['provider_limit'] = provider_limit
            (attempt / 'jobs' / identity / 'state.json').write_text(json.dumps(state))
        with closing(sqlite3.connect(self.database)) as db, db:
            db.execute("INSERT INTO history(at,kind,payload) VALUES(0,'packet-review-failed',?)",
                       (json.dumps({'job_id': identity, 'attempt': str(attempt), 'error': error}),))
            db.execute("INSERT OR REPLACE INTO packets VALUES(?, 'review-failed')", (identity,))

    def count(self, identity, **options):
        with closing(sqlite3.connect(self.database)) as db:
            return execution.stuck_reviews(db, identity, **options)

    def test_out_of_time_and_out_of_budget_are_stuck_but_a_fault_or_a_verdict_is_not(self):
        for error in (TIMEOUT, FAULT, VERDICT, UNFINISHED):
            self.fail('a', error)
        self.fail('a', BUDGET, stage='needs_review')
        self.fail('a', BUDGET + '; result correction failed', stage='correcting-result')
        self.fail('a', FAULT, stage='agent-timeout')   # the runner's own deadline reads as a plain exit status
        self.fail('b', TIMEOUT)
        self.assertEqual(self.count('a'), 3)
        self.assertEqual(self.count('a', last_only=True), 1)
        self.assertEqual(self.count('b'), 1)

    def test_the_wrapper_outlives_the_six_hours_the_runner_gives_a_review(self):
        self.assertGreaterEqual(execution.PACKET_REVIEW_WRAPPER_TIMEOUT_SECONDS, 6 * 3600 + 30 * 60 + 600)

    def bindings(self, **sections):
        path = self.root / 'bindings.json'
        binding = lambda model, effort: {'backend': 'codex', 'model': model, 'reasoning_effort': effort,
                                         'placement': 'ralph'}
        path.write_text(json.dumps({'contract': profiles.BINDING_CONTRACT,
                                    'bindings': {'opus-packet-review': binding('gpt-5.6-terra', 'xhigh')},
                                    **{key: {'opus-packet-review': binding(*value)} for key, value in sections.items()}}))
        return {profiles.BINDINGS_ENV: str(path)}

    def test_a_twice_stuck_packet_reviews_on_the_escalation_binding_and_nothing_else_does(self):
        environ = self.bindings(escalations=('gpt-5.6-sol', 'high'))
        self.assertEqual(profiles.resolve('opus-packet-review', environ=environ).model, 'gpt-5.6-terra')
        escalated = {**environ, profiles.ESCALATED_ENV: 'opus-packet-review'}
        chosen = profiles.resolve('opus-packet-review', environ=escalated)
        self.assertEqual((chosen.model, chosen.reasoning_effort), ('gpt-5.6-sol', 'high'))
        self.assertEqual(profiles.resolve('luna-edit', environ=escalated), profiles.resolve('luna-edit', environ=environ))
        self.assertEqual(profiles.lane_receipt('opus-packet-review'), profiles.lane_receipt('opus-packet-review'))
        self.fail('a', TIMEOUT)
        with patch.dict(execution.os.environ, environ), patch.object(execution.staging, 'connect', sqlite3.connect):
            self.assertFalse(execution.review_environment(self.database, 'a')[1])
            self.fail('a', BUDGET, stage='needs_review')
            environment, is_escalated = execution.review_environment(self.database, 'a')
            self.assertTrue(is_escalated)
            self.assertEqual(environment[profiles.ESCALATED_ENV], 'opus-packet-review')
        # A deployment that names no escalation keeps every review where it is.
        with patch.dict(execution.os.environ, self.bindings()), patch.object(execution.staging, 'connect', sqlite3.connect):
            self.assertFalse(execution.review_environment(self.database, 'a')[1])

    def test_a_malformed_escalation_is_refused_like_a_malformed_binding(self):
        environ = self.bindings(escalations=('gpt-5.6-sol', 'enormous'))
        with self.assertRaisesRegex(ValueError, 'invalid card-agent execution binding'):
            profiles.resolve('opus-packet-review', environ=environ)

    def test_a_provider_limit_earns_a_continuation_but_never_an_escalation(self):
        """2026-09-21: the account's weekly limit ended three reviews; nothing continued them."""
        limit = {'kind': 'usage-limit', 'message': "You've hit your usage limit", 'resets_at': None}
        self.fail('cut', FAULT, provider_limit=limit)
        with closing(sqlite3.connect(self.database)) as db:
            self.assertTrue(execution.provider_interrupted(db, 'cut'))
            self.assertEqual(execution.stuck_reviews(db, 'cut'), 0)      # it says nothing about the reviewer
            self.assertFalse(execution.provider_interrupted(db, 'absent'))
        self.fail('plain', FAULT)
        with closing(sqlite3.connect(self.database)) as db:
            self.assertFalse(execution.provider_interrupted(db, 'plain'))
        calls = []
        with patch.object(driver.staging, 'connect', sqlite3.connect), \
                patch.object(execution, 'retry', side_effect=lambda *a, **k: calls.append((a[2], a[3]))):
            self.assertEqual(driver.continue_stuck_reviews(self.database), 1)
        self.assertEqual([identity for identity, _ in calls], ['cut'])
        self.assertIn('provider ended', calls[0][1])
        # A later stuck stop on the same packet still escalates on its own terms.
        self.fail('cut', TIMEOUT)
        self.fail('cut', BUDGET, stage='needs_review')
        with closing(sqlite3.connect(self.database)) as db:
            self.assertEqual(execution.stuck_reviews(db, 'cut'), 2)

    def test_the_driver_continues_a_stuck_review_from_its_draft_and_leaves_the_rest(self):
        self.fail('stuck', TIMEOUT)
        self.fail('fault', FAULT)
        self.fail('verdict', VERDICT)
        self.fail('unfinished', UNFINISHED, stage='correcting-result')
        self.fail('recovered', TIMEOUT)
        self.fail('recovered', FAULT)        # its last failure is a fault: somebody has to look
        calls = []
        with patch.object(driver.staging, 'connect', sqlite3.connect), \
                patch.object(execution, 'retry', side_effect=lambda *a, **k: calls.append((a[1:3], k))):
            self.assertEqual(driver.continue_stuck_reviews(self.database), 1)
        self.assertEqual(calls, [(('packet-review', 'stuck'), {'resume_draft': True})])
        self.assertIn('ran out of time', driver.CONTINUE_REASON)
        with patch.object(driver.staging, 'connect', sqlite3.connect), \
                patch.object(execution, 'retry', side_effect=ValueError('stage retry budget exhausted')):
            self.assertEqual(driver.continue_stuck_reviews(self.database), 0)


    def park(self, identity, provider_limit=None, draft=False):
        attempt = self.root / f'editor-{identity}-{len(list(self.root.iterdir()))}'
        (attempt / 'jobs' / identity).mkdir(parents=True)
        state = {'stage': 'agent-failed'}
        if provider_limit:
            state['provider_limit'] = provider_limit
        if draft:
            state['draft_checkpoint'] = {'sha256': 'a' * 64}
        (attempt / 'jobs' / identity / 'state.json').write_text(json.dumps(state))
        with closing(sqlite3.connect(self.database)) as db, db:
            db.execute("INSERT INTO history(at,kind,payload) VALUES(0,'editor-parked',?)",
                       (json.dumps({'job_id': identity, 'attempt': str(attempt), 'error': FAULT}),))
            db.execute("INSERT OR REPLACE INTO packets VALUES(?, 'parked')", (identity,))

    def test_the_driver_continues_an_editor_the_provider_stopped(self):
        """2026-10-12: two foundation editors parked within 31 s on "Selected model is at capacity"; none continued."""
        limit = {'kind': 'usage-limit', 'message': 'Selected model is at capacity', 'resets_at': None}
        self.park('fresh', provider_limit=limit)
        self.park('drafted', provider_limit=limit, draft=True)
        self.park('fault')
        with closing(sqlite3.connect(self.database)) as db:
            self.assertEqual(execution.editor_provider_interrupted(db, 'fresh'), (True, False))
            self.assertEqual(execution.editor_provider_interrupted(db, 'drafted'), (True, True))
            self.assertEqual(execution.editor_provider_interrupted(db, 'fault'), (False, False))
            self.assertEqual(execution.editor_provider_interrupted(db, 'absent'), (False, False))
        calls = []
        with patch.object(driver.staging, 'connect', sqlite3.connect), \
                patch.object(execution, 'retry', side_effect=lambda *a, **k: calls.append((a[1:3], k))):
            self.assertEqual(driver.continue_provider_editors(self.database), 2)
        self.assertEqual(sorted(calls), [(('editor', 'drafted'), {'resume_draft': True}),
                                         (('editor', 'fresh'), {'resume_draft': False})])
        # A capacity hold refuses the retry: the packet stays parked for a later tick.
        with patch.object(driver.staging, 'connect', sqlite3.connect), \
                patch.object(execution, 'retry', side_effect=ValueError('editor cannot start while capacity is held')):
            self.assertEqual(driver.continue_provider_editors(self.database), 0)


class UnfinishedFoundationEditorTests(unittest.TestCase):
    """2026-10-21: the companion foundation editor stopped at 28 of 60 minutes with `needs_review` and its draft, as
    its prompt allows, and waited for the repair supervisor because nothing continued a foundation editor."""
    UNFINISHED = 'editor returned needs_review: Remaining: pregame declaration and the once-per-game {3} action.'
    # 2026-10-22: the voting foundation grew its draft from 5 to 123 files in its second hour and parked again on
    # the one-hour window; a continuation is due while each attempt advances the draft.

    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)
        self.database = self.root / 'staging.sqlite'
        with closing(sqlite3.connect(self.database)) as db, db:
            db.execute('CREATE TABLE history(id INTEGER PRIMARY KEY,at REAL,kind TEXT,payload TEXT)')
            db.execute('CREATE TABLE packets(id TEXT PRIMARY KEY,status TEXT,job TEXT)')
        foundation = patch.object(execution, 'foundation_job', side_effect=lambda job: job.get('foundation', False))
        foundation.start()
        self.addCleanup(foundation.stop)

    def park(self, identity, error=UNFINISHED, *, foundation=True, draft=True, provider_limit=None):
        attempt = self.root / f'editor-{identity}'
        (attempt / 'jobs' / identity).mkdir(parents=True)
        state = {'stage': 'agent-failed'}
        if draft:
            state['draft_checkpoint'] = {'sha256': 'a' * 64}
        if provider_limit:
            state['provider_limit'] = provider_limit
        (attempt / 'jobs' / identity / 'state.json').write_text(json.dumps(state))
        with closing(sqlite3.connect(self.database)) as db, db:
            db.execute("INSERT INTO history(at,kind,payload) VALUES(0,'editor-parked',?)",
                       (json.dumps({'job_id': identity, 'attempt': str(attempt), 'error': error}),))
            db.execute("INSERT OR REPLACE INTO packets VALUES(?, 'parked', ?)",
                       (identity, json.dumps({'foundation': foundation})))

    def unfinished(self, identity):
        with closing(sqlite3.connect(self.database)) as db:
            return execution.foundation_editor_unfinished(db, identity)

    def test_only_a_first_unfinished_foundation_stop_with_a_draft_is_continued(self):
        self.park('companion')
        self.park('consumer', foundation=False)
        self.park('no-draft', draft=False)
        self.park('verdict', 'editor returned needs_foundation: needs hidden information')
        self.park('provider', provider_limit={'kind': 'usage-limit'})
        self.park('unchanged')
        self.park('advanced')
        with closing(sqlite3.connect(self.database)) as db, db:
            # 'unchanged' was resumed from the very checkpoint its last attempt left; 'advanced' from an older one.
            for identity, resumed in (('unchanged', 'a' * 64), ('advanced', 'b' * 64)):
                db.execute("INSERT INTO history(at,kind,payload) VALUES(0,'stage-retry',?)",
                           (json.dumps({'stage': 'editor', 'identity': identity, 'attempt_number': 2,
                                        'draft_checkpoint': {'sha256': resumed}}),))
        self.assertEqual({identity: self.unfinished(identity) for identity in
                          ('companion', 'consumer', 'no-draft', 'verdict', 'provider', 'unchanged', 'advanced',
                           'absent')},
                         {'companion': True, 'consumer': False, 'no-draft': False, 'verdict': False,
                          'provider': False, 'unchanged': False, 'advanced': True, 'absent': False})
        calls = []
        with patch.object(driver.staging, 'connect', sqlite3.connect), \
                patch.object(execution, 'retry', side_effect=lambda *a, **k: calls.append((a[1:4], k))):
            self.assertEqual(driver.continue_unfinished_foundation_editors(self.database), 2)
        self.assertEqual(sorted(calls), [(('editor', identity, execution.FOUNDATION_EDITOR_REASON), {'resume_draft': True})
                                         for identity in ('advanced', 'companion')])
        self.assertLessEqual(len(execution.FOUNDATION_EDITOR_REASON), execution.draft.MAX_RETRY_REASON_CHARS)

    def retried(self, identity, reason, resumed):
        with closing(sqlite3.connect(self.database)) as db, db:
            db.execute("INSERT INTO history(at,kind,payload) VALUES(0,'stage-retry',?)",
                       (json.dumps({'stage': 'editor', 'identity': identity, 'reason': reason,
                                    'draft_checkpoint': {'sha256': resumed}}),))

    def test_two_continuations_in_a_row_leave_the_next_stop_to_the_supervisor(self):
        # 2026-10-23: the definition fold 4e40836e parked four times on the same predictor refusal, advancing its
        # draft a little each time, and the driver continued it each time.
        self.park('fold')
        self.retried('fold', execution.FOUNDATION_EDITOR_REASON, 'b' * 64)
        self.assertTrue(self.unfinished('fold'))
        self.retried('fold', execution.FOUNDATION_EDITOR_REASON, 'c' * 64)
        self.assertFalse(self.unfinished('fold'))
        # The supervisor's continuation starts the count again.
        self.retried('fold', 'Predictor repaired in 23be8c01a6; continue from the draft.', 'd' * 64)
        self.assertTrue(self.unfinished('fold'))
        self.retried('fold', execution.FOUNDATION_EDITOR_REASON, 'e' * 64)
        self.assertTrue(self.unfinished('fold'))
        with closing(sqlite3.connect(self.database)) as db:
            self.assertEqual(execution.driver_continuations(db, 'fold'), 1)

    def test_a_refused_retry_leaves_the_packet_parked(self):
        self.park('companion')
        with patch.object(driver.staging, 'connect', sqlite3.connect), \
                patch.object(execution, 'retry', side_effect=ValueError('stage retry budget exhausted')):
            self.assertEqual(driver.continue_unfinished_foundation_editors(self.database), 0)

if __name__ == '__main__':
    unittest.main()
