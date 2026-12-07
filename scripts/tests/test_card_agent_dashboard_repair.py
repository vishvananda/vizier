import tempfile
import unittest
from pathlib import Path
from card_agent_dashboard_repair import read
import card_agent_repair_watch_store as store


class RepairProjectionTests(unittest.TestCase):
    def test_projection_waiting_and_progress(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory)
            db = store.connect(path/'repair.sqlite')
            with db:
                store.observe(db, {'failures':[{'scope':'lane:B','reason':'blocked'}], 'progress':{}})
                turn = store.begin(db, store.pending(db), path/'turns'/'1')
            self.assertEqual(read(path)['status'], 'working')
            with db:
                store.finish(db, turn)
            result = read(path)
            self.assertEqual(result['status'], 'waiting to retry / verify')
            self.assertNotIn('directory', result['turn'])
            self.assertNotIn('payload', result['incidents'][0])
            db.close()

    def test_an_incident_that_is_no_longer_observed_is_counted_not_listed(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory)
            db = store.connect(path/'repair.sqlite')
            with db:
                store.observe(db, {'failures':[{'scope':'optimistic:packet:old','reason':'staging packet review-failed'},
                                               {'scope':'optimistic:driver','reason':'driver requires repair'}], 'progress':{}})
                store.observe(db, {'failures':[{'scope':'optimistic:driver','reason':'driver requires repair'}], 'progress':{}})
            result = read(path)
            self.assertEqual([i['scope'] for i in result['incidents']], ['optimistic:driver'])
            self.assertEqual(result['cleared_incidents'], 1)
            db.close()

    def test_projection_names_the_configured_supervisor_model(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory)
            db = store.connect(path/'repair.sqlite')
            self.assertEqual(read(path)['model'], 'GPT-6 Astra / low')
            with db:
                store.set_setting(db, 'execution', {'backend': 'claude', 'model': 'claude-opus-5',
                                                    'reasoning_effort': 'xhigh'})
            self.assertEqual(read(path)['model'], 'Claude Opus 5 / xhigh')
            db.close()

    def test_missing_state(self):
        self.assertEqual(read(None)['status'], 'not configured')
        self.assertEqual(read(Path('/nonexistent-repair-state'))['status'], 'unavailable')
