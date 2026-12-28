"""Gap discovery turns the compiler gaps no registered family names into candidate families."""
import json
from contextlib import closing
from pathlib import Path
import sqlite3
import tempfile
import unittest

import card_agent_contract as contract
import card_agent_serialized_admission as serialized
import card_agent_foundation_family as foundation_family
import card_agent_gap_discovery as discovery
import card_agent_optimistic_capability as capability
import card_agent_proven_features as proven_features
import registry_fixture
from test_card_agent_optimistic_capability import card, fixture_policy_text

BASE = "a" * 40
DAY = "2026-09-25"


def blocker(clause, kind="unsupported_syntax", fragments=("ability:unsupported_syntax",)):
    return {"gap_kind": kind, "ability_clause": clause, "semantic_fragments": list(fragments),
            "likely_primitives": [], "provisional_route": "B"}


def keyword(word):
    return blocker(word, "unsupported_keyword", [f"keyword:{word}"])


def equipment(number, name, text, clauses, code="TST"):
    return (code, card(name, text, ["Equip"], "Artifact — Equipment", number,
                       [keyword("equip"), blocker("equip {mana}"), *(blocker(clause) for clause in clauses)], code))


# The owner held the planeswalker card type and the saga layout (2026-09-25), so the registry names both and
# discovery folds their gaps into the held entries (`HeldFamilyTests`). The other fixtures test how discovery
# finds a card type or layout family, so their registry lacks the two entries and the transform layout, which
# the owner registered unbuilt with its boundaries on 2026-09-27.
HELD = ("planeswalker-card-type", "layout-saga")
SAGA_HOLD = "sagas need a layout foundation and a clean exemplar; held until planned deliberately"
WALKER_HOLD = ("planeswalkers are not implemented; attacking one needs a public protocol v2 change, planned as its "
               "own foundation when planeswalkers enter scope")
DISCOVERED = HELD + ("layout-transform",)
# Discovery fixtures need the library-look clause to be absent from their registry.
NEWLY_PROVEN = ("equip", "layout-transform", "scry",
                "you-may-look-at-the-top-card-of-your-library-327da3",
                "this-creature-can-t-be-blocked-by-creatures-57f3db")


def registry(held=False, transform_boundary=False):
    value = registry_fixture.value(unbuilt=('hybrid-mana', 'layout-split', 'layout-modal-dfc',
                                           'protection', 'legend-rule', *HELD, 'trample-over-planeswalkers'))
    transform = next((entry for entry in value["features"] if entry["name"] == "layout-transform"), None)
    value["features"] = [entry for entry in value["features"]
                         if entry["name"] not in NEWLY_PROVEN]
    if transform_boundary and transform is not None:
        value["features"].append({**transform, "proof": [],
                                  "boundaries": ["snapshot-codec", "state-schema", "version-migration"]})
        adventure = next(entry for entry in value["features"] if entry["name"] == "layout-adventure")
        adventure["proof"] = []
        adventure["boundaries"] = ["snapshot-codec", "state-schema", "version-migration"]
    if not held:
        value["features"] = [entry for entry in value["features"] if entry["name"] not in DISCOVERED]
    else:
        # These tests exercise the hold mechanism with the saga and planeswalker holds of 2026-09-25. The live
        # registry lifted both on 2026-10-05 (each is built as a foundation), so the fixture restores them rather
        # than track the policy.
        for entry in value["features"]:
            if entry["name"] == "layout-saga":
                entry["hold"] = SAGA_HOLD
                entry.pop("boundaries", None)
            elif entry["name"] == "planeswalker-card-type":
                entry["hold"] = WALKER_HOLD
                entry.pop("boundaries", None)
            elif entry["name"] == "trample-over-planeswalkers":
                entry["hold"] = WALKER_HOLD
    return proven_features.decode(value)


def policy(held=False, transform_boundary=False):
    return capability.FamilyPolicy.from_entries(registry(held, transform_boundary))


RULES = {"headings": {"equip": "702.6", "planeswalkers": "306", "loyalty abilities": "606",
                      "saga cards": "714"}, "ability_words": frozenset({"landfall"}), "lines": ()}


def pool():
    """Equipment, two sagas, a planeswalker, an unmatchable clause and a clause a compiling card prints."""
    cards = [equipment(1, "Short Sword", "Equipped creature gets +1/+1.\nEquip {1} ({1}: Attach to target "
                                         "creature you control. Equip only as a sorcery.)",
                       ["equipped creature gets +{number}/+{number}."]),
             equipment(2, "Bonesplitter", "Equipped creature gets +2/+0.\nEquip {1}",
                       ["equipped creature gets +{number}/+{number}."]),
             equipment(3, "Neurok Hoversail", "Equipped creature has flying.\nEquip {2}",
                       ["equipped creature has flying."], code="ZZZ")]
    cards += [("TST", card(f"Saga {n}", "(As this Saga enters...)\nI — Draw a card.", [], "Enchantment — Saga",
                           10 + n, [blocker("saga", "unsupported_layout", ["ability:unsupported_layout"])]))
              for n in range(2)]
    cards += [("TST", card("Jace", "+1: Draw a card.\n−2: Scry 2.", [], "Legendary Planeswalker — Jace", 20,
                           [blocker("+{number}: draw a card."), blocker("−{number}: scry {number}.")]))]
    cards += [("TST", card(f"Exiler {n}", f"Exile Exiler {n}.", [], "Sorcery", 30 + n, [blocker("exile {card}.")]))
              for n in range(2)]
    cards += [("TST", card(f"Looker {n}", "You may look at the top card of your library any time.", [],
                           "Creature — Elf", 40 + n,
                           [blocker("you may look at the top card of your library any time.")]))
              for n in range(2)]
    # A compiling card prints the lookers' clause, so their text family would hold it.
    cards += [("TST", card("Compiled Looker", "You may look at the top card of your library any time.", [],
                           "Artifact", 50))]
    # A registered family's blocker is not discovered again: the fixture's protection keyword claims it.
    cards += [("TST", card("Warden", "Protection from red", ["Protection"], "Creature — Human", 60,
                           [blocker("protection from red")]))]
    return cards


class ClusteringTests(unittest.TestCase):
    def setUp(self):
        self.candidates = {c.name: c for c in discovery.discover(pool(), policy(), rules=RULES)}

    def test_a_keyword_its_parameter_and_its_participle_are_one_family(self):
        equip = self.candidates["equip"]
        self.assertEqual(equip.matcher, {"keywords": ["equip"]})
        self.assertEqual((len(equip.cards), len(equip.matched)), (3, 3))
        self.assertEqual(equip.description, "equip (CR 702.6)")
        self.assertEqual(equip.sets, ("TST", "ZZZ"))
        self.assertTrue(equip.precise)
        self.assertFalse(any(name.startswith("equipped") for name in self.candidates))

    def test_layouts_and_card_types_get_their_own_matchers(self):
        saga, walker = self.candidates["layout-saga"], self.candidates["planeswalker-card-type"]
        self.assertEqual((saga.matcher, len(saga.matched)), ({"layouts": ["saga"]}, 2))
        self.assertEqual(saga.description, "the saga card layout (CR 714)")
        self.assertEqual((walker.matcher, len(walker.matched)), ({"card_types": ["Planeswalker"]}, 1))
        self.assertEqual(walker.description, "planeswalker cards (CR 306) and their loyalty abilities (CR 606)")

    def test_a_layout_and_its_keyword_action_are_one_family(self):
        cards = [("TST", card(f"Werewolf {n}", "At the beginning of each upkeep, transform this creature.",
                              ["Transform"], "Creature — Werewolf", 80 + n,
                              [blocker("transform", "unsupported_layout", ["ability:unsupported_layout"]),
                               keyword("transform")])) for n in range(2)]
        cards.append(("TST", card("Moonmist", "Transform all Humans.", ["Transform"], "Instant", 90,
                                  [keyword("transform")])))
        found, = discovery.discover(cards, policy(), rules=RULES)
        self.assertEqual((found.name, found.matcher, len(found.matched)),
                         ("layout-transform", {"keywords": ["transform"], "layouts": ["transform"]}, 3))

    def test_a_clause_naming_a_built_keyword_is_its_own_gap(self):
        flyers = [("TST", card(f"Flyer {n}", "Flying\nOther creatures you control have flying.", ["Flying"],
                               "Creature — Bird", 95 + n, [blocker("other creatures you control have flying.")]))
                  for n in range(2)]
        found, = discovery.discover(flyers, policy(), rules=RULES)
        self.assertEqual(found.key, ("text", "other creatures you control have flying."))

    def test_an_unmatchable_or_imprecise_clause_is_reported_not_planned(self):
        exiler = next(c for c in self.candidates.values() if c.key == ("text", "exile {card}."))
        self.assertEqual(exiler.problem, "unmatchable: the clause names the card itself")
        looker = next(c for c in self.candidates.values() if c.key[1].startswith("you may look"))
        self.assertEqual(looker.matcher, {"text_patterns": ["you may look at the top card of your library any time."]})
        self.assertEqual(looker.problem, "imprecise: the matcher also names 1 compiling card")
        planned = {c.name for c in discovery.planned(self.candidates.values(), 1)}
        self.assertEqual(planned, {"equip", "layout-saga", "planeswalker-card-type"})

    def test_a_registered_familys_gap_is_not_discovered_again(self):
        self.assertFalse([c for c in self.candidates.values() if "protection" in c.key[1]])

    def test_the_same_pool_and_policy_discover_the_same_entries(self):
        again = discovery.discover(list(reversed(pool())), policy(), rules=RULES)
        entries = lambda found: [c.entry(DAY) if c.matcher else (c.key, c.problem) for c in found]
        self.assertEqual(entries(again), entries(discovery.discover(pool(), policy(), rules=RULES)))
        # Names never depend on counts: a shortened or colliding slug carries a digest of its cluster.
        long = ("text", "whenever a creature you control with power {number} or greater attacks, draw a card.")
        self.assertRegex(discovery.names([long], set())[long], r"^whenever-a-creature-you-control-with-power-n-or-[0-9a-f]{6}$")
        both = [("keyword", "investigate"), ("text", "investigate.")]
        self.assertEqual(discovery.names(both, set()), {both[0]: "investigate",
                                                        both[1]: discovery.names(both, set())[both[1]]})
        self.assertNotEqual(discovery.names(both, set())[both[1]], "investigate")

    def test_a_placeholder_clause_registers_its_longest_literal_run(self):
        cards = [("TST", card(f"Sneak {n}", f"This creature can't be blocked by creatures with power {n} or less.",
                              [], "Creature — Rogue", 70 + n,
                              [blocker("this creature can't be blocked by creatures with power {number} or less.")]))
                 for n in range(2, 4)]
        found, = discovery.discover(cards, policy(), rules=RULES)
        self.assertEqual(found.matcher, {"text_patterns": ["this creature can't be blocked by creatures with power "]})
        self.assertTrue(found.precise)
        # The registered pattern claims the generic clause, so the cards are its clean exemplars.
        planning = policy().with_registrations([found.entry(DAY)])
        self.assertEqual(capability.blocker_families(cards[0][1]["blockers"][0], planning, cards[0][1]),
                         {found.name})

    def test_a_mana_symbol_pattern_claims_no_clause_that_merely_prints_a_cost(self):
        """Snow's `{s}` pattern is `{mana}` once generic; it claimed every blocker printing a cost (2026-10-14)."""
        live = capability.FamilyPolicy.from_entries(proven_features.features())
        self.assertNotIn("{mana}", {generic for _, generic in live.generic_patterns})
        reducer = card("Cost Cutter", "Creature spells you cast cost {1} less to cast.", [], "Creature — Human", 74,
                       [blocker("creature spells you cast cost {mana} less to cast.")])
        self.assertNotIn("snow", capability.blocker_families(reducer["blockers"][0], live, reducer))
        found = discovery.discover([("TST", reducer)], live, rules=RULES)
        self.assertEqual([c.key for c in found], [("text", "creature spells you cast cost {mana} less to cast.")])

    def test_the_rules_index_reads_headings_ability_words_and_tokens(self):
        rules = discovery.rules_index()
        if not rules["headings"]:
            self.skipTest("the Comprehensive Rules snapshot is not in this checkout")
        self.assertEqual(discovery.keyword_rule("equip", rules), "702.6")
        self.assertEqual(discovery.keyword_rule("landfall", rules), "207.2c")
        self.assertEqual(discovery.keyword_rule("treasure", rules), "111.10a")
        self.assertEqual(discovery.describe(("layout", "transform"), rules), "the transform card layout (CR 712)")


class PlanTimeTests(unittest.TestCase):
    def test_a_discovered_family_gets_a_foundation_that_registers_it(self):
        cards = pool()
        planning = discovery.plan_policy(policy(), cards, at=DAY, rules=RULES,
                                         priority=capability.Priority(min_cards=2))
        self.assertEqual(sorted(planning.registrations), ["equip", "layout-saga"])
        entry = planning.registrations["equip"]
        self.assertEqual(entry, {"name": "equip", "description": "equip (CR 702.6)", "template": "none",
                                 "template_reason": "0 of its 3 pending cards are creatures that print only "
                                                    "keywords, fewer than 10: no keyword class template would "
                                                    "verify its cards",
                                 "keywords": ["equip"], "proof": [], "discovered": {"at": DAY, "cards": 3}})
        # Consumers wait on it as on a registered unbuilt family.
        self.assertEqual(capability.card_pioneers(cards[0][1], planning), {"equip"})
        built = {tuple(foundation_family.families(job)): job for job in capability.foundations(BASE, cards, planning)}
        job = built[("equip",)]
        # The simplest cards by rules text without reminder text: Short Sword ties Bonesplitter.
        self.assertEqual([c["name"] for c in job["cards"]], ["Short Sword", "Bonesplitter", "Neurok Hoversail"])
        self.assertEqual(job["registration"], {"entries": [entry], "exemplars": [c["oracle_id"] for c in job["cards"]]})
        self.assertIn(json.dumps(entry), job["contract_spec"])
        contract.parse_job(job)
        # A family proposed "none" asks for no class template.
        self.assertNotIn("a class template can express, so", job["contract_spec"])
        self.assertNotIn("scripts/card_class_cases.py", job["path_grant"]["exact"])
        # The identity is the job's digest, and discovery is deterministic.
        again = capability.foundations(BASE, cards, discovery.plan_policy(
            policy(), cards, at=DAY, rules=RULES, priority=capability.Priority(min_cards=2)))
        self.assertIn(job["job_id"], [j["job_id"] for j in again])
        # A registered family's foundation carries no registration.
        walker = built[("planeswalker-card-type",)] if ("planeswalker-card-type",) in built else None
        self.assertIsNone(walker)

    def test_the_threshold_and_the_operator_list_decide_what_is_planned(self):
        cards = pool()
        self.assertEqual(discovery.plan_policy(policy(), cards, at=DAY, rules=RULES).registrations, {})
        listed = discovery.plan_policy(policy(), cards, at=lambda: DAY, rules=RULES,
                                       priority=capability.Priority(features=frozenset({"layout-saga"})))
        self.assertEqual(sorted(listed.registrations), ["layout-saga"])
        jace = next(c for _, c in cards if c["name"] == "Jace")
        by_card = discovery.plan_policy(policy(), cards, at=DAY, rules=RULES,
                                        priority=capability.Priority(cards=frozenset({jace["oracle_id"]})))
        self.assertEqual(sorted(by_card.registrations), ["planeswalker-card-type"])
        self.assertEqual(capability.listed_features([{"cards": [jace]}], capability.Priority(
            cards=frozenset({jace["oracle_id"]})), by_card), {"legend-rule", "planeswalker-card-type"})

    def test_a_discovered_keyword_familys_foundation_adds_its_class_template(self):
        """Ten creatures printing only hexproof: the family proposes a keyword template, and its foundation gets
        the template contract and the class generator's paths, without claiming it."""
        cards = [("TST", card(f"Bogle {n}", "Hexproof", ["Hexproof"], "Creature — Beast", 100 + n,
                              [keyword("hexproof")])) for n in range(10)]
        for _, item in cards:
            item["source"].update(power="2", toughness="2")
        before_foundation = registry_fixture.value()
        before_foundation["features"] = [entry for entry in before_foundation["features"]
                                         if entry["name"] != "hexproof"]
        planning = discovery.plan_policy(
            capability.FamilyPolicy.from_entries(proven_features.decode(before_foundation)),
            cards, at=DAY, rules=RULES)
        entry = planning.registrations["hexproof"]
        self.assertEqual((entry["template"], "template_reason" in entry), ("keyword", False))
        self.assertIn("hexproof", planning.templated)
        job, = capability.foundations(BASE, cards, planning)
        self.assertIn('"hexproof" is a keyword a class template can express', job["contract_spec"])
        self.assertTrue(set(capability.foundation_template.PATHS) <= set(job["path_grant"]["exact"]))
        self.assertEqual(job["claims"]["semantic"], ["feature:hexproof"])
        contract.parse_job(job)
        # The editor may downgrade the proposal with a reason; the gate holds only the planner's own fields.
        landed = {**entry, "template": "none", "template_reason": "hexproof needs a targeting case no template has",
                  "proof": ["foundation.hexproof.untargetable"]}
        foundation_family.require_registration(proven_features.decode({"schema": 2, "features": [landed]}), job)
        with self.assertRaisesRegex(ValueError, "otherwise than its packet planned"):
            foundation_family.require_registration([{**landed, "keywords": ["hexproof", "shroud"]}], job)

    def test_a_clause_that_is_its_cards_whole_text_proposes_a_shape(self):
        clause = "you may look at the top card of your library any time."
        cards = [("TST", card(f"Seer {n}", "You may look at the top card of your library any time.", [],
                              "Creature — Human", 120 + n, [blocker(clause)])) for n in range(10)]
        planning = discovery.plan_policy(policy(), cards, at=DAY, rules=RULES)
        entry, = planning.registrations.values()
        self.assertEqual((entry["template"], entry["shape"]), ("shape", entry["name"]))
        job, = capability.foundations(BASE, cards, planning)
        self.assertIn("is a whole-text shape a class template can express", job["contract_spec"])
        self.assertNotIn("is a keyword a class template", job["contract_spec"])
        contract.parse_job(job)

    def test_an_open_authority_foundation_registers_the_boundaries_its_diff_opened(self):
        """corpus-fnd-183e715e (2026-09-30) changed the artifact codec under open boundary authority: audit
        demanded artifact-codec and version-migration in its family's entry, and the planned-entry gate refused
        the boundaries field it had added, so no editor could satisfy both."""
        import card_agent_serialized_admission as serialized
        cards = pool()
        planning = discovery.plan_policy(policy(), cards, at=DAY, rules=RULES,
                                         priority=capability.Priority(min_cards=2))
        job = next(j for j in capability.foundations(BASE, cards, planning)
                   if foundation_family.families(j) == ["equip"])
        self.assertTrue(serialized.open_authority(job))
        entry = job["registration"]["entries"][0]
        # (The artifact codec itself is the integrator's since 2026-10-01; the semantic hash stands in for it.)
        changed = ["crates/vizier-magic-state/src/state/merkle_hash.rs"]
        landed = {**entry, "proof": ["foundation.equip.attach"],
                  "template_reason": "equip is an activated ability, not a keyword a creature prints alone"}
        with self.assertRaisesRegex(ValueError, "semantic-hash that equip does not register"):
            serialized.require_registered(changed, job, [landed])
        registered = {**landed, "boundaries": ["semantic-hash", "version-migration"]}
        entries = proven_features.decode({"schema": 2, "features": [registered]})
        serialized.require_registered(changed, job, entries)
        foundation_family.require_registration(entries, job)
        # A foundation without open authority still lands its entry as planned.
        closed = {key: value for key, value in job.items() if key != "execution_profile"}
        self.assertFalse(serialized.open_authority(closed))
        with self.assertRaisesRegex(ValueError, "otherwise than its packet planned: boundaries differ"):
            foundation_family.require_registration(entries, closed)

    def test_the_gate_holds_the_landed_entry_to_the_planned_one(self):
        cards = pool()
        planning = discovery.plan_policy(policy(), cards, at=DAY, rules=RULES,
                                         priority=capability.Priority(min_cards=2))
        job = next(j for j in capability.foundations(BASE, cards, planning)
                   if foundation_family.families(j) == ["equip"])
        entry = job["registration"]["entries"][0]
        landed = {**entry, "proof": ["foundation.equip.attach"],
                  "template_reason": "equip is an activated ability, not a keyword a creature prints alone"}
        foundation_family.require_registration(proven_features.decode({"schema": 2, "features": [landed]}), job)
        for changed in ({**landed, "description": "equipment"}, {**landed, "text_patterns": ["equip"]},
                        {**landed, "discovered": {"at": DAY, "cards": 4}}):
            with self.assertRaisesRegex(ValueError, "otherwise than its packet planned"):
                foundation_family.require_registration([changed], job)
        broken = {**job, "registration": {**job["registration"], "exemplars": []}}
        with self.assertRaisesRegex(ValueError, "exemplars"):
            contract.parse_job(broken)
        proven = {**job, "registration": {**job["registration"], "entries": [landed]}}
        with self.assertRaisesRegex(ValueError, "unproven, classified discovered entry"):
            contract.parse_job(proven)
        unclassified = {key: value for key, value in entry.items() if key not in ("template", "template_reason")}
        with self.assertRaisesRegex(ValueError, "unproven, classified discovered entry"):
            contract.parse_job({**job, "registration": {**job["registration"], "entries": [unclassified]}})


def packets_db(rows=()):
    """The staging tables `select` reads: packets, and the history its retired packets are recorded in."""
    db = sqlite3.connect(":memory:")
    db.row_factory = sqlite3.Row
    db.execute("CREATE TABLE packets(id TEXT, status TEXT, job TEXT)")
    db.execute("CREATE TABLE history(kind TEXT, payload TEXT)")
    db.executemany("INSERT INTO packets VALUES(?,?,?)", [(job["job_id"], status, json.dumps(job))
                                                        for status, job in rows])
    return db


class HeldFamilyTests(unittest.TestCase):
    def test_a_held_family_discovery_would_find_stays_held(self):
        """Discovery planned a planeswalker foundation beside the trample-over-planeswalkers hold."""
        cards, held = pool(), policy(held=True)
        walker_hold = held.held["planeswalker-card-type"]
        self.assertEqual(walker_hold, held.held["trample-over-planeswalkers"])
        # Their gaps fold into the held entries, so no plan-time family is discovered for them, even listed.
        listed = capability.Priority(min_cards=2, features=frozenset(HELD), cards=frozenset(
            c["oracle_id"] for _, c in cards if c["name"] in ("Jace", "Saga 0")))
        planning = discovery.plan_policy(held, cards, at=DAY, rules=RULES, priority=listed)
        self.assertEqual(sorted(planning.registrations), ["equip"])
        by_name = {c["name"]: c for _, c in cards}
        self.assertEqual(capability.card_holds(by_name["Jace"], planning), {"planeswalker-card-type": walker_hold})
        self.assertEqual(capability.card_holds(by_name["Saga 1"], planning),
                         {"layout-saga": "sagas need a layout foundation and a clean exemplar; held until planned "
                                         "deliberately"})
        waiting = {"Jace", "Saga 0", "Saga 1"}
        foundations = capability.foundations(BASE, cards, planning)
        self.assertEqual(sorted(tuple(foundation_family.families(job)) for job in foundations),
                         [("equip",), ("protection",)])
        for job in foundations + capability.jobs(BASE, cards, policy=planning):
            self.assertFalse(waiting & {c["name"] for c in job["cards"]}, job["job_id"])
        # A planeswalker foundation discovered before the hold, queued or in flight, is refused at selection.
        before = discovery.plan_policy(policy(), cards, at=DAY, rules=RULES, priority=listed)
        stale = [job for job in capability.foundations(BASE, cards, before)
                 if set(foundation_family.families(job)) & set(HELD)]
        # Jace is the legend rule's only card too, so the two were to be built together.
        self.assertEqual(sorted(foundation_family.families(job) for job in stale),
                         [["layout-saga"], ["legend-rule", "planeswalker-card-type"]])
        self.assertEqual(capability.select(packets_db(), stale, 16, policy=planning), [])
        self.assertEqual(capability.select(packets_db([("running", stale[0])]), stale[1:], 16, policy=planning), [])
        self.assertEqual(len(capability.select(packets_db(), stale, 16, policy=before)), 2)

    def test_a_partner_card_waits_on_the_commander_hold_and_is_no_exemplar(self):
        """The owner held partner on 2026-09-27: it only modifies commander deck construction (CR 702.124), so
        foundation corpus-fnd-edd494e3 (exemplar Rograkh, Son of Rohgahh) could register no proved rule and
        parked needs_foundation. A partner card and a partner-with card wait on the hold; neither is an
        exemplar of the families it prints beside partner, nor a consumer."""
        held = policy(held=True)
        self.assertIn("commander is not in scope", held.held["partner"])
        rograkh = card("Rograkh, Son of Rohgahh", "First strike, menace, trample\nPartner",
                       ["First strike", "Menace", "Trample", "Partner"], "Legendary Creature — Kobold Warrior", 70,
                       [keyword("partner")])
        pir = card("Pir, Imaginative Rascal", "Partner with Toothy, Imaginary Friend\nIf one or more counters "
                   "would be put on a permanent you control, that many plus one of each of those kinds of counters "
                   "are put on it instead.", ["Partner with"], "Legendary Creature — Human", 71,
                   [blocker("partner with toothy, imaginary friend", "unsupported_keyword", ["keyword:partner with"]),
                    blocker("if one or more counters would be put on a permanent you control, that many plus one "
                            "of each of those kinds of counters are put on it instead.")])
        cards = [("CMR", rograkh), ("BBD", pir), *pool()]
        for value in (rograkh, pir):
            self.assertIn("partner", capability.card_families(value, held))
            self.assertEqual(capability.card_holds(value, held), {"partner": held.held["partner"]})
        planning = discovery.plan_policy(held, cards, at=DAY, rules=RULES)
        self.assertNotIn("partner", planning.registrations)
        self.assertFalse({name for name in planning.registrations if "partner" in name})
        jobs = capability.foundations(BASE, cards, planning) + capability.jobs(BASE, cards, policy=planning)
        for job in jobs:
            names = {c["name"] for c in job["cards"]}
            self.assertFalse(names & {rograkh["name"], pir["name"]}, job["job_id"])
            self.assertNotIn("partner", foundation_family.families(job))


    def test_a_choose_a_background_card_waits_on_the_commander_hold(self):
        """Gap discovery planned a choose-a-background foundation on 2026-10-01 (corpus-fnd-00f11699, exemplar
        Wilson, Refined Grizzly); it parked needs_foundation in 160 s for the pregame commander rule partner waits
        on. The family is held beside partner, so its cards wait and no foundation is planned."""
        held = policy(held=True)
        self.assertIn("commander is not in scope", held.held["choose-a-background"])
        wilson = card("Wilson, Refined Grizzly", "Choose a Background (You can have a Background as a second "
                      "commander.)\nReach, trample, ward {2}", ["Choose a background", "Reach", "Trample", "Ward"],
                      "Legendary Creature — Bear Warrior", 72, [keyword("choose a background")])
        self.assertIn("choose-a-background", capability.card_families(wilson, held))
        self.assertEqual(capability.card_holds(wilson, held)["choose-a-background"],
                         held.held["choose-a-background"])
        cards = [("CLB", wilson), *pool()]
        planning = discovery.plan_policy(held, cards, at=DAY, rules=RULES)
        self.assertFalse({name for name in planning.registrations if "background" in name})
        for job in capability.foundations(BASE, cards, planning) + capability.jobs(BASE, cards, policy=planning):
            self.assertNotIn(wilson["name"], {c["name"] for c in job["cards"]}, job["job_id"])

    def test_the_playerview_holds_and_the_discovery_bar_were_lifted(self):
        """Owner, 2026-10-03: 76 mechanics and 8 unbuilt families were held and the discovery bar raised until the
        card lane moved to the PlayerView base. The first unified publication (main e9fbae0c59, 2026-10-04) lifted
        them: the planner's DISCOVERY_MIN_CARDS applies again and no live hold names PlayerView, so a card printing
        escape waits on nothing and its family is discovered like any other."""
        priority = capability.priority_policy()
        self.assertFalse(priority.min_cards)
        live = capability.FamilyPolicy.from_entries(proven_features.features())
        self.assertEqual([name for name, reason in live.held.items() if reason.startswith("PlayerView")], [])
        held = policy(held=True)
        hunter = card("Underworld Rage-Hound", "Underworld Rage-Hound attacks each combat if able.\nEscape—{3}{R}, "
                      "Exile three other cards from your graveyard.", ["Escape"], "Creature — Elemental Dog", 73,
                      [keyword("escape")])
        self.assertEqual(capability.card_holds(hunter, held), {})
        # Nothing holds the fixture pool's equip gap back from discovery any more (three cards, below the default bar).
        planning = discovery.plan_policy(held, pool(), at=DAY, rules=RULES, priority=capability.Priority(min_cards=2))
        self.assertIn("equip", planning.registrations)


    def test_every_commander_pairing_waits_on_the_commander_hold(self):
        """Doctor's companion (corpus-fnd-e842213b, Rose Noble, 2026-10-02) parked needs_foundation in 158 s on the
        rule partner and choose-a-background wait on; friends forever is the last commander pairing. Each is held."""
        held = policy(held=True)
        for family, keyword_name, name, number in (("doctor-s-companion", "Doctor's companion", "Rose Noble", 73),
                                                   ("friends-forever", "Friends forever", "Cecily, Haunted Mage", 74)):
            with self.subTest(family=family):
                self.assertIn("commander is not in scope", held.held[family])
                value = card(name, f"{keyword_name}\nFlying", [keyword_name, "Flying"], "Legendary Creature — Human",
                             number, [keyword(keyword_name.lower())])
                self.assertIn(family, capability.card_families(value, held))
                self.assertEqual(capability.card_holds(value, held)[family], held.held[family])
                cards = [("TST", value), *pool()]
                planning = discovery.plan_policy(held, cards, at=DAY, rules=RULES)
                for job in capability.foundations(BASE, cards, planning) + capability.jobs(BASE, cards,
                                                                                            policy=planning):
                    self.assertNotIn(name, {c["name"] for c in job["cards"]}, job["job_id"])

    def test_a_commander_cast_count_waits_on_its_hold_beside_fixed_reductions(self):
        """Discovery merged Font of Magic into the fixed instant-and-sorcery reduction family by its literal run
        (foundation corpus-fnd-a0d9496e, 2026-10-15); it parked needs_foundation in 218 s because the count of
        commander casts from the command zone needs the Commander format. The clause is held, so Font of Magic
        waits and the three fixed reductions are planned without it."""
        registry_fixture.install(self, unbuilt=("instant-and-sorcery-spells-you-cast-cost-mana-2d68d3",))
        held = policy(held=True)
        self.assertIn("commander is not in scope", held.held["commander-cast-count"])
        fixed = "instant and sorcery spells you cast cost {mana} less to cast."
        reducers = [("TST", card(name, "Instant and sorcery spells you cast cost {1} less to cast.", [],
                                 "Creature — Wizard", number, [blocker(fixed)]))
                    for number, name in ((80, "Goblin Electromancer"), (81, "Mocking Sprite"),
                                         (82, "Stormcatch Mentor"))]
        font = card("Font of Magic", "Instant and sorcery spells you cast cost {1} less to cast for each time "
                    "you've cast a commander from the command zone this game.", [], "Artifact", 83,
                    [blocker("instant and sorcery spells you cast cost {mana} less to cast for each time you've "
                             "cast a commander from the command zone this game.")])
        self.assertEqual(capability.card_holds(font, held), {"commander-cast-count": held.held["commander-cast-count"]})
        cards = [*reducers, ("CMM", font)]
        planning = discovery.plan_policy(held, cards, at=DAY, rules=RULES, priority=capability.Priority(min_cards=2))
        jobs = capability.foundations(BASE, cards, planning)
        self.assertEqual([sorted(c["name"] for c in job["cards"]) for job in jobs],
                         [["Goblin Electromancer", "Mocking Sprite", "Stormcatch Mentor"]])
        for job in jobs + capability.jobs(BASE, cards, policy=planning):
            self.assertNotIn(font["name"], {c["name"] for c in job["cards"]}, job["job_id"])

    def test_a_conspiracy_waits_on_the_conspiracy_hold(self):
        """Discovery planned a hidden agenda foundation (corpus-fnd-b3ea45c0, Immediate Action, 2026-10-15); it parked
        needs_foundation in 210 s because a conspiracy starts the game face down in the command zone with a secret
        name. The card type is held, so its cards wait and no hidden agenda foundation is planned."""
        held = policy(held=True)
        self.assertIn("conspiracies are not in scope", held.held["conspiracy-card-type"])
        action = card("Immediate Action", "Hidden agenda (Start the game with this conspiracy face down in the command "
                      "zone and secretly choose a card name. You may turn this conspiracy face up any time and reveal "
                      "that name.)\nCreatures you control with the chosen name have haste.", ["Hidden agenda"],
                      "Conspiracy", 84, [keyword("hidden agenda")])
        self.assertEqual(capability.card_holds(action, held)["conspiracy-card-type"],
                         held.held["conspiracy-card-type"])
        cards = [("CN2", action), *pool()]
        planning = discovery.plan_policy(held, cards, at=DAY, rules=RULES, priority=capability.Priority(min_cards=1))
        self.assertFalse({name for name in planning.registrations if "agenda" in name})
        for job in capability.foundations(BASE, cards, planning) + capability.jobs(BASE, cards, policy=planning):
            self.assertNotIn(action["name"], {c["name"] for c in job["cards"]}, job["job_id"])

    def test_a_draft_matters_card_waits_on_the_draft_hold(self):
        """Discovery planned a draft-this-card-face-up foundation (corpus-fnd-c9a2c072, Cogwork Librarian,
        2026-10-17); it parked needs_foundation because there is no booster draft. Draft-matters text is held, so
        its cards wait and no draft foundation is planned."""
        held = policy(held=True)
        self.assertIn("draft-matters text is not in scope", held.held["draft-matters"])
        clause = "draft this card face up."
        librarian = card("Cogwork Librarian", "Draft this card face up.\nAs you draft a card, you may draft an "
                         "additional card from that booster pack. If you do, put this card into that booster pack.",
                         [], "Artifact Creature — Construct", 85, [blocker(clause)])
        spy = card("Cogwork Spy", "Reveal this card as you draft it. You may look at the next card drafted from "
                   "this booster pack.\nFlying", ["Flying"], "Artifact Creature — Bird Construct", 86,
                   [blocker("reveal this card as you draft it.")])
        for value in (librarian, spy):
            self.assertEqual(capability.card_holds(value, held), {"draft-matters": held.held["draft-matters"]})
        cards = [("CNS", librarian), ("CNS", spy), *pool()]
        planning = discovery.plan_policy(held, cards, at=DAY, rules=RULES, priority=capability.Priority(min_cards=1))
        self.assertFalse({name for name in planning.registrations if "draft" in name})
        for job in capability.foundations(BASE, cards, planning) + capability.jobs(BASE, cards, policy=planning):
            self.assertFalse({librarian["name"], spy["name"]} & {c["name"] for c in job["cards"]}, job["job_id"])

    def test_equinox_waits_on_the_hypothetical_resolution_hold(self):
        """corpus-cap-8f3958ad (2026-10-26) and corpus-cap-a669f052 (2026-10-27) each held Equinox, and each review
        returned needs_foundation: countering a spell if it would destroy a land needs its resolution predicted.
        Released, the card went back to the pool and was packed again. The clause is held, so Equinox is in no
        packet."""
        held = policy(held=True)
        self.assertIn("hypothetical resolution is not built", held.held["hypothetical-resolution"])
        equinox = card("Equinox", "Enchant land\nEnchanted land has \"{T}: Counter target spell if it would destroy "
                       "a land you control.\"", [], "Enchantment — Aura", 87,
                       [blocker("enchanted land has \"{mana}: counter target spell if it would destroy a land you "
                                "control.\"")])
        self.assertEqual(capability.card_holds(equinox, held),
                         {"hypothetical-resolution": held.held["hypothetical-resolution"]})
        cards = [("LEG", equinox), *pool()]
        planning = discovery.plan_policy(held, cards, at=DAY, rules=RULES, priority=capability.Priority(min_cards=1))
        for job in capability.foundations(BASE, cards, planning) + capability.jobs(BASE, cards, policy=planning):
            self.assertNotIn(equinox["name"], {c["name"] for c in job["cards"]}, job["job_id"])

    def test_discreet_retreat_waits_on_the_first_outlaw_spell_hold(self):
        """corpus-cap-43c2a019 (2026-10-26) and corpus-cap-b63f24f7 (2026-10-27) each held Discreet Retreat, and
        each review returned needs_foundation: counting a player's outlaw spells each turn adds a PlayerTurnUsage
        field across serialized boundaries a card packet does not claim. Released, the card was packed again on
        the next base. The trigger is held, so Discreet Retreat is in no packet."""
        held = policy(held=True)
        self.assertIn("per-turn outlaw spell counts are not built", held.held["first-outlaw-spell-each-turn"])
        retreat = card("Discreet Retreat", "Enchant land\nEnchanted land has \"{T}: Add two mana of any one color. "
                       "Spend this mana only to cast outlaw spells or activate abilities of outlaw sources.\"\n"
                       "Whenever you cast your first outlaw spell each turn, you draw a card and you lose 1 life.",
                       [], "Enchantment — Aura", 88,
                       [blocker("whenever you cast your first outlaw spell each turn, you draw a card and you lose "
                                "{number} life.")])
        self.assertEqual(capability.card_holds(retreat, held),
                         {"first-outlaw-spell-each-turn": held.held["first-outlaw-spell-each-turn"]})
        cards = [("OTC", retreat), *pool()]
        planning = discovery.plan_policy(held, cards, at=DAY, rules=RULES, priority=capability.Priority(min_cards=1))
        for job in capability.foundations(BASE, cards, planning) + capability.jobs(BASE, cards, policy=planning):
            self.assertNotIn(retreat["name"], {c["name"] for c in job["cards"]}, job["job_id"])

    def test_spellweaver_volute_waits_on_the_graveyard_copy_cast_hold(self):
        """corpus-cap-45d5a93c (2026-10-28) held Spellweaver Volute, and its review returned needs_foundation: the
        copy must be cast before the enchanted card is exiled and the aura moves, which crosses serialized
        boundaries a card packet does not claim. The clause is held, so Spellweaver Volute is in no packet."""
        held = policy(held=True)
        self.assertIn("copy-casting an enchanted graveyard card is not built",
                      held.held["copy-cast-enchanted-graveyard-card"])
        clause = ("whenever you cast a sorcery spell, copy the enchanted instant card. you may cast the copy without "
                  "paying its mana cost. if you do, exile the enchanted card and attach this aura to another instant "
                  "card in a graveyard.")
        volute = card("Spellweaver Volute", "Enchant instant card in a graveyard\nWhenever you cast a sorcery spell, "
                      "copy the enchanted instant card. You may cast the copy without paying its mana cost. If you "
                      "do, exile the enchanted card and attach Spellweaver Volute to another instant card in a "
                      "graveyard.", [], "Enchantment — Aura", 89,
                      [blocker("enchant instant card in a graveyard"), blocker(clause)])
        self.assertEqual(capability.card_holds(volute, held),
                         {"copy-cast-enchanted-graveyard-card": held.held["copy-cast-enchanted-graveyard-card"]})
        cards = [("FUT", volute), *pool()]
        planning = discovery.plan_policy(held, cards, at=DAY, rules=RULES, priority=capability.Priority(min_cards=1))
        for job in capability.foundations(BASE, cards, planning) + capability.jobs(BASE, cards, policy=planning):
            self.assertNotIn(volute["name"], {c["name"] for c in job["cards"]}, job["job_id"])

    def test_metamorphic_alteration_waits_on_the_chosen_copy_hold(self):
        """corpus-cap-12c9e2a9 (2026-10-28) held Metamorphic Alteration, and its review returned needs_foundation:
        the copiable values of the creature chosen as the aura entered must be kept apart from that creature, which
        crosses serialized boundaries a card packet does not claim. The clause is held, so the card is in no
        packet."""
        held = policy(held=True)
        self.assertIn("a frozen copy of a chosen creature is not built",
                      held.held["enchanted-copy-of-chosen-creature"])
        alteration = card("Metamorphic Alteration", "Enchant creature\nAs Metamorphic Alteration enters, choose a "
                          "creature.\nEnchanted creature is a copy of the chosen creature.", [],
                          "Enchantment — Aura", 90,
                          [blocker("as this aura enters, choose a creature."),
                           blocker("enchanted creature is a copy of the chosen creature.")])
        self.assertEqual(capability.card_holds(alteration, held),
                         {"enchanted-copy-of-chosen-creature": held.held["enchanted-copy-of-chosen-creature"]})
        cards = [("M19", alteration), *pool()]
        planning = discovery.plan_policy(held, cards, at=DAY, rules=RULES, priority=capability.Priority(min_cards=1))
        for job in capability.foundations(BASE, cards, planning) + capability.jobs(BASE, cards, policy=planning):
            self.assertNotIn(alteration["name"], {c["name"] for c in job["cards"]}, job["job_id"])

    def test_infinite_reflection_waits_on_the_entry_copy_hold(self):
        """corpus-cap-46f6a56e (2026-10-28) held Infinite Reflection, and its review returned needs_foundation: each
        creature entering as a copy of the enchanted creature needs a persisted replacement-order continuation
        across serialized boundaries a card packet does not claim. The clause is held, so the card is in no
        packet."""
        held = policy(held=True)
        self.assertIn("entering as a copy of an enchanted creature is not built",
                      held.held["enter-as-copy-of-enchanted-creature"])
        reflection = card("Infinite Reflection", "Enchant creature\nWhen Infinite Reflection enters attached to a "
                          "creature, each other nontoken creature you control becomes a copy of that creature.\n"
                          "Nontoken creatures you control enter as a copy of enchanted creature.", [],
                          "Enchantment — Aura", 91,
                          [blocker("nontoken creatures you control enter as a copy of enchanted creature."),
                           blocker("when this aura enters attached to a creature, each other nontoken creature you "
                                   "control becomes a copy of that creature.")])
        self.assertEqual(capability.card_holds(reflection, held),
                         {"enter-as-copy-of-enchanted-creature": held.held["enter-as-copy-of-enchanted-creature"]})
        cards = [("AVR", reflection), *pool()]
        planning = discovery.plan_policy(held, cards, at=DAY, rules=RULES, priority=capability.Priority(min_cards=1))
        for job in capability.foundations(BASE, cards, planning) + capability.jobs(BASE, cards, policy=planning):
            self.assertNotIn(reflection["name"], {c["name"] for c in job["cards"]}, job["job_id"])

    def test_breath_of_fury_waits_on_the_additional_combat_hold(self):
        """corpus-cap-9064d34b (2026-10-29) held Breath of Fury, and its review returned needs_foundation: nothing
        consumes a granted combat phase, so an additional combat needs turn-structure work a card packet does not
        claim. The clause is held, so the card is in no packet."""
        held = policy(held=True)
        self.assertIn("an additional combat phase is not built", held.held["additional-combat-phase"])
        clause = ("when enchanted creature deals combat damage to a player, sacrifice it and attach this aura to a "
                  "creature you control. if you do, untap all creatures you control and after this phase, there is an "
                  "additional combat phase.")
        fury = card("Breath of Fury", "Enchant creature you control\nWhen enchanted creature deals combat damage to a "
                    "player, sacrifice it and attach Breath of Fury to a creature you control. If you do, untap all "
                    "creatures you control and after this phase, there is an additional combat phase.", [],
                    "Enchantment — Aura", 92, [blocker(clause)])
        self.assertEqual(capability.card_holds(fury, held),
                         {"additional-combat-phase": held.held["additional-combat-phase"]})
        cards = [("CHK", fury), *pool()]
        planning = discovery.plan_policy(held, cards, at=DAY, rules=RULES, priority=capability.Priority(min_cards=1))
        for job in capability.foundations(BASE, cards, planning) + capability.jobs(BASE, cards, policy=planning):
            self.assertNotIn(fury["name"], {c["name"] for c in job["cards"]}, job["job_id"])

    def test_minions_return_waits_on_the_aura_return_hold(self):
        """corpus-ev-5118d4af (2026-10-29) held Minion's Return, and its review returned needs_foundation: after an
        intervening reanimation, PlayerView root reconstruction rejects two departed incarnations sharing one current
        card, which is shared recipient foundation a card-local packet does not claim. The card parses with no
        blocker, so the held clause is matched in its Oracle text and keeps it out of every packet."""
        held = policy(held=True)
        self.assertIn("an aura returning the enchanted card after it dies is not built",
                      held.held["aura-returns-dead-enchanted-card"])
        minions = card("Minion's Return", "Flash\nEnchant creature\nWhen enchanted creature dies, return that card to "
                       "the battlefield under your control.", ["Flash", "Enchant"], "Enchantment — Aura", 93, [])
        self.assertEqual(capability.card_holds(minions, held),
                         {"aura-returns-dead-enchanted-card": held.held["aura-returns-dead-enchanted-card"]})
        cards = [("THB", minions), *pool()]
        planning = discovery.plan_policy(held, cards, at=DAY, rules=RULES, priority=capability.Priority(min_cards=1))
        for job in capability.foundations(BASE, cards, planning) + capability.jobs(BASE, cards, policy=planning):
            self.assertNotIn(minions["name"], {c["name"] for c in job["cards"]}, job["job_id"])

class ProposeTests(unittest.TestCase):
    def test_propose_appends_entries_the_registry_accepts(self):
        candidates = discovery.discover(pool(), policy(held=True), rules=RULES)
        live_original = proven_features.POLICY.read_bytes()
        original = fixture_policy_text().encode()
        value = json.loads(original)
        # Only the two retained families matter to this append contract;
        # unrelated live foundations must not inflate the bounded fixture.
        value["features"] = [entry for entry in value["features"] if entry["name"] in HELD]
        original = (json.dumps(value, indent=2) + "\n").encode()
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "proven-features.json"
            path.write_bytes(original)
            entries = discovery.propose(candidates, path, DAY, 2)
            # The registry holds the saga layout and the planeswalker type, so neither is proposed again.
            self.assertEqual([entry["name"] for entry in entries], ["equip"])
            text = path.read_text()
            # Every existing byte stays; the entries follow the last one in the file's layout.
            self.assertTrue(text.startswith(original.decode()[:-len("\n  ]\n}\n")]))
            self.assertIn('    {\n      "name": "equip",\n', text)
            decoded = proven_features.decode(json.loads(text))
            self.assertEqual(decoded[-1:], tuple(entries))
            self.assertEqual(proven_features.features(path, fresh=True)[-1]["keywords"], ["equip"])
        self.assertEqual(proven_features.POLICY.read_bytes(), live_original)


class MatcherTests(unittest.TestCase):
    INDEX = proven_features.feature_index([
        {"name": "layout-saga", "layouts": ["saga"]}, {"name": "walker", "card_types": ["Planeswalker"]},
        {"name": "equip", "keywords": ["equip"]}, {"name": "look", "text_patterns": ["look at the top card"]}])

    def test_layouts_and_card_types_name_cards(self):
        named = lambda card: proven_features.named_in(card, self.INDEX)
        self.assertEqual(named({"layout": "saga", "type_line": "Enchantment — Saga"}), {"layout-saga"})
        self.assertEqual(named({"type_line": "Legendary Planeswalker — Jace"}), {"walker"})
        self.assertEqual(named({"type_line": "Creature — Planeswalker Hunter"}), frozenset())   # a subtype
        self.assertEqual(named({"type_line": "Instant // Planeswalker — Jace"}), {"walker"})
        self.assertEqual(named({"keywords": ["Equip"], "oracle_text": "Look at the top card (look at the top card)"}),
                         {"equip", "look"})
        # A planned card has no layout of its own; its layout blocker supplies it.
        saga = card("Saga", "I — Draw a card.", [], "Enchantment — Saga", 1,
                    [blocker("saga", "unsupported_layout", ["ability:unsupported_layout"])])
        planning = capability.FamilyPolicy(self.INDEX, {})
        self.assertEqual(capability.card_families(saga, planning), ["layout-saga"])

    def test_the_lookup_matcher_agrees_with_named_in(self):
        entries = proven_features.features()
        index = proven_features.feature_index(entries) + self.INDEX
        matcher = proven_features.FeatureMatcher(index)
        samples = [{"keywords": ["Flying", "Equip"], "oracle_text": "Flying. Look at the top card.",
                    "type_line": "Legendary Planeswalker — Test", "layout": "saga"},
                   {"oracle_text": "Protection from red (reminder: look at the top card)", "type_line": "Creature"},
                   {"oracle_text": "When this creature enters, target creature gets +2/+2 until end of turn."}]
        for sample in samples:
            self.assertEqual(matcher.named(sample), proven_features.named_in(sample, index))

    def test_the_registry_refuses_malformed_matchers(self):
        base = {"name": "x", "description": "x", "proof": []}
        for entry in ({**base, "layouts": ["Transform"]}, {**base, "card_types": ["planeswalker"]},
                      {**base, "layouts": []}, {**base, "keywords": ["x"], "discovered": {"at": "today", "cards": 1}},
                      {**base, "keywords": ["x"], "discovered": {"at": DAY, "cards": 0}}):
            with self.assertRaises(ValueError):
                proven_features.decode({"schema": 2, "features": [entry]})
        proven_features.decode({"schema": 2, "features": [{**base, "layouts": ["modal_dfc"]},
                                                          {**base, "name": "y", "card_types": ["Battle"],
                                                           "discovered": {"at": DAY, "cards": 3}}]})


class CostFamilyTests(unittest.TestCase):
    """Hybrid and Phyrexian mana are families matched by the symbols in a card's mana cost."""

    def hybrid(self, number, cost, blockers=()):
        value = card(f"Hybrid {number}", "", [], "Creature — Elf", number, blockers)
        value["source"]["mana_cost"] = cost
        return ("TST", value)

    def test_cost_symbols_name_cards_by_their_mana_cost(self):
        classes = proven_features.cost_classes
        self.assertEqual(classes({"mana_cost": "{G/W}{G/W}"}), {"hybrid"})
        self.assertEqual(classes({"mana_cost": "{2/W}"}), {"generic-hybrid"})
        self.assertEqual(classes({"mana_cost": "{1}{W/P}"}), {"phyrexian"})
        self.assertEqual(classes({"mana_cost": "{G/W/P}"}), {"hybrid", "phyrexian"})
        self.assertEqual(classes({"mana_cost": "{C/W} // {2}{R}"}), {"hybrid"})
        self.assertEqual(classes({"card_faces": [{"mana_cost": "{1}"}, {"mana_cost": "{U/P}"}]}), {"phyrexian"})
        self.assertEqual(classes({"mana_cost": "{2}{W}{W}"}), frozenset())
        # A cost in the rules text needs the same payment (Harried Artisan, corpus-fnd-97da0aef, 2026-09-26);
        # reminder text only explains a symbol and names nothing.
        artisan = {"mana_cost": "{2}{R} // ", "oracle_text": "Haste\n{3}{W/P}: Transform this creature. Activate only "
                   "as a sorcery. ({W/P} can be paid with either {W} or 2 life.)\n//\nFlying, haste"}
        self.assertEqual(classes(artisan), {"phyrexian"})
        self.assertEqual(classes({"card_faces": [{"mana_cost": "{1}{G}", "oracle_text": "{1}{G/U}: Untap this."}]}),
                         {"hybrid"})
        self.assertEqual(classes({"mana_cost": "{1}{R}", "oracle_text": "Flying (Phyrexian mana like {R/P} is paid "
                                  "with {R} or 2 life.)"}), frozenset())
        self.assertIn("phyrexian-mana", capability.card_families(
            card("Harried Artisan", artisan["oracle_text"], ["Haste"], "Creature \u2014 Human", 3), policy()))
        registered = policy()
        self.assertEqual(capability.card_families(self.hybrid(1, "{R/W}{R/W}")[1], registered), ["hybrid-mana"])
        self.assertEqual(capability.card_families(self.hybrid(2, "{B/P}")[1], registered), ["phyrexian-mana"])

    def test_a_card_that_compiles_with_a_hybrid_cost_waits_on_its_family(self):
        """A card the compiler accepts, its hybrid cost unpayable, is no compiled card: its family holds it.

        Nature's Chant and Gift of Orzhova compiled with no blocker, so the planner put them in compiled-card
        packets, and each packet's review returned needs_foundation (2026-09-25). The registry's cost matcher
        names them without the compiler's unpayable-cost blocker.
        """
        registered = policy()
        chant = self.hybrid(1, "{3}{G/W}")
        payable = ("TST", card("Payable 2", "", [], "Instant", 2))
        self.assertFalse(capability.compiled(chant[1], registered))
        self.assertEqual(capability.card_pioneers(chant[1], registered), {"hybrid-mana"})
        self.assertTrue(capability.compiled(payable[1], registered))
        planned = capability.jobs(BASE, [chant, payable], policy=registered)
        evidence, = [job for job in planned if capability.is_harvest(job)]
        self.assertEqual([c["name"] for c in evidence["cards"]], ["Payable 2"])
        waiting, = [job for job in planned if not capability.is_harvest(job)]
        self.assertEqual(capability.job_pioneers(waiting, registered), ["hybrid-mana"])
        foundation, = capability.foundations(BASE, [chant, payable], registered)
        self.assertEqual(foundation_family.families(foundation), ["hybrid-mana"])

    def test_a_hybrid_aura_is_no_harvest_card_and_its_foundation_claims_the_boundaries(self):
        """Riot Spikes ({B/R}{B/R}) shipped in harvest packet corpus-ev-7c96db31 (2026-09-26), which then changed
        the wire crate under empty claims. With hybrid-mana registered unbuilt with boundaries, the card waits
        on the family: its consumer packet claims nothing and is a pioneer's, and the foundation packet claims
        the snapshot codec and state schema and holds the format files."""
        import card_agent_foundation_authority as foundation_authority
        registered = policy()
        spikes = card("Riot Spikes", "Enchant creature\nEnchanted creature gets +2/-1.", ["Enchant"],
                      "Enchantment — Aura", 1)
        spikes["source"]["mana_cost"] = "{B/R}{B/R}"
        payable = card("Payable 2", "Enchant creature\nEnchanted creature gets +2/-1.", ["Enchant"],
                       "Enchantment — Aura", 2)
        pool = [("EMN", spikes), ("EMN", payable)]
        self.assertEqual(capability.card_families(spikes, registered), ["hybrid-mana"])
        self.assertFalse(capability.compiled(spikes, registered))
        self.assertEqual(capability.card_holds(spikes, registered), {})
        planned = capability.jobs(BASE, pool, policy=registered)
        harvested = [c["name"] for job in planned if capability.is_harvest(job) for c in job["cards"]]
        self.assertEqual(harvested, ["Payable 2"])
        waiting, = [job for job in planned if not capability.is_harvest(job)]
        self.assertEqual([c["name"] for c in waiting["cards"]], ["Riot Spikes"])
        self.assertEqual(capability.job_pioneers(waiting, registered), ["hybrid-mana"])
        self.assertEqual(waiting["claims"]["serialized_boundaries"], [])
        foundation, = capability.foundations(BASE, pool, registered)
        self.assertEqual(foundation_family.families(foundation), ["hybrid-mana"])
        self.assertEqual(foundation["job_kind"], "typed-foundation")
        self.assertEqual(foundation["claims"]["serialized_boundaries"], ["snapshot-codec", "state-schema", "version-migration"])
        self.assertLessEqual(set(foundation_authority.FORMAT_PATHS), set(foundation["path_grant"]["exact"]))
        # The foundation's editor may change the wire crate; the harvest packet's could not have.
        contract.require_declared_boundaries(["crates/vizier-magic-wire/src/wire/object_cost.rs"], foundation)
        with self.assertRaisesRegex(ValueError, "needs_foundation naming the family \\(hybrid-mana\\)"):
            contract.require_declared_boundaries(["crates/vizier-magic-wire/src/wire/object_cost.rs"],
                                                 [job for job in planned if capability.is_harvest(job)][0]
                                                 | {"cards": [spikes]})

    def test_an_unpayable_cost_blocker_is_its_symbols_family(self):
        gap = blocker("{r/w}", "unpayable_cost", ["cost:hybrid"])
        self.assertEqual(capability.blocker_families(gap, policy()), {"hybrid-mana"})
        self.assertEqual(capability.blocker_families(blocker("{b/p}", "unpayable_cost", ["cost:phyrexian"]),
                                                     policy()), {"phyrexian-mana"})
        # Without the registered family, discovery folds the gap into a cost family, not a clause.
        bare = capability.FamilyPolicy.from_entries(
            [entry for entry in registry() if entry["name"] not in ("hybrid-mana", "phyrexian-mana")])
        cards = [self.hybrid(n, "{R/W}{R/W}", [gap]) for n in range(3)]
        found, = discovery.discover(cards, bare, rules=RULES)
        self.assertEqual((found.name, found.matcher, found.template),
                         ("hybrid-mana", {"cost_symbols": ["hybrid", "generic-hybrid"]}, "none"))
        self.assertEqual(found.description, "hybrid mana symbols in mana costs (CR 107.4e)")

    def test_a_boundary_family_claims_its_boundaries_and_format_files(self):
        cards = [self.hybrid(n, "{G/W}{G/W}") for n in range(3)]
        job, = capability.foundations(BASE, cards, policy())
        self.assertEqual(foundation_family.families(job), ["hybrid-mana"])
        self.assertEqual(job["claims"]["serialized_boundaries"], ["snapshot-codec", "state-schema", "version-migration"])
        self.assertTrue(capability.foundation_authority.FORMAT_PATHS <= set(job["path_grant"]["exact"]))
        self.assertNotIn("registration", job)
        contract.parse_job(job)
        # A family without boundaries claims none.
        plain = [("TST", card(f"Warden {n}", "Protection from red", ["Protection"], "Creature — Human", 10 + n))
                 for n in range(2)]
        protection, = capability.foundations(BASE, plain, policy())
        self.assertEqual(protection["claims"]["serialized_boundaries"], [])
        # Its large-model editor holds open boundary authority, so its grant holds the format files too.
        self.assertTrue(capability.foundation_authority.FORMAT_PATHS <= set(protection["path_grant"]["exact"]))
        self.assertTrue(serialized.open_authority(protection))
        # Exert's foundation (2026-10-01) needed the compliance test protocol for its attack-time choice.
        self.assertTrue(capability.foundation_authority.OPEN_FORMAT_PATHS <= set(protection["path_grant"]["exact"]))
        self.assertTrue(contract.grant_allows(protection["path_grant"],
                                              "proto/vizier/test/compliance/v1/compliance.proto"))

    def test_a_layout_that_carries_a_face_through_a_zone_change_claims_the_boundaries(self):
        """Foundation corpus-fnd-fe76adf4 (split, 2026-09-27) and corpus-fnd-97da0aef (transform, 2026-09-26)
        parked needs_foundation: the chosen half or face rides in the stack object's FaceState, a checkpoint codec
        and public schema change no empty-claim packet may make. The owner registered the split, transform,
        modal double-faced and adventure layouts with the boundaries hybrid-mana claims, so their foundations
        claim them and hold the format files; a layout card is no harvest card, its consumer packet claims
        nothing and waits on the pioneer."""
        registered = policy(held=True, transform_boundary=True)
        for family, layout in (("layout-split", "split"), ("layout-modal-dfc", "modal_dfc"),
                               ("layout-adventure", "adventure"), ("layout-transform", "transform")):
            with self.subTest(family=family):
                cards = [("TST", card(f"{layout} {n}", "", [], "Instant", 100 + n,
                                      [blocker(layout, "unsupported_layout", ["ability:unsupported_layout"])]))
                         for n in range(3)]
                self.assertEqual(capability.card_families(cards[0][1], registered), [family])
                self.assertEqual(capability.card_holds(cards[0][1], registered), {})
                self.assertFalse(capability.compiled(cards[0][1], registered))
                foundation, = capability.foundations(BASE, cards, registered)
                self.assertEqual(foundation_family.families(foundation), [family])
                self.assertEqual(foundation["claims"]["serialized_boundaries"],
                                 ["snapshot-codec", "state-schema", "version-migration"])
                self.assertLessEqual(set(capability.foundation_authority.FORMAT_PATHS),
                                     set(foundation["path_grant"]["exact"]))
                contract.parse_job(foundation)
                planned = capability.jobs(BASE, cards, policy=registered)
                self.assertFalse([job for job in planned if capability.is_harvest(job)])
                for waiting in planned:
                    self.assertEqual(capability.job_pioneers(waiting, registered), [family])
                    self.assertEqual(waiting["claims"]["serialized_boundaries"], [])
        # The saga layout is held, and a layout whose face state stays put claims nothing it is not registered for.
        self.assertIn("layout-saga", registered.held)
        self.assertEqual(sorted(name for name, reason in registered.held.items() if name.startswith("layout-")
                                and not reason.startswith("PlayerView handoff:")), ["layout-saga"])

    def test_selection_admits_a_boundary_foundation_by_policy_and_skips_what_the_fence_refuses(self):
        """2026-09-26 14:47 on: the heaviest planned packet was hybrid-mana's foundation, which claims serialized
        boundaries; the canary fence refused those, so every cohort failed and nothing was admitted. The fence now
        admits it under its large-model foundation profile (design/serialized-boundary-admission.md), and a
        packet the fence still refuses, such as the same claim on a Luna profile, is skipped rather than chosen."""
        import card_agent_optimistic_cutover as cutover
        registered = policy()
        heavy = capability.foundations(BASE, [self.hybrid(n, "{G/W}{G/W}") for n in range(6)], registered)[0]
        self.assertEqual(heavy["claims"]["serialized_boundaries"], ["snapshot-codec", "state-schema", "version-migration"])
        self.assertEqual(heavy["execution_profile"], "sol-foundation-edit")
        plain = [("TST", card(f"Warden {n}", "Protection from red", ["Protection"], "Creature \u2014 Human", 20 + n))
                 for n in range(2)]
        light = capability.foundations(BASE, plain, registered)[0]
        luna = {k: v for k, v in heavy.items() if k != "execution_profile"}
        with closing(sqlite3.connect(":memory:")) as target:
            target.executescript("CREATE TABLE packets(id TEXT, status TEXT, job TEXT);"
                                 "CREATE TABLE history(id INTEGER PRIMARY KEY, at REAL, kind TEXT, payload TEXT);")
            chosen = capability.select(target, [heavy, light], 16, policy=registered)
            self.assertEqual([job["job_id"] for job in chosen], [heavy["job_id"], light["job_id"]])
            skipped = capability.select(target, [luna, light], 16, policy=registered)
        self.assertEqual([job["job_id"] for job in skipped], [light["job_id"]])
        # What the fence refuses is exactly what selection skips.
        cutover.reservation(":memory:", chosen, "optimistic-canary-test")
        with self.assertRaisesRegex(ValueError, "claims snapshot-codec, state-schema, version-migration under profile luna-edit"):
            cutover.reservation(":memory:", [luna], "optimistic-canary-test")

    def test_proliferate_foundations_are_planned_with_their_boundaries(self):
        """corpus-fnd-c1aaa9a7 (2026-09-27): discovered unclaimed, proliferate's foundation could only return
        needs_foundation, since its resolution choice needs new private request and choice encoding."""
        cards = [("TST", card(f"Proliferator {n}", "Proliferate.", ["Proliferate"], "Sorcery", 40 + n))
                 for n in range(2)]
        registry_fixture.install(self, unbuilt=('proliferate',))
        job, = capability.foundations(BASE, cards, policy())
        self.assertEqual(foundation_family.families(job), ["proliferate"])
        self.assertEqual(job["claims"]["serialized_boundaries"], ["snapshot-codec", "state-schema", "version-migration"])
        self.assertNotIn("registration", job)
        contract.parse_job(job)

    def test_connive_foundations_are_planned_with_their_boundaries(self):
        """corpus-fnd-24db641e (2026-09-28): discovered unclaimed, connive's foundation could only return
        needs_foundation, since EvaluationRequest::Discard cannot carry the conniving creature."""
        cards = [("TST", card(f"Conniver {n}", "When this creature enters, it connives.", ["Connive"],
                              "Creature \u2014 Rogue", 60 + n)) for n in range(2)]
        registry_fixture.install(self, unbuilt=('connive',))
        job, = capability.foundations(BASE, cards, policy())
        self.assertEqual(foundation_family.families(job), ["connive"])
        self.assertEqual(job["claims"]["serialized_boundaries"], ["snapshot-codec", "state-schema", "version-migration"])
        contract.parse_job(job)

    def test_infect_foundations_are_planned_with_their_boundaries(self):
        """corpus-fnd-831dcc79 (2026-09-30): discovered unclaimed, infect's foundation could only return
        needs_foundation, since the damage event's wire codec cannot record poison and -1/-1 consequences."""
        text = ("Infect (This creature deals damage to creatures in the form of -1/-1 counters and to players in "
                "the form of poison counters.)")
        cards = [("TST", card(f"Infector {n}", text, ["Infect"], "Creature \u2014 Phyrexian", 70 + n))
                 for n in range(2)]
        registry_fixture.install(self, unbuilt=("infect",))
        job, = capability.foundations(BASE, cards, policy())
        self.assertEqual(foundation_family.families(job), ["infect"])
        self.assertEqual(job["claims"]["serialized_boundaries"], ["event-codec", "state-schema", "version-migration"])
        contract.parse_job(job)

    def test_start_your_engines_foundations_are_planned_with_their_boundaries(self):
        """corpus-fnd-649526d9 (2026-09-30): discovered unclaimed, its foundation could only return needs_foundation,
        since speed's increase is a source-less trigger no ObjectReference, snapshot or wire codec can carry."""
        text = ("Start your engines! (If you have no speed, it starts at 1. It increases once on each of your turns "
                "when an opponent loses life. Max speed is 4.)")
        cards = [("TST", card(f"Racer {n}", text, ["Start your engines!"], "Creature \u2014 Demon", 80 + n))
                 for n in range(2)]
        registry_fixture.install(self, unbuilt=("start-your-engines",))
        job, = capability.foundations(BASE, cards, policy())
        self.assertEqual(foundation_family.families(job), ["start-your-engines"])
        self.assertEqual(job["claims"]["serialized_boundaries"],
                         ["artifact-codec", "event-codec", "semantic-hash", "snapshot-codec", "state-schema", "version-migration"])
        contract.parse_job(job)

    def test_the_registry_refuses_unknown_cost_classes_and_boundaries(self):
        base = {"name": "x", "description": "x", "proof": [], "cost_symbols": ["hybrid"]}
        proven_features.decode({"schema": 2, "features": [
            {**base, "boundaries": ["snapshot-codec", "state-schema", "version-migration"]}]})
        # A boundary that moves a version constant brings the ledgers' boundary with it.
        for entry in ({**base, "cost_symbols": ["snow"]}, {**base, "boundaries": ["proto"]},
                      {**base, "boundaries": ["snapshot-codec", "state-schema"]},
                      {**base, "boundaries": ["state-schema", "snapshot-codec"]}, {**base, "boundaries": []}):
            with self.assertRaises(ValueError):
                proven_features.decode({"schema": 2, "features": [entry]})


class PriorityTests(unittest.TestCase):
    def test_both_policy_shapes_read(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "card-priority.json"
            oracle = "60000000-0000-4000-8000-000000000001"
            path.write_text(json.dumps({"schema": 1, "cards": [{"oracle_id": oracle}]}))
            self.assertEqual(capability.priority_policy(path), capability.Priority(frozenset({oracle})))
            path.write_text(json.dumps({"schema": 1, "cards": [], "features": ["equip"], "discovery_min_cards": 20}))
            self.assertEqual(capability.priority_policy(path),
                             capability.Priority(frozenset(), frozenset({"equip"}), 20))
            self.assertEqual(capability.priority_cards(path), frozenset())
            for bad in ({"schema": 1, "features": ["Equip"]}, {"schema": 1, "discovery_min_cards": 0},
                        {"schema": 1, "other": 1}):
                path.write_text(json.dumps(bad))
                with self.assertRaisesRegex(ValueError, "invalid card priority"):
                    capability.priority_policy(path)
        checked_in = capability.priority_policy()
        self.assertEqual((len(checked_in.cards), checked_in.features), (38, frozenset()))


class ResidualOrderTests(unittest.TestCase):
    def test_the_largest_shared_gap_comes_first(self):
        """Near alphabetical order put equipment at packet 116; a gap three cards share now leads."""
        rare = [("TST", card(f"Aardvark {n}", f"Aardvark rule {n}.", [], "Sorcery", n,
                             [blocker(f"aardvark rule {n}.")])) for n in range(2)]
        shared = [("TST", card(f"Zebra {n}", "Zebras fly.", [], "Sorcery", 10 + n, [blocker("zebras fly.")]))
                  for n in range(3)]
        jobs = capability.jobs(BASE, rare + shared, policy=policy())
        self.assertEqual([c["name"] for c in jobs[0]["cards"]], ["Zebra 0", "Zebra 1", "Zebra 2", "Aardvark 0"])
        order = capability.shared_gaps([c for _, c in rare + shared], policy())
        self.assertEqual(order[shared[0][1]["oracle_id"]], (-3, ("text", "zebras fly.")))


if __name__ == "__main__":
    unittest.main()
