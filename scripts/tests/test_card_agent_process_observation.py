import os
import signal
import subprocess
import sys
import unittest
from unittest.mock import Mock, patch

import card_agent_process as process
import test_card_agent_process as fixtures


class ObservationTests(unittest.TestCase):
    def test_opt_in_records_absent_owned_group(self):
        with process.observe_groups() as observations:
            process.bounded_run([sys.executable, '-c', 'pass'], check=True)
        self.assertEqual(len(observations), 1)
        self.assertTrue(observations[0]['stopped'])

    def test_default_does_not_census(self):
        with patch.object(process, 'observe_quiescence') as observer:
            process.bounded_run([sys.executable, '-c', 'pass'], check=True)
        observer.assert_not_called()

    def test_successful_leader_does_not_hide_lingering_child(self):
        code = ('import subprocess,sys; p=subprocess.Popen([sys.executable,"-c",'
                '"import time;time.sleep(30)"],stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL);print(p.pid)')
        child = None
        try:
            with process.observe_groups() as observations:
                result = process.bounded_run([sys.executable, '-c', code], stdout=subprocess.PIPE,
                                             stderr=subprocess.PIPE, text=True, check=True)
            child = int(result.stdout.strip())
            self.assertFalse(observations[0]['stopped'])
            self.assertIn('live members', observations[0]['evidence'])
        finally:
            if child is not None:
                try:
                    os.kill(child, signal.SIGTERM)
                except ProcessLookupError:
                    pass

    def test_cleanup_denied_never_records_stopped(self):
        child = fixtures.ProcessTests().child()
        with patch.object(process.subprocess, 'Popen', return_value=child), \
                patch.object(process, 'stop_group', side_effect=PermissionError('denied')), \
                patch.object(process.subprocess, 'run', return_value=Mock(stdout='12345 S\n')):
            with process.observe_groups() as observations:
                with self.assertRaises(process.OperationalFailure):
                    process.bounded_run(['model'], timeout=1)
        self.assertFalse(observations[0]['stopped'])

    def test_failed_or_malformed_census_is_not_quiescence(self):
        for result in ('', 'not process data'):
            receipt = {'pgid': 123}
            with patch.object(process.subprocess, 'run', return_value=Mock(stdout=result)):
                process.observe_quiescence(receipt)
            self.assertFalse(receipt['stopped'])

    def test_inspect_group_ignores_zombies_and_never_signals(self):
        with patch.object(process.subprocess, 'run', return_value=Mock(stdout='123 Z\n456 S\n')), \
                patch.object(process.os, 'killpg') as kill:
            self.assertTrue(process.inspect_group(123)['stopped'])
            self.assertFalse(process.inspect_group(456)['stopped'])
        kill.assert_not_called()


if __name__ == '__main__':
    unittest.main()
