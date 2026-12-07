"""A packet's cards may come from different sets; each card's case and records belong to its own."""

from __future__ import annotations

import copy
import json
import os
from pathlib import Path
import tempfile
import unittest
from unittest import mock

import card_agent_contract as contract
import card_agent_optimistic as staging
from test_card_agent_store import parsed_job
from test_card_agent_workflow import card_tools, runner

FEM_ORACLE = "22222222-2222-4222-8222-222222222222"


def corpus_job() -> dict:
    """The single-set fixture job plus a Fallen Empires card whose case lives under FEM."""
    job = parsed_job()
    card = copy.deepcopy(job["cards"][0])
    card.update(name="Thorn Thallid", oracle_id=FEM_ORACLE, case_id="set.FEM.thorn-thallid",
                case_path="compliance/cases/sets/FEM/thorn-thallid.mtg")
    card["source"] = {**card["source"], "set": "FEM", "collector_number": "80c"}
    job["cards"].append(card)
    job.update(job_id="corpus-cap-example", capability_id="corpus.cap.example")
    job["evidence"]["set_cases"].append(card["case_id"])
    for key in ("exact", "required"):
        job["path_grant"][key] = sorted([*job["path_grant"][key], card["case_path"]])
    job["path_grant"]["max_changed_files"] = len(job["path_grant"]["exact"])
    return job


class CorpusContractTests(unittest.TestCase):
    def test_each_card_belongs_to_its_own_set(self):
        job = contract.parse_job(corpus_job())
        self.assertEqual(contract.job_sets(job), ["DRK", "FEM"])
        self.assertEqual({code: [card["name"] for card in cards] for code, cards in contract.cards_by_set(job).items()},
                         {"DRK": ["Example"], "FEM": ["Thorn Thallid"]})
        self.assertEqual([contract.case_set(card["case_id"]) for card in job["cards"]], ["DRK", "FEM"])
        self.assertIsNone(contract.case_set("foundation.effects.example"))

    def test_a_card_case_outside_its_own_set_is_refused(self):
        for field, value in (("case_id", "set.DRK.thorn-thallid"),
                             ("case_path", "compliance/cases/sets/DRK/thorn-thallid.mtg")):
            job = corpus_job()
            job["cards"][1][field] = value
            with self.subTest(field=field), self.assertRaisesRegex(ValueError, "card's set"):
                contract.parse_job(job)
        job = corpus_job()
        job["cards"][1]["source"]["set"] = "fem"
        with self.assertRaisesRegex(ValueError, "names no valid set"):
            contract.parse_job(job)

    def test_the_job_set_is_its_first_cards(self):
        job = corpus_job()
        job["set_code"] = "FEM"
        with self.assertRaisesRegex(ValueError, "first card's set"):
            contract.parse_job(job)
        job["cards"].reverse()
        contract.parse_job(job)

    def test_old_single_set_jobs_still_parse(self):
        job = contract.parse_job(parsed_job())
        self.assertEqual((job["set_code"], contract.job_sets(job)), ("DRK", ["DRK"]))


class CorpusRunnerTests(unittest.TestCase):
    def prepare(self, source):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        root = Path(directory.name)
        path = root / "source.json"
        path.write_text(json.dumps(source))
        suites, sources = mock.Mock(), mock.Mock()
        placement = runner.resolve_profile(source.get("execution_profile", "luna-edit")).placement
        with mock.patch.object(runner, "logical_host", return_value=placement), \
                mock.patch.dict(os.environ, {}, clear=True), \
                mock.patch.object(runner, "git", return_value=source["base_ref"]), \
                mock.patch.object(runner, "validate_set_suite", suites), \
                mock.patch.object(runner, "verify_card_sources", sources), \
                mock.patch.object(runner, "link_snapshots"):
            runner.prepare(path, root / "state")
        return [call.args for call in suites.call_args_list], sources

    def test_prepare_requires_every_cards_set_suite(self):
        base = "a" * 40
        suites, sources = self.prepare(corpus_job())
        self.assertEqual(suites, [("DRK", base), ("FEM", base)])
        sources.assert_called_once()
        # An old single-set job checks its one set, as before.
        suites, _ = self.prepare(parsed_job())
        self.assertEqual(suites, [("DRK", base)])

    def test_each_card_is_checked_against_its_own_sets_printings(self):
        job = corpus_job()
        printings = {code: {card["oracle_id"]: {card["source"]["collector_number"]: {
            **card["source"], "oracle_id": card["oracle_id"]}}}
            for code, cards in contract.cards_by_set(job).items() for card in cards}
        catalogs = []

        def show(root, *arguments):
            catalogs.append(arguments[-1].split(":", 1)[1])
            return ""
        with mock.patch.object(runner, "git", side_effect=show), \
                mock.patch.object(runner, "load_set_sources", side_effect=lambda code, cache: printings[code]):
            runner.verify_card_sources(job, "base", Path("cache"))
            self.assertEqual(catalogs, ["fixtures/cards/sets/DRK/candidates.jsonl",
                                        "fixtures/cards/sets/FEM/candidates.jsonl"])
            # A card is never found in another set's printings.
            printings["FEM"] = {}
            with self.assertRaisesRegex(ValueError, "missing pinned Oracle identity in FEM: Thorn Thallid"):
                runner.verify_card_sources(job, "base", Path("cache"))


class CorpusToolTests(unittest.TestCase):
    def test_promotions_split_by_the_set_their_cases_name(self):
        promotions = [("a", ["foundation.x", "set.FEM.a"]), ("b", ["set.DRK.b"]), ("c", ["foundation.x"])]
        self.assertEqual(card_tools.promotions_by_set("DRK", promotions),
                         {"DRK": [("b", ["set.DRK.b"]), ("c", ["foundation.x"])],
                          "FEM": [("a", ["foundation.x", "set.FEM.a"])]})
        self.assertEqual(card_tools.promotions_by_set("DRK", []), {"DRK": []})

    def test_pending_cases_are_the_unindexed_cases_of_each_cards_own_set(self):
        job = corpus_job()
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            coverage = root / "compliance/coverage/sets"
            coverage.mkdir(parents=True)
            (coverage / "DRK.conf").write_text('set_cases = ["set.DRK.example"]\n')
            (coverage / "FEM.conf").write_text("set_cases = []\n")
            cases = [*job["evidence"]["set_cases"], "set.LEA.other", "foundation.effects.example"]
            self.assertEqual(card_tools.unindexed_set_cases(root, job, cases), ["set.FEM.thorn-thallid"])
        self.assertEqual(card_tools.job_sets(job), ["DRK", "FEM"])

    def test_a_successor_may_add_the_support_and_evidence_of_every_cards_set(self):
        original = corpus_job()
        successor = copy.deepcopy(original)
        successor["job_id"] = "corpus-cap-example-v2"
        added = [f"fixtures/card-support/FEM/cards/22/{FEM_ORACLE}.json",
                 "fixtures/cardpacks/sets/FEM-playtest.evidence"]
        successor["path_grant"]["exact"] = sorted([*original["path_grant"]["exact"], *added])
        successor["path_grant"]["max_changed_files"] = len(successor["path_grant"]["exact"])
        staging.successor_job(original, successor)
        wrong = copy.deepcopy(successor)
        wrong["path_grant"]["exact"] = sorted([*original["path_grant"]["exact"],
                                               f"fixtures/card-support/DRK/cards/22/{FEM_ORACLE}.json"])
        wrong["path_grant"]["max_changed_files"] = len(wrong["path_grant"]["exact"])
        with self.assertRaisesRegex(ValueError, "support/evidence shards"):
            staging.successor_job(original, wrong)


if __name__ == "__main__":
    unittest.main()
