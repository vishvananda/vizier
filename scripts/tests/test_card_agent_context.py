"""Bounded context preserves mechanics from every assigned card."""

from pathlib import Path
import copy
import sys
import tempfile
import unittest
from unittest import mock


sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import card_agent_context as context


BANDING = (
    "First strike; banding (Any creatures with banding, and up to one without, "
    "can attack in a band. Bands are blocked as a group. If any creatures with "
    "banding you control are blocking or being blocked by a creature, you divide "
    "that creature's combat damage, not its controller, among any of the creatures "
    "it's being blocked by or is blocking.)"
)


def job_with_texts(*texts):
    return {
        "capability_id": "drk.parsed.02.f8f91ef2b",
        "set_code": "DRK",
        "cards": [{"case_id": f"set.DRK.assigned-{index}",
                   "case_path": f"compliance/cases/sets/DRK/assigned-{index}.mtg",
                   "source": {"oracle_text": text}}
                  for index, text in enumerate(texts)],
        "path_grant": {"exact": []},
        "evidence": {"foundation_cases": [], "roundtrip_tests": []},
    }


class CardContextTests(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.root = Path(temporary.name)

    def fixture(self, relative, source, checks="legal;\n"):
        path = self.root / relative
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(source, encoding="utf-8")
        path.with_suffix(".check").write_text(checks, encoding="utf-8")
        return path

    def regeneration_fixture(self):
        return self.fixture(
            "compliance/cases/foundation/05-effects/regeneration-replaces-destruction.mtg",
            f'id = "{context.REGENERATION_CASE}";\n'
            "actions { A activate $creature ability printed 1;\n"
            "A cast @destroy_creature as $destroy targeting $creature; }\n",
            "legal;\n$creature.zone = battlefield;\n$creature.tapped = true;\n"
            "$creature.damage = 0;\nstack.objects = [];\n",
        )

    def continuation_fixture(self):
        for name in ("resolution_evaluation", "evaluator"):
            self.fixture(f"{context.GAME_OWNER}{name}.rs", "// assigned-base owner\n")
        self.fixture(f"{context.GAME_OWNER}resolution_evaluation_catalog_tests.rs",
                     "assert!(definition.resolution_payment.is_none());\n")
        self.fixture(f"{context.CHECKPOINT_OWNER}_evaluation_work_tests.rs",
                     "let bytes = encode_checkpoint_bytes(engine);\n"
                     "let retry = engine.submit_tracked(meta, command.clone());\n"
                     "assert!(retry.replayed);\n")

    def continuation_job(self):
        job = job_with_texts("Draw a card, then discard a card.")
        job["job_kind"] = "typed-foundation"
        job["path_grant"]["exact"] = [f"{context.GAME_OWNER}chosen_discard.rs"]
        return job

    def registry(self):
        policy = Path(__file__).resolve().parents[2] / context.PROVEN_FEATURES
        target = self.root / context.PROVEN_FEATURES
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_bytes(policy.read_bytes())

    def test_a_harvest_card_is_shown_the_proof_of_the_rules_it_names(self):
        # Packet 12eb8bd2 (2026-10-23): five bounce lands, no foundation cases in the assignment and none in
        # the context, so the editor returned needs_foundation for proof the registry already held.
        self.registry()
        job = job_with_texts("This land enters tapped.\nWhen this land enters, return a land you control to "
                             "its owner's hand.\n{T}: Add {W}{U}.")
        job["cards"][0].update(name="Azorius Chancery", oracle_id="189fc8f4-17ac-4f1d-82c8-8401445bdaf4")
        rendered = context.build_implementation_context(self.root, job)
        self.assertIn("# Registered foundation proof", rendered)
        self.assertIn("foundation.land_entry_return.self", rendered)
        self.assertIn("cards: Azorius Chancery (189fc8f4-17ac-4f1d-82c8-8401445bdaf4)", rendered)
        self.assertLess(rendered.index("# Registered foundation proof"), rendered.index("# Exact owner excerpts"))

    def test_registered_proof_is_bounded_and_absent_without_a_registry(self):
        job = job_with_texts("This land enters tapped.\nWhen this land enters, return a land you control to "
                             "its owner's hand.")
        job["cards"][0].update(name="Azorius Chancery", oracle_id="o")
        self.assertEqual(context.registered_proof(self.root, job), [])
        self.registry()
        self.assertEqual(len(context.registered_proof(self.root, job)), 4)   # heading, note, two rules
        with mock.patch.object(context, "PROOF_BUDGET", 600):
            sections = context.registered_proof(self.root, job)
        self.assertEqual(len(sections), 4)
        self.assertTrue(sections[-1].startswith("[1 more registered rules omitted"), sections[-1])
        self.assertLessEqual(context.rendered_size(sections[:-1]), 600)

    def test_continuation_context_routes_both_editors_without_grant_changes(self):
        self.continuation_fixture()
        for profile in ("luna-edit", "astra-implement"):
            job = self.continuation_job()
            job["execution_profile"] = profile
            original = copy.deepcopy(job)
            rendered = context.build_implementation_context(self.root, job)
            self.assertEqual(job, original)
            for required in (
                "resolution_evaluation*.rs", "game/evaluator*.rs", "typed invocation context",
                "published_live_programs_do_not_bypass_separate_resolution_handlers",
                "return needs_review", "do not extend the write grant",
                "restore each tested decision/work yield", "full state/events",
                "production and checked modes", "replay and exact retries",
                "source departures and applied replacement facts", "audited quiescent setup",
                "definition.resolution_payment.is_none()", "assert!(retry.replayed)",
            ):
                self.assertIn(required, rendered)
            self.assertLessEqual(len(rendered.encode()), context.MAX_BYTES)
            self.assertLessEqual(context.rendered_size(context.continuation_context(self.root, job)),
                                 context.CONTINUATION_EXAMPLE_BUDGET)

    def test_continuation_guidance_requires_assigned_base_owners_and_relevant_grant(self):
        job = self.continuation_job()
        self.assertEqual(context.continuation_context(self.root, job), [])
        self.fixture(f"{context.GAME_OWNER}resolution_evaluation.rs", "// partial source\n")
        self.assertEqual(context.continuation_context(self.root, job), [])
        self.continuation_fixture()
        for kind in ("parsed-consumer", "compiler-cluster"):
            job["job_kind"] = kind
            self.assertEqual(context.continuation_context(self.root, job), [])
        job["job_kind"] = "typed-foundation"
        job["path_grant"]["exact"] = ["crates/vizier-content-magic/src/catalog.rs"]
        self.assertEqual(context.continuation_context(self.root, job), [])
        job["path_grant"]["exact"] = [f"{context.CHECKPOINT_OWNER}_evaluation_tests.rs"]
        self.assertTrue(context.continuation_context(self.root, job))

    def test_continuation_examples_are_bounded_and_preserve_required_notes(self):
        self.continuation_fixture()
        self.fixture(f"{context.GAME_OWNER}resolution_evaluation_catalog_tests.rs",
                     "definition.resolution_payment.is_none();" + "x" * context.MAX_BYTES)
        job = self.continuation_job()
        rendered = context.build_implementation_context(self.root, job)
        self.assertIn("# Continuation owners", rendered)
        self.assertIn("Preserve published_live_programs", rendered)
        self.assertNotIn("x" * 100, rendered)
        self.assertIn("assert!(retry.replayed)", rendered)
        self.assertLessEqual(len(rendered.encode()), context.MAX_BYTES)

    def test_continuation_notes_leave_room_for_roundtrip_and_case_evidence(self):
        self.continuation_fixture()
        job = self.continuation_job()
        job["path_grant"]["exact"] = []
        for index in range(30):
            relative = f"{context.GAME_OWNER}owner_{index}.rs"
            self.fixture(relative, ("// draw discard damage " * 8 + "\n") * 40)
            job["path_grant"]["exact"].append(relative)
        self.fixture("crates/vizier-content-magic-compiler/src/rules_text_tests.rs",
                     "let rendered_again = render();\n")
        job["evidence"]["roundtrip_tests"] = ["exact_roundtrip"]
        self.regeneration_fixture()
        job["evidence"]["foundation_cases"] = [context.REGENERATION_CASE]
        rendered = context.build_implementation_context(self.root, job)
        self.assertIn("# Continuation owners", rendered)
        self.assertIn("additional granted Rust owners omitted", rendered)
        self.assertIn("let rendered_again", rendered)
        self.assertIn("regeneration-replaces-destruction.check", rendered)
        self.assertLessEqual(len(rendered.encode()), context.MAX_BYTES)

    def test_round_robin_retains_later_mechanics_after_long_reminder(self):
        job = job_with_texts(BANDING,
                            "Flying\n{R}: This creature gets +1/+0 until end of turn. "
                            "Activate only once each turn.",
                            "Flying\n{U}{U}{U}: Regenerate this creature.",
                            "{3}: Regenerate this creature.")
        terms = context.context_terms(job)
        self.assertEqual(terms[:5], ["first", "flying", "regenerate", "strike", "gets"])
        self.assertIn("banding", terms)
        self.assertIn("once", terms)
        self.assertEqual(len(terms), context.MAX_TERMS)
        self.assertEqual(len(set(terms)), len(terms))
        self.assertEqual(terms, context.context_terms(job))

    def test_each_card_has_equal_term_opportunities(self):
        job = job_with_texts(*(f"shared " + " ".join(f"card{index}_term{term}" for term in range(30))
                              for index in range(4)))
        terms = context.context_terms(job)
        counts = [sum(term.startswith(f"card{index}_") for term in terms) for index in range(4)]
        self.assertLessEqual(max(counts) - min(counts), 1)
        self.assertEqual(len(terms), context.MAX_TERMS)
        self.assertEqual(terms.count("shared"), 1)

    def test_metadata_fills_unused_budget_and_mana_keeps_priority(self):
        job = job_with_texts("{T}: Add {G}.", "{B}: Regenerate this creature.")
        job["cluster"] = {"semantic_fragments": ["roundtrip serialization"]}
        terms = context.context_terms(job)
        self.assertEqual(terms[0], "mana")
        self.assertIn("regenerate", terms)
        self.assertIn("serialization", terms)
        self.assertLessEqual(len(terms), context.MAX_TERMS)

    def test_empty_planner_examples_receive_regeneration_pair_and_banding(self):
        regeneration = self.regeneration_fixture()
        self.fixture("compliance/cases/sets/2ED/banding.mtg",
                     'id = "set.2ED.banding";\ncase = "First strike and banding in combat";\n')
        job = job_with_texts(BANDING, "Flying", "{3}: Regenerate this creature.")
        rendered = context.build_implementation_context(self.root, job)
        self.assertIn("For regeneration, reuse", rendered)
        self.assertIn(str(regeneration.relative_to(self.root)), rendered)
        self.assertIn("regeneration-replaces-destruction.check", rendered)
        self.assertIn("A cast @destroy_creature", rendered)
        self.assertIn("$creature.tapped = true;", rendered)
        self.assertIn("$creature.damage = 0;", rendered)
        self.assertIn("banding.mtg", rendered)
        self.assertEqual(job["evidence"]["foundation_cases"], [])
        self.assertLessEqual(len(rendered.encode()), context.MAX_BYTES)

    def test_mechanic_guidance_does_not_depend_on_search_term_cap(self):
        job = job_with_texts(*(f"unique{index}" for index in range(context.MAX_TERMS)),
                            "{B}: Regenerate this creature.")
        self.assertNotIn("regenerate", context.context_terms(job))
        self.regeneration_fixture()
        rendered = context.build_implementation_context(self.root, job)
        self.assertIn("For regeneration, reuse", rendered)
        self.assertIn("regeneration-replaces-destruction.check", rendered)

    def test_regeneration_is_not_inferred_from_card_identity(self):
        job = job_with_texts("")
        job["cards"][0]["name"] = "Regenerate"
        self.regeneration_fixture()
        rendered = context.build_implementation_context(self.root, job)
        self.assertNotIn("For regeneration", rendered)
        self.assertNotIn("regeneration-replaces-destruction.mtg", rendered)

    def test_required_examples_are_deduplicated_and_include_checks(self):
        regeneration = self.regeneration_fixture()
        job = job_with_texts("{B}: Regenerate this creature.")
        job["evidence"]["foundation_cases"] = [context.REGENERATION_CASE]
        self.assertEqual(context.existing_required_cases(self.root, job), [regeneration])
        rendered = context.build_implementation_context(self.root, job)
        self.assertEqual(rendered.count("regeneration-replaces-destruction.mtg"), 1)
        self.assertEqual(rendered.count("regeneration-replaces-destruction.check"), 1)

    def test_example_pair_limits_lines_and_skips_oversized_pairs(self):
        path = self.regeneration_fixture()
        path.write_text(path.read_text() + "case line\n" * 100, encoding="utf-8")
        path.with_suffix(".check").write_text("check line\n" * 100, encoding="utf-8")
        rendered = context.build_implementation_context(
            self.root, job_with_texts("{B}: Regenerate this creature."))
        self.assertIn("[bounded: 60 lines omitted]", rendered)
        self.assertNotIn("91: case line", rendered)
        self.assertLessEqual(len(rendered.encode()), context.MAX_BYTES)
        path.with_suffix(".check").write_text("é" * context.MAX_BYTES, encoding="utf-8")
        rendered = context.build_implementation_context(
            self.root, job_with_texts("{B}: Regenerate this creature."))
        self.assertNotIn("regeneration-replaces-destruction.mtg", rendered)
        self.assertNotIn("regeneration-replaces-destruction.check", rendered)
        self.assertLessEqual(len(rendered.encode()), context.MAX_BYTES)


if __name__ == "__main__":
    unittest.main()
