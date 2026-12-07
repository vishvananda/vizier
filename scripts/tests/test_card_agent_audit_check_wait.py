from pathlib import Path
import unittest
from unittest.mock import patch

from test_card_agent_tools_help import tools


class AuditCheckWaitTests(unittest.TestCase):
    def test_audit_and_abandon_wait_before_inspecting_temporary_catalog(self):
        with patch.dict(tools.os.environ, {'VIZIER_CARD_AGENT_TOOL_STATE':'/state', 'VIZIER_CARD_AGENT_EXECUTOR':'0'}), \
                patch.object(tools.check_status, 'status', return_value={'status':'running'}), \
                patch.object(tools, 'changed_paths', side_effect=AssertionError('must not inspect transient edits')):
            for operation in (tools.audit_job, tools.abandon_job):
                with self.assertRaisesRegex(ValueError, 'Scoped check is still running'):
                    operation(Path('/work'), {}, [])

    def test_completed_or_failed_check_does_not_waive_normal_audit(self):
        with patch.dict(tools.os.environ, {'VIZIER_CARD_AGENT_TOOL_STATE':'/state', 'VIZIER_CARD_AGENT_EXECUTOR':'0'}):
            for status in ('passed', 'failed', 'stale', 'not-run'):
                with patch.object(tools.check_status, 'status', return_value={'status':status}):
                    tools.require_check_finished(Path('/work'), {})

    def test_executor_does_not_consume_editor_feedback(self):
        with patch.dict(tools.os.environ, {'VIZIER_CARD_AGENT_TOOL_STATE':'/state', 'VIZIER_CARD_AGENT_EXECUTOR':'1'}), \
                patch.object(tools.check_status, 'status', side_effect=AssertionError('editor state')):
            tools.require_check_finished(Path('/work'), {})
