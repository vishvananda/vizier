from contextlib import closing
from pathlib import Path
from types import SimpleNamespace
import unittest
from unittest.mock import patch

import card_agent_lane_drain as drain
import card_agent_lane_continuation as continuation
import card_agent_lane_packet_policy as policy
import card_agent_lane_publication as publication
import card_agent_lanes as lanes
import card_agent_store as store
from card_agent_lane_runner import Parent
import test_card_agent_lanes as fixtures


class LaneDrainTests(unittest.TestCase):
    setUp=fixtures.LaneStateTests.setUp
    create=fixtures.LaneStateTests.create
    assign=fixtures.LaneStateTests.assign
    ready=fixtures.LaneStateTests.ready
    snapshot=fixtures.LaneStateTests.snapshot

    def request(self, lane_id='A', generation=1, authority=fixtures.AUTHORITY, reason='Finish current work; switch intake'):
        return drain.request(self.database,lane_id,generation,authority,reason)

    def test_request_is_idempotent_and_preserves_active_work_and_claims(self):
        self.create()
        self.assign()
        with self.db:
            self.db.execute("UPDATE jobs SET status='leased',worker='useful-worker' WHERE id='job-a'")
        before=self.snapshot(('jobs','claims','pipeline_lanes','queue_control'))
        first=self.request()
        self.assertEqual(self.request(),first)
        self.assertEqual(self.snapshot(tuple(before)),before)
        self.assertEqual(self.db.execute('SELECT COUNT(*) FROM events WHERE event_type=?',(drain.EVENT,)).fetchone()[0],1)
        self.assertEqual(lanes.require_lane(self.db,'A',1,fixtures.AUTHORITY)['generation'],1)

    def test_wrong_authority_stale_generation_and_changed_boundary_fail_closed(self):
        self.create()
        for args in ({'generation':2},{'authority':'wrong'}):
            with self.assertRaises(ValueError):
                self.request(**args)
        self.request()
        with self.assertRaisesRegex(ValueError,'different retained'):
            self.request(reason='Reset allowance')
        with self.assertRaisesRegex(ValueError,'existing coordinator'):
            drain.request(self.database.parent/'missing.sqlite','A',1,fixtures.AUTHORITY,'stop')

    def test_paused_current_lane_can_record_drain_then_resume_repair(self):
        self.create()
        lanes.pause_lane(self.db,'A',1,'transient capacity',fixtures.AUTHORITY)
        self.request()
        lanes.resume_lane(self.db,'A',1,fixtures.AUTHORITY)
        self.assertFalse(lanes.require_lane(self.db,'A',1,fixtures.AUTHORITY)['pause_reason'])

    def test_parent_and_policy_hold_next_generation_without_source_discovery(self):
        self.create()
        self.request()
        saved=lanes.lane(self.db,'A')
        parent=SimpleNamespace(database=self.database,authority=fixtures.AUTHORITY)
        with patch.object(policy,'active',side_effect=AssertionError('must not prepare next intake')):
            self.assertEqual(Parent.next_cohort(parent,saved)['status'],'held')
            self.assertEqual(policy.tick(self.database,lane_id='A',generation=1,authority=fixtures.AUTHORITY)['status'],'held')
        with patch.object(continuation,'settled',side_effect=AssertionError('must not discover')):
            self.assertEqual(continuation.advance(self.database,'A',1,fixtures.AUTHORITY,Path('/unused'))['status'],'held')

    def test_current_publication_allowed_but_base_advance_blocked(self):
        self.create()
        build=self.ready()
        self.request()
        # Existing readiness and publisher acquisition stay authorized.
        publication.mark_ready(self.db,'A',1,build,fixtures.AUTHORITY)
        token=publication.acquire_publisher(self.db,'A',1,fixtures.AUTHORITY,'publisher',fixtures.BASE)
        self.assertIsNotNone(token)
        before=lanes.lane(self.db,'A')
        with self.assertRaisesRegex(ValueError,'intake stopped'):
            publication.advance_base(self.db,'A',1,fixtures.DELIVERY,fixtures.SOURCES,fixtures.AUTHORITY)
        self.assertEqual(lanes.lane(self.db,'A'),before)

    def test_direct_next_generation_admission_rolls_back_all_mutations(self):
        self.create()
        self.create('B')
        self.request()
        fixtures.seed_job(self.db,'new-card')
        before=self.snapshot(('pipeline_lanes','jobs','claims','lane_jobs'))
        with self.assertRaisesRegex(ValueError,'intake stopped'):
            with self.db:
                self.db.execute("UPDATE pipeline_lanes SET generation=2 WHERE id='A'")
                lanes.assign_jobs(self.db,'A',2,['new-card'],fixtures.AUTHORITY)
        self.assertEqual(self.snapshot(tuple(before)),before)
        self.assertIsNone(drain.held(self.db,'B',1,fixtures.AUTHORITY))
        lanes.assign_jobs(self.db,'B',1,['new-card'],fixtures.AUTHORITY)


if __name__=='__main__':
    unittest.main()
