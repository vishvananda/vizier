"""The reset report ranks node blockers over cards in the gap."""

import csv
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

import oracle_reset_report as report


def refusal(form, *beneath):
    return {"form": form, "path": "abilities[0]", "capability": "lowering",
            "beneath": list(beneath)}


def ability(*refusals, ordinal=0):
    return {"face": 0, "ordinal": ordinal, "refusals": list(refusals)}


def write_jsonl(path, rows):
    path.write_text("".join(json.dumps(row) + "\n" for row in rows), encoding="utf-8")


def read_tsv(path):
    with path.open(encoding="utf-8") as stream:
        return list(csv.DictReader(stream, delimiter="\t"))


class ResetReportTests(unittest.TestCase):
    def run_report(self, rows, layouts):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        root = Path(directory.name)
        for row in rows:
            row.setdefault("lowering", {"path": "unselected"})
        write_jsonl(root / "audit.jsonl", rows)
        write_jsonl(root / "sources.jsonl",
                    [{"oracle_id": oracle_id, "layout": layout} for oracle_id, layout in layouts])
        summary = report.report(root / "audit.jsonl", root / "sources.jsonl", root / "out")
        return root / "out", dict(line.split("\t") for line in summary)

    def test_greedy_cover_takes_the_sole_blocker_first(self):
        order = report.greedy_cover({"a": {"X"}, "b": {"X", "Y"}, "c": {"Y", "Z"}})
        self.assertEqual(order[0], ("X", 1))
        self.assertEqual(order[-1][1], 3)

    def test_work_groups_separate_admissions_and_count_each_card_once(self):
        def card(key, *issues, path="unselected"):
            row = {"card": {"oracle_id": key, "name": key}, "node": list(issues),
                   "lowering": {"path": path, "reason": "ability"}}
            if path == "unselected":
                row["unsupported"] = []
            else:
                row.update(catalog_hash="00", legacy=[])
            return row

        x = ability(refusal("X", "B", "A"))
        y = ability(refusal("X", "C"))
        node_refusal = card("a", ability(refusal("X", "A", "B")))
        node_refusal["lowering"] = {"path": "node"}
        rows = [card("z", x, x), node_refusal,
                card("b", x, path="matcher"), card("c", x, path="dungeon"),
                card("d", x, y), card("e", y), card("f", x, path="node"),
                card("g", x), card("h", ability(dict(refusal("X", "B", "A"), capability="slot")))]
        out, _ = self.run_report(rows, [(key, "token" if key == "g" else "normal")
                                        for key in "zabcdefgh"])
        groups = read_tsv(out / "work-groups.tsv")
        self.assertEqual(len(groups), 3)
        self.assertEqual(groups[0], {
            "cards": "4", "refused": "2", "matcher": "1", "dungeon": "1",
            "unit": "X", "capability": "lowering", "beneath": "A B",
            "refused_ids": "a z", "matcher_ids": "b", "dungeon_ids": "c",
        })
        self.assertEqual([item["refused_ids"] for item in groups[1:]], ["e", "h"])

    def test_excluded_layouts_and_missing_printings_leave_the_gap(self):
        rows = [
            {"card": {"oracle_id": "a", "name": "A"}, "catalog_hash": "00",
             "lowering": {"path": "matcher", "reason": "ability"},
             "legacy": [{"face": 0, "ordinal": 0, "syntax": "spell.draw", "mechanic": "draw"}],
             "node": [ability(refusal("Ability::Spell", "Draw"))]},
            {"card": {"oracle_id": "b", "name": "B"},
             "unsupported": [{"reason": "unsupported_syntax", "detail": "layout"}],
             "node": {"error": report.NO_PRINTING}},
            {"card": {"oracle_id": "c", "name": "C"}, "unsupported": [],
             "node": [ability(refusal("Ability::Spell", "Draw"))]},
            {"card": {"oracle_id": "d", "name": "D"}, "catalog_hash": "01", "legacy": [],
             "lowering": {"path": "node"}, "node": [ability()]},
        ]
        out, summary = self.run_report(rows, [("a", "normal"), ("b", "normal"),
                                              ("c", "art_series"), ("d", "normal")])
        self.assertEqual(summary["gap"], "2")
        self.assertEqual(summary["excluded.no_printing"], "1")
        self.assertEqual(summary["excluded.art_series"], "1")
        self.assertEqual(summary["gap.node_admitted"], "1")
        blockers = {row["unit"]: row for row in read_tsv(out / "blockers.tsv")}
        self.assertEqual(set(blockers), {"Ability::Spell"})
        self.assertEqual((blockers["Ability::Spell"]["cards"], blockers["Ability::Spell"]["sole_blocker_cards"]),
                         ("1", "1"))
        self.assertEqual(read_tsv(out / "beneath.tsv"), [{"variant": "Draw", "cards": "1"}])
        hits = read_tsv(out / "legacy-hits.tsv")
        self.assertEqual(hits, [{"syntax": "spell.draw", "mechanic": "draw", "abilities": "1"}])

    def test_fallback_counts_all_programs_even_when_ordinal_matches_a_clear_node(self):
        rows = [{"card": {"oracle_id": "a", "name": "A"}, "catalog_hash": "00",
                 "lowering": {"path": "matcher", "reason": "ability"},
                 "legacy": [{"face": 0, "ordinal": 0, "syntax": "s", "mechanic": "m"},
                            {"face": 0, "ordinal": 1, "syntax": "t", "mechanic": "m"}],
                 "node": [ability(), ability(refusal("Ability::Static"), ordinal=1)]}]
        out, _ = self.run_report(rows, [("a", "normal")])
        self.assertEqual([row["syntax"] for row in read_tsv(out / "legacy-hits.tsv")], ["s", "t"])

    def test_clear_nodes_do_not_override_card_path_or_catalog_errors(self):
        rows = [
            {"card": {"oracle_id": "a", "name": "A"}, "catalog_hash": "00", "legacy": [],
             "lowering": {"path": "matcher", "reason": "printed_line"}, "node": [ability()]},
            {"card": {"oracle_id": "b", "name": "B"}, "catalog_error": "InvalidReference",
             "lowering": {"path": "node"}, "node": [ability()]},
            {"card": {"oracle_id": "c", "name": "C"}, "catalog_hash": "01", "legacy": [],
             "lowering": {"path": "node"}, "node": []},
        ]
        out, summary = self.run_report(rows, [(key, "normal") for key in "abc"])
        self.assertEqual(summary["gap.node_admitted"], "1")
        self.assertEqual(summary["gap.matcher_admitted"], "1")
        self.assertEqual(summary["gap.catalog_admitted"], "2")
        self.assertEqual(summary["catalog_errors"], "1")
        self.assertEqual(summary["gap.printed_abilities"], "1")
        self.assertEqual(read_tsv(out / "catalog-errors.tsv")[0]["oracle_id"], "b")
        self.assertEqual(read_tsv(out / "refusal-sets.tsv")[0]["refusals"], "card [printed_line]")
        code = subprocess.run([sys.executable, report.__file__, out.parent / "audit.jsonl",
                               out.parent / "sources.jsonl", out], capture_output=True)
        self.assertEqual(code.returncode, 1)
        self.assertIn(b"catalog errors", code.stderr)

    def test_compare_extends_the_frozen_matcher_and_previous_sets(self):
        def row(key, path, digest):
            result = {"card": {"oracle_id": key, "name": key}, "lowering": {"path": path},
                      "legacy": [], "node": []}
            if path == "matcher":
                result["lowering"]["reason"] = "empty_face"
            if digest:
                result["catalog_hash"] = digest
            else:
                result["unsupported"] = []
            return result

        previous = [row("a", "matcher", "00"), row("b", "node", "01"), row("c", "node", "02"),
                    row("d", "unselected", None)]
        rows = [row("a", "node", "11"), row("b", "matcher", "01"), row("c", "unselected", None),
                row("d", "node", "03")]
        out, _ = self.run_report(rows, [(key, "normal") for key in "abcd"])
        root = out.parent
        write_jsonl(root / "previous.jsonl", previous)
        matchers = [row(k, "matcher", value) for k, value in zip("abcd", ("00", None, "02", None))]
        for entry in matchers:
            entry["lowering"]["reason"] = "matchers_only"
        write_jsonl(root / "matchers.jsonl", matchers)
        code = subprocess.run([sys.executable, report.__file__, root / "audit.jsonl",
                               root / "sources.jsonl", out, "--previous", root / "previous.jsonl",
                               "--matchers", root / "matchers.jsonl"], capture_output=True)
        self.assertEqual(code.returncode, 1)
        summary = dict(line.split("\t") for line in code.stdout.decode().splitlines())
        for counter in ("new", "lost", "matcher_to_node", "node_to_matcher", "changed_hash"):
            self.assertEqual(summary["previous." + counter], "1")
        self.assertEqual(summary["matchers.lost"], "1")
        self.assertEqual(summary["matchers.new"], "2")
        self.assertEqual({r["oracle_id"] for r in read_tsv(out / "changes.tsv") if r["change"] == "lost"},
                         {"c"})

    def test_runtime_gate_distinguishes_missing_rejected_and_loaded(self):
        row = {"card": {"oracle_id": "a", "name": "A"}, "catalog_hash": "00", "legacy": [],
               "lowering": {"path": "node"}, "node": [ability()]}
        out, summary = self.run_report([row], [("a", "normal")])
        self.assertEqual(summary["runtime_unchecked"], "1")
        root = out.parent
        command = [sys.executable, report.__file__, root / "audit.jsonl", root / "sources.jsonl", out]
        strict = [*command, "--require-runtime"]
        self.assertIn(b"missing engine checks", subprocess.run(strict, capture_output=True).stderr)
        row["runtime_error"] = "UnsupportedResolutionInvocation"
        write_jsonl(root / "audit.jsonl", [row])
        self.assertEqual(subprocess.run(command, capture_output=True).returncode, 1)
        self.assertEqual(read_tsv(out / "runtime-errors.tsv"),
                         [{"oracle_id": "a", "name": "A", "path": "node", "error": row["runtime_error"]}])
        row["runtime_error"] = None
        write_jsonl(root / "audit.jsonl", [row])
        result = subprocess.run(strict, capture_output=True, check=True)
        self.assertIn(b"runtime_loaded\t1", result.stdout)
        self.assertEqual(read_tsv(out / "runtime-errors.tsv"), [])
        row["runtime_error"] = False
        with self.assertRaisesRegex(ValueError, "invalid runtime result"):
            self.run_report([row], [("a", "normal")])

    def test_missing_and_duplicate_source_ids_fail(self):
        row = {"card": {"oracle_id": "a", "name": "A"}, "unsupported": [], "node": []}
        with self.assertRaisesRegex(ValueError, "IDs differ"):
            self.run_report([row], [("a", "normal"), ("b", "normal")])
        with self.assertRaisesRegex(ValueError, "duplicate"):
            self.run_report([row, row], [("a", "normal")])

    def test_baselines_cannot_swap_roles(self):
        row = {"card": {"oracle_id": "a", "name": "A"}, "unsupported": [], "node": [],
               "lowering": {"path": "matcher", "reason": "ability"}}
        out, _ = self.run_report([row], [("a", "normal")])
        audit = out.parent / "audit.jsonl"
        with self.assertRaisesRegex(ValueError, "normal result"):
            report.audit_rows(audit, {"a": "normal"}, matchers_only=True)
        row["lowering"]["reason"] = "matchers_only"
        write_jsonl(audit, [row])
        with self.assertRaisesRegex(ValueError, "forced matcher"):
            report.audit_rows(audit, {"a": "normal"})


class CardPacketTests(unittest.TestCase):
    def test_version_change_keeps_new_faces_and_migrations_at_the_front(self):
        sources = {oid: {"layout": "normal", "set": oid} for oid in ["a", "b", "c", "z"]}
        sources["z"].update(layout="transform", card_faces=[{"name": "Front"}, {"name": "Back"}])
        rows = {oid: {"card": {"name": oid}, "lowering": {"path": "node"},
                      "catalog_hash": "current", "runtime_error": None} for oid in sources}
        previous = {
            "a": rows["a"],
            "b": {"lowering": {"path": "node"}, "catalog_hash": "old"},
            "c": {"lowering": {"path": "matcher"}, "catalog_hash": "old"},
            "z": {"lowering": {"path": "matcher"}},
        }
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            summary = report.write_card_packets(root, rows, sources, set(), previous)
            review = read_tsv(root / "card-review.tsv")
        self.assertEqual([row["change"] for row in review],
                         ["new", "matcher_to_node", "changed", "backlog"])
        self.assertIn("card_review.new_faces\t2", summary)
        self.assertIn("card_review.migrated\t1", summary)
        self.assertIn("card_review.changed\t1", summary)

    def test_new_faces_stay_together_and_verified_cards_are_rechecked_separately(self):
        sources = {key: {"layout": "normal", "set": "abc"} for key in "abcdefg"}
        sources["a"].update(layout="transform", card_faces=[{"name": "Front"}, {"name": "Back"}])
        sources["e"]["layout"] = "scheme"
        rows = {key: {"card": {"name": key}, "lowering": {"path": "node"},
                      "catalog_hash": key, "runtime_error": None} for key in sources}
        rows["c"]["lowering"]["path"] = "matcher"
        rows["d"]["runtime_error"] = "load failed"
        del rows["f"]["runtime_error"]
        baseline = {
            "a": {"lowering": {"path": "matcher"}, "node": [ability(refusal("A"))]},
            "b": {"lowering": {"path": "matcher"}, "catalog_hash": "old"},
            "g": rows["g"],
        }
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            report.write_card_packets(root, rows, sources, {"b", "g"}, baseline)
            review = read_tsv(root / "card-review.tsv")
            rechecks = read_tsv(root / "verified-rechecks.tsv")
        self.assertEqual([row["oracle_id"] for row in review], ["a"])
        self.assertEqual(review[0]["face_names"], "Front // Back")
        self.assertEqual(review[0]["change"], "new")
        self.assertEqual(review[0]["previous_refusals"], "A")
        self.assertEqual([row["oracle_id"] for row in rechecks], ["b"])
        self.assertEqual(rechecks[0]["change"], "matcher_to_node")


if __name__ == "__main__":
    unittest.main()
