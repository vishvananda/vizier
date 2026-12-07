"""Capability intake plans open-grant packets and one foundation per unbuilt shared rule."""
from contextlib import closing, contextmanager
import json
import sqlite3
import tempfile
from pathlib import Path
from types import SimpleNamespace
import unittest
from unittest.mock import Mock, patch

import card_agent_contract as contract
import card_agent_foundation_family as foundation_family
import card_agent_legacy_release as release
import card_agent_optimistic as staging
import card_agent_optimistic_campaign as campaign
import card_agent_optimistic_capability as capability
import card_agent_optimistic_intake as intake
import card_agent_optimistic_release as optimistic_release
import card_agent_capability_preparation as preparation
import card_agent_store as store
import test_card_agent_lane_source_admission as source_fixture
import test_card_agent_optimistic_intake as fixtures

LEGENDARY = range(1, 7)
BLOCKER = {"gap_kind": "unsupported_syntax", "ability_clause": "rampage 2",
           "semantic_fragments": ["keyword:rampage", "selection:target"], "likely_primitives": [],
           "provisional_route": "A"}


def capability_sources():
    """Six legends, then two plain cards whose text does not compile yet."""
    packed, files = source_fixture.source_files()
    audit = json.loads(files["fixtures/cards/sets/TST/audit.json"])
    candidates = [json.loads(line) for line in files["fixtures/cards/sets/TST/candidates.jsonl"].splitlines()]
    for index, (row, card) in enumerate(zip(audit["cards"], candidates), start=1):
        card['set'] = 'TST'
        if index in LEGENDARY:
            card["type_line"] = "Legendary Creature — Human"
        else:
            row["status"] = "unsupported"
            row["blockers"] = [BLOCKER] * 14
            card["oracle_text"] = "Whenever this creature becomes blocked, it gets +1/+1."
    files["fixtures/cards/sets/TST/audit.json"] = json.dumps(audit)
    files["fixtures/cards/sets/TST/candidates.jsonl"] = "".join(json.dumps(c) + "\n" for c in candidates)
    files["policy/proven-features.json"] = fixture_policy_text()
    return packed, files


# The protection family as these fixtures were written against it: a keyword family the base still lacks.
# Batch 1ffb7762 (2026-09-24) registered the five fixed-colour wordings on main as text patterns with proof;
# the fixture keeps the keyword form so a blocker about `keyword:protection` stays the family's own.
PROTECTION_FIXTURE = {"name": "protection", "description": "protection (CR 702.16)", "keywords": ["protection"],
                      "template": "none", "template_reason": "its quality is a printed parameter compiled as an "
                                                             "ability outside the class shape",
                      "proof": [], "substitutable": False}


# Families the fixture keeps out of the registry. The two plain cards use the blocked-pump wording as text that does
# not compile yet; the 2026-10-21 backlog landing registered that wording as a family on main, so the fixture strips
# it to keep them plain consumers, as it strips the legend rule its foundation tests build.
FIXTURE_UNREGISTERED = ("legend-rule", "whenever-this-creature-becomes-blocked-it-gets-98e050")


def fixture_policy_text():
    """The registry with the legend rule unbuilt and protection the unbuilt keyword family.

    These fixtures use six legends as their shared rule the base still lacks. The real registry cites the
    legend rule's foundation cases, so it would no longer hold anything; the fixture keeps it unbuilt.
    """
    value = json.loads(capability.proven_features.POLICY.read_text())
    value["features"] = [PROTECTION_FIXTURE if entry["name"] == "protection" else entry
                         for entry in value["features"] if entry["name"] not in FIXTURE_UNREGISTERED]
    return json.dumps(value)


def install_fixture_policy(test, unbuilt=(), held=None):
    """Planning outside a prepared catalog reads the checkout's registry; give it the fixture's.

    `unbuilt` names families whose proof the fixture strips: a test about an unbuilt rule must not turn
    red when a batch registers that rule on main (the world rule, batch 54289f01, 2026-09-24). `held` maps a
    family to the planning hold the fixture gives it, or to None to lift the registry's.
    """
    value = json.loads(fixture_policy_text())
    held = held or {}
    for entry in value["features"]:
        if entry["name"] in held:
            entry.pop("hold", None)
            if held[entry["name"]] is not None:
                entry["hold"] = held[entry["name"]]
        if entry["name"] in unbuilt:
            # An unbuilt keyword family has no template either: its foundation packet adds both.
            entry["proof"] = []
            entry.pop("substitutable", None)
            for key in capability.proven_features.ENTRY_TEMPLATE_KEYS:
                entry.pop(key, None)
    entries = capability.proven_features.decode(value)
    patcher = patch.object(capability.proven_features, "features", lambda *args, **kwargs: entries)
    patcher.start()
    test.addCleanup(patcher.stop)


def card(name, text, keywords, type_line, number, blockers=(), code="TST"):
    """One planned card, as `coordinator.card_packet` shapes it from an audit row and its source."""
    oracle = f"60000000-0000-4000-8000-{number:012d}"
    source = {"name": name, "oracle_id": oracle, "oracle_text": text, "keywords": list(keywords),
              "type_line": type_line, "collector_number": str(number), "mana_cost": "{1}",
              "power": None, "toughness": None}
    return capability.coordinator.card_packet(code, {"blockers": list(blockers)}, source)


def no_class_proof(repo, base, cards):
    """Routing fixture only; these tiny Git repos contain no executable engine."""
    return {card['oracle_id']: False for card in cards}


def install_class_proof(test):
    """Stub the executable owner; retain real planning, manifests and reservations.

    `test.proof` answers every request, one call per request, whether it came through `generate_at_commit` or
    a `session`; `test.sessions` counts the checkouts a sweep opened.
    """
    test.proof = Mock(side_effect=no_class_proof)

    def generation(repo, base, cards):
        decisions = test.proof(repo, base, cards)
        generated = {}
        for card in cards:
            if not decisions[card['oracle_id']]:
                continue
            code, slug = card['set'], capability.coordinator.slugify(card['name'])
            identities = [f'set.{code}.{slug}', f'set.{code}.{slug}.template']
            files = {}
            for identity in identities:
                path = f"compliance/cases/sets/{code}/{identity.removeprefix(f'set.{code}.')}"
                files[path + '.mtg'] = f'id = "{identity}";\n'
                files[path + '.check'] = 'legal;\n'
            generated.setdefault(code, {})[card['oracle_id']] = {'set_code': code, 'case_ids': identities,
                'foundation_cases': ['foundation.combat.bear_damages_player'], 'files': files}
        return {'decisions': decisions, 'generated': generated}

    @contextmanager
    def session(repo, base):
        yield SimpleNamespace(generate=lambda cards: generation(repo, base, cards),
                              admit=lambda cards: test.proof(repo, base, cards))

    proof = patch.object(preparation.admission, 'generate_at_commit', side_effect=generation)
    sessions = patch.object(preparation.admission, 'session', side_effect=session)
    preparation.forget_denials()   # the campaign retains denials in-process; each test starts without any
    proof.start()
    test.sessions = sessions.start()
    test.addCleanup(proof.stop)
    test.addCleanup(sessions.stop)
    test.addCleanup(preparation.forget_denials)


class CapabilityPlanTests(unittest.TestCase):
    def setUp(self):
        install_class_proof(self)
        install_fixture_policy(self)
        with patch.object(fixtures, "source_files", capability_sources):
            fixtures.IntakeTests.setUp(self)
        self.approval = {**self.approval, "max_cards": 16}

    def plan(self, owner=None):
        return intake.plan(self.database, self.legacy, self.repo, self.snapshot, base=self.base,
                           owner=owner or self.owner, approval=self.approval, planner="capability")

    def packets(self):
        with closing(intake.readonly(self.database)) as db:
            return {row["id"]: (row["status"], json.loads(row["job"])) for row in db.execute("SELECT * FROM packets")}

    def test_packets_open_their_grants_and_carry_what_the_cards_need(self):
        jobs = self.plan()["inputs"]["jobs"]
        for job in jobs:
            contract.parse_job(job)
            self.assertTrue(job["job_id"].startswith("corpus-fnd-" if foundation_family.applies(job) else "corpus-cap-"))
            self.assertEqual(job["set_code"], "TST")
            self.assertEqual(job["path_grant"]["roots"], list(contract.OPEN_GRANT_ROOTS))
            self.assertEqual(job["path_grant"]["max_changed_files"], contract.OPEN_GRANT_MAX_FILES)
            self.assertEqual(job["evidence"]["set_cases"], [c["case_id"] for c in job["cards"]])
        plain = next(j for j in jobs if not capability.job_families(j))
        self.assertEqual(len(plain["cards"]), 2)
        self.assertEqual(len(plain["cards"][0]["blockers"]), capability.MAX_BLOCKERS)
        self.assertIn("do not compile yet", plain["contract_spec"])
        self.assertEqual(self.plan()["inputs"]["jobs"], jobs)

    def test_only_fresh_class_admission_removes_cards_from_model_packets(self):
        """Parsed status alone cannot cover a whole card: it goes to a model-reviewed consumer packet."""
        def sources():
            packed, files = capability_sources()
            audit = json.loads(files["fixtures/cards/sets/TST/audit.json"])
            candidates = [json.loads(line) for line in files["fixtures/cards/sets/TST/candidates.jsonl"].splitlines()]
            for row, card in list(zip(audit["cards"], candidates))[6:]:   # the two plain cards now compile
                row["status"], row["blockers"] = "parsed", []
            files["fixtures/cards/sets/TST/audit.json"] = json.dumps(audit)
            return packed, files
        with patch.object(fixtures, "source_files", sources):
            fixtures.IntakeTests.setUp(self)
        self.approval = {**self.approval, "max_cards": 16}
        first = self.plan()
        self.assertEqual(first['inputs']['class_candidates'], {})
        compiled, = [job for job in first['inputs']['jobs'] if capability.is_harvest(job)]
        self.assertEqual(({c['name'] for c in compiled['cards']}, 'template_generation' in compiled,
                          compiled.get('execution_profile', 'luna-edit')), ({'Card 7', 'Card 8'}, False, 'luna-edit'))
        names = {'Card 1', 'Card 7'}
        self.proof.side_effect = lambda repo, base, rows: {c['oracle_id']: c['name'] in names for c in rows}
        # Keep the raw catalog cache warm: this operation must still execute proof.
        second = self.plan()
        left = {card['name'] for job in second['inputs']['jobs'] if 'template_generation' not in job
                for card in job['cards']}
        self.assertFalse(names & left)
        self.assertIn('Card 8', left)
        generated = {card['name'] for job in second['inputs']['jobs'] if 'template_generation' in job
                     for card in job['cards']}
        self.assertEqual(generated, names)
        self.assertEqual(second['inputs']['class_candidates'], {'TST': [
            '30000000-0000-4000-8000-000000000001', '30000000-0000-4000-8000-000000000007']})
        self.assertEqual(self.proof.call_count, 2)

    def test_compiled_cards_of_one_set_share_packets_across_feature_signatures(self):
        """Grouping compiled cards by feature signature left most of 10E's in packets of one (2026-09-23)."""
        install_fixture_policy(self)
        policy = capability.FamilyPolicy.from_entries(capability.proven_features.features())
        sources = {}
        for number in range(1, 9):
            flyer = number > 4
            source = {"name": f"Card {number}", "oracle_id": f"60000000-0000-4000-8000-{number:012d}",
                      "oracle_text": "Flying" if flyer else "", "keywords": ["Flying"] if flyer else [],
                      "type_line": f"Creature — Test{number}", "collector_number": str(number), "mana_cost": f"{{{number}}}",
                      "power": str(number), "toughness": "1"}
            sources[source["oracle_id"]] = source
        audited = {oracle: {"oracle_id": oracle, "name": source["name"], "status": "parsed", "blockers": []}
                   for oracle, source in sources.items()}
        pool = capability.canonical_pool({"TST": {"audited": audited, "sources": sources, "excluded": []}})
        planned = capability.jobs("a" * 40, pool, policy=policy)
        self.assertTrue(all(capability.is_harvest(job) for job in planned))
        # Four plain cards and a four-card flyer cycle: two signatures, one packet.
        self.assertEqual([len(job["cards"]) for job in planned], [8])

    def test_a_card_naming_an_unproven_feature_waits_and_a_compiled_one_is_a_consumer(self):
        """Compiling is not running it. Three harvest packets on 2026-09-21 had to change the engine anyway.

        Landwalk and protection compiled and `compiler_permanent_condition.rs` did not implement them; storage
        lands compiled and entered untapped. The registry names those features, so a card that names one waits
        with the shared-rule cards and its packet says which rule to build.
        """
        def sources():
            packed, files = capability_sources()
            audit = json.loads(files["fixtures/cards/sets/TST/audit.json"])
            candidates = [json.loads(line) for line in files["fixtures/cards/sets/TST/candidates.jsonl"].splitlines()]
            for row, card in list(zip(audit["cards"], candidates))[6:]:   # both plain cards now compile
                row["status"], row["blockers"] = "parsed", []
            candidates[6]["oracle_text"] = "Protection from red"           # a keyword the registry leaves unproven
            candidates[6]["keywords"] = ["Protection"]
            candidates[7]["oracle_text"] = "Flying"                        # a keyword a foundation case proves
            candidates[7]["keywords"] = ["Flying"]
            files["fixtures/cards/sets/TST/audit.json"] = json.dumps(audit)
            files["fixtures/cards/sets/TST/candidates.jsonl"] = "".join(json.dumps(c) + "\n" for c in candidates)
            return packed, files
        with patch.object(fixtures, "source_files", sources):
            fixtures.IntakeTests.setUp(self)
        self.approval = {**self.approval, "max_cards": 16}
        jobs = self.plan()["inputs"]["jobs"]
        # Flying is registered with proof, so a flyer that compiles only needs its own proof.
        harvested = {card["name"] for job in jobs if capability.is_harvest(job) for card in job["cards"]}
        self.assertEqual(harvested, {"Card 8"})
        waiting = [job for job in jobs if "Card 7" in {card["name"] for card in job["cards"]}]
        self.assertEqual([capability.job_families(job) for job in waiting], [["protection"]])
        # Its only card needs nothing but protection, so it is the exemplar of the rule's foundation packet.
        self.assertEqual(foundation_family.families(waiting[0]), ["protection"])
        self.assertIn("protection (CR 702.16)", waiting[0]["contract_spec"])
        self.assertIn('add or extend the entry named "protection"', waiting[0]["contract_spec"])

    def test_planning_the_catalog_never_blocks_a_staging_writer(self):
        """The catalog takes tens of seconds to plan; staging keeps a rollback journal, so no reader may wait on it."""
        real, commits = preparation.prepare, []

        def pool(*arguments, **options):
            with closing(sqlite3.connect(self.database, timeout=0)) as db, db:
                staging.record(db, 'writer-during-planning', {})
            commits.append(True)
            return real(*arguments, **options)
        with patch.object(preparation, "prepare", pool), patch.dict(intake._POOLS, clear=True):
            self.assertTrue(self.plan()["inputs"]["jobs"])
        self.assertEqual(commits, [True])

    def test_compiled_cards_pack_by_what_their_rules_do_not_by_type_line(self):
        """Eight pump creatures and eight mana-on-death creatures, type lines interleaved, make two packets by effect."""
        install_fixture_policy(self)
        policy = capability.FamilyPolicy.from_entries(capability.proven_features.features())
        sources = {}
        for number in range(1, 17):
            pump = number % 2 == 1
            text = (f"Whenever this creature attacks, it gets +{number}/-{number} until end of turn." if pump
                    else "When this creature dies, add {C}.")
            source = {"name": f"Card {number}", "oracle_id": f"60000000-0000-4000-8000-{number:012d}",
                      "oracle_text": text, "keywords": [], "collector_number": str(number), "mana_cost": "{2}",
                      "type_line": "Artifact Creature \u2014 Myr" if number <= 8 else "Creature \u2014 Beast",
                      "power": "2", "toughness": "2"}
            sources[source["oracle_id"]] = source
        audited = {oracle: {"oracle_id": oracle, "name": source["name"], "status": "parsed", "blockers": []}
                   for oracle, source in sources.items()}
        pool = capability.canonical_pool({"TST": {"audited": audited, "sources": sources, "excluded": []}})
        planned = capability.jobs("a" * 40, pool, policy=policy)
        packets = {frozenset(card["name"] for card in job["cards"]) for job in planned}
        self.assertEqual(packets, {frozenset(f"Card {n}" for n in range(1, 17) if n % 2 == 1),
                                   frozenset(f"Card {n}" for n in range(1, 17) if n % 2 == 0)})
        self.assertEqual(capability.effect_shape({"name": "X", "source": {"name": "X", "oracle_text": "X gets +3/-3."}}),
                         "~ gets +N/-N.")

    def test_a_cycle_stays_in_one_packet_wherever_the_cut_would_fall(self):
        def card(name, text, types="Artifact"):
            return {"name": name, "source": {"name": name, "oracle_text": text, "type_line": types}}
        battery = lambda color, mana: card(
            f"{color} Mana Battery", f"{{2}}, {{T}}: Put a charge counter on {color} Mana Battery.\n"
            f"{{T}}, Remove any number of charge counters from {color} Mana Battery: Add {{{mana}}}, then add "
            f"an additional {{{mana}}} for each charge counter removed this way.")
        batteries = [battery(*pair) for pair in (("Black", "B"), ("Blue", "U"), ("Green", "G"), ("Red", "R"), ("White", "W"))]
        others = [card(f"Other {n}", f"{{T}}: Draw {n} cards.") for n in range(1, 7)]
        vanilla = [card("Bear A", "", "Creature \u2014 Bear"), card("Bear B", "", "Creature \u2014 Bear")]
        # The cycle starts at the third place, where a cut every four would split it 2 + 3.
        members = others[:2] + batteries[:2] + others[2:4] + batteries[2:] + others[4:] + vanilla
        packets = capability.packed(members, capability.PACKET_CARDS)
        names = [[c["name"] for c in packet] for packet in packets]
        self.assertIn([c["name"] for c in batteries], names)
        self.assertEqual(sorted(n for packet in names for n in packet), sorted(c["name"] for c in members))
        self.assertTrue(all(len(packet) <= 4 or packet == [c["name"] for c in batteries] for packet in names))
        self.assertNotEqual(capability.sibling_key(others[0]), capability.sibling_key(others[1]))
        self.assertIsNone(capability.sibling_key(vanilla[0]))     # textless cards are nobody's siblings
        # A cycle beyond the job contract's eight is cut into even parts, not 8 + 2.
        lands = [card(f"Fetch {n}", "{T}, Pay 1 life, Sacrifice Fetch %d: Search your library for a Forest or "
                                    "Island card, put it onto the battlefield, then shuffle." % n, "Land")
                 for n in range(10)]
        self.assertEqual([len(packet) for packet in capability.packed(lands, 4)], [5, 5])
        self.assertEqual(capability.SIBLING_CARDS, 8)

    def test_owner_priority_cards_share_the_first_packets(self):
        """`policy/card-priority.json` moves listed cards to the front; it changes no card and no bound."""
        plain = self.plan()["inputs"]["jobs"]
        everyone = sorted(card["oracle_id"] for job in plain for card in job["cards"])
        # Priority orders consumer packets; a foundation's exemplars are the simplest cards of its rule.
        last = plain[-1]["cards"][-1]
        other = plain[-1]["cards"][0]
        wanted = frozenset({last["oracle_id"], other["oracle_id"]})
        with patch.object(capability, "priority_policy", lambda path=None: capability.Priority(wanted)), \
                patch.dict(intake._POOLS, clear=True):
            jobs = self.plan(owner=self.owner + "-priority")["inputs"]["jobs"]
        self.assertTrue(capability.has_priority(jobs[0], wanted))
        first = [job for job in jobs if capability.has_priority(job, wanted)]
        self.assertEqual(jobs[:len(first)], first)                      # priority packets are selected first
        self.assertTrue(all(job["cards"][0]["oracle_id"] in wanted for job in first))   # and lead their packets
        self.assertEqual(sorted(card["oracle_id"] for job in jobs for card in job["cards"]), everyone)
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "card-priority.json"
            self.assertEqual(capability.priority_cards(path), frozenset())
            path.write_text(json.dumps({"schema": 1, "cards": [{"oracle_id": "not-an-id"}]}))
            with self.assertRaisesRegex(ValueError, "invalid card priority"):
                capability.priority_cards(path)
        self.assertEqual(len(capability.priority_cards()), 38)

    def test_harvest_only_admits_only_compiled_card_consumers(self):
        """A retained harvest-only intent still replays: it admits compiled-card consumers and nothing else."""
        def sources():
            packed, files = capability_sources()
            audit = json.loads(files["fixtures/cards/sets/TST/audit.json"])
            for row in audit["cards"][6:]:
                row["status"], row["blockers"] = "parsed", []
            files["fixtures/cards/sets/TST/audit.json"] = json.dumps(audit)
            return packed, files
        with patch.object(fixtures, "source_files", sources):
            fixtures.IntakeTests.setUp(self)
        self.approval = {**self.approval, "max_cards": 16}
        value = intake.plan(self.database, self.legacy, self.repo, self.snapshot, base=self.base,
                            owner=self.owner, approval=self.approval, planner="capability", harvest_only=True)
        self.assertEqual([sorted(c["name"] for c in job["cards"]) for job in value["inputs"]["jobs"]],
                         [["Card 7", "Card 8"]])
        self.assertTrue(value["harvest_only"])
        self.assertEqual(intake.apply(self.database, value)["status"], "admitted")
        with self.assertRaises(intake.packets.Held) as held:
            intake.plan(self.database, self.legacy, self.repo, self.snapshot, base=self.base,
                        owner=self.owner + "-again", approval=self.approval, planner="capability", harvest_only=True)
        self.assertEqual(held.exception.report['reason'], 'pool-empty')

    def register(self, name="legend-rule"):
        """Publish a registration of `name` as the new staging base, as a settled foundation packet would."""
        value = json.loads(fixture_policy_text())
        value["features"].append(next(entry for entry in json.loads(capability.proven_features.POLICY.read_text())
                                      ["features"] if entry["name"] == name))
        (self.repo / "policy/proven-features.json").write_text(json.dumps(value))
        staging.git(self.repo, "add", "policy/proven-features.json")
        staging.git(self.repo, "commit", "-qm", f"Register {name}")
        self.base = staging.git(self.repo, "rev-parse", "HEAD")
        with closing(staging.connect(self.database)) as db, db:
            db.execute("UPDATE staging_config SET base=?", (self.base,))

    def test_one_foundation_builds_a_rule_and_its_consumers_follow_its_registration(self):
        value = self.plan()
        jobs = value["inputs"]["jobs"]
        self.assertEqual([capability.job_families(j) for j in jobs], [["legend-rule"], []])
        foundation = jobs[0]
        self.assertEqual((foundation["job_kind"], foundation["execution_profile"], foundation["claims"]["semantic"]),
                         ("typed-foundation", "sol-foundation-edit", ["feature:legend-rule"]))
        self.assertEqual(len(foundation["cards"]), capability.FOUNDATION_CARDS)
        self.assertIn("policy/proven-features.json", foundation["path_grant"]["required"])
        self.assertIn("legend rule", foundation["contract_spec"])
        self.assertEqual(intake.apply(self.database, value)["status"], "admitted")
        # The family's other cards wait while its foundation is in flight, through review and integration, and
        # while it is parked or its review failed: it still reserves the exemplars an operator may resume.
        for status in ("queued", "running", "candidate", "reviewing", "reviewed", "consolidating", "parked",
                       "review-failed"):
            with closing(staging.connect(self.database)) as db, db:
                db.execute("UPDATE packets SET status=? WHERE id=?", (status, foundation["job_id"]))
            with self.subTest(status=status), self.assertRaises(intake.packets.Held) as held:
                self.plan("optimistic-canary-intake-next")
            self.assertEqual(held.exception.report["reason"], "pool-empty")
        # Releasing the parked foundation frees the rule: another foundation may try it. The identical
        # assignment waits for the next base.
        with closing(staging.connect(self.database)) as db, db:
            db.execute("UPDATE packets SET status='parked' WHERE id=?", (foundation["job_id"],))
        optimistic_release.release_parked(self.database, foundation["job_id"], approved_by="owner",
                                          reason="the runner parked it")
        staging.git(self.repo, "commit", "-q", "--allow-empty", "-m", "Fix the runner")
        self.base = staging.git(self.repo, "rev-parse", "HEAD")
        staging.advance_base(self.database, self.base)
        self.assertEqual([foundation_family.families(j) for j in self.plan("optimistic-canary-intake-next")
                          ["inputs"]["jobs"]], [["legend-rule"]])
        with closing(staging.connect(self.database)) as db, db:
            staging.record(db, "batch-settled", {"batch": "b1", "packets": [foundation["job_id"]]})
        # Settling without a registration built nothing: the family still gets another foundation.
        again = self.plan("optimistic-canary-intake-next")["inputs"]["jobs"]
        self.assertEqual([foundation_family.families(j) for j in again], [["legend-rule"]])
        # Once the registration is on the base, the family is built and its cards, the released foundation's
        # exemplars among them, are ordinary consumers.
        self.register()
        later = self.plan("optimistic-canary-intake-next")["inputs"]["jobs"]
        self.assertEqual([len(j["cards"]) for j in later], [len(LEGENDARY)])
        self.assertEqual(capability.job_families(later[0]), ["legend-rule"])
        self.assertEqual(capability.job_pioneers(later[0], self.policy_at_base()), [])
        self.assertEqual((later[0]["job_kind"], later[0].get("execution_profile", "luna-edit")),
                         ("parsed-consumer", "luna-edit"))
        self.assertEqual(intake.apply(self.database, self.plan("optimistic-canary-intake-last"))["status"],
                         "admitted")

    def policy_at_base(self):
        text = staging.git(self.repo, "show", f"{self.base}:policy/proven-features.json")
        return capability.FamilyPolicy.from_entries(capability.proven_features.decode(json.loads(text)))

    def test_only_a_rule_the_base_may_lack_holds_packets_behind_its_pioneer(self):
        """Flying groups flyers together but serializes nothing; protection still waits for its pioneer."""
        def job(name, text, keywords, offset):
            cards = [{"oracle_id": f"50000000-0000-4000-8000-{offset + index:012d}", "name": f"{name} {index}",
                      "source": {"name": f"{name} {index}", "oracle_text": text, "keywords": keywords,
                                 "type_line": "Creature — Test"}} for index in range(2)]
            return {"job_id": f"tst-cap-{name.lower()}-{offset}", "cards": cards}
        install_fixture_policy(self)
        flyers = [job("Flyer", "Flying", ["Flying"], offset) for offset in (10, 20, 30)]
        wardens = [job("Warden", "Protection from red", ["Protection"], offset) for offset in (40, 50, 60)]
        with closing(staging.connect(self.database)) as db, db:
            for pioneer in (flyers[0], wardens[0]):
                db.execute("INSERT INTO packets VALUES(?,?,'digest','queued',NULL,NULL)",
                           (pioneer["job_id"], json.dumps(pioneer)))
        with closing(intake.readonly(self.database)) as db:
            chosen = [j["job_id"] for j in capability.select(db, wardens[1:] + flyers[1:], 16)]
        self.assertEqual(chosen, [flyers[1]["job_id"], flyers[2]["job_id"]])
        self.assertEqual(capability.job_families(flyers[1]), ["flying"])
        self.assertEqual(capability.job_pioneers(flyers[1]), [])
        self.assertEqual(capability.job_pioneers(wardens[1]), ["protection"])

    def test_the_rule_gating_the_most_cards_is_built_first(self):
        """Across the whole corpus, catalog order would put a large unlock behind small early work."""
        install_fixture_policy(self, unbuilt=("world-rule", "protection"))
        def job(name, text, keywords, type_line, offset, cards=2):
            members = [card(f"{name} {index}", text, keywords, type_line, offset + index) for index in range(cards)]
            return {"job_id": f"tst-cap-{name.lower()}-{offset}", "cards": members}
        standalone = job("Plain", "Draw a card.", [], "Sorcery", 10)
        worlds = job("World", "Creatures get +1/+1.", [], "World Enchantment", 20)
        wardens = [job("Warden", "Protection from red", ["Protection"], "Creature — Human", offset)
                   for offset in (30, 40, 50)]
        consumers = [standalone, worlds, *wardens]
        built = capability.foundations(self.base, [("TST", c) for j in consumers for c in j["cards"]])
        self.assertEqual([foundation_family.families(j) for j in built], [["protection"], ["world-rule"]])
        possible = consumers + built
        self.assertEqual(capability.unlock_weights(possible), [0, 2, 6, 6, 6, 6, 2])
        with closing(intake.readonly(self.database)) as db:
            chosen = [j["job_id"] for j in capability.select(db, possible, 16)]
        # Protection gates six cards, the world rule two. Each gets its foundation; their consumers wait for the
        # registration, and work that waits on nothing fills the rest.
        self.assertEqual(chosen, [built[0]["job_id"], built[1]["job_id"], standalone["job_id"]])

    def test_the_simplest_cards_are_a_foundations_exemplars(self):
        """Graveblade Marauder was the deathtouch pioneer with a graveyard-counting trigger besides."""
        install_fixture_policy(self, unbuilt=("world-rule", "protection"))
        own = {"gap_kind": "unsupported_keyword", "ability_clause": "protection",
               "semantic_fragments": ["keyword:protection"], "likely_primitives": [], "provisional_route": "B"}
        other = {"gap_kind": "unsupported_syntax", "ability_clause": "whenever ~ deals combat damage, draw a card",
                 "semantic_fragments": ["trigger:damage"], "likely_primitives": [], "provisional_route": "A"}
        warden = lambda name, text, number, blockers=(), types="Creature — Human", code="TST": card(
            name, text, ["Protection"], types, number, blockers, code)
        pool = [
            ("TST", warden("Marauder", "Protection from red\nWhenever ~ deals combat damage, draw a card.", 1,
                           [own, other])),
            ("TST", warden("World Warden", "Protection from red", 2, [own], "World Enchantment Creature — Human")),
            ("TST", warden("Long Warden", "Protection from red. (It can't be blocked, targeted, dealt damage, or "
                                          "enchanted by anything red.)", 3, [own])),
            ("TST", warden("Warden", "Protection from red", 4, [own])),
            ("ZZZ", warden("Distant Warden", "Protection from red", 5, [own], code="ZZZ")),
            ("TST", card("Lone World", "Creatures get +1/+1.", [], "World Enchantment", 6)),
        ]
        protection, world = capability.foundations(self.base, pool)
        # Its own blocker doesn't count against a card; another blocker, another unbuilt rule or a longer text
        # does. Exemplars come from any set, and a card with another blocker is never an extra exemplar.
        self.assertEqual([c["name"] for c in protection["cards"]], ["Warden", "Distant Warden", "Long Warden"])
        self.assertEqual([contract.card_set(c) for c in protection["cards"]], ["TST", "ZZZ", "TST"])
        self.assertEqual(foundation_family.families(protection), ["protection"])
        self.assertEqual([c["name"] for c in world["cards"]], ["Lone World"])
        # Only the rule's own cards: a card needing protection and the world rule waits for both as a consumer.
        self.assertEqual(capability.card_pioneers(pool[1][1], capability.FamilyPolicy.from_entries(
            capability.proven_features.features())), {"protection", "world-rule"})
        contract.parse_job(protection)
        # With no cleaner card, the one with the fewest other blockers is the exemplar.
        alone, = capability.foundations(self.base, pool[:1])
        self.assertEqual([c["name"] for c in alone["cards"]], ["Marauder"])

    def test_rules_printed_only_together_are_built_together(self):
        install_fixture_policy(self, unbuilt=("world-rule", "protection"))
        def warden(number):
            return ("TST", card(f"World Warden {number}", "Protection from red", ["Protection"],
                                "World Enchantment Creature — Human", number))
        both, = capability.foundations(self.base, [warden(1), warden(2)])
        self.assertEqual(foundation_family.families(both), ["protection", "world-rule"])
        self.assertIn('"protection", "world-rule"', both["contract_spec"])
        # A family that has its own clean exemplar builds alone, and the pair waits for it.
        plain = ("TST", card("Warden", "Protection from red", ["Protection"], "Creature — Human", 3))
        alone, = capability.foundations(self.base, [warden(1), warden(2), plain])
        self.assertEqual((foundation_family.families(alone), [c["name"] for c in alone["cards"]]),
                         (["protection"], ["Warden"]))

    HOLD = "planeswalkers are not implemented; attacking one needs a public protocol change"

    def hold_pool(self):
        """Wardens that need protection alone, one that needs the world rule too, and a plain world card."""
        def warden(name, number, types="Creature — Human"):
            return ("TST", card(name, "Protection from red", ["Protection"], types, number))
        return [warden("Warden", 1), warden("Other Warden", 2),
                warden("World Warden", 3, "World Enchantment Creature — Human"),
                ("TST", card("Lone World", "Creatures get +1/+1.", [], "World Enchantment", 4))]

    def planned(self, pool):
        """Each planned packet's families and card names: the foundations, then every consumer packet."""
        return ([(foundation_family.families(j), [c["name"] for c in j["cards"]])
                 for j in capability.foundations(self.base, pool)],
                sorted(sorted(c["name"] for c in j["cards"]) for j in capability.jobs(self.base, pool)))

    def test_a_held_family_is_never_planned_while_the_same_unheld_family_is(self):
        pool = self.hold_pool()
        install_fixture_policy(self, unbuilt=("world-rule", "protection"))
        foundations, consumers = self.planned(pool)
        self.assertEqual(foundations, [(["protection"], ["Warden", "Other Warden"]), (["world-rule"], ["Lone World"])])
        self.assertIn(["Other Warden", "Warden"], consumers)
        self.assertIn(["World Warden"], consumers)
        # The same registry holding protection: no foundation for it, no card that needs it in any packet, and a
        # card that needs it beside the world rule is no exemplar of the world rule either.
        install_fixture_policy(self, unbuilt=("world-rule", "protection"), held={"protection": self.HOLD})
        foundations, consumers = self.planned(pool)
        self.assertEqual(foundations, [(["world-rule"], ["Lone World"])])
        self.assertEqual(consumers, [["Lone World"]])
        # A family printed only beside a held one waits too, rather than building both in one packet.
        self.assertEqual(self.planned(pool[2:3]), ([], []))

    def test_a_card_waiting_only_on_a_held_family_is_planned_nowhere_and_its_wait_names_the_hold(self):
        install_fixture_policy(self, unbuilt=("protection",), held={"protection": self.HOLD})
        policy = capability.FamilyPolicy.from_entries(capability.proven_features.features())
        warden = self.hold_pool()[0]
        self.assertEqual(policy.held["protection"], self.HOLD)
        self.assertEqual(capability.card_holds(warden[1], policy), {"protection": self.HOLD})
        self.assertEqual(capability.card_holds(self.hold_pool()[3][1], policy), {})
        self.assertEqual(self.planned([warden]), ([], []))
        # A foundation planned before the hold, or its consumers, are not admitted once the family is held.
        install_fixture_policy(self, unbuilt=("protection",))
        before, = capability.foundations(self.base, [warden])
        consumer, = capability.jobs(self.base, [warden])
        install_fixture_policy(self, unbuilt=("protection",), held={"protection": self.HOLD})
        with closing(intake.readonly(self.database)) as db:
            self.assertEqual(capability.select(db, [before, consumer], 16), [])
        install_fixture_policy(self, unbuilt=("protection",))
        with closing(intake.readonly(self.database)) as db:
            self.assertEqual([j["job_id"] for j in capability.select(db, [before, consumer], 16)], [before["job_id"]])

    def test_reserved_slots_split_a_cohort_and_lend_what_a_kind_cannot_use(self):
        install_fixture_policy(self, unbuilt=("flash", "deathtouch", "lifelink"))  # all three built by 2026-09-24
        def compiled(number):
            members = [card(f"Bear {number}{side}", "", [], "Creature — Bear", number * 10 + side) for side in (1, 2)]
            return {"job_id": f"tst-ev-bears-{number}", "cards": members}
        words = ("Flash", "Deathtouch", "Lifelink")
        built = capability.foundations(self.base, [("TST", card(f"{word} Bear", word, [word], "Creature — Bear",
                                                                 900 + n)) for n, word in enumerate(words)])
        bears = [compiled(number) for number in range(1, 6)]

        def chosen(possible, compiled_slots, other, free=4):
            with closing(intake.readonly(self.database)) as db:
                return [j["job_id"] for j in capability.select(
                    db, possible, 16, slots={"compiled": compiled_slots, "other": other, "free": free})]
        # Both kinds available: each takes its share, alternately, so neither spends the card allowance first.
        both = chosen(bears + built, 3, 1)
        self.assertEqual(sum("-ev-" in job for job in both), 3)
        self.assertEqual(sum("-fnd-" in job for job in both), 1)
        # Only one kind available: it may fill every free slot.
        self.assertEqual(len(chosen(bears, 1, 3)), 4)
        self.assertEqual(sorted(chosen(built, 3, 1)), sorted(j["job_id"] for j in built))
        with self.assertRaisesRegex(ValueError, "cohort slots"):
            chosen(bears, 5, 0)

    def test_lane_room_keeps_a_full_lanes_packets_out_whatever_slots_lend(self):
        """Intake admits a cohort as one transaction, so one packet of a full lane would hold the whole cohort."""
        install_fixture_policy(self, unbuilt=("flash", "deathtouch", "lifelink"))
        def compiled(number):
            members = [card(f"Bear {number}{side}", "", [], "Creature — Bear", number * 10 + side) for side in (1, 2)]
            return {"job_id": f"tst-ev-bears-{number}", "job_kind": "parsed-consumer", "cards": members}
        words = ("Flash", "Deathtouch", "Lifelink")
        built = capability.foundations(self.base, [("TST", card(f"{word} Bear", word, [word], "Creature — Bear",
                                                                 900 + n)) for n, word in enumerate(words)])
        bears = [compiled(number) for number in range(1, 6)]

        def chosen(lanes, slots={"compiled": 3, "other": 1, "free": 4}):
            with closing(intake.readonly(self.database)) as db:
                return [j["job_id"] for j in capability.select(db, bears + built, 16, slots=slots, lanes=lanes)]
        # The model lane is full: its slot stays empty and lending fills the cohort with riders instead.
        riders_only = chosen({"model": 0, "cases-only": 8})
        self.assertEqual((sum("-ev-" in job for job in riders_only), sum("-fnd-" in job for job in riders_only)), (4, 0))
        # The cases-only lane has room for one rider; foundations take the rest.
        picked = chosen({"model": 8, "cases-only": 1})
        self.assertEqual((sum("-ev-" in job for job in picked), sum("-fnd-" in job for job in picked)), (1, 3))
        self.assertEqual(chosen({"model": 0, "cases-only": 0}), [])
        with self.assertRaisesRegex(ValueError, "lane room"):
            chosen({"model": 1})

    def test_reminder_text_does_not_make_an_exemplar_longer(self):
        """Short Sword's reminder text measured 110 characters against Bonesplitter's 39 and dropped it."""
        install_fixture_policy(self, unbuilt=("protection",))
        reminded = ("TST", card("Reminded Warden", "Protection from red (It can't be blocked, targeted, dealt "
                                "damage, or enchanted by anything red.)", ["Protection"], "Creature — Human", 1))
        plain = ("TST", card("Plain Warden", "Protection from red", ["Protection"], "Creature — Human", 2))
        longer = ("TST", card("Longer Warden", "Protection from red and from blue", ["Protection"],
                              "Creature — Human", 3))
        built, = capability.foundations(self.base, [longer, plain, reminded])
        self.assertEqual([c["name"] for c in built["cards"]], ["Plain Warden", "Reminded Warden", "Longer Warden"])
        self.assertEqual(capability.rules_text(reminded[1]), capability.rules_text(plain[1]))

    def test_listed_features_and_a_listed_cards_families_go_first(self):
        """The operator's override pulls a foundation ahead of unlock weight, never a consumer past it."""
        install_fixture_policy(self, unbuilt=("world-rule", "protection"))
        wardens = [card(f"Warden {n}", "Protection from red", ["Protection"], "Creature — Human", 10 + n)
                   for n in range(3)]
        worlds = [card(f"World {n}", "Creatures get +1/+1.", [], "World Enchantment", 20 + n) for n in range(2)]
        consumers = [{"job_id": "tst-cap-wardens", "cards": wardens[1:]}, {"job_id": "tst-cap-worlds",
                                                                          "cards": worlds[1:]}]
        protection, world = capability.foundations(self.base, [("TST", c) for c in wardens + worlds])
        possible = consumers + [protection, world]

        def chosen(priority):
            with patch.object(capability, "priority_policy", lambda path=None: priority), \
                    closing(intake.readonly(self.database)) as db:
                return [j["job_id"] for j in capability.select(db, possible, 16, max_packets=1)]
        # Protection gates more cards; listing the world rule, or a card waiting on it, builds that first.
        self.assertEqual(chosen(capability.Priority()), [protection["job_id"]])
        self.assertEqual(chosen(capability.Priority(features=frozenset({"world-rule"}))), [world["job_id"]])
        self.assertEqual(chosen(capability.Priority(cards=frozenset({worlds[1]["oracle_id"]}))), [world["job_id"]])
        # The listed card's own consumer packet still waits for that foundation.
        with patch.object(capability, "priority_policy",
                          lambda path=None: capability.Priority(cards=frozenset({worlds[1]["oracle_id"]}))), \
                closing(intake.readonly(self.database)) as db:
            self.assertNotIn("tst-cap-worlds", [j["job_id"] for j in capability.select(db, possible, 16)])

    def test_an_in_flight_discovered_family_keeps_holding_its_cards(self):
        """A plan whose pool lost the foundation's exemplars may not discover the family again."""
        install_fixture_policy(self)
        policy = capability.FamilyPolicy.from_entries(capability.proven_features.features())
        entry = {"name": "zebra-rule", "description": "zebras", "text_patterns": ["zebras fly"], "proof": [],
                 "discovered": {"at": "2026-09-25", "cards": 3}}
        zebras = [card(f"Zebra {n}", "Zebras fly.", [], "Creature — Zebra", 30 + n) for n in range(3)]
        foundation, = capability.foundations(self.base, [("TST", zebras[0])], policy.with_registrations([entry]))
        self.assertEqual(foundation["registration"]["entries"], [entry])
        with closing(staging.connect(self.database)) as db, db:
            db.execute("INSERT INTO packets VALUES(?,?,'digest','running',NULL,NULL)",
                       (foundation["job_id"], json.dumps(foundation)))
        # The next plan's policy lacks the family; its consumers were packed as ordinary cards.
        consumer = capability.packet(self.base, zebras[1:], policy=policy)
        self.assertEqual(capability.job_pioneers(consumer, policy), [])
        # A parked foundation or a failed review keeps its registration holding the family.
        for status in ("running", "parked", "review-failed"):
            with closing(staging.connect(self.database)) as db, db:
                db.execute("UPDATE packets SET status=? WHERE id=?", (status, foundation["job_id"]))
            with self.subTest(status=status), closing(intake.readonly(self.database)) as db:
                self.assertEqual(capability.select(db, [consumer], 16, policy=policy), [])
        # Released, it registers nothing, and the family's cards are ordinary cards again.
        with closing(staging.connect(self.database)) as db, db:
            db.execute("UPDATE packets SET status='released' WHERE id=?", (foundation["job_id"],))
        with closing(intake.readonly(self.database)) as db:
            self.assertEqual(capability.select(db, [consumer], 16, policy=policy), [consumer])

    def test_settled_packet_history_cannot_supply_feature_proof(self):
        import copy
        pioneer = self.plan()["inputs"]["jobs"][0]
        def twin(suffix, offset):
            value = copy.deepcopy(pioneer)
            value["job_id"] += suffix
            for index, card in enumerate(value["cards"]):
                card["oracle_id"] = f"40000000-0000-4000-8000-{offset + index:012d}"
            return value
        b, c = twin("-b", 10), twin("-c", 20)
        with closing(staging.connect(self.database)) as db, db:
            # A supersession releases its predecessor without publishing anything.
            db.execute("INSERT INTO packets VALUES(?,?,'digest','released',NULL,NULL)",
                       (pioneer["job_id"], json.dumps(pioneer)))
        with closing(intake.readonly(self.database)) as db:
            self.assertEqual([j["job_id"] for j in capability.select(db, [b, c], 16)], [b["job_id"]])
        with closing(staging.connect(self.database)) as db, db:
            staging.record(db, "batch-settled", {"batch": "b1", "packets": [pioneer["job_id"]]})
        with closing(intake.readonly(self.database)) as db:
            self.assertEqual([j["job_id"] for j in capability.select(db, [b, c], 16)], [b["job_id"]])

    def test_a_parked_foundation_holds_its_rule_until_it_is_released(self):
        """On 2026-09-26 five transform foundations were planned in 45 minutes, each parked within seconds."""
        import copy
        foundation = self.plan()["inputs"]["jobs"][0]
        twin = copy.deepcopy(foundation)
        twin["job_id"] += "-twin"
        for index, member in enumerate(twin["cards"]):
            member["oracle_id"] = f"40000000-0000-4000-8000-{10 + index:012d}"
        with closing(staging.connect(self.database)) as db, db:
            db.execute("INSERT INTO packets VALUES(?,?,'digest','parked',NULL,NULL)",
                       (foundation["job_id"], json.dumps(foundation)))
        for status in ("parked", "review-failed"):
            with closing(staging.connect(self.database)) as db, db:
                db.execute("UPDATE packets SET status=? WHERE id=?", (status, foundation["job_id"]))
            with self.subTest(status=status), closing(intake.readonly(self.database)) as db:
                self.assertEqual(capability.select(db, [twin], 16), [])
                self.assertEqual(capability.foundation_duplicates(db), {})
        # Duplicates planned before the fix are listed for an operator, and only unreleased ones.
        with closing(staging.connect(self.database)) as db, db:
            db.execute("INSERT INTO packets VALUES(?,?,'digest','running',NULL,NULL)",
                       (twin["job_id"], json.dumps(twin)))
        with closing(intake.readonly(self.database)) as db:
            listed = {"legend-rule": [{"id": foundation["job_id"], "status": "review-failed"},
                                      {"id": twin["job_id"], "status": "running"}]}
            self.assertEqual(capability.foundation_duplicates(db), listed)
            self.assertEqual(capability.foundation_duplicates(db, "feature:legend-rule"), listed)
            self.assertEqual(capability.foundation_duplicates(db, "world-rule"), {})
        with closing(staging.connect(self.database)) as db, db:
            db.execute("DELETE FROM packets WHERE id=?", (twin["job_id"],))
            db.execute("UPDATE packets SET status='released' WHERE id=?", (foundation["job_id"],))
            staging.record(db, optimistic_release.PARKED_EVENT, {"job_id": foundation["job_id"]})
        with closing(intake.readonly(self.database)) as db:
            self.assertEqual(capability.select(db, [twin], 16), [twin])
            self.assertEqual(capability.foundation_duplicates(db), {})

    def test_the_catalog_is_read_outside_the_legacy_write_lock(self):
        value = self.plan()
        intake._POOLS.clear()
        calls = []
        original = intake.packets.sources.catalog_sources

        def observed(*args, **kwargs):
            probe = sqlite3.connect(self.legacy, timeout=0)
            try:
                probe.execute("BEGIN IMMEDIATE")
                probe.rollback()
                calls.append("unlocked")
            except sqlite3.OperationalError:
                calls.append("locked")
            finally:
                probe.close()
            return original(*args, **kwargs)

        with patch.object(intake.packets.sources, "catalog_sources", side_effect=observed):
            self.assertEqual(intake.apply(self.database, value)["status"], "admitted")
        self.assertEqual(calls, ["unlocked"])

    def old_job(self, status):
        """One card of the pool, named by a job the retired route left at `status`."""
        first = next(job for job in self.plan(owner=self.owner + "-probe")["inputs"]["jobs"]
                     if not foundation_family.applies(job))
        old = json.loads(json.dumps(first))
        coordinator = intake.packets.sources.coordinator
        old.update(job_id="old-" + status, cards=old["cards"][:1])
        old["path_grant"] = coordinator.parsed_path_grant("TST", old["cards"])
        old["evidence"]["set_cases"] = [old["cards"][0]["case_id"]]
        with closing(store.connect(self.legacy)) as db, db:
            db.execute("INSERT OR IGNORE INTO waves VALUES('old-wave','TST',?,1,'old')", (self.base,))
            coordinator.insert_job(db, "old-wave", old)
            db.execute("UPDATE jobs SET status=? WHERE id=?", (status, old["job_id"]))
        return old["cards"][0]["oracle_id"]

    def staged(self, plan):
        return {card["oracle_id"] for job in plan["inputs"]["jobs"] for card in job["cards"]}

    RELEASE = {"sets": ["TST"], "approved_by": "owner", "reason": "the old route is retired",
               "owner": "legacy-release-test"}

    def test_an_owners_release_frees_an_abandoned_card_through_every_guard(self):
        oracle = self.old_job("needs_foundation")
        self.assertIn(oracle, self.plan()["excluded_oracles"])   # before: the old job owns the card
        with closing(intake.readonly(self.legacy)) as db:
            self.assertEqual(list(release.plan(db, ["TST"])["cards"]), [oracle])
        result = release.apply(self.legacy, self.RELEASE)
        self.assertEqual((result["status"], result["jobs"], result["cards"]), ("released", 1, 1))
        planned = self.plan()
        self.assertNotIn(oracle, planned["excluded_oracles"])   # the exclusion list
        self.assertIn(oracle, self.staged(planned))              # and its claims no longer conflict
        intake.apply(self.database, planned)                     # the apply-time recheck and the legacy fence
        self.assertIn(oracle, {c["oracle_id"] for _, job in self.packets().values() for c in job["cards"]})
        with closing(intake.readonly(self.legacy)) as db:        # nothing of the old route was deleted
            self.assertEqual(db.execute("SELECT status FROM jobs WHERE id='old-needs_foundation'").fetchone()[0],
                             "needs_foundation")
            self.assertTrue(db.execute("SELECT 1 FROM claims WHERE job_id='old-needs_foundation'").fetchone())

    def test_a_release_refuses_delivered_live_and_verified_work_and_a_reused_owner(self):
        oracle = self.old_job("promoted")
        with closing(intake.readonly(self.legacy)) as db:
            planned = release.plan(db, ["TST"])
        self.assertEqual((planned["jobs"], len(planned["held"])), ([], 1))
        with self.assertRaisesRegex(ValueError, "no abandoned assignment"):
            release.apply(self.legacy, self.RELEASE)
        with closing(store.connect(self.legacy)) as db, db:
            db.execute("UPDATE jobs SET status='leased' WHERE id='old-promoted'")
        with self.assertRaisesRegex(ValueError, "still has live work"):
            release.apply(self.legacy, self.RELEASE)
        with closing(store.connect(self.legacy)) as db, db:
            db.execute("UPDATE jobs SET status='needs_review' WHERE id='old-promoted'")
            db.execute("UPDATE card_identities SET implementation_status='verified' WHERE oracle_id=?", (oracle,))
        with self.assertRaisesRegex(ValueError, "no abandoned assignment"):
            release.apply(self.legacy, self.RELEASE)
        self.assertIn(oracle, self.plan()["excluded_oracles"])
        for bad in ({**self.RELEASE, "sets": ["TST", "TST"]}, {**self.RELEASE, "owner": "someone"},
                    {**self.RELEASE, "reason": ""}, {**self.RELEASE, "extra": 1}):
            with self.assertRaises(ValueError):
                release.apply(self.legacy, bad)


def corpus_frames(sets):
    """Catalog frames as `catalog_sources` reads them: {set: (release date, [(number, name, text, keywords)])}."""
    frames = {}
    for code, (released, members) in sets.items():
        sources = {}
        for number, name, text, keywords in members:
            oracle = f"70000000-0000-4000-8000-{number:012d}"
            sources[oracle] = {"name": name, "oracle_id": oracle, "oracle_text": text, "keywords": list(keywords),
                               "type_line": "Creature — Test", "collector_number": str(number), "mana_cost": "{1}",
                               "power": "1", "toughness": "1", "set": code.lower()}
        audited = {oracle: {"oracle_id": oracle, "name": source["name"], "status": "parsed", "blockers": []}
                   for oracle, source in sources.items()}
        frames[code] = {"audited": audited, "sources": sources, "excluded": [], "candidate_ids": sorted(sources),
                        "released_at": released}
    return frames


class CorpusPacketTests(unittest.TestCase):
    """Packets group a feature's cards across the whole corpus, each Oracle identity once."""

    def setUp(self):
        install_fixture_policy(self)
        self.policy = capability.FamilyPolicy.from_entries(capability.proven_features.features())

    def plan(self, frames, unbuilt=()):
        """Plan the frames under the fixture registry, with each family in `unbuilt` stripped of its proof."""
        policy = json.loads(fixture_policy_text())
        for entry in policy["features"]:
            if entry["name"] in unbuilt:
                # An unbuilt keyword family has no template either: its foundation packet adds both.
                entry["proof"] = []
                entry.pop("substitutable", None)
                for key in capability.proven_features.ENTRY_TEMPLATE_KEYS:
                    entry.pop(key, None)
        raw = ({"source_digest": "0" * 64}, frames, set(), json.dumps(policy, sort_keys=True).encode())
        (_, possible, _), _ = preparation.prepare(None, "a" * 40, raw, class_admission=False)
        return list(possible.values())

    def test_a_family_spread_one_card_a_set_fills_one_packet(self):
        """Flying is registered with proof: eight flyers from eight sets are one compiled-card packet."""
        codes = ["AAA", "BBB", "CCC", "DDD", "EEE", "FFF", "GGG", "HHH"]
        frames = corpus_frames({code: (f"199{index}-01-01", [(index + 1, f"Flyer {code}", "Flying", ["Flying"])])
                                for index, code in enumerate(codes)})
        packet, = self.plan(frames)
        contract.parse_job(packet)
        self.assertTrue(capability.is_harvest(packet))
        self.assertTrue(packet["job_id"].startswith("corpus-ev-"))
        self.assertEqual(len(packet["cards"]), capability.HARVEST_CARDS)
        self.assertEqual(contract.job_sets(packet), codes)
        self.assertEqual(packet["set_code"], contract.card_set(packet["cards"][0]))
        # Every set it touches gets its card's case pair, its support shard and its playtest evidence.
        for card in packet["cards"]:
            code, slug = contract.card_set(card), capability.coordinator.slugify(card["name"])
            self.assertEqual((card["case_id"], card["case_path"]),
                             (f"set.{code}.{slug}", f"compliance/cases/sets/{code}/{slug}.mtg"))
            self.assertIn(f"compliance/cases/sets/{code}/{slug}.check", packet["path_grant"]["required"])
            self.assertIn(f"fixtures/card-support/{code}/cards/{card['oracle_id'][:2]}/{card['oracle_id']}.json",
                          packet["path_grant"]["exact"])
            self.assertIn(f"fixtures/cardpacks/sets/{code}-playtest.evidence", packet["path_grant"]["exact"])
        self.assertEqual(packet["evidence"]["set_cases"], [card["case_id"] for card in packet["cards"]])

    def test_blocked_cards_of_one_rule_share_packets_across_sets(self):
        """Lifelink is unbuilt: its foundation takes exemplars from any set, its consumers pack four at a time."""
        # Different texts: a cycle, one card printed several times over, would stay in one packet of eight.
        frames = corpus_frames({code: ("1995-01-01", [(
            10 * index + side, f"Leech {code} {side}",
            f"Lifelink\nWhen this creature dies, you gain {10 * index + side} life.", ["Lifelink"])
            for side in (1, 2)]) for index, code in enumerate(("AAA", "BBB", "CCC"), start=1)})
        jobs = self.plan(frames, unbuilt=("lifelink",))   # main registered lifelink on 2026-09-23; keep it unbuilt here
        consumers = [job for job in jobs if not foundation_family.applies(job)]
        foundation, = [job for job in jobs if foundation_family.applies(job)]
        self.assertEqual([len(job["cards"]) for job in consumers], [4, 2])
        self.assertEqual([contract.job_sets(job) for job in consumers], [["AAA", "BBB"], ["CCC"]])
        self.assertEqual({capability.job_families(job)[0] for job in consumers}, {"lifelink"})
        self.assertEqual(len(foundation["cards"]), capability.FOUNDATION_CARDS)
        self.assertEqual(contract.job_sets(foundation), ["AAA", "BBB"])
        self.assertTrue(foundation["job_id"].startswith("corpus-fnd-"))

    def test_a_reprint_is_planned_once_under_its_earliest_release(self):
        """The supported pack keeps a reprint's earliest printing; the planner files its case under that set."""
        reprint = (1, "Old Bear", "", [])
        frames = corpus_frames({
            "NEW": ("2001-01-01", [reprint, (2, "New Bear", "", [])]),
            "OLD": ("1994-01-01", [reprint]),
            "TIE": ("1994-01-01", [reprint, (3, "Tie Bear", "", [])]),
        })
        pool = capability.canonical_pool(frames)
        self.assertEqual([(code, card["name"]) for code, card in pool],
                         [("OLD", "Old Bear"), ("TIE", "Tie Bear"), ("NEW", "New Bear")])
        packet, = self.plan(frames)
        cards = {card["name"]: card for card in packet["cards"]}
        self.assertEqual(sorted(cards), ["New Bear", "Old Bear", "Tie Bear"])
        self.assertEqual((cards["Old Bear"]["case_id"], cards["Old Bear"]["source"]["set"]),
                         ("set.OLD.old-bear", "OLD"))
        # A set with no recorded release date sorts after every dated one.
        del frames["OLD"]["released_at"]
        self.assertEqual(capability.canonical_pool(frames)[0][0], "TIE")
        # A card admitted to the class template path in any set leaves the model packets everywhere.
        oracle = cards["Old Bear"]["oracle_id"]
        self.assertNotIn(oracle, {card["oracle_id"] for _, card in capability.canonical_pool(frames, {oracle})})


class RollingCampaignTests(unittest.TestCase):
    def setUp(self):
        install_class_proof(self)
        install_fixture_policy(self)
        with patch.object(fixtures, "source_files", capability_sources):
            fixtures.IntakeTests.setUp(self)
        self.prefix = "optimistic-canary-rolling-test"
        self.campaign = {"sets": ["TST"], "max_total_cards": 16, "max_cohorts": 8, "owner_prefix": self.prefix,
                         "approved_by": "test operator", "reason": "rolling rollout",
                         "planner": "capability", "in_flight_packets": 2}
        campaign.approve(self.database, self.legacy, self.repo, self.snapshot, self.campaign)

    def tick(self):
        return campaign.tick(self.database, self.legacy, self.prefix)

    def test_cohorts_roll_up_to_the_in_flight_bound_without_settling(self):
        self.assertEqual(self.tick()["status"], "admitted")
        held = self.tick()
        self.assertEqual((held["status"], held["reason"]), ("held", "rolling campaign is at its in-flight packet bound"))
        with closing(staging.connect(self.database)) as db, db:
            # A candidate waiting for integration frees its editor slot.
            db.execute("UPDATE packets SET status='candidate' WHERE job NOT LIKE '%Legendary%'")
            db.execute("UPDATE packets SET status='released' WHERE job LIKE '%Legendary%'")
            released = [row[0] for row in db.execute("SELECT id FROM packets WHERE status='released'")]
            staging.record(db, "batch-settled", {"batch": "b1", "packets": released})
        self.assertEqual(self.tick()["status"], "admitted")
        status = campaign.status(self.database, self.legacy, self.prefix)
        self.assertEqual((status["cohorts_charged"], status["cards_charged"]), (2, 8))

    def test_the_bound_reserves_compiled_slots_and_lends_what_a_kind_cannot_use(self):
        """Nine blocked packets against a bound of six kept every harvest packet out on 2026-09-20."""
        reserved = capability.COMPILED_IN_FLIGHT
        self.assertEqual(reserved, 3)
        slots = lambda editing, limit=6: campaign.bound(editing, limit, "capability")["slots"]
        self.assertEqual(slots([]), {"compiled": 3, "other": 3, "free": 6})
        self.assertEqual(slots(["ice-fnd-1", "ice-cap-2"]), {"compiled": 3, "other": 1, "free": 4})
        self.assertEqual(slots(["ice-ev-1", "ice-fnd-1", "ice-cap-2", "ice-cap-3"]),
                         {"compiled": 2, "other": 0, "free": 2})
        # A kind that borrowed slots earlier leaves the other its share of what is free, never more.
        self.assertEqual(slots(["ice-ev-1", "ice-ev-2", "ice-ev-3", "ice-ev-4"]), {"compiled": 0, "other": 2, "free": 2})
        self.assertEqual(slots([], 2), {"compiled": 2, "other": 0, "free": 2})
        full = campaign.bound([f"ice-cap-{n}" for n in range(6)], 6, "capability")
        self.assertEqual((full["status"], full["reason"]), ("held", "rolling campaign is at its in-flight packet bound"))
        self.assertIsNone(campaign.bound(["ice-cap-1"], 6, None))              # another planner splits nothing
        self.assertEqual(campaign.bound(["a", "b"], 2, None)["status"], "held")

    def test_a_campaign_admits_both_kinds_and_one_kind_may_fill_every_slot(self):
        def sources():
            packed, files = capability_sources()
            audit = json.loads(files["fixtures/cards/sets/TST/audit.json"])
            for row in audit["cards"][6:]:   # the two plain cards compile
                row["status"], row["blockers"] = "parsed", []
            files["fixtures/cards/sets/TST/audit.json"] = json.dumps(audit)
            return packed, files
        with patch.object(fixtures, "source_files", sources):
            fixtures.IntakeTests.setUp(self)
        self.prefix = "optimistic-canary-both-kinds"
        campaign.approve(self.database, self.legacy, self.repo, self.snapshot,
                         {**self.campaign, "owner_prefix": self.prefix, "in_flight_packets": 6})
        admitted = self.tick()
        self.assertEqual(admitted["status"], "admitted")
        packets = self.packets()
        self.assertEqual(sorted(("-ev-" in identity, foundation_family.applies(job)) for identity, job in packets),
                         [(False, True), (True, False)])
        # With the rest of the family held behind its foundation, nothing else is admissible.
        self.assertEqual(self.tick()["reason"], "pool-empty")

    def packets(self):
        with closing(intake.readonly(self.database)) as db:
            return [(row["id"], json.loads(row["job"])) for row in db.execute("SELECT id,job FROM packets")]

    def test_a_full_model_lane_admits_the_compiled_kind_and_reports_capacity_when_nothing_fits(self):
        """2026-10-17: fifty reviewed foundations held the one bound at 64 while the cases-only lane sat idle."""
        def sources():
            packed, files = capability_sources()
            audit = json.loads(files["fixtures/cards/sets/TST/audit.json"])
            for row in audit["cards"][6:]:   # the two plain cards compile
                row["status"], row["blockers"] = "parsed", []
            files["fixtures/cards/sets/TST/audit.json"] = json.dumps(audit)
            return packed, files
        with patch.object(fixtures, "source_files", sources):
            fixtures.IntakeTests.setUp(self)
        self.prefix = "optimistic-canary-full-model-lane"
        campaign.approve(self.database, self.legacy, self.repo, self.snapshot,
                         {**self.campaign, "owner_prefix": self.prefix, "in_flight_packets": 6})
        reviewed = {f"corpus-fnd-{n:032x}" for n in range(2)}
        with closing(staging.connect(self.database)) as db, db:
            db.execute("UPDATE staging_config SET capacity=2")
            for identity in sorted(reviewed):   # two reviewed foundations fill the model lane
                job = {"job_id": identity, "job_kind": "typed-foundation", "cards": []}
                db.execute("INSERT INTO packets VALUES(?,?,?,'reviewed',NULL,NULL)",
                           (identity, json.dumps(job), staging.digest(job)))
        admitted = self.tick()
        self.assertEqual(admitted["status"], "admitted")
        packets = [(identity, job) for identity, job in self.packets() if identity not in reviewed]
        self.assertEqual([("-ev-" in identity, foundation_family.applies(job)) for identity, job in packets],
                         [(True, False)])
        # The foundation is admissible but its lane is full: the queue, not an empty pool, is the reason.
        held = self.tick()
        self.assertEqual((held["status"], held["reason"], held["lane"]), ("held", "staging-capacity", "model"))
        self.assertEqual(held["lanes"]["model"], {"retained": 2, "requested": 1, "capacity": 2})
        self.assertEqual(held["lanes"]["cases-only"]["retained"], 1)

    def test_the_default_fixture_lends_the_compiled_share_to_other_work(self):
        """It has no compiled card, so its foundation and capability packet take every slot of the bound of two."""
        self.assertEqual(self.tick()["status"], "admitted")
        self.assertEqual(len(self.packets()), 2)
        self.assertFalse(any("-ev-" in identity for identity, _ in self.packets()))

    def test_the_campaign_proves_each_denied_candidate_once(self):
        """Every tick planned afresh, so each denied candidate cost a full accepted-base proof per tick."""
        self.assertEqual(self.tick()["status"], "admitted")
        self.assertEqual(self.proof.call_count, 1)   # the plan proved; its apply reused the same denials
        for _ in range(3):
            self.tick()
        self.assertEqual(self.proof.call_count, 1)

    def test_candidates_awaiting_integration_do_not_hold_editor_slots(self):
        self.assertEqual(self.tick()["status"], "admitted")
        with closing(staging.connect(self.database)) as db, db:
            db.execute("UPDATE packets SET status='candidate'")
        # Every card is now in a packet or held behind the legend pioneer.
        self.assertEqual(self.tick()["reason"], "pool-empty")

    def test_a_campaign_rejects_unknown_rolling_settings(self):
        for key, value in (("planner", "other"), ("in_flight_packets", 0), ("extra", 1)):
            with self.subTest(key=key):
                with self.assertRaises(ValueError):
                    campaign.approval({**self.campaign, key: value})


if __name__ == "__main__":
    unittest.main()
