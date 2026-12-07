import copy
import json
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

import card_agent_repair_watch as watch


class ReloadTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.path = Path(self.temp.name) / 'config.json'
        self.original = {'ssh': 'ralph', 'optimistic': {'database': '/state/staging.sqlite',
            'worktree': '/workflow', 'executor_commit': 'a' * 40, 'owner': 'owner', 'manage_ready': True}}
        self.config = copy.deepcopy(self.original)
        self.state = Path(self.temp.name) / 'state'

    def run_once(self):
        with patch.object(watch, 'poll') as poll, patch.object(watch, 'run_turn') as turn:
            watch.serve(self.config, self.state, once=True, config_path=self.path)
        return poll, turn

    def test_pin_reload_preserves_scope_and_reaches_next_probe_configuration(self):
        latest = copy.deepcopy(self.original)
        latest['optimistic']['executor_commit'] = 'b' * 40
        self.path.write_text(json.dumps(latest))
        poll, turn = self.run_once()
        self.assertEqual(poll.call_args.args[1], latest)
        self.assertEqual(turn.call_args.args[1], latest)
        self.assertEqual(self.config, self.original)

    def test_invalid_configuration_stops_before_probe_or_execution(self):
        for key, value in [('database', 'relative.sqlite'), ('owner', ''),
                           ('manage_ready', 'false'), ('executor_commit', 'invalid')]:
            latest = copy.deepcopy(self.original)
            latest['optimistic'][key] = value
            self.path.write_text(json.dumps(latest))
            before = copy.deepcopy(self.config)
            poll, turn = self.run_once()
            poll.assert_not_called()
            turn.assert_not_called()
            self.assertEqual(self.config, before)

    def test_partial_config_write_fails_closed(self):
        self.path.write_text('{')
        poll, turn = self.run_once()
        poll.assert_not_called()
        turn.assert_not_called()
        self.assertEqual(self.config['optimistic'], self.original['optimistic'])
