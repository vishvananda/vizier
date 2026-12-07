from contextlib import redirect_stderr
import fcntl
import io
import os
from pathlib import Path
import tempfile
import time
import tomllib
import unittest
from unittest import mock

import card_agent_cache_cleanup as cleanup
import card_agent_resources as resources
from card_agent_process import OperationalFailure


class CacheCleanupTests(unittest.TestCase):
    def slot(self, root, name="slot-01"):
        slot = root / name
        slot.mkdir()
        (slot / "slot.lock").touch()
        with cleanup.record_slot_use(slot):
            pass
        old = time.time() - 4 * 60 * 60 - 10
        os.utime(slot / cleanup.MARKER, (old, old))
        for profile in (*cleanup.PROFILES, "release"):
            target = slot / "worktree" / "target" / profile
            target.mkdir(parents=True)
            (target / "binary").write_text("rebuildable")
        (slot / "worktree" / "source.rs").write_text("source")
        (slot / "verification.json").write_text("evidence")
        return slot

    def reclaim(self, root):
        return cleanup.reclaim((root,), root.stat().st_dev, lambda: False)

    def test_removes_only_rebuildable_profiles_and_keeps_evidence(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory).resolve()
            slot = self.slot(root)
            report = self.reclaim(root)
            self.assertEqual(len(report["removed"]), len(cleanup.PROFILES))
            self.assertFalse((slot / "worktree/target/fast").exists())
            self.assertTrue((slot / "worktree/target/release/binary").is_file())
            self.assertTrue((slot / "worktree/source.rs").is_file())
            self.assertTrue((slot / "verification.json").is_file())
            self.assertTrue((slot / "slot.lock").is_file())

    def test_active_and_unregistered_slots_are_kept_but_recent_idle_cache_is_reclaimed(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory).resolve()
            active, recent, unknown = [self.slot(root, f"slot-{n:02}") for n in range(1, 4)]
            (recent / cleanup.MARKER).touch()
            (unknown / cleanup.MARKER).unlink()
            with (active / "slot.lock").open("r+") as lock:
                fcntl.flock(lock, fcntl.LOCK_EX)
                report = self.reclaim(root)
            self.assertEqual(report["removed"], [str(recent / "worktree/target" / p) for p in cleanup.PROFILES])
            self.assertEqual(report["skipped"], [str(active)])
            self.assertTrue((unknown / "worktree/target/debug/binary").is_file())
            self.assertTrue((unknown / "worktree/target/fast/binary").is_file())
            self.assertTrue((active / "worktree/target/fast/binary").is_file())

    def test_symlinks_and_different_filesystems_are_kept(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory).resolve()
            slot = self.slot(root)
            target = slot / "worktree/target"
            target.rename(slot / "outside")
            target.symlink_to(slot / "outside", target_is_directory=True)
            self.assertEqual(self.reclaim(root)["removed"], [])
            target.unlink()
            (slot / "outside").rename(target)
            report = cleanup.reclaim((root,), root.stat().st_dev + 1, lambda: False)
            self.assertEqual(report["removed"], [])
            outside = root / "outside-slot"
            slot.rename(outside)
            (root / "slot-02").symlink_to(outside, target_is_directory=True)
            self.assertEqual(self.reclaim(root)["removed"], [])

    def test_stops_after_enough_space_or_two_slots(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory).resolve()
            slots = [self.slot(root, f"slot-{n:02}") for n in range(1, 4)]
            report = cleanup.reclaim((root,), root.stat().st_dev,
                                     lambda: not (slots[0] / "worktree/target/debug").exists())
            self.assertEqual(len(report["removed"]), 1)
            report = self.reclaim(root)
            self.assertEqual(len(report["removed"]), 2 * len(cleanup.PROFILES) - 1)
            self.assertTrue((slots[2] / "worktree/target/debug").is_dir())

    def test_fast_is_the_registered_regenerable_dev_profile(self):
        manifest = Path(__file__).resolve().parents[2] / "Cargo.toml"
        config = tomllib.loads(manifest.read_text())
        self.assertEqual(config["profile"]["fast"]["inherits"], "dev")
        self.assertIn("fast", cleanup.PROFILES)
        self.assertNotIn("release", cleanup.PROFILES)
        self.assertNotIn("dev-debug", cleanup.PROFILES)

    def test_fast_profile_symlink_cannot_remove_its_target(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory).resolve()
            slot = self.slot(root)
            fast = slot / "worktree/target/fast"
            retained = root / "other-project-fast"
            fast.rename(retained)
            fast.symlink_to(retained, target_is_directory=True)
            report = self.reclaim(root)
            self.assertNotIn(str(fast), report["removed"])
            self.assertTrue((retained / "binary").is_file())
            self.assertTrue(fast.is_symlink())

    def test_invalid_marker_and_symlinked_lock_keep_fast_cache(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory).resolve()
            slot = self.slot(root)
            marker = slot / cleanup.MARKER
            original = marker.read_text()
            for value in ('{}', '{"contract":"other-cache","slot":"wrong"}', ' ' * 4097):
                marker.write_text(value)
                self.assertEqual(self.reclaim(root)["removed"], [])
                self.assertTrue((slot / "worktree/target/fast/binary").is_file())
            marker.write_text(original)
            lock = slot / "slot.lock"
            retained_lock = root / "other-project.lock"
            lock.rename(retained_lock)
            lock.symlink_to(retained_lock)
            report = self.reclaim(root)
            self.assertEqual(report["removed"], [])
            self.assertTrue(report["errors"])
            self.assertTrue((slot / "worktree/target/fast/binary").is_file())

    def test_residual_fast_cache_restores_capacity_after_debug_was_removed(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory).resolve()
            slot = self.slot(root)
            debug = slot / "worktree/target/debug"
            (debug / "binary").unlink()
            debug.rmdir()
            fast = slot / "worktree/target/fast"
            def usage(_):
                return mock.Mock(free=int((7.9 if fast.exists() else 8.4) * resources.GIB))
            with mock.patch.dict(os.environ, {}, clear=True), \
                    mock.patch.object(resources.shutil, "disk_usage", side_effect=usage), \
                    redirect_stderr(io.StringIO()):
                report = resources.require_capacity(root, cache_roots=(root,))
            self.assertEqual(report[0]["cleanup"]["removed"], [str(fast)])
            self.assertTrue((slot / "worktree/target/release/binary").is_file())
            self.assertTrue((slot / "verification.json").is_file())

    def test_use_marks_slot_recent_even_when_validation_fails(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory).resolve()
            slot = self.slot(root)
            old = (slot / cleanup.MARKER).stat().st_mtime
            with self.assertRaisesRegex(ValueError, "failed"):
                with cleanup.record_slot_use(slot):
                    raise ValueError("failed")
            self.assertGreater((slot / cleanup.MARKER).stat().st_mtime, old)

    def test_recently_released_slots_are_evicted_oldest_first(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory).resolve()
            newest, oldest = self.slot(root), self.slot(root, "slot-02")
            stamp = time.time()
            os.utime(oldest / cleanup.MARKER, (stamp - 60, stamp - 60))
            os.utime(newest / cleanup.MARKER, (stamp, stamp))
            debug = oldest / "worktree/target/debug"
            report = cleanup.reclaim((root,), root.stat().st_dev, lambda: not debug.exists())
            self.assertEqual(report["removed"], [str(debug)])
            self.assertTrue((newest / "worktree/target/debug/binary").is_file())

    def test_capacity_retries_after_real_cleanup_and_records_it(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory).resolve()
            slot = self.slot(root)
            debug = slot / "worktree/target/debug"
            def usage(_):
                return mock.Mock(free=(7 if debug.exists() else 12) * resources.GIB)
            with mock.patch.dict(os.environ, {"VIZIER_CARD_CACHE_ROOTS": str(root)}, clear=True), \
                    mock.patch.object(resources.shutil, "disk_usage", side_effect=usage), \
                    redirect_stderr(io.StringIO()) as log:
                report = resources.require_capacity(root, startup=True)
            self.assertEqual(report[0]["cleanup"]["removed"], [str(debug)])
            self.assertIn("capacity-cleanup-retry", log.getvalue())

    def test_cleanup_error_still_rechecks_then_fails_without_a_loop(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory).resolve()
            self.slot(root)
            with mock.patch.dict(os.environ, {}, clear=True), \
                    mock.patch.object(resources.shutil, "disk_usage", return_value=mock.Mock(free=0)), \
                    mock.patch.object(cleanup.shutil, "rmtree", side_effect=OSError("denied")) as remove, \
                    redirect_stderr(io.StringIO()) as log:
                with self.assertRaisesRegex(OperationalFailure, "after cache cleanup/retry"):
                    resources.require_capacity(root, cache_roots=(root,))
            remove.assert_called_once()
            self.assertIn("denied", log.getvalue())


if __name__ == "__main__":
    unittest.main()
