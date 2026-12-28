"""Serialized boundary admission: the policy table, its obligations on a diff, the fence tiers and the approval.

design/serialized-boundary-admission.md.
"""

from contextlib import closing
import copy
import json
from pathlib import Path
import sqlite3
import subprocess
import sys
import tempfile
import unittest

import card_agent_contract as contract
import card_agent_optimistic as staging
import card_agent_optimistic_capability as capability
import card_agent_optimistic_cutover as cutover
import card_agent_serialized_admission as serialized
from card_agent_profiles import FOUNDATION_EDIT
from test_card_agent_gap_discovery import BASE, policy
from test_card_agent_optimistic_capability import card

ROOT = Path(__file__).resolve().parents[2]
LEDGER = json.dumps({"schema": 1, "boundaries": [
    {"id": "mtg-state-codec", "path": "crates/vizier-magic-state/src/state/topology.rs", "constant": "MTG_STATE_CODEC_VERSION",
     "baseline": 33, "owner": "x", "decision": "x"},
    {"id": "mtg-state-hash", "path": "crates/vizier-magic-state/src/state/topology.rs", "constant": "MTG_STATE_HASH_PROFILE",
     "baseline": 22, "owner": "x", "decision": "x"},
    {"id": "mtg-wire-schema", "path": "crates/vizier-magic-wire/src/wire/mod.rs", "constant": "MTG_WIRE_SCHEMA_VERSION",
     "baseline": 27, "owner": "x", "decision": "x"},
    {"id": "public-mtg-schema", "path": "crates/vizier-client-protocol/src/public_mtg.rs", "constant": "MTG_SCHEMA_VERSION",
     "baseline": 27, "owner": "x", "decision": "x"}]})
TOPOLOGY = "pub const MTG_STATE_CODEC_VERSION: u32 = 55;\npub const MTG_STATE_HASH_PROFILE: u32 = 36;\n"
WIRE = "pub const MTG_WIRE_SCHEMA_VERSION: u32 = 41;\n"
PUBLIC = "pub const MTG_SCHEMA_VERSION: u32 = 41;\n"
PROTO = ("syntax = \"proto3\";\nmessage Cost {\n  uint32 amount = 1;\n  oneof kind {\n    Hybrid hybrid = 2;\n  }\n}\n"
         "enum Kind {\n  KIND_UNSPECIFIED = 0;\n  KIND_HYBRID = 1;\n}\n")
BASE_FILES = {serialized.LEDGER: LEDGER, serialized.MIGRATIONS: "[]",
              "crates/vizier-magic-state/src/state/topology.rs": TOPOLOGY, "crates/vizier-magic-wire/src/wire/mod.rs": WIRE,
              "crates/vizier-client-protocol/src/public_mtg.rs": PUBLIC, "proto/vizier/mtg/v2/state.proto": PROTO}
RECORD = {"boundary": "mtg-state-codec", "from": 55, "to": 56, "reason": "hybrid", "migration": "pinned engines",
          "compatibility_test": "vizier_magic_wire::wire::checkpoint::tests::rejects_codec_55"}


def reader(new_files):
    files = {"base": BASE_FILES, "new": {**BASE_FILES, **new_files}}
    return lambda ref, path: files[ref].get(path)


# The wire moved with both public versions and their records, for a candidate whose change is elsewhere.
WIRED = {"crates/vizier-magic-wire/src/wire/mod.rs": WIRE.replace("41", "42"),
         "crates/vizier-client-protocol/src/public_mtg.rs": PUBLIC.replace("41", "42"),
         serialized.MIGRATIONS: json.dumps([{**RECORD, "boundary": "mtg-wire-schema", "from": 41, "to": 42},
                                            {**RECORD, "boundary": "public-mtg-schema", "from": 41, "to": 42}])}


def staging_database(directory):
    path = Path(directory) / "staging.sqlite"
    with closing(staging.connect(path)) as db, db:
        db.execute("CREATE TABLE history(id INTEGER PRIMARY KEY,at REAL,kind TEXT,payload TEXT)")
    return path


def job(claims, **extra):
    return {"job_id": "corpus-fnd-test", "job_kind": "typed-foundation",
            "claims": {"serialized_boundaries": claims}, "cards": [], **extra}


def hybrid(number, cost="{G/W}{G/W}"):
    value = card(f"Hybrid {number}", "", [], "Creature — Elf", number)
    value["source"]["mana_cost"] = cost
    return ("TST", value)


def foundation(profile=FOUNDATION_EDIT):
    """The hybrid-mana foundation the planner writes, with its profile changed to `profile` (None drops it)."""
    value = capability.foundations(BASE, [hybrid(n) for n in range(4)], policy())[0]
    if profile is None:
        value.pop("execution_profile")
    else:
        value["execution_profile"] = profile
    return value


class TableTests(unittest.TestCase):
    def test_the_table_owns_the_contract_paths_and_names_ledger_ids(self):
        rows = serialized.table()
        self.assertEqual(set(rows), set(contract.SERIALIZED_BOUNDARIES))
        self.assertEqual({name: row["paths"] for name, row in rows.items()}, contract.BOUNDARY_PATHS)
        ids = {entry["id"] for entry in json.loads((ROOT / serialized.LEDGER).read_text())["boundaries"]}
        for name, row in rows.items():
            self.assertTrue(set(row["versions"]) | set(row["may_move"]) <= ids, name)
            self.assertTrue(row["obligation"].strip(), name)
        self.assertEqual(rows["state-schema"]["versions"], ["mtg-wire-schema", "public-mtg-schema"])
        self.assertEqual(rows["snapshot-codec"]["versions"], ["mtg-state-codec"])
        self.assertEqual(rows["version-migration"]["versions"], [])

    def test_the_task_view_text_names_the_claimed_rows_only(self):
        text = serialized.describe(job(["snapshot-codec"]))
        self.assertIn("snapshot-codec:", text)
        self.assertIn("must move by one when its paths change: mtg-state-codec", text)
        self.assertNotIn("state-schema:", text)
        self.assertEqual(serialized.describe(job([])), "")


class ObligationTests(unittest.TestCase):
    def test_a_claimed_codec_change_moves_its_version_once_with_a_record(self):
        proof = serialized.require_obligations(
            ["crates/vizier-magic-state/src/state/topology.rs", serialized.MIGRATIONS], job(["snapshot-codec"]),
            reader({"crates/vizier-magic-state/src/state/topology.rs": TOPOLOGY.replace("55", "56"),
                    serialized.MIGRATIONS: json.dumps([RECORD])}))
        self.assertEqual(proof["moved"]["mtg-state-codec"],
                         {"from": 55, "to": 56, "constant": "MTG_STATE_CODEC_VERSION",
                          "path": "crates/vizier-magic-state/src/state/topology.rs", "boundaries": ["snapshot-codec"]})
        self.assertEqual(list(proof["migrations"]), ["mtg-state-codec"])
        self.assertEqual(serialized.summary(job(["snapshot-codec"]), proof)["boundaries"], ["snapshot-codec"])

    def test_a_claimed_change_without_a_version_move_is_refused(self):
        with self.assertRaisesRegex(ValueError, "claims snapshot-codec and changes .*mtg-state-codec must move"):
            serialized.require_obligations(["crates/vizier-magic-state/src/state/topology.rs"], job(["snapshot-codec"]),
                                           reader({"crates/vizier-magic-state/src/state/topology.rs": TOPOLOGY + "// x\n"}))
        # Tests under the boundary and the ledgers themselves do not trigger the move.
        serialized.require_obligations(["crates/vizier-magic-wire/src/wire/checkpoint_tests.rs"], job(["snapshot-codec"]),
                                       reader({}))

    def test_a_version_moves_only_under_a_claim_that_implies_it_and_only_by_one(self):
        moved = {"crates/vizier-magic-state/src/state/topology.rs": TOPOLOGY.replace("55", "56"),
                 serialized.MIGRATIONS: json.dumps([RECORD])}
        with self.assertRaisesRegex(ValueError, "moves MTG_STATE_CODEC_VERSION .* claims no serialized boundary"):
            serialized.require_obligations(list(moved), job([]), reader(moved))
        with self.assertRaisesRegex(ValueError, "claims artifact-codec, none of which implies it"):
            serialized.require_obligations(list(moved), job(["artifact-codec"]), reader(moved))
        with self.assertRaisesRegex(ValueError, "moves from 55 to 57; one packet moves a version by exactly one"):
            serialized.require_obligations(
                list(moved), job(["snapshot-codec"]),
                reader({**moved, "crates/vizier-magic-state/src/state/topology.rs": TOPOLOGY.replace("55", "57")}))
        # A boundary that may move the hash moves it with its own record.
        both = {**moved, "crates/vizier-magic-state/src/state/topology.rs": TOPOLOGY.replace("55", "56").replace("36", "37")}
        with self.assertRaisesRegex(ValueError, "mtg-state-hash moved without a policy/version-migrations.json record"):
            serialized.require_obligations(list(both), job(["snapshot-codec"]), reader(both))
        hashed = {**both, serialized.MIGRATIONS: json.dumps([RECORD, {**RECORD, "boundary": "mtg-state-hash",
                                                                      "from": 36, "to": 37}])}
        proof = serialized.require_obligations(list(hashed), job(["snapshot-codec"]), reader(hashed))
        self.assertEqual(sorted(proof["moved"]), ["mtg-state-codec", "mtg-state-hash"])

    def test_the_wire_moves_both_public_versions_together(self):
        wire = {"crates/vizier-magic-wire/src/wire/mod.rs": WIRE.replace("41", "42")}
        with self.assertRaisesRegex(ValueError, "so public-mtg-schema must move by one"):
            serialized.require_obligations(list(wire), job(["state-schema"]), reader(wire))
        with self.assertRaisesRegex(ValueError, "mtg-wire-schema, public-mtg-schema must move by one"):
            serialized.require_obligations(["proto/vizier/mtg/v2/state.proto"], job(["state-schema"]),
                                           reader({"proto/vizier/mtg/v2/state.proto": PROTO + "// x\n"}))
        proof = serialized.require_obligations(list(WIRED), job(["state-schema"]), reader(WIRED))
        self.assertEqual(sorted(proof["moved"]), ["mtg-wire-schema", "public-mtg-schema"])

    def test_the_migration_ledger_is_appended_and_matches_the_move(self):
        base = {"crates/vizier-magic-state/src/state/topology.rs": TOPOLOGY.replace("55", "56")}
        cases = [
            (json.dumps([{**RECORD, "to": 57}]), "runs 55 to 57; mtg-state-codec moves 55 to 56"),
            (json.dumps([RECORD, RECORD]), "does not move exactly once"),
            (json.dumps([{**RECORD, "reason": " "}]), "empty reason"),
            (json.dumps([{k: v for k, v in RECORD.items() if k != "migration"}]), "needs exactly"),
            (json.dumps([{**RECORD, "compatibility_test": "no test path"}]), "not a test function"),
        ]
        for ledger, message in cases:
            with self.assertRaisesRegex(ValueError, message, msg=ledger):
                serialized.require_obligations([*base, serialized.MIGRATIONS], job(["snapshot-codec"]),
                                               reader({**base, serialized.MIGRATIONS: ledger}))
        with self.assertRaisesRegex(ValueError, "keeps its existing records"):
            files = {"base": {**BASE_FILES, serialized.MIGRATIONS: json.dumps([{**RECORD, "from": 54, "to": 55}])},
                     "new": {**BASE_FILES, **base, serialized.MIGRATIONS: json.dumps([RECORD])}}
            serialized.require_obligations([*base, serialized.MIGRATIONS], job(["snapshot-codec"]),
                                           lambda ref, path: files[ref].get(path))
        with self.assertRaisesRegex(ValueError, "changes while no version constant moves"):
            serialized.require_obligations([serialized.MIGRATIONS], job(["version-migration"]),
                                           reader({serialized.MIGRATIONS: json.dumps([RECORD])}))
        with self.assertRaisesRegex(ValueError, "never edits a compatibility boundary"):
            serialized.require_obligations([serialized.LEDGER], job(["version-migration"]),
                                           reader({serialized.LEDGER: LEDGER.replace('"baseline": 33', '"baseline": 34')}))

    def test_a_named_compatibility_test_must_exist_in_the_tree(self):
        class Reader:
            def __init__(self, present):
                self.present, self.read = present, reader({
                    "crates/vizier-magic-state/src/state/topology.rs": TOPOLOGY.replace("55", "56"),
                    serialized.MIGRATIONS: json.dumps([RECORD])})

            def __call__(self, ref, path):
                return self.read(ref, path)

            def contains(self, ref, directory, needle):
                return (ref, directory, needle) == ("new", "crates/vizier-magic-wire/src", "fn rejects_codec_55") and self.present

        changed = ["crates/vizier-magic-state/src/state/topology.rs", serialized.MIGRATIONS]
        serialized.require_obligations(changed, job(["snapshot-codec"]), Reader(True))
        with self.assertRaisesRegex(ValueError, "rejects_codec_55, which is not a test function under crates/vizier-magic-wire/src"):
            serialized.require_obligations(changed, job(["snapshot-codec"]), Reader(False))

    def test_a_claimed_proto_stays_additive(self):
        path = "proto/vizier/mtg/v2/state.proto"
        changed = [path, *WIRED]
        serialized.require_obligations(changed, job(["state-schema"]), reader(
            {**WIRED, path: PROTO.replace("KIND_HYBRID = 1;", "KIND_HYBRID = 1;\n  KIND_PHYREXIAN = 2;")}))
        for text, message in ((PROTO.replace("  KIND_HYBRID = 1;\n", ""), "removes Kind.KIND_HYBRID = 1"),
                              (PROTO.replace("amount = 1", "amount = 3"), "changes or removes Cost.amount = 1"),
                              (PROTO.replace("Hybrid hybrid = 2;", "Hybrid hybrid = 2;\n    Phyrexian phyrexian = 1;"),
                               "gives Cost.phyrexian the number 1, which Cost already uses")):
            with self.assertRaisesRegex(ValueError, message):
                serialized.require_obligations(changed, job(["state-schema"]), reader({**WIRED, path: text}))
        # The proto rule applies only under a claim that owns the file; the diff rule refuses the rest.
        serialized.require_obligations([path], job(["artifact-codec"]), reader({path: PROTO.replace("amount = 1", "amount = 3")}))

    def test_the_tree_reader_reads_git_refs_and_the_worktree(self):
        with tempfile.TemporaryDirectory() as directory:
            repo = Path(directory)
            run = lambda *args: subprocess.run(("git", *args), cwd=repo, check=True, stdout=subprocess.DEVNULL)
            run("init", "-q")
            run("-c", "user.name=t", "-c", "user.email=t@t", "commit", "-q", "--allow-empty", "-m", "root")
            (repo / "crates/x/src").mkdir(parents=True)
            (repo / "crates/x/src/lib.rs").write_text("fn old() {}\n")
            run("add", "."); run("-c", "user.name=t", "-c", "user.email=t@t", "commit", "-q", "-m", "base")
            (repo / "crates/x/src/lib.rs").write_text("fn old() {}\nfn fresh() {}\n")
            read = serialized.TreeReader(repo, "HEAD")
            self.assertEqual(read("base", "crates/x/src/lib.rs"), "fn old() {}\n")
            self.assertIn("fresh", read("new", "crates/x/src/lib.rs"))
            self.assertIsNone(read("base", "missing.rs"))
            self.assertTrue(read.contains("new", "crates/x/src", "fn fresh"))
            self.assertFalse(read.contains("base", "crates/x/src", "fn fresh"))
            run("add", "."); run("-c", "user.name=t", "-c", "user.email=t@t", "commit", "-q", "-m", "new")
            committed = serialized.TreeReader(repo, "HEAD~1", "HEAD")
            self.assertTrue(committed.contains("new", "crates/x/src", "fn fresh"))
            self.assertFalse(committed.contains("base", "crates/x/src", "fn fresh"))


CHARACTERISTICS = "crates/vizier-magic-state/src/state/snapshot_characteristics.rs"


def unclaimed(profile=FOUNDATION_EDIT):
    """The hybrid foundation with no registered boundary, as the planner writes one before the registry lists it."""
    value = foundation(profile)
    value["claims"]["serialized_boundaries"] = []
    return value


def reset_reader(new_files):
    """A reader whose base tree has the lowering reset open."""
    policy_ = json.loads((ROOT / serialized.POLICY).read_text(encoding="utf-8"))
    base = {**BASE_FILES, serialized.POLICY: json.dumps(policy_)}
    files = {"base": base, "new": {**base, **new_files}}
    return lambda ref, path: files[ref].get(path)


class LoweringResetTests(unittest.TestCase):
    """design/serialized-boundary-admission.md#lowering-reset."""
    TOPOLOGY_PATH = "crates/vizier-magic-state/src/state/topology.rs"

    def test_the_checked_in_policy_has_the_reset_open(self):
        self.assertTrue(serialized.reset_open(reset_reader({})))
        self.assertFalse(serialized.reset_open(reader({})))

    def test_a_packet_changes_a_claimed_boundary_without_moving_its_version(self):
        changed = reset_reader({self.TOPOLOGY_PATH: TOPOLOGY + "// x\n"})
        proof = serialized.require_obligations([self.TOPOLOGY_PATH], job(["snapshot-codec"]), changed)
        self.assertEqual(proof, {"moved": {}, "migrations": {}})

    def test_a_packet_does_not_move_a_version(self):
        moved = reset_reader({self.TOPOLOGY_PATH: TOPOLOGY.replace("55", "56")})
        with self.assertRaisesRegex(ValueError, "moves mtg-state-codec; while the lowering reset is open"):
            serialized.require_obligations([self.TOPOLOGY_PATH], job(["snapshot-codec"]), moved)

    def test_the_merged_batch_moves_the_version_once_without_a_record(self):
        unmoved = reset_reader({self.TOPOLOGY_PATH: TOPOLOGY + "// x\n"})
        with self.assertRaisesRegex(ValueError, "mtg-state-codec must move"):
            serialized.require_obligations([self.TOPOLOGY_PATH], job(["snapshot-codec"]), unmoved, merged=True)
        moved = reset_reader({self.TOPOLOGY_PATH: TOPOLOGY.replace("55", "56")})
        proof = serialized.require_obligations([self.TOPOLOGY_PATH], job(["snapshot-codec"]), moved, merged=True)
        self.assertEqual((proof["moved"]["mtg-state-codec"]["to"], proof["migrations"]), (56, {}))
        twice = reset_reader({self.TOPOLOGY_PATH: TOPOLOGY.replace("55", "57")})
        with self.assertRaisesRegex(ValueError, "by exactly one"):
            serialized.require_obligations([self.TOPOLOGY_PATH], job(["snapshot-codec"]), twice, merged=True)

    def test_a_record_added_during_the_reset_is_still_checked(self):
        moved = reset_reader({self.TOPOLOGY_PATH: TOPOLOGY.replace("55", "56"),
                              serialized.MIGRATIONS: json.dumps([{**RECORD, "to": 57}])})
        with self.assertRaisesRegex(ValueError, "runs 55 to 57"):
            serialized.require_obligations([self.TOPOLOGY_PATH, serialized.MIGRATIONS], job(["snapshot-codec"]),
                                           moved, merged=True)


class OpenAuthorityTests(unittest.TestCase):
    """Connive, infect and start-your-engines (2026-09-28 to 09-30) each parked needs_foundation for a boundary
    no family registered; a large-model foundation now changes it in its own turn under the same obligations."""

    def test_a_large_model_foundation_claims_the_boundaries_its_diff_touches(self):
        self.assertTrue(serialized.open_authority(unclaimed()))
        self.assertEqual(serialized.effective(unclaimed(), [CHARACTERISTICS]), ["snapshot-codec"])
        contract.require_declared_boundaries([CHARACTERISTICS], unclaimed())
        self.assertIn("never a reason for needs_foundation", serialized.describe(unclaimed()))
        # A Luna editor keeps the diff rule: the change is a foundation's.
        luna = unclaimed(None)
        self.assertFalse(serialized.open_authority(luna))
        self.assertEqual(serialized.effective(luna, [CHARACTERISTICS]), [])
        with self.assertRaisesRegex(ValueError, "return needs_foundation"):
            contract.require_declared_boundaries([CHARACTERISTICS], luna)
        self.assertNotIn("needs_foundation", serialized.describe(luna))

    def test_a_path_a_claimed_boundary_owns_adds_no_other_owner(self):
        """Connive corpus-fnd-f0234c61 claims snapshot-codec and changed topology.rs, which event-codec and
        semantic-hash also own; batch 9200b1b8's handoff was refused for not moving the event codec."""
        topology = "crates/vizier-magic-state/src/state/topology.rs"
        self.assertEqual(serialized.effective(foundation(), [topology]), serialized.claims(foundation()))
        serialized.require_obligations(
            [topology, serialized.MIGRATIONS], foundation(),
            reader({topology: TOPOLOGY.replace("55", "56"), serialized.MIGRATIONS: json.dumps([RECORD])}))
        # Unclaimed, the path is covered by all of its owners.
        self.assertEqual(serialized.effective(unclaimed(), [topology]), ["event-codec", "semantic-hash", "snapshot-codec"])

    def test_an_open_grant_reaches_proto_only_through_the_boundary_rule(self):
        """proto/ is an open-grant root (2026-10-01); only boundary authority makes a change there admissible."""
        compliance = "proto/vizier/test/compliance/v1/compliance.proto"
        luna = unclaimed(None)
        luna["path_grant"] = {**luna["path_grant"], "roots": list(contract.OPEN_GRANT_ROOTS)}
        self.assertTrue(contract.grant_allows(luna["path_grant"], compliance))
        with self.assertRaisesRegex(ValueError, "return needs_foundation"):
            contract.require_declared_boundaries([compliance], luna)
        contract.require_declared_boundaries([compliance], unclaimed())
        self.assertEqual(serialized.effective(unclaimed(), [compliance]), ["state-schema"])

    def test_open_authority_never_opens_the_integrators_cardpack_versions(self):
        """Earthbend's foundation (2026-10-01) bumped the cardpack versions under open authority; every .vzc broke."""
        artifact = "crates/vizier-content-magic/src/artifact.rs"
        self.assertEqual(serialized.effective(unclaimed(), [artifact]), [])
        with self.assertRaisesRegex(ValueError, "(?s)versions are the integrator's.*Leave these files at their base"):
            contract.require_declared_boundaries([artifact], unclaimed())
        # A file no boundary owns stays free; a job that claims the boundary is held to it as before.
        contract.require_declared_boundaries(["crates/vizier-content-magic/src/artifact/catalog_values.rs"], unclaimed())
        claimed = unclaimed()
        claimed["claims"]["serialized_boundaries"] = ["artifact-codec"]
        contract.require_declared_boundaries([artifact], claimed)

    def test_a_card_packet_that_bumps_cardpack_versions_is_told_to_leave_them_not_to_find_a_foundation(self):
        """Card packet corpus-ev-20c37a0d (2026-10-07) moved the cardpack versions for a new face field. The general
        refusal told its reviewer to return needs_foundation, but no packet moves these versions: the encoding
        belongs in artifact/ and the integrator versions the section when it recompiles."""
        artifact = "crates/vizier-content-magic/src/artifact.rs"
        card = unclaimed(None)
        card["path_grant"] = {**card["path_grant"], "roots": list(contract.OPEN_GRANT_ROOTS)}
        with self.assertRaisesRegex(ValueError, "(?s)versions are the integrator's.*Leave these files at their base") as raised:
            contract.require_declared_boundaries([artifact], card)
        self.assertNotIn("needs_foundation", str(raised.exception))
        # Any other unclaimed boundary still routes to its foundation.
        with self.assertRaisesRegex(ValueError, "return needs_foundation"):
            contract.require_declared_boundaries([artifact, "proto/vizier/test/compliance/v1/compliance.proto"], card)

    def test_a_touched_boundary_carries_its_obligations(self):
        with self.assertRaisesRegex(ValueError, "claims snapshot-codec and changes .*mtg-state-codec must move"):
            serialized.require_obligations([CHARACTERISTICS], unclaimed(), reader({CHARACTERISTICS: "// x\n"}))
        changed = [CHARACTERISTICS, "crates/vizier-magic-wire/src/wire/mod.rs", serialized.MIGRATIONS]
        changes = {CHARACTERISTICS: "// x\n", "crates/vizier-magic-wire/src/wire/mod.rs": WIRE + "// y\n"}
        with self.assertRaisesRegex(ValueError, "must move"):
            serialized.require_obligations(changed, unclaimed(), reader(changes))

    def test_a_boundary_its_families_do_not_register_must_be_registered(self):
        entry = {"name": "hybrid-mana"}
        with self.assertRaisesRegex(ValueError, "snapshot-codec that hybrid-mana does not register"):
            serialized.require_registered([CHARACTERISTICS], unclaimed(), [entry])
        serialized.require_registered([CHARACTERISTICS], unclaimed(), [{**entry, "boundaries": ["snapshot-codec"]}])
        # A registered claim, or a job without open authority, needs nothing more.
        serialized.require_registered([CHARACTERISTICS], foundation(), [entry])
        serialized.require_registered([CHARACTERISTICS], unclaimed(None), [entry])


    def test_the_merged_tree_claims_what_open_packets_claimed_by_their_diffs(self):
        import card_agent_optimistic_handoff as handoff
        manifest = {"packets": [{"job": unclaimed()}, {"job": job(["artifact-codec"])}]}
        lineage = [{handoff.OPENED: ["snapshot-codec"]}, {}]
        self.assertEqual(handoff.merged_claims(manifest, lineage)["boundaries"], ["artifact-codec", "snapshot-codec"])
        self.assertEqual(handoff.merged_claims(manifest, [{}, {}])["boundaries"], ["artifact-codec"])

    def test_a_review_from_before_open_authority_answers_for_its_claims(self):
        """Batch 9200b1b8 (2026-09-30) froze the connive foundation corpus-fnd-f0234c61, reviewed on 09-29 under
        snapshot-codec, state-schema and version-migration, which own every boundary path it changed. Held to
        the boundaries its diff touched, its state/topology.rs change was refused for not moving mtg-event-codec."""
        import card_agent_optimistic_handoff as handoff
        claimed = foundation()
        claimed["claims"]["serialized_boundaries"] = ["snapshot-codec", "state-schema", "version-migration"]
        topology = "crates/vizier-magic-state/src/state/topology.rs"
        changed = [topology, serialized.MIGRATIONS]
        read = reader({topology: TOPOLOGY.replace("55", "56") + "// source-less\n",
                       serialized.MIGRATIONS: json.dumps([RECORD])})
        # A claimed owner covers topology.rs, so no other owner joins, under either rule.
        self.assertEqual(serialized.effective(claimed, changed), serialized.claims(claimed))
        for held in (None, serialized.claims(claimed)):
            proof = serialized.require_obligations(changed, claimed, read, held)
            self.assertEqual(sorted(proof["moved"]), ["mtg-state-codec"])
        # A path no claim covers (the semantic hash) joins only under a review from open authority's runtime on.
        uncovered = changed + ["crates/vizier-magic-state/src/state/merkle_hash.rs"]
        with tempfile.TemporaryDirectory() as directory, \
                closing(staging.connect(staging_database(directory))) as db, db:
            for at in (serialized.OPEN_AUTHORITY_SINCE - 3600, serialized.OPEN_AUTHORITY_SINCE + 3600):
                db.execute("INSERT INTO history(at,kind,payload) VALUES(?,'packet-review-started','{}')", (at,))
            before, after = (row[0] for row in db.execute("SELECT id FROM history ORDER BY id"))
            self.assertEqual(handoff.held_boundaries(db, claimed, uncovered, before), serialized.claims(claimed))
            self.assertEqual(handoff.held_boundaries(db, claimed, uncovered, after),
                             sorted(serialized.claims(claimed) + ["semantic-hash"]))

    def test_a_review_from_before_the_artifact_exclusion_keeps_artifact_codec_open(self):
        """Batch 1f12542c (2026-10-01) froze the destroy-power and speed foundations, reviewed on 09-30 when open
        authority still opened artifact-codec; the handoff refused their artifact.rs versions as the integrator's."""
        import card_agent_optimistic_handoff as handoff
        changed = ["crates/vizier-content-magic/src/artifact.rs"]
        job = foundation()
        job["claims"]["serialized_boundaries"] = []
        self.assertNotIn("artifact-codec", serialized.effective(job, changed))
        with self.assertRaisesRegex(ValueError, "whose versions are the integrator's"):
            contract.require_declared_boundaries(changed, job)
        with tempfile.TemporaryDirectory() as directory, \
                closing(staging.connect(staging_database(directory))) as db, db:
            for at in (serialized.INTEGRATOR_VERSIONED_SINCE - 3600, serialized.INTEGRATOR_VERSIONED_SINCE + 3600):
                db.execute("INSERT INTO history(at,kind,payload) VALUES(?,'packet-review-started','{}')", (at,))
            before, after = (row[0] for row in db.execute("SELECT id FROM history ORDER BY id"))
            self.assertIn("artifact-codec", handoff.held_boundaries(db, job, changed, before))
            self.assertEqual(contract.undeclared_boundary_paths(changed, handoff.held_boundaries(db, job, changed,
                                                                                                    before)), {})
            self.assertNotIn("artifact-codec", handoff.held_boundaries(db, job, changed, after))
        self.assertGreater(serialized.INTEGRATOR_VERSIONED_SINCE, serialized.OPEN_AUTHORITY_SINCE)

    def test_the_editor_check_reads_the_registry_only_for_a_boundary_it_opened(self):
        from unittest import mock
        import card_agent_tools as tools
        with mock.patch.object(tools.foundation_family, "worktree_entries", return_value=[]) as entries:
            tools.check_boundary_registration(Path("."), unclaimed(), ["crates/vizier-rules/src/model.rs"])
            entries.assert_not_called()
            with self.assertRaisesRegex(ValueError, "add them to the \"boundaries\""):
                tools.check_boundary_registration(Path("."), unclaimed(), [CHARACTERISTICS])
            entries.assert_called_once_with(Path("."), BASE)
        with mock.patch.object(tools.foundation_family, "committed_entries",
                               return_value=[{"name": "hybrid-mana", "boundaries": ["snapshot-codec"]}]) as entries:
            tools.check_boundary_registration(Path("."), unclaimed(), [CHARACTERISTICS], "abc")
            entries.assert_called_once_with(Path("."), "abc", BASE)

class FenceTests(unittest.TestCase):
    def test_a_large_model_foundation_is_admitted_by_policy_and_a_luna_claim_is_not(self):
        self.assertTrue(serialized.policy_admits(foundation()))
        self.assertTrue(serialized.policy_admits(foundation("astra-implement")))
        self.assertFalse(serialized.policy_admits(foundation(None)))
        self.assertFalse(serialized.policy_admits({**foundation(), "job_kind": "parsed-consumer"}))
        cutover.reservation(":memory:", [foundation()], "optimistic-canary-test")
        with self.assertRaisesRegex(ValueError, "claims snapshot-codec, state-schema, version-migration under profile luna-edit"):
            cutover.reservation(":memory:", [foundation(None)], "optimistic-canary-test")
        waiting = foundation()
        waiting["dependencies"] = ["corpus-fnd-parent"]
        with self.assertRaisesRegex(ValueError, "prerequisites must already be in the base"):
            cutover.reservation(":memory:", [waiting], "optimistic-canary-test")
        # A re-derived fence of an admitted cohort is not judged again.
        cutover.reservation(":memory:", [foundation(None)], "optimistic-canary-test", admissions=None)

    def test_an_operator_approval_admits_one_luna_claim_and_is_spent(self):
        with tempfile.TemporaryDirectory() as directory:
            database = staging_database(directory)
            luna = foundation(None)
            with closing(staging.connect(database)) as db:
                self.assertEqual(serialized.approvals(db), [])
            with self.assertRaisesRegex(ValueError, "claims no serialized boundary"):
                serialized.approve(database, "feature:protection", approved_by="owner", reason="test")
            with self.assertRaisesRegex(ValueError, "names the serialized boundaries"):
                serialized.approve(database, luna["job_id"], approved_by="owner", reason="test")
            approval = serialized.approve(database, "feature:hybrid-mana", approved_by="owner", reason="test")
            self.assertEqual((approval["families"], approval["boundaries"]),
                             (["hybrid-mana"], ["snapshot-codec", "state-schema", "version-migration"]))
            self.assertEqual(serialized.approve(database, "feature:hybrid-mana", approved_by="owner", reason="test"),
                             approval)
            with closing(staging.connect(database)) as db:
                admissions = serialized.approvals(db)
            self.assertEqual(len(admissions), 1)
            self.assertIs(serialized.matching(luna, admissions), admissions[0])
            cutover.reservation(":memory:", [luna], "optimistic-canary-test", admissions=admissions)
            other = foundation(None)
            other["claims"]["serialized_boundaries"] = ["snapshot-codec"]
            self.assertIsNone(serialized.matching(other, admissions))
            with closing(staging.connect(database)) as db, db:
                db.execute("BEGIN IMMEDIATE")
                self.assertIsNone(serialized.spend(db, foundation(), admissions))
                spent = serialized.spend(db, luna, admissions)
            self.assertEqual(spent["approval_digest"], approval["digest"])
            with closing(staging.connect(database)) as db:
                self.assertEqual(serialized.approvals(db), [])
            by_job = serialized.approve(database, other["job_id"], approved_by="owner", reason="test",
                                        boundaries=["snapshot-codec"])
            self.assertEqual(by_job["job_id"], other["job_id"])
            with closing(staging.connect(database)) as db:
                self.assertEqual(serialized.matching(other, serialized.approvals(db))["digest"], by_job["digest"])

    def test_selection_takes_a_policy_admitted_foundation_and_holds_a_luna_claim_for_approval(self):
        registered = policy()
        heavy = capability.foundations(BASE, [hybrid(n) for n in range(6)], registered)[0]
        self.assertEqual(heavy["execution_profile"], FOUNDATION_EDIT)
        plain = [("TST", card(f"Warden {n}", "Protection from red", ["Protection"], "Creature — Human", 20 + n))
                 for n in range(2)]
        light = capability.foundations(BASE, plain, registered)[0]
        with closing(sqlite3.connect(":memory:")) as target:
            target.executescript("CREATE TABLE packets(id TEXT, status TEXT, job TEXT);"
                                 "CREATE TABLE history(id INTEGER PRIMARY KEY, at REAL, kind TEXT, payload TEXT);")
            chosen = capability.select(target, [heavy, light], 16, policy=registered)
            self.assertEqual([j["job_id"] for j in chosen], [heavy["job_id"], light["job_id"]])
            luna = copy.deepcopy(heavy)
            luna.pop("execution_profile")
            self.assertEqual([j["job_id"] for j in capability.select(target, [luna, light], 16, policy=registered)],
                             [light["job_id"]])
            approval = {"contract": serialized.CONTRACT, "families": ["hybrid-mana"],
                        "boundaries": ["snapshot-codec", "state-schema", "version-migration"], "digest": "x"}
            chosen = capability.select(target, [luna, light], 16, policy=registered, admissions=[approval])
            self.assertEqual([j["job_id"] for j in chosen], [luna["job_id"], light["job_id"]])

    def test_the_operator_command_records_the_approval(self):
        with tempfile.TemporaryDirectory() as directory:
            database = staging_database(directory)
            result = subprocess.run(
                (sys.executable, str(ROOT / "scripts/card-agent-optimistic.py"), "--database", str(database),
                 "admit-serialized", "feature:phyrexian-mana", "--approved-by", "owner", "--reason", "phase 2"),
                check=True, stdout=subprocess.PIPE, text=True, env={"PYTHONPATH": str(ROOT / "scripts"), "PATH": "/usr/bin:/bin"})
            value = json.loads(result.stdout)
            self.assertEqual(value["families"], ["phyrexian-mana"])
            with closing(staging.connect(database)) as db:
                self.assertEqual([a["digest"] for a in serialized.approvals(db)], [value["digest"]])

    def test_publication_records_the_moved_versions_once(self):
        with tempfile.TemporaryDirectory() as directory:
            database = staging_database(directory)
            accepted = {"batch_id": "b" * 24, "commit": "c" * 40, "candidate_lineage": [
                {"job_id": "a"}, {"job_id": "f", "serialized_boundaries":
                                  {"job_id": "f", "boundaries": ["snapshot-codec"], "moved": {}, "migrations": {}}}]}
            self.assertIsNone(serialized.record_published(database, {**accepted, "candidate_lineage": [{"job_id": "a"}]}))
            first = serialized.record_published(database, accepted)
            self.assertEqual(first["packets"][0]["job_id"], "f")
            self.assertIsNone(serialized.record_published(database, accepted))
            with closing(staging.connect(database)) as db:
                rows = db.execute("SELECT kind FROM history").fetchall()
            self.assertEqual([r[0] for r in rows], [serialized.PUBLISHED])


TOPOLOGY_PATH = "crates/vizier-magic-state/src/state/topology.rs"
WIRE_PATH = "crates/vizier-magic-wire/src/wire/mod.rs"


class IntegratorOpenedTests(unittest.TestCase):
    """Since 2026-10-21 the integrator may change a boundary no packet claims, held to that boundary's rules."""

    def test_a_shared_path_opens_the_owner_whose_version_moved_or_every_owner(self):
        moved = reader({TOPOLOGY_PATH: TOPOLOGY.replace("55", "56"), serialized.MIGRATIONS: json.dumps([RECORD])})
        changed = [TOPOLOGY_PATH, serialized.MIGRATIONS]
        self.assertEqual(serialized.integrator_opened(changed, [], moved), ["snapshot-codec", "version-migration"])
        self.assertEqual(serialized.integrator_opened([TOPOLOGY_PATH], ["event-codec"], moved), [])   # already covered
        # A change that moves no version opens every owner, so the refusal names each version it might need.
        self.assertEqual(serialized.integrator_opened([TOPOLOGY_PATH], [], reader({TOPOLOGY_PATH: TOPOLOGY + "// x\n"})),
                         ["event-codec", "semantic-hash", "snapshot-codec"])
        held = sorted(serialized.integrator_opened(changed, [], moved))
        proof = serialized.require_obligations(changed, job(held), moved)
        self.assertEqual(sorted(proof["moved"]), ["mtg-state-codec"])

    def repository(self, directory):
        repo = Path(directory) / "repo"
        repo.mkdir()
        run = lambda *args: subprocess.run(("git", "-c", "user.name=t", "-c", "user.email=t@t", *args), cwd=repo,
                                           check=True, stdout=subprocess.PIPE, text=True).stdout.strip()

        def commit(files, message):
            for path, text in files.items():
                (repo / path).parent.mkdir(parents=True, exist_ok=True)
                (repo / path).write_text(text)
            run("add", ".")
            run("commit", "-qm", message)
            return run("rev-parse", "HEAD")
        run("init", "-q")
        test = {"crates/vizier-magic-wire/src/wire/checkpoint_tests.rs": "fn rejects_codec_55() {}\n"}
        return repo, commit, commit({**BASE_FILES, **test}, "target")

    def test_the_merged_proof_records_the_boundaries_the_integrator_opened(self):
        import card_agent_optimistic_handoff as handoff
        with tempfile.TemporaryDirectory() as directory:
            repo, commit, target = self.repository(directory)
            proposal = commit(WIRED, "Move both public wire versions for a change no packet claimed")
            database = staging_database(directory)
            with closing(staging.connect(database)) as db, db:
                staging.record(db, "batch-frozen", {"id": "b" * 24})
                frozen = db.execute("SELECT MAX(id) FROM history").fetchone()[0]
            manifest = {"target": target, "packets": []}
            with closing(staging.connect(database)) as db:
                entry = handoff.merged_proof(db, manifest, repo, proposal, [], frozen)
            self.assertEqual(entry["boundaries"], [])
            self.assertEqual(entry[handoff.INTEGRATOR_OPENED], ["state-schema", "version-migration"])
            self.assertEqual(sorted(entry["moved"]), ["mtg-wire-schema", "public-mtg-schema"])
            accepted = {"batch_id": "b" * 24, "commit": proposal, "candidate_lineage": [],
                        handoff.MOVED: entry}
            published = serialized.record_published(database, accepted)
            self.assertEqual(published["merged"][handoff.INTEGRATOR_OPENED], ["state-schema", "version-migration"])
            # A proposal that breaks the rules itself stays refused, and is the integrator's to repair.
            skipped = commit({WIRE_PATH: WIRE.replace("41", "43")}, "Move the wire version by two")
            with closing(staging.connect(database)) as db, self.assertRaises(handoff.ProposalRefused) as refused:
                handoff.merged_proof(db, manifest, repo, skipped, [], frozen)
            self.assertIn("moves from 41 to 43", str(refused.exception))
            self.assertTrue(str(refused.exception).startswith(handoff.MERGED_REFUSED))


if __name__ == "__main__":
    unittest.main()
