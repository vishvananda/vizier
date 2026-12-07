"""The executor merges what merges mechanically and hands the model only a real clash."""

from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import card_agent_integrator_premerge as premerge

EVIDENCE = "fixtures/cardpacks/sets/ICE-playtest.evidence"
MODULES = "crates/game/mod.rs"
PARSER = "crates/compiler/static.rs"
HEADER = "vizier-evidence-v0\n"


def row(letter, face="-", ability="-", kind="import"):
    return f"{letter * 8}-{letter * 4}-4{letter * 3}-8{letter * 3}-{letter * 12}|{face}|{ability}|{kind}|{letter * 64}\n"


class PremergeTests(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.repo = Path(temporary.name)
        self.git("init", "-q", "-b", "main")
        self.base = self.commit({EVIDENCE: HEADER + row("a"), MODULES: "mod alpha;\nmod omega;\n",
                                 PARSER: "fn parse() {\n    old()\n}\n", "crates/quiet.rs": "\n"})
        self.quiet = self.branch("quiet", {"crates/quiet_packet.rs": "quiet\n"})
        self.lists = self.branch("lists", {EVIDENCE: HEADER + row("a") + row("e"), MODULES: "mod alpha;\nmod omega;\nmod lists;\n"})
        self.clash = self.branch("clash", {PARSER: "fn parse() {\n    clash()\n}\n"})
        self.late = self.branch("late", {"crates/late.rs": "late\n"})
        # Main moved under all of them, at the same insertion points and in the parser.
        self.commit({EVIDENCE: HEADER + row("a") + row("c"), MODULES: "mod alpha;\nmod omega;\nmod main_only;\n",
                     PARSER: "fn parse() {\n    main()\n}\n"})

    def git(self, *arguments):
        return subprocess.run(("git", "-c", "user.name=T", "-c", "user.email=t@example.test", *arguments),
                              cwd=self.repo, check=False, capture_output=True, text=True).stdout.strip()

    def commit(self, files):
        for name, text in files.items():
            (self.repo / name).parent.mkdir(parents=True, exist_ok=True)
            (self.repo / name).write_text(text)
        self.git("add", "-A")
        self.git("commit", "-qm", "change")
        return self.git("rev-parse", "HEAD")

    def branch(self, name, files):
        self.git("checkout", "-q", "-b", name, self.base)
        commit = self.commit(files)
        self.git("checkout", "-q", "main")
        return commit

    def test_a_retargeted_proposal_merged_first_carries_its_candidates(self):
        # A retarget merges the batch's prior proposal onto the newer main, then its candidates, which it holds.
        self.git("checkout", "-q", "-b", "proposal", self.base)
        self.git("merge", "-q", "--no-ff", "-m", "integrate", self.lists)
        proposal = self.git("rev-parse", "HEAD")
        self.git("checkout", "-q", "main")
        report = premerge.premerge(self.repo, [proposal, self.lists], {proposal: "proposal", self.lists: "lists"})
        self.assertEqual([entry["candidate"] for entry in report["merged"]], ["proposal"])
        self.assertEqual(report["merged"][0]["evidence_rows_unioned"], {EVIDENCE: 1})
        self.assertEqual((report["already"], report["in_progress"], report["pending"]), (["lists"], None, []))
        self.assertTrue(premerge.merged(self.repo, self.lists))
        self.assertEqual((self.repo / EVIDENCE).read_text(), HEADER + row("a") + row("c") + row("e"))

    def test_mechanical_merges_are_committed_and_the_first_real_clash_is_left_open(self):
        order = [self.clash, self.quiet, self.lists, self.late]  # the clash comes first, as it did in every real batch
        labels = dict(zip(order, ("clash", "quiet", "lists", "late")))
        report = premerge.premerge(self.repo, order, labels)
        self.assertEqual([entry["candidate"] for entry in report["merged"]], ["quiet", "lists", "late"])
        self.assertEqual(report["merged"][1]["generated_took_merged_side"], [])
        self.assertEqual(report["merged"][1]["kept_both_insertions"], {MODULES: 1})
        self.assertEqual(report["merged"][1]["evidence_rows_unioned"], {EVIDENCE: 1})
        self.assertEqual((report["in_progress"]["candidate"], report["in_progress"]["conflicted"]), ("clash", [PARSER]))
        self.assertEqual(report["pending"], [])
        # Every merged candidate is a real ancestor, by a two-parent merge; the open one is a merge in progress.
        for commit in (self.quiet, self.lists, self.late):
            self.assertTrue(premerge.merged(self.repo, commit))
        self.assertEqual(len(self.git("log", "-1", "--format=%P").split()), 2)
        self.assertFalse(premerge.merged(self.repo, self.clash))
        self.assertTrue((self.repo / ".git/MERGE_HEAD").exists())
        self.assertEqual((self.repo / MODULES).read_text(), "mod alpha;\nmod omega;\nmod main_only;\nmod lists;\n")
        self.assertEqual((self.repo / EVIDENCE).read_text(), HEADER + row("a") + row("c") + row("e"))
        self.assertIn("||||||| ancestor", (self.repo / PARSER).read_text())
        note = premerge.describe(report)
        self.assertIn("A merge of the candidate under `in_progress` is open", note["instructions"])
        # The model finishes the open merge the ordinary way.
        (self.repo / PARSER).write_text("fn parse() {\n    main(); clash()\n}\n")
        self.git("add", PARSER)
        self.git("commit", "--no-edit")
        self.assertTrue(premerge.merged(self.repo, self.clash))
        # A second call does nothing to what is merged and carries on with the rest.
        again = premerge.premerge(self.repo, order, labels)
        self.assertEqual((sorted(again["already"]), again["merged"], again["in_progress"]),
                         (["clash", "late", "lists", "quiet"], [], None))

    def test_the_model_continues_the_premerge_with_the_command_it_is_given(self):
        import json
        import os
        import sys
        second_clash = self.branch("second", {PARSER: "fn parse() {\n    second()\n}\n"})
        order = [self.clash, second_clash, self.lists]
        labels = dict(zip(order, ("clash", "second", "lists")))
        report = premerge.premerge(self.repo, order, labels)
        self.assertEqual((report["in_progress"]["candidate"], report["pending"]), ("clash", ["second"]))
        note = premerge.describe(report, "python3 continue")
        self.assertEqual(note["continue_command"], "python3 continue")
        self.assertIn("run `continue_command`", note["instructions"])
        (self.repo / PARSER).write_text("fn parse() {\n    main(); clash()\n}\n")
        self.git("add", PARSER)
        self.git("commit", "--no-edit")
        request = self.repo.parent / (self.repo.name + "-request.json")
        self.addCleanup(lambda: request.unlink(missing_ok=True))
        request.write_text(json.dumps({"candidates": order, "manifest": {"packets": [
            {"candidate": {"commit": commit}, "job": {"job_id": label}} for commit, label in labels.items()]}}))
        script = Path(__file__).resolve().parents[1] / "card-agent-integrator-premerge.py"
        done = subprocess.run((sys.executable, str(script), "--request", str(request), "--root", str(self.repo)),
                              capture_output=True, text=True, env={**os.environ, "PYTHONPATH": str(script.parent)})
        continued = json.loads(done.stdout)
        self.assertEqual((done.returncode, continued["status"], sorted(continued["already"])), (1, "conflict", ["clash", "lists"]))
        self.assertEqual((continued["in_progress"]["candidate"], continued["in_progress"]["conflicted"]), ("second", [PARSER]))
        self.assertTrue(premerge.merged(self.repo, self.lists))
        self.assertIn("||||||| ancestor", (self.repo / PARSER).read_text())

    def test_two_candidates_rows_in_one_sets_evidence_both_survive_in_the_generators_order(self):
        """Batches 0c3ab9e7, 0054367c and a1d40b98 each restored by hand the rows the generated-file rule dropped."""
        import card_evidence
        first = self.branch("first", {EVIDENCE: HEADER + row("a") + row("b") + row("b", "0", "0", "resolve")})
        second = self.branch("second", {EVIDENCE: HEADER + row("a") + row("d") + row("d", "0", "1", "resolve")
                                        + row("d", "0", "0", "resolve")})
        report = premerge.premerge(self.repo, [first, second], {first: "first", second: "second"})
        self.assertEqual([entry["evidence_rows_unioned"] for entry in report["merged"]], [{EVIDENCE: 2}, {EVIDENCE: 3}])
        self.assertIsNone(report["in_progress"])
        text = (self.repo / EVIDENCE).read_text()
        self.assertEqual(text, HEADER + row("a") + row("b") + row("b", "0", "0", "resolve") + row("c") + row("d")
                         + row("d", "0", "0", "resolve") + row("d", "0", "1", "resolve"))
        self.assertEqual(sorted(card_evidence.parse_aggregate(self.repo / EVIDENCE)), [row(x).split("|")[0] for x in "abcd"])
        self.assertIn("no candidate's rows need restoring", premerge.describe(report)["instructions"])

    def test_a_dirty_worktree_is_refused_and_nothing_to_do_says_nothing(self):
        self.assertIsNone(premerge.describe(premerge.premerge(self.repo, [])))
        (self.repo / "crates/untracked.rs").write_text("")
        with self.assertRaisesRegex(ValueError, "clean worktree"):
            premerge.premerge(self.repo, [self.quiet])

    def test_the_worker_restores_the_worktree_when_the_premerge_faults(self):
        import card_agent_optimistic_integrator_worker as worker
        from unittest import mock
        rounds = self.repo.parent / (self.repo.name + "-round")
        rounds.mkdir()
        self.addCleanup(lambda: __import__("shutil").rmtree(rounds, ignore_errors=True))
        start = self.git("rev-parse", "HEAD")
        request = {"candidates": [self.quiet], "manifest": {"packets": []}}
        with mock.patch.object(premerge, "premerge", side_effect=RuntimeError("git fault")):
            self.assertIsNone(worker.initial_merge(request, self.repo, rounds))
        self.assertEqual((self.git("rev-parse", "HEAD"), self.git("status", "--porcelain")), (start, ""))
        merged = worker.initial_merge(request, self.repo, rounds)
        self.assertEqual([entry["commit"] for entry in merged["merged"]], [self.quiet])
        (rounds / "attempt-1").mkdir()
        self.assertIsNone(worker.initial_merge(request, self.repo, rounds))  # a round that spent an attempt is left alone


if __name__ == "__main__":
    unittest.main()
