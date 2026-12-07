from __future__ import annotations

import copy
import json
from pathlib import Path
import sqlite3
import subprocess
import sys
import tempfile
import unittest
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import shared_backend_porting as porting


class PortingReportTests(unittest.TestCase):
    def setUp(self):
        self.temporary = tempfile.TemporaryDirectory()
        self.addCleanup(self.temporary.cleanup)
        self.root = Path(self.temporary.name)
        effect = self.root / "crates/vizier-content-text/src/effect.rs"
        effect.parent.mkdir(parents=True)
        effect.write_text("pub enum EffectPrimitive {\n    Draw,\n    DealDamage,\n}\n")
        (self.root / "runtime.rs").write_text("// reviewed runtime owner\n")
        self.policy = {"schema_version": 1, "families": [{
            "name": "stats", "variants": ["Pump", "StaticPowerToughness"],
            "runtime": {"status": "partial", "note": "arithmetic only",
                        "evidence": ["runtime.rs"]},
        }, {
            "name": "draw", "variants": ["Draw"],
            "runtime": {"status": "partial", "note": "staging remains",
                        "evidence": ["runtime.rs"]},
        }]}
        self.inventory = {
            "input_fingerprint": "current", "expected_input_fingerprint": "current",
            "errors": [], "card_count": 3, "variant_usage": {"EffectSpec": {
                "Draw": {"count": 1, "cards": ["a"]},
                "DealDamage": {"count": 1, "cards": ["b"]},
                "Pump": {"count": 2, "cards": ["a", "b"]},
                "StaticPowerToughness": {"count": 2, "cards": ["b", "c"]},
                "MagicOnly": {"count": 0, "cards": []},
            }},
        }

    def report(self, snapshot=None):
        return porting.report(self.root, self.inventory, self.policy, snapshot)

    def test_counts_deduplicate_cards_and_do_not_infer_runtime_from_ast(self):
        result = self.report()
        self.assertEqual(result["families"][0]["card_count"], 3)
        self.assertEqual(result["summary"]["defined_effects"], 5)
        self.assertEqual(result["summary"]["used_effects"], 4)
        self.assertEqual(result["summary"]["shared_primitives"], 2)
        draw = next(row for row in result["effects"] if row["variant"] == "Draw")
        self.assertTrue(draw["effect_is_primitive"])
        self.assertEqual(draw["runtime_status"], "partial")
        other = next(row for row in result["effects"] if row["variant"] == "MagicOnly")
        self.assertIsNone(other["family"])
        self.assertEqual(other["runtime_status"], "unreviewed")
        self.assertEqual(result["families"][0]["overlap_status"], "not_checked")
        self.assertEqual(result["families"][1]["authoring_status"], "ported")
        self.assertEqual(result["families"][1]["overlap_status"], "not_checked")

    def test_overlap_records_exact_candidate_and_variants(self):
        result = self.report({"candidates": [{"packet": "p", "commit": "head",
                                              "variants": ["Pump", "Draw"]}]})
        self.assertEqual(result["families"][0]["overlap_status"], "overlap")
        self.assertEqual(result["families"][0]["overlaps"], [
            {"packet": "p", "commit": "head", "variants": ["Pump"]}])
        # A finished extraction must still be checked against candidates before
        # landing; moving the variant cannot make its conflicts disappear.
        self.assertEqual(result["families"][1]["authoring_status"], "ported")
        self.assertEqual(result["families"][1]["overlap_status"], "overlap")
        self.assertEqual(result["families"][1]["overlaps"][0]["variants"], ["Draw"])

    def test_missing_candidate_blocks_an_apparent_clear_family(self):
        result = self.report({"candidates": [{"packet": "running", "error": "no commit"}]})
        self.assertEqual(result["uninspected_candidates"], ["running"])
        self.assertEqual(result["families"][0]["overlap_status"], "unknown")
        self.assertEqual(self.report({"candidates": []})["families"][0]["overlap_status"],
                         "no_observed_overlap")

    def test_shared_operand_envelope_stays_game_owned_and_checks_overlap(self):
        family = self.policy["families"][0]
        review = {"operand": "Movement", "note": "Game sequencing over shared movement.",
                  "evidence": ["runtime.rs"]}
        family["shared_operand_envelopes"] = {name: review for name in family["variants"]}
        result = self.report({"candidates": [{"packet": "p", "commit": "tip",
                                              "variants": ["Pump"]}]})
        self.assertEqual(result["families"][0]["pending_variants"], [])
        self.assertEqual(result["families"][0]["overlap_status"], "overlap")
        row = next(row for row in result["effects"] if row["variant"] == "Pump")
        self.assertFalse(row["effect_is_primitive"])
        self.assertTrue(row["uses_shared_operand_envelope"])
        self.assertEqual(row["runtime_status"], "partial")
        self.assertEqual(result["summary"]["shared_primitives"], 2)
        self.assertEqual(result["summary"]["shared_operand_envelopes"], 2)

    def test_shared_operand_review_rejects_missing_evidence_or_wrong_owner(self):
        review = {"operand": "Movement", "note": "Game sequencing.", "evidence": ["runtime.rs"]}
        for name, value in [("Pump", dict(review, evidence=["missing.rs"])),
                            ("Gone", review), ("Pump", dict(review, note="")),
                            ("Pump", dict(review, operand=""))]:
            self.policy["families"][0]["shared_operand_envelopes"] = {name: value}
            with self.subTest(name=name, value=value), self.assertRaisesRegex(ValueError, "invalid shared operand"):
                self.report()
        self.policy["families"][0].pop("shared_operand_envelopes")
        self.policy["families"][1]["shared_operand_envelopes"] = {"Draw": review}
        with self.assertRaisesRegex(ValueError, "invalid shared operand"):
            self.report()

    def test_neutral_rename_keeps_legacy_worker_conflicts_visible(self):
        usage = self.inventory["variant_usage"]["EffectSpec"]
        usage["ModifyCharacteristics"] = usage.pop("Pump")
        family = self.policy["families"][0]
        family["variants"][0] = "ModifyCharacteristics"
        family["legacy_names"] = {"Pump": "ModifyCharacteristics"}
        result = self.report({"candidates": [
            {"packet": "old-worker", "commit": "old-head", "variants": ["Pump"]},
            {"packet": "new-worker", "commit": "new-head", "variants": ["ModifyCharacteristics"]},
        ]})
        overlaps = result["families"][0]["overlaps"]
        self.assertEqual(result["families"][0]["overlap_status"], "overlap")
        self.assertEqual(overlaps[0], {"packet": "old-worker", "commit": "old-head",
                                     "variants": ["ModifyCharacteristics"], "legacy_tokens": ["Pump"]})
        self.assertEqual(overlaps[1]["variants"], ["ModifyCharacteristics"])
        self.assertEqual(porting.validate_policy(self.root, self.policy, set(usage)),
                         {"Pump": "ModifyCharacteristics"})

    def test_legacy_names_cannot_hide_a_current_effect_or_cross_families(self):
        for aliases in ({"Pump": "StaticPowerToughness"}, {"OldPump": "Draw"}, {"Old::Pump": "Pump"}):
            self.policy["families"][0]["legacy_names"] = aliases
            with self.subTest(aliases=aliases), self.assertRaisesRegex(ValueError, "invalid legacy effect name"):
                self.report()

    def test_stale_or_invalid_census_cannot_produce_a_report(self):
        self.inventory["input_fingerprint"] = "old"
        with self.assertRaisesRegex(ValueError, "stale census"):
            self.report()
        self.inventory["errors"] = ["unknown EffectSpec"]
        with self.assertRaisesRegex(ValueError, "invalid census"):
            self.report()

    def test_policy_rejects_unknown_duplicate_and_missing_evidence(self):
        original = copy.deepcopy(self.policy)
        for mutation, message in [
            (lambda p: p["families"][0]["variants"].append("Removed"), "unknown variants"),
            (lambda p: p["families"][1]["variants"].append("Pump"), "duplicate ownership"),
            (lambda p: p["families"][0]["runtime"].update(evidence=["gone.rs"]), "invalid runtime evidence"),
            (lambda p: p["families"][0]["runtime"].update(status="probably shared"), "invalid runtime status"),
        ]:
            self.policy = copy.deepcopy(original)
            mutation(self.policy)
            with self.subTest(message=message), self.assertRaisesRegex(ValueError, message):
                self.report()

    def disposition_policy(self):
        return {"schema_version": 1, "groups": [{
            "name": "rules", "category": "game_rule", "variants": ["MagicOnly"],
            "note": "Retain the game's rule vocabulary.", "evidence": ["runtime.rs"],
        }]}

    def test_placement_review_does_not_claim_a_port_or_runtime_extraction(self):
        result = porting.report(self.root, self.inventory, self.policy, None,
                                self.disposition_policy())
        other = next(row for row in result["effects"] if row["variant"] == "MagicOnly")
        self.assertEqual(other["disposition"], "game_rule")
        self.assertEqual(other["disposition_group"], "rules")
        self.assertFalse(other["effect_is_primitive"])
        self.assertEqual(other["runtime_status"], "unreviewed")
        self.assertIsNone(other["family"])
        # An unscheduled and unclassified effect must remain visible, even if
        # the AST already marks it as shared (DealDamage in this fixture).
        self.assertEqual(result["summary"]["unclassified_effects"], 1)
        self.assertEqual(result["summary"]["unassigned_effects"], 2)
        self.assertEqual(result["summary"]["dispositions"]["game_rule"], 1)

    def test_disposition_rejects_stale_duplicate_and_unsubstantiated_reviews(self):
        for mutation, message in [
            (lambda p: p["groups"][0]["variants"].append("Gone"), "unknown disposition variants"),
            (lambda p: p["groups"][0]["variants"].append("Pump"), "duplicate review"),
            (lambda p: p["groups"].append(dict(p["groups"][0], name="another")), "duplicate review"),
            (lambda p: p["groups"][0].update(category="shared"), "invalid disposition review"),
            (lambda p: p["groups"][0].update(note=""), "invalid disposition review"),
            (lambda p: p["groups"][0].update(evidence=["missing.rs"]), "invalid disposition evidence"),
            (lambda p: p.update(schema_version=0), "unsupported effect disposition"),
        ]:
            policy = self.disposition_policy()
            mutation(policy)
            with self.subTest(message=message), self.assertRaisesRegex(ValueError, message):
                porting.report(self.root, self.inventory, self.policy, None, policy)

    def test_new_effects_remain_unclassified_without_a_catch_all(self):
        self.inventory["variant_usage"]["EffectSpec"]["FutureEffect"] = {"count": 0, "cards": []}
        result = porting.report(self.root, self.inventory, self.policy, None,
                                self.disposition_policy())
        future = next(row for row in result["effects"] if row["variant"] == "FutureEffect")
        self.assertEqual(future["disposition"], "unreviewed")
        self.assertEqual(future["runtime_status"], "unreviewed")
        self.assertEqual(result["summary"]["unclassified_effects"], 2)


class CandidateScanTests(unittest.TestCase):
    def test_changed_rust_tokens_include_unqualified_variants_but_not_context(self):
        diff = """diff --git a/crates/a.rs b/crates/a.rs
--- a/crates/a.rs
+++ b/crates/a.rs
@@ -1,2 +1,2 @@
 EffectSpec::StaticPowerToughness
-    Pump { power, toughness }
+    EffectSpec::Draw { count }
diff --git a/crates/notes.md b/crates/notes.md
--- a/crates/notes.md
+++ b/crates/notes.md
+StaticPowerToughness
"""
        self.assertEqual(porting.changed_variants(diff, {"Pump", "Draw", "StaticPowerToughness"}),
                         ["Draw", "Pump"])

    def test_deleted_rust_files_still_count(self):
        diff = "--- a/crates/old.rs\n+++ /dev/null\n-EffectSpec::Pump\n"
        self.assertEqual(porting.changed_variants(diff, {"Pump"}), ["Pump"])

    def test_readonly_snapshot_checks_every_active_packet_without_fetching(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            database = root / "staging.sqlite"
            with sqlite3.connect(database) as db:
                db.execute("CREATE TABLE packets(id TEXT, status TEXT, candidate TEXT, job TEXT)")
                for name, status, candidate in [
                    ("ready", "reviewed", {"base_commit": "base", "commit": "tip"}),
                    ("busy", "running", None),
                    ("busy-with-old-candidate", "running", {"base_commit": "base", "commit": "old"}),
                    ("ignored", "released", None),
                    ("parked", "parked", None),
                    ("future", "new-state", None),
                ]:
                    db.execute("INSERT INTO packets VALUES (?, ?, ?, ?)",
                               (name, status, json.dumps(candidate) if candidate else None,
                                json.dumps({"job_kind": "parsed-consumer"})))
            before = database.read_bytes()
            with mock.patch.object(porting, "git", side_effect=[
                "base", "tip", "--- a/crates/a.rs\n+++ b/crates/a.rs\n+Pump {}"
            ]) as git:
                snapshot = porting.candidate_snapshot(database, root, {"Pump"})
            self.assertEqual(database.read_bytes(), before)
            rows = {row["packet"]: row for row in snapshot["candidates"]}
            self.assertEqual(set(rows), {"ready", "busy", "busy-with-old-candidate", "future"})
            self.assertEqual(rows["ready"]["variants"], ["Pump"])
            self.assertIn("error", rows["busy"])
            self.assertIn("error", rows["busy-with-old-candidate"])
            self.assertIn("error", rows["future"])
            self.assertEqual([call.args[1] for call in git.call_args_list],
                             ["rev-parse", "rev-parse", "diff"])
            with mock.patch.object(porting, "git", side_effect=subprocess.CalledProcessError(1, "git")):
                unavailable = porting.candidate_snapshot(database, root, {"Pump"})
            ready = next(row for row in unavailable["candidates"] if row["packet"] == "ready")
            self.assertIn("unavailable", ready["error"])
            self.assertNotIn("variants", ready)


if __name__ == "__main__":
    unittest.main()
