"""A registry compatibility claim is proven by running the template with the claimed keyword on its subject.

`compatible_keywords` said which other keywords cannot decide a template's case. Until 2026-09-24 that was a
declaration: the reach template claimed deathtouch compatible while asserting its 0/20 flyer's survival, and
Deadly Recluse (2X2) failed the generated case on every retry. Now each claim is a case: the template as written
with the keyword added to its generic subject, which must pass. These tests pin what needs no engine: which
claims exist, how the variant is built, how a failure is reported and what the foundation exit check selects.
"""

from __future__ import annotations

import json
from pathlib import Path
import re
import subprocess
import unittest
from unittest.mock import patch

from scripts import card_agent_contract as contract
from scripts import card_agent_foundation_template as foundation_template
from scripts import card_agent_optimistic_capability as capability
from scripts import card_class_cases as classes
from scripts import card_class_mutation as mutation

ROOT = Path(__file__).resolve().parents[2]
REACH = "foundation.combat.reach_blocks_flying"
FIRST_STRIKE = "foundation.combat.first_strike_blocker_survives_lethal_attacker"


class ClaimTests(unittest.TestCase):
    def test_every_compatible_keyword_of_every_keyword_template_is_a_claim(self) -> None:
        claims = mutation.compatibilities()
        self.assertEqual(len({(claim.template.case_id, claim.keyword) for claim in claims}), len(claims))
        by_case = {}
        for claim in claims:
            by_case.setdefault(claim.template.case_id, set()).add(claim.keyword)
        templates = classes.proven_features.substitutable()
        for keyword, options in templates.items():
            for template in options:
                with self.subTest(template=template.case_id, keyword=keyword):
                    self.assertEqual(by_case.get(template.case_id, set()), set(template.contract.compatible_keywords))
                    self.assertNotIn(keyword, by_case.get(template.case_id, set()))
        # A shape template claims nothing: its class admits no keyword beside the shape.
        for name, options in classes.proven_features.shape_templates().items():
            for template in options:
                self.assertNotIn(template.case_id, by_case, name)
        self.assertGreater(len(claims), 150)

    def test_the_claims_and_the_decisions_are_the_same_list(self) -> None:
        """`test_every_template_decides_every_templated_keyword` requires each keyword to be compatible or
        excluded; this proof runs exactly the compatible ones, so nothing is decided without being run."""
        templates = classes.proven_features.substitutable()
        covered = {keyword for keyword, options in templates.items()
                   if any(option.rampage_blockers is None for option in options)}
        run = {}
        for claim in mutation.compatibilities():
            run.setdefault(claim.template.case_id, set()).add(claim.keyword)
        for keyword, options in templates.items():
            for template in options:
                if template.rampage_blockers is not None:
                    continue
                role_refused = {"defender"} if template.contract.role.value == "attacker" else set()
                expected = covered - {keyword} - template.contract.excluded_keywords - role_refused
                with self.subTest(template=template.case_id, keyword=keyword):
                    self.assertEqual(run.get(template.case_id, set()), expected)

    def test_claims_touching_a_keyword_are_its_templates_and_every_template_that_lists_it(self) -> None:
        claims = mutation.compatibilities(keywords={"first strike"})
        own = {claim.keyword for claim in claims if claim.template.case_id == FIRST_STRIKE}
        self.assertEqual(own, set(classes.proven_features.substitutable()["first strike"][0].contract.compatible_keywords))
        others = {claim.template.case_id for claim in claims if claim.template.case_id != FIRST_STRIKE}
        listing = {template.case_id for options in classes.proven_features.substitutable().values()
                   for template in options if "first strike" in template.contract.compatible_keywords}
        self.assertEqual(others, listing)
        self.assertTrue(all(claim.keyword == "first strike" for claim in claims
                            if claim.template.case_id != FIRST_STRIKE))
        self.assertIn(REACH, others)
        self.assertEqual(mutation.compatibilities(keywords={"activated-pump"}), [])


class VariantTests(unittest.TestCase):
    def test_the_variant_adds_one_keyword_to_the_subject_and_changes_nothing_else(self) -> None:
        index = classes.foundation_cases(ROOT)
        own = []
        for claim in mutation.compatibilities():
            with self.subTest(template=claim.template.case_id, keyword=claim.keyword):
                original, _ = classes.template_text(index[claim.template.case_id])
                identity = claim.case_id()
                if mutation.prints(original, claim.template.subject, claim.keyword):
                    own.append((claim.template.case_id, claim.keyword))   # the template as written is the run
                    continue
                text = mutation.with_keyword(original, claim.template.subject, claim.keyword, identity)
                start, end = mutation._definition(text, claim.template.subject)
                definition = text[start:end]
                token = mutation.keyword_token(claim.keyword)
                self.assertEqual(len(re.findall(rf"\bkeyword {token};", definition)), 1)
                self.assertIn(f'id = "{identity}";', text)
                self.assertEqual(text[text.index("\nstate {"):], original[original.index("\nstate {"):])
                # The subject keeps everything it printed.
                start, end = mutation._definition(original, claim.template.subject)
                before = original[start:end]
                printed = re.findall(r"\b(?:keyword|static) [a-z_]+", before)
                self.assertTrue(printed)
                for ability in printed:
                    self.assertIn(ability, definition)
        self.assertCountEqual(own, [
            ("foundation.casting.flash_creature_cast_on_opponents_turn", "reach"),
            ("foundation.combat.flying_defender_blocks_flying", "defender"),
            ("foundation.effects.changeling_every_creature_type", "reach"),
        ])

    def test_a_subject_that_already_prints_the_keyword_is_refused(self) -> None:
        index = classes.foundation_cases(ROOT)
        text, _ = classes.template_text(index[REACH])
        with self.assertRaisesRegex(ValueError, "already prints reach"):
            mutation.with_keyword(text, "reacher", "reach", "foundation.class_compatibility.x")
        with self.assertRaisesRegex(ValueError, "defines no @absent"):
            mutation.with_keyword(text, "absent", "deathtouch", "foundation.class_compatibility.x")

    def test_a_subject_without_abilities_gets_a_block(self) -> None:
        text = ('compliance = 3;\nid = "foundation.x";\ncase = "x";\nrules = "r";\noracle = "o";\n'
                'defaults = isolated_action_v3;\ntags = [];\ncovers = [];\n\ndefinitions {\n  card @bear {\n'
                '    name = "Bear";\n    types = [creature];\n    power = 2;\n    toughness = 2;\n  }\n}\n\n'
                'state {\n  card @bear as $bear { owner = A; controller = A; zone = battlefield; }\n}\n\n'
                'actions { A pass priority; }\n')
        variant = mutation.with_keyword(text, "bear", "first strike", "foundation.class_compatibility.x")
        self.assertIn("abilities { keyword first_strike; }", variant)


class ExecutionTests(unittest.TestCase):
    def run_verdicts(self, rows: dict) -> dict:
        template = mutation.Template("reach", REACH, "reacher")
        claim = mutation.Compatibility(template, "deathtouch")
        written = {}

        def run(command, **kwargs):
            if "prepare-compliance-corpus.py" in str(command[1]):
                (Path(command[command.index("--output-root") + 1]) / "compliance").mkdir(parents=True)
                return subprocess.CompletedProcess(command, 0)
            corpus = Path(command[command.index("--root") + 1])
            path = (corpus / mutation.COMPATIBILITIES / claim.case_id().split(".")[-1]).with_suffix(".mtg")
            written["case"] = path.read_text()
            written["check"] = path.with_suffix(".check").read_text()
            written["selected"] = [command[i + 1] for i, word in enumerate(command) if word == "--case"]
            Path(command[command.index("--json-report") + 1]).write_text(
                json.dumps({"cases": [{"id": key, **value} for key, value in rows.items()]}))
            return subprocess.CompletedProcess(command, 0)
        with patch.object(mutation.subprocess, "run", side_effect=run):
            verdicts = mutation.execute(ROOT, Path("/adapter"), [template], compatible=[claim])
        return verdicts, written

    def test_a_claim_runs_the_template_with_the_keyword_and_the_templates_own_check(self) -> None:
        passed = {"passed": True, "result_code": 0, "failures": []}
        identity = mutation.compatibility_id(REACH, "deathtouch")
        verdicts, written = self.run_verdicts({
            REACH: passed, mutation.mutant_id(REACH, "reach"): {"passed": False, "result_code": 1,
                                                                 "failures": ["expected legal"]},
            identity: passed})
        self.assertIn("keyword deathtouch;", written["case"])
        self.assertIn("keyword reach;", written["case"])
        self.assertEqual(written["check"], (ROOT / "compliance/cases/foundation/03-combat/reach-blocks-flying.check")
                         .read_text())
        self.assertIn(identity, written["selected"])
        self.assertEqual(verdicts["compatibilities"], {identity: None})
        self.assertEqual(verdicts["claims"], {identity: (REACH, "deathtouch")})
        self.assertEqual(mutation.problems(verdicts), [])

    def test_a_failed_claim_names_the_template_the_keyword_and_the_assertion(self) -> None:
        passed = {"passed": True, "result_code": 0, "failures": []}
        identity = mutation.compatibility_id(REACH, "deathtouch")
        verdicts, _ = self.run_verdicts({
            REACH: passed, mutation.mutant_id(REACH, "reach"): {"passed": False, "result_code": 1,
                                                                 "failures": ["expected legal"]},
            identity: {"passed": False, "result_code": 0,
                       "failures": ["$flyer.zone expected battlefield, observed A.graveyard"]}})
        problems = mutation.problems(verdicts)
        self.assertEqual(len(problems), 1)
        for word in (REACH, "with deathtouch", "$flyer.zone expected battlefield", "exclude it"):
            self.assertIn(word, problems[0])


# The packet's base registry is the shipped one: the family it builds is the only one in scope.
@patch.object(foundation_template, "_base_entries", lambda repo, job: foundation_template.proven_features.features())
@patch.object(foundation_template, "composed_cards", lambda root, job: [])
class ExitCheckTests(unittest.TestCase):
    def test_the_family_foundation_proves_its_claims_in_both_directions(self) -> None:
        cards = [capability.coordinator.card_packet("10E", {"blockers": []}, classes.candidate(ROOT, "10E", "Youthful Knight"))]
        job = contract.parse_job(capability.foundation_packet("a" * 40, cards, ["first-strike"]))
        verdicts = {"templates": {}, "mutants": {}, "compatibilities": {}, "claims": {}, "generated": {},
                    "evidence": {}}
        with patch("card_class_mutation.execute", return_value=verdicts) as execute:
            foundation_template.exit_check(ROOT, job, "/adapter")
        compatible = execute.call_args.kwargs["compatible"]
        self.assertEqual({(c.template.case_id, c.keyword) for c in compatible},
                         {(c.template.case_id, c.keyword) for c in mutation.compatibilities(keywords={"first strike"})})
        self.assertIn((REACH, "first strike"), {(c.template.case_id, c.keyword) for c in compatible})
        identity = mutation.compatibility_id(REACH, "first strike")
        failing = {**verdicts, "compatibilities": {identity: "expected legal"},
                   "claims": {identity: (REACH, "first strike")}}
        with patch("card_class_mutation.execute", return_value=failing), \
                self.assertRaisesRegex(ValueError, f"compatibility {REACH} with first strike"):
            foundation_template.exit_check(ROOT, job, "/adapter")


if __name__ == "__main__":
    unittest.main()
