import importlib.util
from contextlib import redirect_stdout
import io
import json
from pathlib import Path
import unittest
from types import SimpleNamespace
from unittest.mock import patch

import card_agent_optimistic_resource_recovery as recovery

spec = importlib.util.spec_from_file_location(
    'recover_stranded',
    Path(__file__).resolve().parents[1] / 'card-agent-optimistic-recover-stranded.py')
driver = importlib.util.module_from_spec(spec)
spec.loader.exec_module(driver)

REQUEST = {'contract': recovery.STRANDED_CONTRACT,
           'token': 'optimistic-' + 'a' * 32, 'start_event': 41,
           'attempt_id': 'ice-cap-packet-review-0123456789ab',
           'job_id': 'ice-cap-packet', 'owner_host': 'owner.example'}
CENSUS = {'contract': recovery.STRANDED_CONTRACT, 'token': REQUEST['token'],
          'start_event': 41, 'attempt_id': REQUEST['attempt_id'], 'host': 'owner.example',
          'census': [{'pgid': 4321, 'stopped': True,
                      'evidence': 'owned process-group census: no live members'}]}


class DriverTests(unittest.TestCase):
    def test_the_release_uses_the_census_taken_on_the_owning_host(self):
        calls = []

        def fake_ssh(host, argv, *, input=None, text=True, timeout=300, check=True):
            calls.append((host, argv, input))
            payload = (REQUEST if 'stranded-request' in argv
                       else {'token': REQUEST['token'], 'released': True})
            return SimpleNamespace(stdout=json.dumps(payload))

        with patch.object(driver, 'ssh_command', fake_ssh), \
                patch.object(recovery, 'census_observation', return_value=CENSUS) as census:
            out = io.StringIO()
            with redirect_stdout(out), patch('sys.argv', [
                    'driver', '--ssh', 'ralph', '--executor', '/dep', '--database', '/dep/s.sqlite',
                    '--token', REQUEST['token'], '--reason', 'reclaim capacity',
                    '--state-dir', '/lanes/one']):
                driver.main()
        census.assert_called_once_with(REQUEST, [Path('/lanes/one')])
        # The owner's census is uploaded, and the release names that exact file.
        uploaded = [c for c in calls if c[2] is not None][0]
        self.assertEqual(json.loads(uploaded[2]), CENSUS)
        release = [c for c in calls if 'recover-stranded' in c[1]][0]
        self.assertIn('--proof', release[1])
        self.assertEqual(json.loads(out.getvalue())['token'], REQUEST['token'])

    def test_a_blank_reason_is_refused_before_asking_the_staging_host(self):
        with patch.object(driver, 'ssh_command', side_effect=AssertionError('must not ask')):
            with self.assertRaisesRegex(ValueError, 'bounded reason'):
                with patch('sys.argv', ['driver', '--ssh', 'ralph', '--executor', '/dep',
                                        '--database', '/dep/s.sqlite', '--token', 'x',
                                        '--reason', '  ', '--state-dir', '/lanes/one']):
                    driver.main()

    def test_an_unnamed_host_is_refused(self):
        with self.assertRaisesRegex(ValueError, 'named SSH staging host'):
            driver.checked_host('bad host;rm -rf /')


if __name__ == '__main__':
    unittest.main()
