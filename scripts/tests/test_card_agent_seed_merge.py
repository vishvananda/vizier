"""A candidate carried across a newer main keeps only the conflicts that need a reader."""

from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import card_agent_seed_merge as seed_merge

EVIDENCE = "fixtures/cardpacks/sets/ICE-playtest.evidence"
MODULES = "crates/game/mod.rs"
PARSER = "crates/compiler/static.rs"
HEADER = "vizier-evidence-v0\n"
ROW_A = "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa|-|-|import|" + "a" * 64 + "\n"
ROW_MAIN = "bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb|-|-|import|" + "b" * 64 + "\n"
ROW_PACKET = "cccccccc-cccc-4ccc-8ccc-cccccccccccc|-|-|import|" + "c" * 64 + "\n"


class SeedMergeTests(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.repo = Path(temporary.name)
        self.git("init", "-q", "-b", "main")
        self.ancestor = self.commit({EVIDENCE: HEADER + ROW_A, MODULES: "mod alpha;\nmod omega;\n",
                                     PARSER: "fn parse() {\n    old()\n}\n"})
        self.git("checkout", "-q", "-b", "packet")
        self.packet = self.commit({EVIDENCE: HEADER + ROW_A + ROW_PACKET, MODULES: "mod alpha;\nmod omega;\nmod packet_count;\n",
                                   PARSER: "fn parse() {\n    packet()\n}\n"})
        self.git("checkout", "-q", "main")
        self.commit({EVIDENCE: HEADER + ROW_A + ROW_MAIN, MODULES: "mod alpha;\nmod omega;\nmod main_discard;\n",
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

    def test_evidence_rows_union_insertions_keep_both_and_a_real_clash_stays_marked(self):
        self.git("merge", "--squash", "--no-commit", self.packet)
        conflicts = self.git("diff", "--name-only", "--diff-filter=U").splitlines()
        self.git("reset", "--quiet")
        self.assertEqual(sorted(conflicts), sorted([EVIDENCE, MODULES, PARSER]))
        settled = seed_merge.resolve(self.repo, self.repo, self.ancestor, self.packet, conflicts)
        self.assertEqual(settled, {"generated": [], "unioned": {MODULES: 1}, "evidence": {EVIDENCE: 1}, "left": [PARSER]})
        self.assertEqual((self.repo / EVIDENCE).read_text(), HEADER + ROW_A + ROW_MAIN + ROW_PACKET)
        self.assertEqual((self.repo / MODULES).read_text(), "mod alpha;\nmod omega;\nmod main_discard;\nmod packet_count;\n")
        parser = (self.repo / PARSER).read_text()
        for expected in ("<<<<<<< main", "    main()", "||||||| ancestor", "    old()", "    packet()", ">>>>>>> packet"):
            self.assertIn(expected, parser)
        told = seed_merge.describe(settled)
        self.assertNotIn("main's copy was taken", told)
        self.assertIn("kept by row key", told)
        self.assertIn(EVIDENCE + " (1)", told)
        self.assertIn(MODULES + " (1)", told)
        self.assertIn("still have conflict markers", told)
        self.assertEqual(self.git("diff", "--cached", "--name-only"), "")  # still uncommitted, unstaged work

    def test_a_generated_file_takes_mains_copy_and_a_disagreeing_evidence_row_is_left(self):
        census = "policy/card-scale-middle-tier-census.json"
        self.git("checkout", "-q", "packet")
        packet = self.commit({census: "packet\n", EVIDENCE: HEADER + ROW_A.replace("a" * 64, "d" * 64) + ROW_PACKET})
        self.git("checkout", "-q", "main")
        self.commit({census: "main\n", EVIDENCE: HEADER + ROW_A.replace("a" * 64, "e" * 64) + ROW_MAIN})
        settled = seed_merge.resolve(self.repo, self.repo, self.ancestor, packet, [census, EVIDENCE])
        self.assertEqual((settled["generated"], settled["evidence"], settled["left"]), ([census], {}, [EVIDENCE]))
        self.assertEqual((self.repo / census).read_text(), "main\n")
        self.assertIn("main's copy was taken", seed_merge.describe(settled))

    def test_a_file_added_on_both_sides_is_left_alone(self):
        self.git("checkout", "-q", "packet")
        packet = self.commit({"crates/new.rs": "packet\n"})
        self.git("checkout", "-q", "main")
        self.commit({"crates/new.rs": "main\n"})
        self.git("merge", "--squash", "--no-commit", packet)
        self.git("reset", "--quiet")
        before = (self.repo / "crates/new.rs").read_text()
        self.assertEqual(seed_merge.resolve(self.repo, self.repo, self.ancestor, packet, ["crates/new.rs"])["left"],
                         ["crates/new.rs"])
        self.assertEqual((self.repo / "crates/new.rs").read_text(), before)

    def test_only_a_region_with_no_ancestor_text_is_kept_whole(self):
        text = ("a\n<<<<<<< main\nx\n||||||| ancestor\n=======\ny\n>>>>>>> packet\nb\n"
                "<<<<<<< main\nx2\n||||||| ancestor\nold\n=======\ny2\n>>>>>>> packet\n")
        merged, kept, left = seed_merge.union_insertions(text)
        self.assertEqual((kept, left), (1, 1))
        self.assertTrue(merged.startswith("a\nx\ny\nb\n<<<<<<< main\nx2\n||||||| ancestor\nold\n=======\ny2\n"))
        with self.assertRaises(ValueError):
            seed_merge.union_insertions("<<<<<<< main\nx\n")


class NameListTests(unittest.TestCase):
    def region(self, ours, base, theirs):
        return ("before\n<<<<<<< main\n" + ours + "||||||| ancestor\n" + base + "=======\n" + theirs
                + ">>>>>>> packet\nafter\n")

    def test_a_reflowed_use_list_is_merged_as_a_set(self):
        base = "    Alpha, Beta, Delta,\n    Epsilon, Omega,\n"
        ours = "    Alpha, Beta, CostSubject, Delta,\n    Epsilon, Omega,\n"          # main added one
        theirs = "    Alpha, Beta, CombatRole, Delta,\n    Omega,\n"                   # the packet added one, dropped one
        text, kept, left = seed_merge.union_insertions(self.region(ours, base, theirs), lists=True)
        self.assertEqual((kept, left), (1, 0))
        self.assertEqual(text, "before\n    Alpha,\n    Beta,\n    CostSubject,\n    Delta,\n    Omega,\n    CombatRole,\nafter\n")
        # Without the wider rule it stays a clash, exactly as before.
        self.assertEqual(seed_merge.union_insertions(self.region(ours, base, theirs))[1:], (0, 1))

    def test_or_pattern_alternatives_are_merged_and_code_is_not(self):
        base = "            | Self::Old { .. }\n"
        ours = "            | Self::Old { .. }\n            | Self::MainAdded(..)\n"
        theirs = "            | Self::Old { .. }\n            | Self::PacketAdded\n"
        text, kept, left = seed_merge.union_insertions(self.region(ours, base, theirs), lists=True)
        self.assertEqual((kept, left), (1, 0))
        self.assertEqual(text.splitlines()[1:4], ["            | Self::Old { .. }", "            | Self::MainAdded(..)",
                                                  "            | Self::PacketAdded"])
        for ours, base, theirs in (
                ("    let x = main();\n", "    let x = old();\n", "    let x = packet();\n"),           # code
                ("    A, B,\n", "    A,\n", "    A | C\n"),                                              # two separators
                ("use a::{A, B};\n", "use a::{A};\n", "use b::{A, C};\n"),                               # another path
                ("    A, A,\n", "    A,\n", "    A, B,\n")):                                             # a repeated name
            self.assertEqual(seed_merge.union_insertions(self.region(ours, base, theirs), lists=True)[1:], (0, 1))

    def test_a_whole_use_statement_keeps_its_frame(self):
        base = "pub use spec::{Alpha, Omega};\n"
        ours = "pub use spec::{Alpha, Middle, Omega};\n"
        theirs = "pub use spec::{Alpha, Omega, Zeta};\n"
        text, kept, left = seed_merge.union_insertions(self.region(ours, base, theirs), lists=True)
        self.assertEqual((kept, left), (1, 0))
        laid_out = seed_merge.formatted(text.replace("before\n", "").replace("after\n", ""))
        if laid_out is not None:  # rustfmt is present on every pipeline host; a bare test machine may lack it
            self.assertEqual(laid_out, "pub use spec::{Alpha, Middle, Omega, Zeta};\n")


if __name__ == "__main__":
    unittest.main()
