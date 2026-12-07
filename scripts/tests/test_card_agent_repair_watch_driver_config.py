"""A stale `max_workers` is config drift, not a driver failure.

`optimistic:driver` parked repeatedly because an operator raised or lowered the
driver's worker count without updating the supervisor's copy, and the exact
config comparison reported that as "dead, stale, mismatched, in progress or
degraded". A parked scope cannot report the real driver failure it exists to
catch, so the identity fields still have to match exactly while the scheduling
knob only surfaces as drift.
"""

import json
from pathlib import Path
import sqlite3
import tempfile
import time
import unittest
from unittest.mock import patch

import card_agent_repair_watch_read as reader


LIVE = {'boot': 'boot-id', 'host': 'driver-host', 'pid': 4321, 'start': '99'}


class DriverConfigDriftTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)
        self.database = self.root / 'staging.sqlite'
        sqlite3.connect(self.database).close()
        self.config = {
            'database': str(self.database), 'worktree': str(self.root),
            'executor_commit': 'a' * 40, 'owner': 'staging-owner',
            'driver': {'state_dir': str(self.root), 'legacy': str(self.root / 'legacy.sqlite'),
                       'owner_prefix': 'canary', 'max_workers': 3, 'interval_seconds': 30},
        }
        self.expected = {**self.config['driver'],
                         **{k: self.config[k] for k in ('database', 'worktree', 'executor_commit')}}

    def write(self, **overrides):
        report = {
            'contract': 'card-optimistic-driver-v1', 'config': dict(self.expected),
            'completed_at': time.time(), 'process': dict(LIVE), 'sequence': 7, 'managed': [],
            'operations': {'campaign': {'ok': True, 'result': {'status': 'held'}},
                           'dispatch': {'ok': True, 'result': {'status': 'ticked', 'held_count': 0}}},
        }
        report.update(overrides)
        (self.root / 'driver.json').write_text(json.dumps(report))

    def snapshot(self):
        with sqlite3.connect(self.database) as db:
            db.row_factory = sqlite3.Row
            with patch.object(reader, 'dispatch_worker_live', return_value=True):
                return reader.driver_snapshot(db, self.config)

    def test_a_scheduling_knob_set_on_the_driver_alone_is_not_a_mismatch(self):
        """max_workers set on the driver alone read as a dead driver for hours on 2026-09-21."""
        from card_agent_repair_watch_read import driver_identity_matches, DRIVER_SCHEDULING_KNOBS
        expected = {**self.expected}
        self.assertTrue(driver_identity_matches({**expected}, expected))
        for knob, value in (('max_workers', 99), ('admit_cohorts', False), ('class_admission', False)):
            self.assertIn(knob, DRIVER_SCHEDULING_KNOBS)
            self.assertTrue(driver_identity_matches({**expected, knob: value}, expected), knob)
            self.assertTrue(driver_identity_matches(expected, {**expected, knob: value}), knob)
        # A field that names which driver reported still has to match exactly.
        self.assertFalse(driver_identity_matches({**expected, 'owner_prefix': 'optimistic-canary-other'}, expected))
        self.assertFalse(driver_identity_matches({**expected, 'unexpected': 1}, expected))
        from card_agent_repair_watch_read import driver_config_drift
        # Reporting drift must not raise for a knob this copy never carried.
        drift = driver_config_drift({**expected, 'admit_cohorts': False}, expected)
        self.assertEqual(drift, {'admit_cohorts': {'expected': True, 'driver': False}})
        self.assertEqual(driver_config_drift({**expected, 'admit_cohorts': False},
                                             {**expected, 'admit_cohorts': False}), {})

    def test_matching_config_is_healthy_with_no_drift(self):
        self.write()
        value = self.snapshot()
        self.assertEqual(value['status'], 'healthy')
        self.assertNotIn('config_drift', value)

    def test_drifted_max_workers_stays_healthy_and_reports_the_drift(self):
        self.write(config={**self.expected, 'max_workers': 4})
        value = self.snapshot()
        self.assertEqual(value['status'], 'healthy')
        self.assertEqual(value['config_drift'],
                         {'max_workers': {'expected': 3, 'driver': 4}})

    def test_optional_cohort_admission_hold_reports_drift_without_breaking_the_probe(self):
        self.write(config={**self.expected, 'admit_cohorts': False})
        value = self.snapshot()
        self.assertEqual(value['status'], 'healthy')
        self.assertEqual(value['config_drift'],
                         {'admit_cohorts': {'expected': True, 'driver': False}})

        self.config['driver']['admit_cohorts'] = False
        self.write(config=dict(self.expected))
        value = self.snapshot()
        self.assertEqual(value['status'], 'healthy')
        self.assertEqual(value['config_drift'],
                         {'admit_cohorts': {'expected': False, 'driver': True}})

    def test_a_different_executor_pin_is_still_a_failure(self):
        self.write(config={**self.expected, 'executor_commit': 'b' * 40})
        self.assertEqual(self.snapshot()['status'], 'repair-required')

    def test_a_different_database_is_still_a_failure(self):
        self.write(config={**self.expected, 'database': str(self.root / 'other.sqlite')})
        self.assertEqual(self.snapshot()['status'], 'repair-required')

    def test_a_different_tick_interval_is_still_a_failure(self):
        # This read measures staleness against it, so it is not a free knob.
        self.write(config={**self.expected, 'interval_seconds': 5})
        self.assertEqual(self.snapshot()['status'], 'repair-required')

    def test_an_extra_or_missing_config_key_is_still_a_failure(self):
        for config in ({**self.expected, 'surprise': 1},
                       {k: v for k, v in self.expected.items() if k != 'owner_prefix'}):
            with self.subTest(config=sorted(config)):
                self.write(config=config)
                self.assertEqual(self.snapshot()['status'], 'repair-required')

    def test_a_dead_driver_is_still_a_failure_while_max_workers_drifts(self):
        self.write(config={**self.expected, 'max_workers': 4},
                   completed_at=time.time() - 10_000)
        self.assertEqual(self.snapshot()['status'], 'repair-required')

    def test_in_progress_start_tolerates_the_drift_too(self):
        self.write(config={**self.expected, 'max_workers': 4},
                   completed_at=None, started_at=time.time())
        value = self.snapshot()
        self.assertEqual(value['status'], 'starting')
        self.assertEqual(value['config_drift'],
                         {'max_workers': {'expected': 3, 'driver': 4}})


if __name__ == '__main__':
    unittest.main()
