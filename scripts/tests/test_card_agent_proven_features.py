"""The registry decides which features the engine has proof of, and so which cards are free."""
from __future__ import annotations

import json
from pathlib import Path
import tempfile
import copy
import subprocess
import unittest

import card_agent_proven_features as features
import card_agent_private_proof as private_proof
import registry_fixture

ROOT = Path(__file__).resolve().parents[2]
POLICY = ROOT / "policy/proven-features.json"


def policy(*entries) -> dict:
    return {"schema": 2, "features": list(entries)}


def entry(name="flying", **changes) -> dict:
    value = {"name": name, "description": name + " (CR 702.9)", "keywords": [name], "proof": [], }
    result = {**value, **changes}
    if result.get("substitutable"):
        result.setdefault("subject_contract", {"role": "attacker"})
    return result


def written(directory, value) -> Path:
    path = Path(directory) / "proven-features.json"
    path.write_text(json.dumps(value), encoding="utf-8")
    return path


class ShippedPolicy(unittest.TestCase):
    def test_the_policy_in_the_tree_loads(self):
        self.assertTrue(features.features(POLICY))

    def test_every_substitutable_feature_is_proven(self):
        proven = {keyword.lower() for entry in features.features(POLICY) if entry["proof"]
                  for keyword in entry.get("keywords") or ()}
        self.assertEqual(set(features.substitutable(POLICY)) - proven, set())

    def test_the_class_lane_generates_cases_only_for_substitutable_keywords(self):
        from scripts import card_class_cases as classes
        self.assertEqual(classes.proven_features.substitutable(), features.substitutable())

    def test_every_feature_is_described_for_a_packet_contract(self):
        described = features.described(POLICY)
        self.assertEqual(set(described), {value["name"] for value in features.features(POLICY)})
        self.assertTrue(all(text.strip() for text in described.values()))

    def test_every_proof_reference_names_a_public_case_or_reviewed_private_test(self):
        from scripts import card_class_cases as classes
        entries = features.features(POLICY)
        referenced = frozenset(case for value in entries for case in value["proof"])
        cases = (set(classes.foundation_cases(ROOT)) | features.live_set_proof_ids(ROOT)
                 | set(private_proof.reviewed(ROOT, referenced)))
        for value in entries:
            with self.subTest(feature=value["name"]):
                self.assertEqual([case for case in value["proof"] if case not in cases], [])


class PublicSetProofIndex(unittest.TestCase):
    def test_only_correctly_scoped_set_case_with_expectation_is_indexed(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            folder = root / "compliance/cases/sets/TST"
            folder.mkdir(parents=True)
            (folder / "real.mtg").write_text('id = "set.TST.real";\ntags = ["set:TST"];\n')
            (folder / "real.check").write_text('legal;\n')
            (folder / "wrong.mtg").write_text('id = "set.OTHER.wrong";\ntags = ["set:TST"];\n')
            (folder / "wrong.check").write_text('legal;\n')
            (folder / "unchecked.mtg").write_text('id = "set.TST.unchecked";\ntags = ["set:TST"];\n')
            (folder / "generated.mtg").write_text('id = "set.TST.generated";\ntags = ["set:TST", "class:generated"];\n')
            (folder / "generated.check").write_text('legal;\n')
            self.assertEqual(features.live_set_proof_ids(root), frozenset({"set.TST.real"}))


class ReconciledScope(unittest.TestCase):
    """A proof reference covers what its cases exercise; a variant they do not exercise keeps its card waiting.

    Printed text is taken from the Oracle catalog. The broad entry is proven and a narrower unproven entry names
    each uncovered variant, so a card naming one still waits even though the broad entry also names it.
    """

    def waiting(self, text, keywords=()):
        """What the card waits on in the default registry: the checked-in one, or the fixture a test installs."""
        return set(features.unproven({"oracle_text": text, "keywords": list(keywords)}))

    def test_typed_landwalk_is_proven_and_supertype_walks_wait_for_their_foundation(self):
        # The supertype family stated unbuilt, as a foundation in flight finds it.
        registry_fixture.install(self, built=("landwalk",), unbuilt=("supertype-landwalk",))
        self.assertEqual(self.waiting("Swampwalk", ["Landwalk", "Swampwalk"]), set())
        self.assertEqual(self.waiting("Desertwalk", ["Desertwalk", "Landwalk"]), set())
        supertype = {"supertype-landwalk"}
        self.assertEqual(self.waiting("Legendary landwalk", ["Landwalk", "Legendary landwalk"]), supertype)
        # Batch edd316af (2026-09-25) made snow landwalk a keyword of the family for its class template, and the
        # family keeps the text pattern: Scryfall prints Zombie Musher's keywords as Landwalk and Regenerate.
        for keywords in (["Landwalk", "Snow landwalk"], ["Landwalk", "Regenerate"]):
            self.assertEqual(self.waiting("Snow landwalk\n{S}: Regenerate this creature.", keywords),
                             supertype)                                                # Zombie Musher
        # A walk over snow lands of one subtype waits: on the supertype family, or on the snow-subtype family
        # a foundation splits off it (corpus-fnd-e68fb040, 2026-09-24), whichever names the text.
        snow_subtype = self.waiting("Snow swampwalk", ["Landwalk", "Swampwalk"])
        self.assertTrue(snow_subtype)
        self.assertLessEqual(snow_subtype, {"supertype-landwalk", "snow-subtype-landwalk"})
        # Built, the supertype family holds nothing back.
        registry_fixture.install(self, built=("landwalk", "supertype-landwalk"))
        self.assertEqual(self.waiting("Legendary landwalk", ["Landwalk", "Legendary landwalk"]), set())

    def test_banding_and_bands_with_other_are_proven(self):
        """Batch f8f6a2c4 (2026-09-24) registered bands with other from the Tolaria foundation."""
        self.assertEqual(self.waiting("Banding", ["Banding"]), set())
        # Scryfall lists no keyword on most of these cards; the text pattern names the family.
        self.assertEqual(self.waiting("Bands with other Legends"), set())

    def test_trample_is_proven_but_trample_over_planeswalkers_is_not(self):
        registry_fixture.install(self, built=("trample",), unbuilt=("trample-over-planeswalkers",))
        self.assertEqual(self.waiting("Trample", ["Trample"]), set())
        self.assertEqual(self.waiting("Trample over planeswalkers", ["Trample"]),
                         {"trample-over-planeswalkers"})

    def test_entering_tapped_is_proven_by_registered_wording_and_other_forms_name_no_family(self):
        """Batch 0054367c (2026-09-23) proved the all-permanents wording; batch 777f82e3 (2026-09-24) the
        Amulet foundation, which narrowed the conditional family to the one wording its proofs run. Every
        other conditional, compound or selected-subject form names no registered feature now, so it falls
        to the compiler audit; the other-permanents family still waits on its foundation."""
        self.assertEqual(self.waiting("This land enters tapped.\n{T}: Add {U} or {B}."), set())
        self.assertEqual(self.waiting("Permanents enter tapped."), set())
        conditional = {"oracle_text": "This land enters tapped unless a player has two or more opponents.",
                       "keywords": []}
        self.assertIn("enters-tapped-conditional-compound", features.named(conditional, POLICY))
        self.assertEqual(self.waiting(conditional["oracle_text"]), set())
        for text in ("This land enters tapped unless you control a Plains.",
                     "If you control two or more other lands, this land enters tapped.\n"
                     "This land enters tapped if an opponent controls more lands.",
                     "This land enters tapped with two storage counters on it.",
                     "This creature enters tapped and attacking."):
            with self.subTest(text=text):
                self.assertNotIn("enters-tapped-conditional-compound", features.named({"oracle_text": text,
                                                                                        "keywords": []}, POLICY))
                self.assertEqual(self.waiting(text), set())
        other = "enters-tapped-other-permanents"
        registry_fixture.install(self, unbuilt=(other,))
        self.assertEqual(self.waiting("Creatures your opponents control enter tapped."), {other})
        registry_fixture.install(self, built=(other,))
        self.assertEqual(self.waiting("Creatures your opponents control enter tapped."), set())

    def test_protection_and_cumulative_upkeep_are_proven_only_for_their_registered_wordings(self):
        """Protection (batch 1ffb7762, 2026-09-24) is registered by the five fixed-colour wordings its proofs
        run; cumulative upkeep (batch 0054367c, 2026-09-23) by its three exact costs. Any other wording names
        no registered feature, so it falls to the compiler audit rather than being called proven."""
        self.assertEqual(self.waiting("Protection from red", ["Protection"]), set())
        self.assertNotIn("protection", features.named({"oracle_text": "Protection from artifacts",
                                                       "keywords": ["Protection"]}, POLICY))
        for text in ("Cumulative upkeep {1}.", "Cumulative upkeep—Pay 1 life.",
                     "Cumulative upkeep—Put a -1/-1 counter on this creature."):
            with self.subTest(text=text):
                self.assertIn("cumulative-upkeep", features.named({"oracle_text": text, "keywords": []}, POLICY))
                self.assertEqual(self.waiting(text), set())
        for text in ("Cumulative upkeep—Sacrifice a land.", "Cumulative upkeep—Pay 2 life."):
            with self.subTest(text=text):
                self.assertNotIn("cumulative-upkeep", features.named({"oracle_text": text, "keywords": []}, POLICY))

    def test_first_strike_regeneration_and_fear_are_proven(self):
        self.assertEqual(self.waiting("First strike", ["First strike"]), set())
        self.assertEqual(self.waiting("{B}: Regenerate this creature.", ["Regenerate"]), set())
        self.assertEqual(self.waiting("Fear", ["Fear"]), set())


class BuiltSchedulingFamilies(unittest.TestCase):
    """A hand-written scheduling family stops serializing packets once the registry cites its proof."""

    def test_the_built_scheduling_families_are_referenced_and_the_unbuilt_ones_are_not(self):
        """Batch 54289f01 (2026-09-24) built the world rule and the next-upkeep draw, batch 1ffb7762 protection
        from a colour, batch f8f6a2c4 banding with other, and batch 0fc26aa2 menace. The registry states each
        family's proof, built or not, so a foundation that registers one does not change what this checks."""
        from scripts import card_agent_optimistic_capability as capability
        built = ("legend-rule", "snow", "end-of-combat", "cumulative-upkeep", "world-rule", "next-upkeep-draw",
                 "protection", "bands-with-other", "menace")
        registry_fixture.install(self, built=built, unbuilt=("double-strike",))
        referenced = capability.FamilyPolicy.from_entries(features.features()).referenced
        self.assertLessEqual(set(built), referenced)
        self.assertNotIn("double-strike", referenced)
        self.assertTrue({"legend-rule", "snow", "end-of-combat"} <= set(capability.FAMILIES))


class Validation(unittest.TestCase):
    def rejects(self, value, directory):
        with self.assertRaises(ValueError):
            features.features(written(directory, value))

    def test_a_missing_policy_is_a_broken_tree_not_an_empty_registry(self):
        with tempfile.TemporaryDirectory() as directory:
            with self.assertRaises(OSError):
                features.features(Path(directory) / "absent.json")

    def test_registry_byte_limit_allows_growth_and_still_refuses_oversize(self):
        with tempfile.TemporaryDirectory() as directory:
            path = written(directory, policy(entry()))
            # A valid registry may grow past the original 256 KiB bound.
            text = path.read_text(encoding="utf-8")
            path.write_text(text + " " * (300 * 1024 - len(text)), encoding="utf-8")
            self.assertEqual(features.features(path, fresh=True)[0], entry())
            path.write_text(text + " " * features.MAX_BYTES, encoding="utf-8")
            with self.assertRaisesRegex(ValueError, "bounded regular file"):
                features.features(path, fresh=True)

    def test_it_rejects_a_malformed_registry(self):
        with tempfile.TemporaryDirectory() as directory:
            self.rejects({"schema": 1, "features": [entry()]}, directory)
            self.rejects(policy(), directory)
            self.rejects(policy(entry(), entry()), directory)          # duplicate name
            self.rejects(policy(entry(description="")), directory)
            self.rejects(policy({"name": "x", "description": "x", "proof": []}), directory)  # names nothing
            self.rejects(policy(entry(proof="a case")), directory)

    def test_each_family_declares_whether_a_class_template_expresses_it(self):
        with tempfile.TemporaryDirectory() as directory:
            shape = dict(keywords=None, text_patterns=["when this creature enters, you gain"], shape="flying")
            self.rejects(policy(entry(template="keywords")), directory)               # unknown kind
            self.rejects(policy(entry(template=None)), directory)
            self.rejects(policy(entry(template="none")), directory)                    # no reason
            for reason in ("", " a keyword ", "two\nlines", "x" * (features.MAX_TEMPLATE_REASON + 1), 3):
                self.rejects(policy(entry(template="none", template_reason=reason)), directory)
            self.rejects(policy(entry(template="keyword", template_reason="why")), directory)
            self.rejects(policy(entry(template_reason="why")), directory)              # a reason for nothing
            self.rejects(policy(entry(template="shape")), directory)                   # no registered shape
            self.rejects(policy(entry(template="keyword", **shape)), directory)        # a shape entry is a shape
            self.rejects(policy(entry(template="none", template_reason="why", **shape)), directory)
            self.rejects(policy(entry(name="world-rule", keywords=None, text_patterns=["world"],
                                      template="keyword")), directory)                 # keyword without keywords
            self.rejects(policy(entry(template="none", template_reason="why",
                                      proof=["foundation.combat.flying_rejects_ground_blocker"],
                                      substitutable=True, subject="flyer")), directory)
            for value in (entry(), entry(template="keyword"), entry(template="none", template_reason="a reason"),
                          entry(template="shape", **shape)):
                with self.subTest(value=value):
                    self.assertEqual(features.features(written(directory, policy(value)), fresh=True)[0], value)

    def test_a_hold_is_one_line_on_an_unbuilt_family(self):
        with tempfile.TemporaryDirectory() as directory:
            for reason in ("", "   ", " padded ", "two\nlines", "x" * (features.MAX_HOLD + 1), 3, None, ["why"]):
                with self.subTest(reason=reason):
                    self.rejects(policy(entry(hold=reason)), directory)
            # Proof ends a hold: a built family carries none.
            self.rejects(policy(entry(hold="not yet", proof=["foundation.combat.flying_rejects_ground_blocker"])),
                         directory)
            value = entry(template="none", template_reason="a reason", hold="planeswalkers are not implemented")
            path = written(directory, policy(value, entry(name="reach")))
            self.assertEqual(features.features(path, fresh=True)[0], value)
            self.assertEqual(features.held(path), {"flying": "planeswalkers are not implemented"})

    def test_the_tree_holds_trample_over_planeswalkers_until_planeswalkers_are_in_scope(self):
        """The owner held it on 2026-09-25 and, on 2026-10-05, kept it held behind planeswalker-card-type's
        foundation, which builds attacks on planeswalkers. Lifting the hold is the owner's decision, and changes
        this test with it."""
        holds = features.held(POLICY)
        self.assertIn("planeswalkers are not implemented", holds["trample-over-planeswalkers"])
        for value in features.features(POLICY):
            with self.subTest(family=value["name"]):
                self.assertFalse("hold" in value and value["proof"])

    def test_the_tree_holds_encore_until_attacks_name_their_own_defender(self):
        """corpus-fnd-a8046608 returned needs_foundation on 1d5967b642: encore's tokens attack several opponents
        in one combat, and main sends every attacker at one defender and ends blocking after one declaration.
        Per-attacker defenders belong to planeswalker-card-type's reviewed foundation, so encore waits for it on
        main and then owns per-defending-player blocks, which its description now names for the planner."""
        holds = features.held(POLICY)
        self.assertIn("planeswalker-card-type", holds["encore"])
        encore = next(value for value in features.features(POLICY) if value["name"] == "encore")
        self.assertIn("each defending player declares blockers", encore["description"])

    def test_the_tree_holds_partner_until_commander_is_in_scope(self):
        """The owner held it on 2026-09-27: partner only modifies commander deck construction (CR 702.124), and
        the engine has no commander identity, pregame selection or pair legality for a foundation to prove
        (corpus-fnd-edd494e3, Rograkh, Son of Rohgahh). Partner with pairs the same way, so it is the same held
        family rather than one that would plan a foundation beside the hold."""
        holds = features.held(POLICY)
        self.assertIn("commander is not in scope", holds["partner"])
        self.assertIn("partner with pairs the same way", holds["partner"])
        for printed in ("Partner", "Partner with"):
            self.assertIn("partner", features.named({"keywords": [printed]}, POLICY))
        self.assertNotIn("partner", features.named({"keywords": ["Friends forever"]}, POLICY))

    def test_the_tree_classifies_every_family(self):
        for value in features.features(POLICY):
            with self.subTest(family=value["name"]):
                self.assertIn(value.get("template"), features.TEMPLATE_KINDS)
                self.assertEqual("template_reason" in value, value["template"] == "none")

    def test_a_substitutable_feature_needs_a_proof_subject_and_contract(self):
        with tempfile.TemporaryDirectory() as directory:
            proven = dict(proof=["foundation.combat.flying_rejects_ground_blocker"], substitutable=True)
            self.rejects(policy(entry(**proven)), directory)                        # no subject
            self.rejects(policy(entry(**proven, subject="")), directory)
            self.rejects(policy(entry(**{**proven, "proof": []}, subject="flyer")), directory)
            self.rejects(policy(entry(**proven, subject="flyer", subject_contract={})), directory)
            path = written(directory, policy(entry(**proven, subject="flyer")))
            self.assertEqual(features.substitutable(path),
                             {"flying": (features.CaseTemplate("foundation.combat.flying_rejects_ground_blocker",
                                 "flyer", features.SubjectContract(features.SubjectRole.ATTACKER),
                         keywords=frozenset({"flying"})),)})

    def test_template_contracts_are_closed_and_alternatives_need_linked_proof(self):
        with tempfile.TemporaryDirectory() as directory:
            base = entry(proof=["foundation.primary"], subject="flyer", substitutable=True)
            for contract in ({}, {"role": "unreviewed"}, {"role": "attacker", "anything": True},
                             {"role": "blocker", "maximum_power": True},
                             {"role": "blocker", "maximum_power": 2**63},
                             {"role": "blocker", "excluded_keywords": ["Flying"]}):
                self.rejects(policy({**base, "subject_contract": contract}), directory)
            alternate = {"case": "foundation.alternate", "subject": "blocker",
                         "subject_contract": {"role": "blocker"}}
            self.rejects(policy({**base, "alternatives": [alternate]}), directory)
            linked = {**base, "proof": ["foundation.primary", "foundation.alternate"],
                      "alternatives": [alternate]}
            self.assertEqual(len(features.substitutable(written(directory, policy(linked)))["flying"]), 2)
            self.rejects(policy({**linked, "alternatives": [alternate, alternate]}), directory)

    def test_contracts_enforce_role_and_numeric_boundaries(self):
        contracts = features.substitutable(POLICY)
        flyer, blocker = contracts["flying"]
        self.assertTrue(flyer.accepts(frozenset({"flying"}), 2, 4))
        self.assertFalse(flyer.accepts(frozenset({"flying", "defender"}), 2, 4))
        self.assertTrue(blocker.accepts(frozenset({"flying", "defender"}), 23, 1))
        self.assertFalse(blocker.accepts(frozenset({"flying", "defender", "reach"}), 2, 4))
        # A cast subject is neither attacker nor blocker, so defender does not refuse it.
        flash = contracts["flash"][0]
        self.assertEqual(flash.contract.role, features.SubjectRole.SPELL)
        self.assertTrue(flash.accepts(frozenset({"flash", "defender"}), 0, 5))
        lifelink = contracts["lifelink"][0]
        self.assertEqual(lifelink.life_gain, "A")
        self.assertTrue(lifelink.accepts(frozenset({"lifelink", "trample"}), 19, 1))
        # Only the controller's life is asserted, so a deathtouch lifelinker killing the blocker changes nothing.
        self.assertTrue(lifelink.accepts(frozenset({"deathtouch", "lifelink"}), 2, 3))
        self.assertFalse(lifelink.accepts(frozenset({"lifelink"}), 0, 1))
        self.assertFalse(lifelink.accepts(frozenset({"lifelink"}), 20, 1))
        reach = contracts["reach"][0]
        self.assertTrue(reach.accepts(frozenset({"reach", "defender"}), 19, 1))
        # The reach case asserts the legal block, not the flyer's survival: no power bound, deathtouch compatible.
        self.assertTrue(reach.accepts(frozenset({"reach"}), 20, 1))
        self.assertTrue(reach.accepts(frozenset({"deathtouch", "reach"}), 1, 2))
        self.assertFalse(reach.accepts(frozenset({"flying", "reach"}), 1, 2))
        self.assertFalse(reach.accepts(frozenset({"reach"}), 2, 0))
        # The contract alone does not know its case's keyword: an allowlist refuses what it does not name.
        self.assertFalse(flyer.contract.accepts(frozenset({"flying"}), 2, 4))
        self.assertTrue(flyer.contract.accepts(frozenset({"flying"}), 2, 4, frozenset({"flying"})))


class Readiness(unittest.TestCase):
    """A card is ready when every feature it names is proven, by keyword or by text."""

    def setUp(self):
        self.directory = tempfile.TemporaryDirectory()
        self.addCleanup(self.directory.cleanup)
        self.path = written(self.directory.name, policy(
            entry("flying", proof=["foundation.combat.flying_rejects_ground_blocker"],
                  substitutable=True, subject="flyer"),
            entry("landwalk", keywords=["landwalk", "forestwalk"]),
            entry("enters-tapped", keywords=[], text_patterns=["enters tapped"]),
        ))

    def test_a_card_naming_only_proven_features_is_ready(self):
        card = {"name": "Drake", "keywords": ["Flying"], "oracle_text": "Flying"}
        self.assertEqual(features.named(card, self.path), {"flying"})
        self.assertTrue(features.ready(card, self.path))

    def test_a_keyword_the_engine_cannot_run_holds_the_card_back(self):
        card = {"name": "Cat Warriors", "keywords": ["Forestwalk"], "oracle_text": "Forestwalk"}
        self.assertEqual(features.unproven(card, self.path), {"landwalk"})
        self.assertFalse(features.ready(card, self.path))

    def test_a_feature_with_no_keyword_is_found_in_the_text(self):
        land = {"name": "Dwarven Ruins", "oracle_text": "Dwarven Ruins enters tapped."}
        self.assertEqual(features.unproven(land, self.path), {"enters-tapped"})

    def test_reminder_text_does_not_name_a_feature(self):
        card = {"name": "Reminder", "oracle_text": "Vigilance (Attacking doesn't cause it to enters tapped.)"}
        self.assertEqual(features.named(card, self.path), frozenset())

    def test_a_card_naming_nothing_registered_is_ready(self):
        """The registry proves features; it does not claim to know every ability that exists."""
        self.assertTrue(features.ready({"name": "Bear", "oracle_text": ""}, self.path))


class Unlocks(unittest.TestCase):
    """Foundation work is ranked by the cards proving it would release."""

    def setUp(self):
        self.directory = tempfile.TemporaryDirectory()
        self.addCleanup(self.directory.cleanup)
        self.root = Path(self.directory.name)
        self.policy = written(self.root, policy(
            entry("flying", proof=["foundation.combat.flying_rejects_ground_blocker"],
                  substitutable=True, subject="flyer"),
            entry("trample"),
            entry("landwalk", keywords=["forestwalk"]),
        ))
        cards, audit = [], []
        for index, (text, keywords, status) in enumerate([
                ("Trample", ["Trample"], "parsed"),          # one unproven feature: counts for trample
                ("Trample", ["Trample"], "parsed"),
                ("Forestwalk", ["Forestwalk"], "parsed"),    # one unproven feature: counts for landwalk
                ("Trample, forestwalk", ["Trample", "Forestwalk"], "parsed"),   # two: counts for neither
                ("Flying", ["Flying"], "parsed"),            # proven: free already
                ("Trample", ["Trample"], "unsupported")]):   # does not compile: a pioneer's business
            oracle = f"0000000{index}-0000-0000-0000-00000000000{index}"
            cards.append({"name": f"Card {index}", "oracle_id": oracle,
                          "oracle_text": text, "keywords": keywords})
            audit.append({"name": f"Card {index}", "oracle_id": oracle, "status": status,
                          "blockers": [] if status == "parsed" else [{"gap_kind": "unsupported_syntax"}]})
        sets = self.root / "fixtures/cards/sets/TST"
        sets.mkdir(parents=True)
        (sets / "candidates.jsonl").write_text("".join(json.dumps(c) + "\n" for c in cards), encoding="utf-8")
        (sets / "audit.json").write_text(json.dumps({"cards": audit}), encoding="utf-8")
        for card in cards:
            self.support("TST", card["oracle_id"], "pending")

    def support(self, code, oid, status):
        shard = self.root / "fixtures/card-support" / code / "cards" / oid[:2] / (oid + ".json")
        shard.parent.mkdir(parents=True, exist_ok=True)
        shard.write_text(json.dumps({"oracle_id": oid, "verification_status": status}), encoding="utf-8")
        return shard

    def test_it_ranks_a_feature_by_the_cards_it_alone_holds_back(self):
        ranked = features.unlocks(self.root, self.policy)
        self.assertEqual([(row["feature"], row["pending_single_feature"]) for row in ranked],
                         [("trample", 2), ("landwalk", 1)])
        self.assertEqual([card["name"] for card in ranked[0]["witnesses"]], ["Card 0", "Card 1"])
        self.assertEqual([card["oracle_id"] for card in ranked[0]["witnesses"]], ranked[0]["oracle_ids"])
        self.assertEqual(ranked[0]["sets"], ["TST"])

    def test_a_card_waiting_on_two_features_is_counted_under_neither(self):
        """It comes free only when both are proven, so it must not inflate either one's case."""
        ranked = {row["feature"]: row for row in features.unlocks(self.root, self.policy)}
        self.assertEqual(ranked["trample"]["pending_multi_feature"], 1)
        self.assertEqual(ranked["trample"]["also_waiting_on"], ["landwalk"])

    def test_a_proven_feature_is_not_work_and_a_card_that_does_not_compile_is_not_counted(self):
        ranked = {row["feature"]: row for row in features.unlocks(self.root, self.policy)}
        self.assertNotIn("flying", ranked)
        self.assertEqual(ranked["trample"]["pending_single_feature"], 2)

    def test_reprints_count_once_and_verified_oracles_do_not_count_as_new_consumers(self):
        source = self.root / "fixtures/cards/sets/TST"
        other = source.parent / "REP"
        other.mkdir()
        for name in ("candidates.jsonl", "audit.json"):
            (other / name).write_bytes((source / name).read_bytes())
        cards = [json.loads(line) for line in (source / "candidates.jsonl").read_text().splitlines()]
        for card in cards:
            self.support("REP", card["oracle_id"], "pending")
        ranked = {row["feature"]: row for row in features.unlocks(self.root, self.policy)}
        self.assertEqual(ranked["trample"]["pending_single_feature"], 2)
        self.assertEqual(ranked["trample"]["pending_multi_feature"], 1)
        self.assertEqual(ranked["trample"]["witnesses"][0]["sets"], ["REP", "TST"])
        self.support("REP", cards[0]["oracle_id"], "verified")
        ranked = {row["feature"]: row for row in features.unlocks(self.root, self.policy)}
        self.assertEqual(ranked["trample"]["pending_single_feature"], 1)
        self.assertNotIn(cards[0]["oracle_id"], ranked["trample"]["oracle_ids"])

    def test_paired_only_features_remain_ranked_with_zero_single_feature_consumers(self):
        source = self.root / "fixtures/cards/sets/TST/candidates.jsonl"
        cards = [json.loads(line) for line in source.read_text().splitlines()]
        for card in cards[:3]:
            self.support("TST", card["oracle_id"], "verified")
        ranked = features.unlocks(self.root, self.policy)
        self.assertEqual([row["feature"] for row in ranked], ["landwalk", "trample"])
        self.assertTrue(all(row["pending_single_feature"] == 0 for row in ranked))
        self.assertTrue(all(row["pending_multi_feature"] == 1 for row in ranked))
        self.assertTrue(all(row["paired_oracle_ids"] == [cards[3]["oracle_id"]] for row in ranked))

    def test_verified_support_outside_the_audited_sets_also_excludes_a_consumer(self):
        oid = "00000000-0000-0000-0000-000000000000"
        self.support("OLD", oid, "verified")
        ranked = {row["feature"]: row for row in features.unlocks(self.root, self.policy)}
        self.assertEqual(ranked["trample"]["pending_single_feature"], 1)
        self.assertNotIn(oid, ranked["trample"]["oracle_ids"])

    def test_absent_support_is_unknown_and_mismatched_identity_rejects(self):
        oid = "00000000-0000-0000-0000-000000000000"
        shard = self.support("TST", oid, "pending")
        shard.unlink()
        ranked = {row["feature"]: row for row in features.unlocks(self.root, self.policy)}
        self.assertEqual(ranked["trample"]["pending_single_feature"], 1)
        shard.write_text(json.dumps({"oracle_id": "another", "verification_status": "pending"}))
        with self.assertRaisesRegex(ValueError, "another Oracle ID"):
            features.unlocks(self.root, self.policy)


if __name__ == "__main__":
    unittest.main()


class InheritedBoundaryRuleTests(unittest.TestCase):
    """Batch 8c662ecb (2026-09-27): foundation candidates frozen on older bases carried hybrid-mana's pre-rule
    boundaries, and repeating their reviews under the new version-migration rule refused all three."""

    def entries(self):
        registry = json.loads(Path(features.POLICY).read_text())
        old = copy.deepcopy(registry)
        entry = next(item for item in old['features'] if item['name'] == 'hybrid-mana')
        entry['boundaries'] = [name for name in entry['boundaries'] if name != 'version-migration']
        return registry, old, entry

    def test_an_inherited_entry_escapes_a_rule_added_after_its_base(self):
        registry, old, entry = self.entries()
        with self.assertRaisesRegex(ValueError, 'must also list version-migration'):
            features.decode(old)
        self.assertEqual(features.decode(old, inherited=copy.deepcopy(old)), tuple(old['features']))
        # An entry the candidate wrote itself meets every rule.
        changed = copy.deepcopy(old)
        next(item for item in changed['features'] if item['name'] == 'hybrid-mana')['description'] += ' (edited)'
        with self.assertRaisesRegex(ValueError, 'must also list version-migration'):
            features.decode(changed, inherited=old)
        # The current registry needs no exemption.
        features.decode(registry)

    def test_committed_entries_read_their_base(self):
        import card_agent_foundation_family as family
        _, old, _ = self.entries()
        with tempfile.TemporaryDirectory() as directory:
            repo = Path(directory)
            run = lambda *args: subprocess.run(('git', *args), cwd=repo, check=True, capture_output=True, text=True)
            run('init', '-q'); run('config', 'user.email', 't@e'); run('config', 'user.name', 't')
            path = repo / family.REGISTRY
            path.parent.mkdir(parents=True)
            path.write_text(json.dumps(old))
            run('add', '.'); run('commit', '-qm', 'base')
            base = run('rev-parse', 'HEAD').stdout.strip()
            with self.assertRaisesRegex(ValueError, 'version-migration'):
                family.committed_entries(repo, base)
            self.assertEqual(len(family.committed_entries(repo, base, base)), len(old['features']))
            self.assertEqual(len(family.worktree_entries(repo, base)), len(old['features']))
