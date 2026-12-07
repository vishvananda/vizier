"""Coordinator progress wakes the next step without bypassing wait backoff."""

import json
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

import card_agent_optimistic_integrator as integrator


class Finished(BaseException):
    pass


class PollingTests(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.root = Path(temporary.name).resolve()
        self.config = {name: str(self.root / name) for name in integrator.REQUIRED}
        self.config['interval_seconds'] = 60

    def sequence(self, outcomes):
        events = []
        outcomes = iter(outcomes)

        def tick(_):
            try:
                result = next(outcomes)
            except StopIteration:
                raise Finished from None
            events.append(('tick', str(result) if isinstance(result, Exception) else result['status']))
            if isinstance(result, Exception):
                raise result
            return result

        def sleep(seconds):
            # A sleeping coordinator has already made its current status visible.
            status = json.loads((Path(self.config['state_dir']) / 'integrator.json').read_text())
            events.append(('sleep', seconds, status['report']['status']))

        with patch.object(integrator, 'tick', side_effect=tick), self.assertRaises(Finished):
            integrator.run(self.config, sleep=sleep)
        return events

    def test_ready_steps_and_next_batch_have_no_polling_delay(self):
        events = self.sequence([
            {'batch': 'a', 'from': 'merging', 'status': 'sealed'},
            {'batch': 'a', 'from': 'review-required', 'status': 'validated'},
            {'batch': 'a', 'from': 'awaiting-review', 'status': 'waiting-for-review'},
            {'batch': 'a', 'from': 'validated-handoff', 'status': 'settled'},
            {'batch': 'b', 'status': 'requested'},
        ])
        self.assertEqual(events, [
            ('tick', 'sealed'), ('tick', 'validated'), ('tick', 'waiting-for-review'),
            ('sleep', 60, 'waiting-for-review'), ('tick', 'settled'),
            ('tick', 'requested'), ('sleep', 60, 'requested'),
        ])

    def test_waits_failures_unknown_and_repeated_progress_keep_backoff(self):
        ready = {'batch': 'a', 'from': 'review-required', 'status': 'validated'}
        statuses = ['idle', 'collecting', 'held', 'paused', 'blocked', 'waiting-for-integrator',
                    'waiting-for-review', 'step-failed', 'validation-failed', 'unknown']
        events = self.sequence([ready, ready, ready, *({'status': s} for s in statuses),
                                ValueError('temporary transport failure')])
        sleeps = [row for row in events if row[0] == 'sleep']
        self.assertEqual(sleeps, [('sleep', 60, s) for s in
                                  ['validated', 'validated', *statuses, 'tick-failed']])

    def test_once_still_executes_only_one_step_without_sleeping(self):
        for status in ['sealed', 'validated', 'settled', 'idle']:
            with self.subTest(status=status), \
                    patch.object(integrator, 'tick', return_value={'status': status}) as tick:
                result = integrator.run(self.config, once=True,
                                        sleep=lambda _: self.fail('one-shot command slept'))
                self.assertEqual(result, {'status': status})
                tick.assert_called_once()


if __name__ == '__main__':
    unittest.main()
