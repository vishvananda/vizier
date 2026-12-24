"""The bench boards' recorded keys move with the supported pack alone; a key change stays a failure."""

import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import bench_board_keys as bench
import supported_pack

NAMES = ("t21", "wide")
BASE_PACK = b"\x00\xffbase pack\r\n"
GROWN_PACK = BASE_PACK + b"\xf0added card\n"


def keys(seed):
    import hashlib
    return {name: hashlib.sha256(f"{seed}{name}".encode()).hexdigest() for name in NAMES}


class BenchBoardKeysTests(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.repo = Path(temporary.name)
        self.git("init", "-q", "-b", "main")
        self.base_keys = keys("1")
        self.write_pack(BASE_PACK)
        self.write(bench.FIXTURE, bench.render(self.base_keys))
        self.git("add", "-A")
        self.git("commit", "-qm", "base")
        self.base = self.git("rev-parse", "HEAD")

    def git(self, *arguments):
        return subprocess.run(("git", "-c", "user.name=T", "-c", "user.email=t@example.test", *arguments),
                              cwd=self.repo, check=True, capture_output=True, text=True).stdout.strip()

    def write(self, path, text):
        (self.repo / path).parent.mkdir(parents=True, exist_ok=True)
        (self.repo / path).write_text(text)

    def write_pack(self, data):
        artifact = self.repo / supported_pack.ARTIFACT
        artifact.parent.mkdir(parents=True, exist_ok=True)
        artifact.write_bytes(data)

    def measured(self, by_pack):
        """A stand-in engine that reads the exact artifact bytes."""
        def measure(root, pack):
            data = (Path(pack) if pack else root / supported_pack.ARTIFACT).read_bytes()
            return by_pack[data]
        return measure

    def test_unchanged_keys_leave_the_record_alone(self):
        record = bench.refresh(self.repo, self.base, measured=self.measured({BASE_PACK: self.base_keys}))
        self.assertEqual(record, {"status": "unchanged", "keys": self.base_keys})
        self.assertIn("unchanged", bench.summary(record))

    def test_a_grown_pack_refreshes_the_record_with_a_justified_account(self):
        self.write_pack(GROWN_PACK)
        grown = keys("2")
        record = bench.refresh(self.repo, self.base, measured=self.measured(
            {BASE_PACK: self.base_keys, GROWN_PACK: grown}))
        self.assertEqual(record["status"], "refreshed")
        self.assertEqual(sorted(record["moved"]), sorted(NAMES))
        self.assertEqual(record["moved"]["t21"], {"before": self.base_keys["t21"], "after": grown["t21"]})
        self.assertNotEqual(record["pack_sha256"]["base"], record["pack_sha256"]["current"])
        self.assertEqual((self.repo / bench.FIXTURE).read_text(), bench.render(grown))
        self.assertIn("refreshed 2 boards", bench.summary(record))
        # Run again: nothing to do, and the record already says so.
        self.assertEqual(bench.refresh(self.repo, self.base, measured=self.measured(
            {BASE_PACK: self.base_keys, GROWN_PACK: grown}))["status"], "unchanged")

    def test_a_key_that_moves_for_the_targets_pack_is_refused(self):
        self.write_pack(GROWN_PACK)
        changed_code = {BASE_PACK: keys("3"), GROWN_PACK: keys("4")}
        with self.assertRaisesRegex(ValueError, "moved for the target's pack as well") as caught:
            bench.refresh(self.repo, self.base, measured=self.measured(changed_code))
        self.assertIn("--record", str(caught.exception))
        self.assertEqual((self.repo / bench.FIXTURE).read_text(), bench.render(self.base_keys))
        # The same code with the same pack: the pack did not move, so only the code can have.
        self.write_pack(BASE_PACK)
        with self.assertRaisesRegex(ValueError, "moved for the target's pack as well"):
            bench.refresh(self.repo, self.base, measured=self.measured({BASE_PACK: keys("3")}))

    def test_a_target_without_a_record_cannot_justify_a_refresh(self):
        self.git("rm", "-q", bench.FIXTURE)
        self.git("commit", "-qm", "no record")
        older = self.git("rev-parse", "HEAD")
        self.write(bench.FIXTURE, bench.render(self.base_keys))
        with self.assertRaisesRegex(ValueError, "no recorded keys"):
            bench.refresh(self.repo, older, measured=self.measured({BASE_PACK: keys("2")}))

    def test_narrow_predicts_the_refreshs_verdict_from_the_targets_pack(self):
        """Publication's refresh runs after normalization grew the pack; narrow asks its question of the target's pack."""
        grown = keys("2")
        record = bench.predict(self.repo, self.base, measured=self.measured({BASE_PACK: self.base_keys, GROWN_PACK: grown}))
        self.assertEqual(record["status"], "rerecorded")
        self.assertNotIn("finding", record)
        self.assertIn("publication preparation re-records", record["message"])
        changed = {**self.base_keys, "t21": keys("3")["t21"]}
        record = bench.predict(self.repo, self.base, measured=self.measured({BASE_PACK: changed}))
        self.assertEqual((record["status"], list(record["moved_for_target_pack"])), ("refused", ["t21"]))
        finding = record["finding"]
        self.assertEqual((finding["check"], finding["command"]), ("bench-board-keys", bench.RECORD_COMMAND))
        self.assertIn("changed what the key reads", finding["message"])
        self.assertIn("(t21)", finding["message"])
        self.assertIn(bench.RECORD_COMMAND, finding["message"])
        self.git("rm", "-q", bench.FIXTURE)
        self.git("commit", "-qm", "no record")
        record = bench.predict(self.repo, self.git("rev-parse", "HEAD"), measured=self.measured({}))
        self.assertEqual(record["status"], "unpredicted")

    def test_the_record_is_one_key_per_board(self):
        for text in ("", "t21 abc\n", "t21 " + "a" * 64 + "\nt21 " + "b" * 64 + "\n"):
            with self.assertRaises(ValueError):
                bench.parse(text, "x")
        self.assertEqual(bench.parse("wide " + "0" * 64 + "\n", "x"), {"wide": "0" * 64})

    def test_the_publication_report_carries_a_refresh_into_the_normalization_step(self):
        import card_agent_optimistic_execution as execution
        from unittest import mock
        directory = self.repo / "evidence"
        directory.mkdir()
        (directory / "publication-preparation.json").write_text(json.dumps(
            {"bench_board_keys": {"status": "refreshed", "moved": {"t21": {"before": "a", "after": "b"}}}}))
        steps = []
        with mock.patch.object(execution, "module") as module, \
                mock.patch.object(execution, "bounded_run"), \
                mock.patch.object(execution.staging, "git", return_value="deadbeef"), \
                mock.patch.object(execution.timing, "span") as span, \
                mock.patch.object(execution, "verification_environment", return_value={}):
            span.return_value.__enter__ = lambda *_: {}
            span.return_value.__exit__ = lambda *_: False
            steps = execution.run_normalization([("publish",)], self.repo, directory)
        self.assertEqual(steps[0]["bench_board_keys"]["moved"]["t21"], {"before": "a", "after": "b"})
        module.return_value.commit_changes.assert_called_once()

    def test_the_current_profile_gate_reads_only_the_record_publication_rewrites(self):
        # Batch 39b3bb68: a pack-selected second record left this one stale, so
        # every later batch's refresh compared the target's pack with old keys.
        import re
        source = Path(__file__).resolve().parents[2] / "crates" / "vizier-magic" / "src"
        profile = int(re.search(r"pub const MTG_STATE_HASH_PROFILE: u32 = (\d+);",
                                (source / "state" / "topology.rs").read_text()).group(1))
        owner = (source / "state" / "hash_key.rs").read_text()
        self.assertIn('#[path = "hash_key_tests.rs"]', owner)
        self.assertIn("mod tests;", owner)
        gate = (source / "state" / "hash_key_tests.rs").read_text()
        body = gate[gate.index("fn the_bench_boards_keys_are_what_they_were"):]
        match = body[body.index("match super::super::MTG_STATE_HASH_PROFILE"):body.index("};")]
        arms = match.split("{", 1)[1]
        # rustfmt wraps a long profile list with a block body. Read the whole
        # arm while still requiring the current profile's sole unconditional
        # reference to the publication record, without any pack-dependent path.
        current = []
        for head, value in re.findall(r"(?:^|,)\s*([\d\s|.=]+)\s*=>\s*(\{[^}]*\}|[^,\n]*)", arms):
            for pattern in head.split("|"):
                bounds = [int(number) for number in re.findall(r"\d+", pattern)]
                if bounds[0] <= profile <= bounds[-1]:
                    current.append((head.strip(), value.strip()))
                    break
        self.assertEqual(len(current), 1, current)
        self.assertRegex(current[0][1], r"^(?:BENCH_BOARD_KEYS|\{\s*BENCH_BOARD_KEYS\s*\})$")
        self.assertNotIn(" if ", current[0][0])
        self.assertIn(bench.FIXTURE, body)


if __name__ == "__main__":
    unittest.main()
