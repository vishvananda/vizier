"""Untested workflow bytes cannot launch a service; engine changes reuse tests."""

import json
from pathlib import Path
import unittest

import card_agent_workflow_runtime as runtime
import workflow_test_lane as lane
import test_workflow_test_lane as fixtures


class WorkflowRuntimeTests(unittest.TestCase):
    def setUp(self):
        self.f = fixtures.WorkflowLaneTests()
        self.addCleanup(self.f.doCleanups)
        self.root = self.f.repository().resolve()
        for name in runtime.SERVICES.values():
            (self.root / 'scripts' / name).write_text('raise AssertionError("must not execute in a test")\n')
        lane.git(self.root, 'add', 'scripts')
        lane.git(self.root, 'commit', '-qm', 'Add service entry points')
        self.receipt = self.f.receipt(self.root)
        self.commit = lane.git(self.root, 'rev-parse', 'HEAD')

    def prepare(self, service='driver', arguments=None, commit=None):
        return runtime.prepare(self.root, self.receipt, commit or self.commit, service, arguments or ['run'])

    def test_every_service_uses_the_pinned_interpreter_and_checked_entry_point(self):
        for service in ('driver', 'worker', 'packet-reviewer', 'supervisor'):
            command, record = self.prepare(service, ['--config', '/private/config.json', 'run'])
            self.assertEqual(command[1], str(self.root / 'scripts' / runtime.SERVICES[service]))
            self.assertEqual(command[2:], ['--config', '/private/config.json', 'run'])
            self.assertEqual(record['executor_commit'], self.commit)
            self.assertEqual(record['tooling_input_digest'], lane.binding(self.root)['input_digest'])

    def test_coordinator_cannot_start_with_optional_preflight_or_a_different_receipt(self):
        path = self.root / 'coordinator.json'
        for value in ({}, {'require_preflight': True, 'workflow_receipt': '/different.json'}):
            path.write_text(json.dumps(value))
            with self.assertRaisesRegex(ValueError, 'require final preflight'):
                self.prepare('coordinator', ['--config', str(path), 'run'])
        path.write_text(json.dumps({'require_preflight': True, 'workflow_receipt': str(self.receipt)}))
        self.prepare('coordinator', ['--config', str(path), 'run'])

    def test_missing_failed_or_incomplete_receipt_prevents_startup(self):
        original = self.receipt.read_text()
        for change in ({'passed': False}, {'complete': False}, {'modules': []}):
            self.receipt.write_text(json.dumps({**json.loads(original), **change}))
            with self.assertRaises(ValueError):
                self.prepare()
        self.receipt.unlink()
        with self.assertRaises(OSError):
            self.prepare()

    def test_changed_tooling_and_unpinned_executor_prevent_startup(self):
        with self.assertRaisesRegex(ValueError, 'exact deployed executor'):
            self.prepare(commit='0' * 40)
        (self.root / 'scripts' / runtime.SERVICES['driver']).write_text('different tooling\n')
        with self.assertRaisesRegex(ValueError, 'clean tooling inputs'):
            self.prepare()

    def test_engine_only_descendant_reuses_complete_workflow_receipt(self):
        (self.root / 'crates/engine.rs').write_text('engine repair\n')
        lane.git(self.root, 'add', 'crates/engine.rs')
        lane.git(self.root, 'commit', '-qm', 'Repair engine')
        updated = lane.git(self.root, 'rev-parse', 'HEAD')
        _, record = self.prepare(commit=updated)
        self.assertEqual(record['executor_commit'], updated)
        self.assertNotEqual(record['executor_commit'], json.loads(self.receipt.read_text())['source']['commit'])


if __name__ == '__main__':
    unittest.main()
