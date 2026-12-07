import json
import os
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

import card_agent_repair_watch as watch
import card_agent_repair_watch_store as store


def snapshot(reason='broken', progress=('1',)):
    return {'failures': [{'scope': 'lane:B', 'reason': reason}] if reason else [],
            'progress': {'lane:B': list(progress)}, 'observed_at': 1}


class RepairWatchTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)
        self.db = store.connect(self.root/'repair.sqlite')
        self.addCleanup(self.db.close)

    def observe(self, value):
        with self.db:
            store.observe(self.db, value)

    def test_duplicates_and_new_failures_during_turn(self):
        self.observe(snapshot())
        with self.db:
            turn = store.begin(self.db, store.pending(self.db), self.root)
        self.observe(snapshot())
        self.assertEqual(store.pending(self.db), [])
        self.observe(snapshot('different failure'))
        self.assertEqual(len(store.pending(self.db)), 1)
        with self.db:
            store.finish(self.db, turn)
        self.assertEqual(self.db.execute('SELECT COUNT(*) FROM incidents').fetchone()[0], 2)

    def test_resume_alone_does_not_resolve(self):
        self.observe(snapshot())
        self.observe(snapshot(None))
        # Still open, because nothing proved it fixed, but not worth a turn
        # while the failure itself is gone.
        self.assertEqual(store.status(self.db)['incidents'][0]['status'], 'pending')
        self.assertEqual(store.pending(self.db), [])
        self.observe(snapshot(None, ('1', '2')))
        self.assertEqual(store.pending(self.db), [])
        self.assertEqual(store.status(self.db)['incidents'][0]['status'], 'resolved')
        self.observe(snapshot())
        self.assertEqual(len(store.pending(self.db)), 1)

    def test_three_attempts_park_without_reset(self):
        self.observe(snapshot())
        for _ in range(3):
            with self.db:
                turn = store.begin(self.db, store.pending(self.db), self.root)
                store.finish(self.db, turn, 'failed', cooldown=0)
        self.observe(snapshot())
        self.assertEqual(store.pending(self.db), [])
        self.assertEqual(store.status(self.db)['incidents'][0]['tries'], 3)

    def test_thread_and_usage_survive_restart(self):
        self.observe(snapshot())
        with self.db:
            turn = store.begin(self.db, store.pending(self.db), self.root)
        (self.root/'events.jsonl').write_text(json.dumps({'type': 'thread.started', 'thread_id': 'retained'})+'\n')
        with self.db:
            watch.recover(self.db)
        self.assertEqual(store.setting(self.db, 'thread'), 'retained')
        self.assertEqual(store.status(self.db)['turns'][0]['status'], 'failed')
        self.assertIn('resume', watch.command({}, 'retained', self.root/'out'))
        self.assertNotIn('--last', watch.command({}, 'retained', self.root/'out'))

    def test_partial_json_event_waits_for_newline(self):
        path = self.root/'events'
        path.write_text('{"type":"thread.started"')
        self.assertEqual(watch.events(path), (0, []))
        path.write_text('{"type":"thread.started"}\n')
        offset, values = watch.events(path)
        self.assertGreater(offset, 0)
        self.assertEqual(len(values), 1)

    def test_poll_failure_cannot_resolve_incident(self):
        self.observe(snapshot())
        with patch.object(watch, 'probe', side_effect=OSError('offline')):
            watch.poll(self.db, {}, self.root)
        self.assertEqual(store.status(self.db)['incidents'][0]['status'], 'pending')
        self.assertEqual(store.setting(self.db, 'poll_error'), 'offline')

    def test_real_subprocess_turn_and_persistent_resume(self):
        fake = self.root/'fake-codex'
        fake.write_text('''#!/usr/bin/env python3
import json,sys
from pathlib import Path
sys.stdin.read()
print(json.dumps({'type':'thread.started','thread_id':'test-persistent'}),flush=True)
print(json.dumps({'type':'turn.completed','usage':{'input_tokens':7,'output_tokens':3}}),flush=True)
Path(sys.argv[sys.argv.index('--output-last-message')+1]).write_text('checked')
''')
        fake.chmod(0o700)
        config = {'codex': str(fake), 'worktree': str(self.root), 'context': str(self.root/'context'),
                  'poll_seconds': 0.01}
        self.observe(snapshot())
        with (self.root/'lock').open('w') as lock, patch.object(watch, 'probe', return_value=snapshot()):
            watch.run_turn(self.db, config, self.root, lock.fileno())
            self.observe(snapshot('second'))
            watch.run_turn(self.db, config, self.root, lock.fileno())
        state = store.status(self.db)
        self.assertEqual(state['thread'], 'test-persistent')
        self.assertEqual(len(state['turns']), 2)
        self.assertEqual(state['turns'][0]['status'], 'finished')
        self.assertEqual(json.loads(state['turns'][0]['usage'])['input_tokens'], 7)
        self.assertNotEqual(state['incidents'][0]['status'], 'resolved')

    def test_claude_supervisor_resumes_its_session_and_records_reported_usage(self):
        fake = self.root/'fake-claude'
        fake.write_text('''#!/usr/bin/env python3
import json,sys
argv = sys.argv[1:]
sys.stdin.read()
with open(%r, 'a') as log:
    log.write(json.dumps(argv)+'\\n')
session = argv[argv.index('--resume')+1] if '--resume' in argv else '00000000-0000-4000-8000-0000000000aa'
print(json.dumps({'type':'system','subtype':'init','session_id':session,'model':'claude-opus-5'}),flush=True)
print(json.dumps({'type':'result','subtype':'success','is_error':False,'result':'checked','session_id':session,
    'total_cost_usd':0.5,'modelUsage':{'claude-opus-5':{'inputTokens':7,'outputTokens':3,
    'cacheReadInputTokens':0,'cacheCreationInputTokens':0,'webSearchRequests':0,'costUSD':0.5}}}),flush=True)
''' % str(self.root/'calls.jsonl'))
        fake.chmod(0o700)
        (self.root/'AGENTS.md').write_text('Repository instructions')
        config = {'backend': 'claude', 'model': 'claude-opus-5', 'effort': 'high', 'claude': str(fake),
                  'worktree': str(self.root), 'context': str(self.root/'context'), 'poll_seconds': 0.01}
        self.observe(snapshot())
        with (self.root/'lock').open('w') as lock, patch.object(watch, 'probe', return_value=snapshot()):
            watch.run_turn(self.db, config, self.root, lock.fileno())
            self.observe(snapshot('second'))
            watch.run_turn(self.db, config, self.root, lock.fileno())
        state = store.status(self.db)
        self.assertEqual((state['backend'], state['model'], state['reasoning_effort']), ('claude', 'claude-opus-5', 'high'))
        self.assertEqual(state['thread'], '00000000-0000-4000-8000-0000000000aa')
        self.assertEqual([turn['status'] for turn in state['turns']], ['finished', 'finished'])
        usage = json.loads(state['turns'][0]['usage'])
        self.assertEqual((usage['input_tokens'], usage['total_cost_usd']), (7, 0.5))
        first, second = [json.loads(line) for line in (self.root/'calls.jsonl').read_text().splitlines()]
        self.assertNotIn('--resume', first)
        self.assertEqual(second[second.index('--resume')+1], '00000000-0000-4000-8000-0000000000aa')
        for argv in (first, second):
            self.assertIn('--dangerously-skip-permissions', argv)
            self.assertEqual(argv[argv.index('--disallowedTools')+1], 'Task,Agent,WebFetch,WebSearch')
            self.assertEqual(argv[argv.index('--append-system-prompt-file')+1], str(self.root/'AGENTS.md'))
        # A Codex thread cannot resume a Claude session: switching backends starts fresh.
        self.assertIn('resume', watch.command({}, 'codex-thread', self.root/'out'))
        with self.db:
            store.set_setting(self.db, 'thread_backend', 'claude')
        with patch.object(watch.subprocess, 'Popen', side_effect=OSError('stop')), \
                patch.object(watch, 'probe', return_value=snapshot()):
            self.observe(snapshot('third'))
            watch.run_turn(self.db, {'worktree': str(self.root), 'context': str(self.root/'context')},
                           self.root, 0)
        self.assertIsNone(store.status(self.db)['thread'])

    def test_status_names_the_configured_binding_before_any_turn(self):
        config = {'backend': 'claude', 'model': 'claude-opus-5', 'effort': 'xhigh'}
        with patch.object(watch, 'probe', return_value=snapshot()):
            watch.poll(self.db, config, self.root)
        state = store.status(self.db)
        self.assertEqual((state['backend'], state['model'], state['reasoning_effort']), ('claude', 'claude-opus-5', 'xhigh'))
        self.assertIsNone(state['poll_error'])
        with patch.object(watch, 'probe', return_value=snapshot()):
            watch.poll(self.db, {'backend': 'claude', 'model': 'claude-haiku-4-5'}, self.root)
        state = store.status(self.db)
        self.assertEqual((state['backend'], state['model'], state['reasoning_effort']),
                         ('claude', 'claude-haiku-4-5', 'high'))
        self.assertIsNone(state['poll_error'])

    def test_claude_supervisor_environment_cannot_bill_the_api(self):
        with patch.dict(os.environ, {'ANTHROPIC_API_KEY': 'sk-x', 'ANTHROPIC_AUTH_TOKEN': 't', 'SSH_AUTH_SOCK': '/s'}):
            value = watch.environment({'backend': 'claude'})
            self.assertIsNone(watch.environment({}))
        self.assertNotIn('ANTHROPIC_API_KEY', value)
        self.assertNotIn('ANTHROPIC_AUTH_TOKEN', value)
        self.assertEqual(value['SSH_AUTH_SOCK'], '/s')
        self.assertEqual(value['CLAUDE_CODE_DISABLE_AUTO_MEMORY'], '1')
        self.assertEqual(value['BASH_DEFAULT_TIMEOUT_MS'], '600000')

    def test_quiet_open_objective_raises_one_incident_per_quiet_period(self):
        # A hold suppresses the objective only on the supervisor's own
        # credential channel, so the config names the backend it runs as, as
        # production does. An unrelated channel's hold must not park it.
        config = {'backend': 'claude',
                  'objective': {'description': 'Complete LEG and ICE', 'idle_minutes': 30}}
        quiet = {'failures': [], 'progress': {'lane:A': ['1']}, 'observed_at': 1}
        with patch.dict(os.environ, {
                'VIZIER_CLAUDE_CAPACITY_HOLD': str(self.root/'hold.json'),
                'VIZIER_OPENAI_CAPACITY_HOLD': str(self.root/'openai-hold.json')}):
            first = watch.watch_objective(self.db, config, quiet, now=1000)
            self.assertEqual(first['failures'], [])
            idle = watch.watch_objective(self.db, config, quiet, now=1000 + 31*60)
            self.assertEqual([f['scope'] for f in idle['failures']], ['objective'])
            again = watch.watch_objective(self.db, config, quiet, now=1000 + 90*60)
            self.assertEqual(idle['failures'], again['failures'])
            rearmed = watch.watch_objective(self.db, config, quiet, now=1000 + 6*3600 + 60)
            self.assertIn('(quiet period 2)', rearmed['failures'][0]['reason'])
            moved = {**quiet, 'progress': {'lane:A': ['1', '2']}}
            self.assertEqual(watch.watch_objective(self.db, config, moved, now=1000 + 91*60)['failures'], [])
            later = watch.watch_objective(self.db, config, moved, now=1000 + 130*60)
            self.assertNotEqual(later['failures'], idle['failures'])
            busy = watch.watch_objective(self.db, config, {**moved, 'active_leases': 1}, now=1000 + 130*60)
            self.assertEqual(busy['failures'], [])
            reviewing = {**moved, 'optimistic': {'batches': [{'status': 'reviewing'}]}}
            self.assertEqual(watch.watch_objective(self.db, config, reviewing, now=1000 + 130*60)['failures'], [])
            done = {'objective': {**config['objective'], 'complete': True}}
            self.assertEqual(watch.watch_objective(self.db, done, moved, now=1000 + 999*60)['failures'], [])
            (self.root/'hold.json').write_text(json.dumps({'until': 10**12}))
            self.assertEqual(watch.watch_objective(self.db, config, moved, now=1000 + 999*60)['failures'], [])
        with self.assertRaises(ValueError):
            watch.objective_config({'objective': {'description': 'x', 'idle_minutes': 5}})

    def test_an_incident_waiting_on_a_claim_cannot_hide_a_stall(self):
        config = {'objective': {'description': 'Complete LEG and ICE', 'idle_minutes': 30}}
        failure = {'scope': 'optimistic:batch:b1', 'reason': 'staging batch validation-failed'}
        quiet = {'failures': [failure], 'progress': {'lane:A': ['1']}, 'observed_at': 1}
        with patch.dict(os.environ, {
                'VIZIER_CLAUDE_CAPACITY_HOLD': str(self.root/'hold.json'),
                'VIZIER_OPENAI_CAPACITY_HOLD': str(self.root/'openai-hold.json')}):
            store.observe(self.db, quiet, now=1000)
            watch.watch_objective(self.db, config, quiet, now=1000)
            busy = watch.watch_objective(self.db, config, quiet, now=1000 + 31*60)
            self.assertEqual([f['scope'] for f in busy['failures']], ['optimistic:batch:b1'])
            waiting = {**quiet, 'capacity_waits': {'optimistic:batch:b1': {'stage': 'vocabulary-admission', 'reason': 'x'}}}
            stalled = watch.watch_objective(self.db, config, waiting, now=1000 + 31*60)
            self.assertEqual([f['scope'] for f in stalled['failures']], ['optimistic:batch:b1', 'objective'])

    def test_provider_usage_limit_returns_the_attempt_and_holds_new_turns(self):
        fake = self.root/'fake-claude'
        fake.write_text("""#!/usr/bin/env python3
import json,sys
sys.stdin.read()
print(json.dumps({'type':'system','subtype':'init','session_id':'00000000-0000-4000-8000-0000000000bb'}),flush=True)
print(json.dumps({'type':'rate_limit_event','rate_limit_info':{'resetsAt':4102444800}}),flush=True)
print(json.dumps({'type':'result','subtype':'success','is_error':True,'result':"You've hit your usage limit",
    'session_id':'00000000-0000-4000-8000-0000000000bb','modelUsage':{}}),flush=True)
""")
        fake.chmod(0o700)
        config = {'backend': 'claude', 'claude': str(fake), 'worktree': str(self.root),
                  'context': str(self.root/'context'), 'poll_seconds': 0.01}
        self.observe(snapshot())
        with patch.dict(os.environ, {'VIZIER_CLAUDE_CAPACITY_HOLD': str(self.root/'hold.json')}), \
                (self.root/'lock').open('w') as lock, patch.object(watch, 'probe', return_value=snapshot()):
            watch.run_turn(self.db, config, self.root, lock.fileno())
            incident = store.status(self.db)['incidents'][0]
            self.assertEqual((incident['status'], incident['tries']), ('pending', 0))
            self.assertEqual(incident['next_try'], 4102444800 + 120)
            self.assertIn('usage-limit', store.status(self.db)['turns'][0]['error'])
            self.assertEqual(json.loads((self.root/'hold.json').read_text())['until'], 4102444800 + 120)
            with self.db:
                self.db.execute("UPDATE incidents SET next_try=0")
            with patch.object(watch.subprocess, 'Popen') as spawn:
                watch.run_turn(self.db, config, self.root, lock.fileno())
            spawn.assert_not_called()

    def test_supervisor_accepts_deployment_selected_model_bindings(self):
        self.assertEqual(watch.binding({'backend': 'claude', 'model': 'claude-haiku-4-5'}),
                         ('claude', 'claude-haiku-4-5', 'high'))
        with self.assertRaises(ValueError):
            watch.binding({'backend': 'gemini'})
        self.assertEqual(watch.binding({}), ('codex', 'gpt-6-astra', 'low'))

    def test_failure_churn_cannot_bypass_hourly_circuit_breaker(self):
        self.observe(snapshot())
        with self.db:
            for _ in range(6):
                turn = store.begin(self.db, [], self.root)
                store.finish(self.db, turn)
        with patch.object(watch.subprocess, 'Popen') as spawn:
            watch.run_turn(self.db, {}, self.root, 0)
        spawn.assert_not_called()


if __name__ == '__main__':
    unittest.main()
