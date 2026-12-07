"""Opt-in disposable Linux user-unit smoke. Never touches pipeline services/DBs.

VIZIER_SYSTEMD_RECOVERY_SMOKE=1 PYTHONPATH=scripts:scripts/tests python3 -m unittest
test_card_agent_optimistic_systemd_live -v
"""

import os
import subprocess
import sys
import time
import unittest
import uuid

import card_agent_optimistic_dispatch as dispatch
import card_agent_optimistic_dispatch_recovery as recovery
import card_agent_optimistic_systemd as systemd


@unittest.skipUnless(sys.platform.startswith('linux') and os.environ.get('VIZIER_SYSTEMD_RECOVERY_SMOKE')=='1',
                     'explicit opt-in disposable systemd-user units required')
class LiveSystemdTests(unittest.TestCase):
    def test_independent_worker_survives_driver_then_has_checked_empty_cgroup(self):
        token=uuid.uuid4().hex
        unit='vizier-optimistic-editor-'+token+'.service'
        driver='vizier-optimistic-driver-smoke-'+token+'.service'
        argv=[sys.executable,'-c','import time; time.sleep(120)']
        intent={'token':token,'unit':unit,'argv':argv}
        policy=['--property=Type=exec','--property=KillMode=control-group','--property=Delegate=no',
                '--property=Restart=no','--property=CollectMode=inactive']
        worker=['systemd-run','--user','--quiet','--unit='+unit,*policy,'--',*argv]
        code='import subprocess,time; subprocess.run('+repr(worker)+',check=True); time.sleep(120)'
        def control(*args,check=True):
            return subprocess.run(['systemctl','--user',*args],capture_output=True,text=True,check=check,timeout=15)
        def wait_for(predicate):
            deadline=time.monotonic()+15
            while time.monotonic()<deadline:
                if predicate():
                    return
                time.sleep(0.1)
            self.fail('disposable unit did not reach expected state')
        try:
            subprocess.run(['systemd-run','--user','--quiet','--unit='+driver,*policy,'--',sys.executable,'-c',code],
                           capture_output=True,text=True,check=True,timeout=15)
            wait_for(lambda: control('show',unit,'--property=MainPID','--value',check=False).stdout.strip() not in {'','0'})
            pid=int(control('show',unit,'--property=MainPID','--value').stdout.strip())
            registered={'process':dispatch.process_identity(pid),'systemd':dispatch.systemd_identity(intent,pid)}
            control('stop',driver)
            self.assertEqual(dispatch.process_identity(pid),registered['process'])
            self.assertEqual(systemd.properties(unit)['ActiveState'],'active')
            with self.assertRaises(ValueError):
                recovery.unit_quiescence(intent,registered)
            control('kill','--kill-whom=all','--signal=SIGKILL',unit)
            wait_for(lambda: systemd.properties(unit)['ActiveState']=='failed')
            proof=recovery.unit_quiescence(intent,registered)
            self.assertEqual(proof['systemd']['LoadState'],'loaded')
            self.assertEqual(proof['systemd']['InvocationID'],registered['systemd']['invocation_id'])
            self.assertIn(proof['cgroup']['state'],{'empty','removed'})
            self.assertTrue(proof['worker']['stopped'])
        finally:
            # Explicit unique disposable units only; retained real services are
            # neither matched by patterns nor inspected/mutated by this test.
            control('stop',driver,unit,check=False)
            control('reset-failed',driver,unit,check=False)
