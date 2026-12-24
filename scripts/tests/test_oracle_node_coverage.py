"""Distinguish form evidence from whole-card admission and direct refusals."""

import csv
from pathlib import Path
import tempfile
import unittest

from oracle_ast_inventory import SchemaInventory
from oracle_node_coverage import Coverage


def visitor():
    return SchemaInventory({
        "Card": {"Struct": {"Named": [
            ("frame", {"Named": "Frame"}),
            ("abilities", {"Vec": {"Named": "Ability"}}),
        ]}},
        "Frame": {"Enum": {"adjacent": False, "variants": [("Ordinary", "Unit")]}},
        "Ability": {"Enum": {"adjacent": True, "variants": [
            (kind, "Unit") for kind in ("Draw", "Move", "Counter", "Unseen", "Scry")
        ]}},
    })


def face(oid, *kinds):
    card = {"frame": "Ordinary", "abilities": [{"kind": kind} for kind in kinds]}
    return {"status": "unique", "semantic_readings": 1,
            "identity": {"provider_id": oid, "face_index": 0},
            "readings": [{"card": card}, {"card": card}]}


def check(ordinal, form=None):
    issues = [{"form": form, "capability": "lowering", "path": "body"}] if form else []
    return {"face": 0, "ordinal": ordinal, "refusals": issues}


class NodeCoverageTests(unittest.TestCase):
    def test_refusals_are_independent_of_success_on_another_ability(self):
        coverage = Coverage(visitor(), {
            "a": {"lowering": {"path": "matcher"}, "catalog_hash": "a", "node": [
                check(0), check(1, "Ability::Draw"), check(2, "Ability::Move"),
                check(3, "Program"), check(4),
            ]},
        })
        coverage.record(face("a", "Draw", "Draw", "Move", "Counter", "Scry"))
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            states = coverage.write(root)
            with (root / "node-forms.tsv").open(encoding="utf-8") as stream:
                rows = {row["form"]: row for row in csv.DictReader(stream, delimiter="\t")}
            other = (root / "other-node-refusals.tsv").read_text(encoding="utf-8")
        self.assertEqual(sum(states.values()), 6)
        self.assertEqual(rows["Ability::Draw"]["state"], "mixed")
        self.assertEqual(rows["Ability::Draw"]["ordinal"], "1")
        self.assertEqual(rows["Ability::Draw"]["clear_abilities"], "1")
        self.assertEqual(rows["Ability::Move"]["state"], "refused")
        self.assertEqual(rows["Ability::Counter"]["state"], "blocked")
        self.assertEqual(rows["Ability::Scry"]["state"], "witness")
        self.assertEqual(rows["Ability::Scry"]["node_cards"], "0")
        self.assertEqual(rows["Frame::Ordinary"]["state"], "no_ability_check")
        self.assertEqual(rows["Ability::Unseen"]["state"], "unobserved")
        self.assertIn("Program\tlowering\t1", other)

    def test_node_card_is_counted_once_and_can_cover_non_ability_forms(self):
        coverage = Coverage(visitor(), {
            "a": {"lowering": {"path": "node"}, "catalog_hash": "a", "node": []},
        })
        for index in (0, 1):
            row = face("a")
            row["identity"]["face_index"] = index
            coverage.record(row)
        self.assertEqual(coverage.state("Frame::Ordinary"), "witness")
        self.assertEqual(coverage.node_cards["Frame::Ordinary"], {"a"})

    def test_missing_ability_is_not_counted_as_an_unobserved_form(self):
        coverage = Coverage(visitor(), {"a": {"node": [check(1)]}})
        coverage.record(face("a", "Move"))
        with tempfile.TemporaryDirectory() as directory:
            with self.assertRaisesRegex(ValueError, "unmatched node checks"):
                coverage.write(Path(directory))


def matcher(*checks, reason="ability"):
    return {"lowering": {"path": "matcher", "reason": reason}, "catalog_hash": "yes",
            "node": list(checks)}


def queue_rows(coverage, *, pending=False):
    def read(path):
        with path.open(encoding="utf-8") as stream:
            return list(csv.DictReader(stream, delimiter="\t"))

    with tempfile.TemporaryDirectory() as directory:
        root = Path(directory)
        coverage.write(root)
        if pending:
            return read(root / "node-queue.tsv"), read(root / "node-inputs.tsv")
        return read(root / "matcher-queue.tsv"), read(root / "matcher-forms.tsv")


class MatcherQueueTests(unittest.TestCase):
    def test_pending_contracts_span_routes_and_use_global_witnesses(self):
        def refused(path, *checks):
            return {"lowering": {"path": path}, "unsupported": [], "node": list(checks)}

        coverage = Coverage(visitor(), {
            "n": refused("node", check(0, "Ability::Move"), check(1, "Ability::Move")),
            "u": refused("unselected", check(0, "Ability::Draw"), check(1, "Ability::Move")),
            "c": refused("node", check(0)),
            "m": matcher(check(0, "Ability::Counter")),
            "w": {"lowering": {"path": "node"}, "catalog_hash": "ok", "node": [check(0)]},
        })
        for row in [face("n", "Move", "Move"), face("u", "Draw", "Move"),
                    face("c", "Scry"), face("m", "Counter"), face("w", "Move")]:
            coverage.record(row)
        tasks, inputs = queue_rows(coverage, pending=True)
        self.assertEqual({r["form"] for r in inputs}, {"Ability::Draw"})
        self.assertEqual([(r["form"], r["ids"], r["sole_cards"]) for r in tasks], [
            ("Ability::Draw", "u", "0"), ("Ability::Move", "n u", "1")])

    def test_only_matcher_admissions_create_tasks_but_all_cards_supply_evidence(self):
        coverage = Coverage(visitor(), {
            "m": matcher(check(0, "Ability::Move"), check(1, "Ability::Move")),
            "n": {"lowering": {"path": "node"}, "catalog_hash": "ok", "node": [check(0)]},
            "u": {"lowering": {"path": "matcher"}, "unsupported": [], "node": [check(0, "Ability::Draw")]},
            "d": {"lowering": {"path": "dungeon"}, "catalog_hash": "ok", "node": [check(0, "Program")]},
            "f": matcher(check(0), reason="declaration"),
            "l": matcher(check(0, "Program"), reason="layout"),
        })
        for row in [face("m", "Move", "Move"), face("u", "Draw"), face("d", "Counter"),
                    face("l", "Counter"), face("f", "Scry"), face("n", "Move")]:
            coverage.record(row)
        tasks, forms = queue_rows(coverage)
        self.assertEqual({r["form"] for r in forms}, {"Ability::Counter"})
        self.assertEqual(forms[0]["ids"], "l")
        self.assertEqual(forms[0]["contracts"], "0")
        self.assertEqual({(r["form"], r["capability"], r["ids"], r["sole_cards"]) for r in tasks}, {
            ("Ability::Move", "lowering", "m", "1"), ("Program", "lowering", "l", "0"),
            ("Card", "declaration", "f", "1"), ("Card", "layout", "l", "0"),
        })
        self.assertTrue(all(r["unwitnessed"] == "0" for r in tasks))

    def test_reuse_precedes_card_counts_and_slot_demand_is_local(self):
        schema = visitor()
        schema.enums["Ability"] = (True, {k: {"Tuple": [{"Named": "Expr"}]} for k in ("Draw", "Move")})
        schema.enums["Expr"] = (False, {"Shared": "Unit", "Common": "Unit"})
        slot = check(0, "Expr::Shared")
        slot["refusals"][0]["capability"] = "slot:move"
        rows = {"a": matcher(check(0, "Expr::Shared")), "b": matcher(slot),
                "c": matcher(check(0, "Expr::Common")), "d": matcher(check(0, "Expr::Common"))}

        def run(order):
            coverage = Coverage(schema, rows)
            for oid in order:
                row = face(oid, "Move" if oid == "b" else "Draw")
                row["readings"][0]["card"]["abilities"][0]["args"] = "Shared" if oid in "ab" else "Common"
                coverage.record(row)
            return queue_rows(coverage)

        tasks, forms = run(rows)
        self.assertEqual((tasks, forms), run(reversed(rows)))
        self.assertEqual([r["owner_rank"] for r in tasks], ["1", "2", "3"])
        self.assertEqual([r["ids"] for r in tasks], ["a", "c d", "b"])
        self.assertEqual(tasks[0]["consumer_forms"], "Ability::Draw | Ability::Move")
        self.assertEqual(tasks[-1]["consumer_forms"], "Ability::Move")
        self.assertEqual(forms[0]["form"], "Expr::Shared")
        self.assertEqual(forms[0]["contracts"], "2")

    def test_dispatchers_split_on_typed_variant_and_prefer_fewer_missing_inputs(self):
        schema = visitor()
        schema.enums["Ability"] = (True, {"Mechanic": {"Named": [
            ("mechanic", {"Named": "Mechanic"}), ("cost", {"Option": {"Named": "CostPart"}}),
        ]}})
        schema.enums["Mechanic"] = (False, {"Echo": "Unit", "Kicker": "Unit"})
        schema.enums["CostPart"] = (False, {"Mana": "Unit"})
        coverage = Coverage(schema, {k: matcher(check(0, "Ability::Mechanic")) for k in "abc"})
        for oid, kind, cost in [("a", "Echo", "Mana"), ("b", "Echo", None), ("c", "Kicker", "Mana")]:
            row = face(oid, "Mechanic")
            row["readings"][0]["card"]["abilities"][0]["args"] = {"mechanic": kind, "cost": cost}
            coverage.record(row)
        tasks, forms = queue_rows(coverage)
        self.assertEqual([r["form"] for r in tasks], ["Mechanic::Echo", "Mechanic::Kicker"])
        self.assertEqual(tasks[0]["reported_unit"], "Ability::Mechanic")
        self.assertEqual(tasks[0]["oracle_id"], "b")
        self.assertEqual(tasks[0]["missing_inputs"], "0")
        self.assertEqual(tasks[1]["input_forms"], "CostPart::Mana")
        self.assertEqual(next(r["contracts"] for r in forms if r["form"] == "CostPart::Mana"), "0")

    def test_retired_matchers_leave_both_lists_empty(self):
        coverage = Coverage(visitor(), {"n": {"catalog_hash": "ok", "lowering": {"path": "node"}, "node": []}})
        coverage.record(face("n", "Draw"))
        self.assertEqual(queue_rows(coverage), ([], []))

    def test_ambiguous_paths_do_not_assign_a_dispatcher_to_the_wrong_child(self):
        schema = visitor()
        schema.enums["Ability"] = (True, {
            "List": {"Tuple": [{"Vec": {"Named": "Ability"}}]},
            "Keyword": {"Tuple": [{"Named": "Keyword"}]},
        })
        schema.enums["Keyword"] = (False, {"Flying": "Unit", "Haste": "Unit"})
        issue = check(0, "Ability::Keyword")
        issue["refusals"].append({**issue["refusals"][0], "path": "abilities[0][1]"})
        coverage = Coverage(schema, {"m": matcher(issue)})
        row = face("m", "List")
        row["readings"][0]["card"]["abilities"][0]["args"] = [
            {"kind": "Keyword", "args": k} for k in ("Flying", "Haste")
        ]
        coverage.record(row)
        tasks, _ = queue_rows(coverage)
        self.assertEqual([(r["form"], r["missing_inputs"], r["sole_cards"]) for r in tasks],
                         [("Keyword::Haste", "0", "0"), ("Ability::Keyword", "", "0")])
