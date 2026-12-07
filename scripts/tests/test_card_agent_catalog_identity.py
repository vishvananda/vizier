"""Exact full-record catalog remapping and pure retained proof regressions."""
import base64
import copy
import json
from pathlib import Path
import sys
import tempfile
import unittest
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import card_agent_catalog_correspondence as correspondence
import card_agent_catalog_identity as identity
import card_agent_catalog_identity_compare as compare
import card_agent_reports as reports

BASE, SOURCE = "a" * 40, "b" * 40
PREFIX = "vizier.mtg.v2."


def hash_message(number):
    return {"value": base64.b64encode(bytes([number]) * 32).decode()}


def catalog(source=False):
    domains = {kind: [] for kind in correspondence.DOMAINS}
    row = lambda key, residual: {"key": key, "residual": correspondence.digest(residual), "references": []}
    domains["CardDefinitionId"] = [row("retained-oracle", "retained complete card")]
    domains["CardTypeId"] = [row([1, "Creature"], "complete Creature descriptor")]
    domains["CardNameId"] = [row([1, "Abu Ja'far"], "complete Abu descriptor")]
    if source:
        domains["CardDefinitionId"].insert(0, row("new-oracle", "new complete card"))
        domains["CardNameId"].insert(0, row([1, "Abomination"], "new name descriptor"))
    return {"contract": correspondence.CONTRACT, "residual_encoding": correspondence.RESIDUAL_ENCODING,
            "domains": domains, "ruleset": {
        "version": 1, "hash": "c" * 64, "native_registry": "unchanged", "capabilities": "unchanged",
        "descriptors": []}}


def fixture():
    def field(child=None, repeated=False):
        return {"message": PREFIX + child if child else None, "map": False, "list": repeated, "number": 1}
    schema = {
        PREFIX + "MagicStateSnapshot": {"header": field("Header"), "objects": field("Object", True),
            "stateHash": field("Hash"), "eventChainHash": field("Hash")},
        PREFIX + "CommittedBatch": {"events": field("Object", True), "stateHash": field("Hash"), "eventChainHash": field("Hash")},
        PREFIX + "Header": {"cardpackHash": field("Hash"), "rulesetHash": field("Hash"), "engineBuild": field()},
        PREFIX + "Object": {"definition": field("CardDefinitionId"), "value": field()},
        PREFIX + "CardDefinitionId": {"value": field()}, PREFIX + "Hash": {"value": field()},
    }
    old_case = {"case": "compliance/cases/test.mtg", "card": "Retained", "cluster": "fixture",
                "command_trace_hash": "d" * 64, "event_chain_hash": "04" * 32, "state_hash": "03" * 32}
    baseline_case = {key: value for key, value in old_case.items() if key != "state_hash"}
    baseline = {"schema": 1, "hash_domains": {}, "cases": [baseline_case]}
    def probe(source):
        definition = {"value": 1} if source else {}
        header = {"cardpackHash": hash_message(12 if source else 1), "rulesetHash": hash_message(13 if source else 2), "engineBuild": "same"}
        initial = {"header": header, "objects": [{"definition": definition, "value": 0}],
                   "stateHash": hash_message(14 if source else 5), "eventChainHash": hash_message(0)}
        final = {"header": header, "objects": [{"definition": definition, "value": 1}],
                 "stateHash": hash_message(15 if source else 3), "eventChainHash": hash_message(16 if source else 4)}
        case = {**old_case, "catalog": catalog(source), "boundaries": [initial, final],
                "batches": [{"events": [{"definition": definition, "value": 1}],
                             "stateHash": final["stateHash"], "eventChainHash": final["eventChainHash"]}]}
        if source:
            case.update(state_hash="0f" * 32, event_chain_hash="10" * 32)
        return {"contract": "card-catalog-identity-probe-v1", "baseline": baseline, "schema": schema, "cases": [case]}
    return baseline, probe(False), probe(True)


class CatalogIdentityTests(unittest.TestCase):
    def setUp(self):
        self.baseline, self.before, self.after = fixture()

    def prepare(self):
        return compare.prepare(self.baseline, self.before, self.after, BASE, SOURCE)

    def test_full_record_mapping_and_native_ledger_allow_only_event_state_refresh(self):
        common = self.prepare()
        result = identity.prove(self.baseline, self.before, self.after, common, identity.native_ledger(common), BASE, SOURCE)
        expected = copy.deepcopy(self.baseline)
        expected["cases"][0].update(event_chain_hash="10" * 32)
        self.assertEqual(result["expected_baseline"], expected)
        self.assertEqual(result["summary"]["batches"], 1)
        self.assertEqual(common["contract"], "card-catalog-common-replay-v1")

    def test_changed_non_id_event_or_state_rejected(self):
        for field, index in (("boundaries", 1), ("batches", 0)):
            with self.subTest(field=field):
                self.setUp()
                key = "objects" if field == "boundaries" else "events"
                self.after["cases"][0][field][index][key][0]["value"] = 2
                with self.assertRaisesRegex(ValueError, "non-derived"):
                    self.prepare()

    def test_initial_header_and_history_cannot_be_ignored(self):
        for key in ("engine", "chain"):
            with self.subTest(key=key):
                self.setUp()
                initial = self.after["cases"][0]["boundaries"][0]
                if key == "engine":
                    initial["header"]["engineBuild"] = "changed"
                else:
                    initial["eventChainHash"] = hash_message(9)
                with self.assertRaisesRegex(ValueError, "non-derived|initial event history"):
                    self.prepare()

    def test_unknown_message_field_or_protobuf_map_fails_closed(self):
        self.after["cases"][0]["boundaries"][0]["newRuntimeField"] = 9
        with self.assertRaisesRegex(ValueError, "unknown protobuf field"):
            self.prepare()
        self.setUp()
        for probe in (self.before, self.after):
            probe["schema"][PREFIX + "MagicStateSnapshot"]["objects"]["map"] = True
        with self.assertRaisesRegex(ValueError, "explicit.*extension"):
            self.prepare()

    def test_source_only_id_or_changed_complete_definition_rejected(self):
        self.after["cases"][0]["boundaries"][0]["objects"][0]["definition"] = {}
        with self.assertRaisesRegex(ValueError, "unmapped"):
            self.prepare()
        self.setUp()
        self.after["cases"][0]["catalog"]["domains"]["CardDefinitionId"][1]["residual"] = correspondence.digest("changed ability semantics")
        with self.assertRaisesRegex(ValueError, "compiled definition changed"):
            self.prepare()

    def test_changed_command_baseline_descriptor_or_native_capability_rejected(self):
        for mutation in ("command", "baseline", "descriptor", "capabilities"):
            with self.subTest(mutation=mutation):
                self.setUp()
                if mutation == "command":
                    self.after["cases"][0]["command_trace_hash"] = "0" * 64
                elif mutation == "baseline":
                    self.before["cases"][0]["event_chain_hash"] = "0" * 64
                elif mutation == "descriptor":
                    self.after["schema"] = {**self.after["schema"], "new": {}}
                else:
                    self.after["cases"][0]["catalog"]["ruleset"]["capabilities"] = "changed"
                with self.assertRaises(ValueError):
                    self.prepare()

    def test_retained_common_input_and_every_native_boundary_are_recomputed(self):
        common = self.prepare()
        native = identity.native_ledger(common)
        altered = copy.deepcopy(common)
        altered["cases"][0]["translated"]["batches"][0]["events"][0]["value"] = 4
        with self.assertRaisesRegex(ValueError, "replay input differs"):
            identity.prove(self.baseline, self.before, self.after, altered, native, BASE, SOURCE)
        native["ledger"][0]["boundaries"][0]["state_hash"] = "0" * 64
        with self.assertRaisesRegex(ValueError, "every retained"):
            identity.prove(self.baseline, self.before, self.after, common, native, BASE, SOURCE)

    def test_raw_source_terminal_hash_must_match_snapshot(self):
        common = self.prepare()
        self.after["cases"][0]["event_chain_hash"] = "0" * 64
        with self.assertRaisesRegex(ValueError, "complete final state"):
            identity.prove(self.baseline, self.before, self.after, common, identity.native_ledger(common), BASE, SOURCE)

    def test_opaque_name_is_exact_native_profile_not_global_zero_exemption(self):
        value = {"object": {"representation": {"cardLike": {"substrate": {"components": {}},
            "face": {"face": {}, "faceDownRule": {"value": 52}, "castMethodRule": {"value": 52},
                     "orientation": "FACE_ORIENTATION_NORMAL"}}}, "role": {"zoneCard": {}}},
            "characteristics": {"name": {}, "power": "2", "toughness": "2", "typeLine": {"cardTypes": [{}]}}}
        self.assertTrue(compare.opaque_lki(value, catalog()))
        for mutation in ("copy", "rule", "ability", "name", "power", "controller", "role"):
            with self.subTest(mutation=mutation):
                changed = copy.deepcopy(value)
                card = changed["object"]["representation"]["cardLike"]
                if mutation == "copy": card["copy"] = {}
                elif mutation == "rule": card["face"]["faceDownRule"]["value"] = 53
                elif mutation == "role": changed["object"]["role"] = {"permanent": {}}
                else: changed["characteristics"][{"ability": "abilities"}.get(mutation, mutation)] = 1
                self.assertFalse(compare.opaque_lki(changed, catalog()))
        changed = copy.deepcopy(value)
        changed["object"]["role"] = {"spell": {"castVia": {"alternativeRule": {"value": 52}}, "controller": {"value": 2}}}
        changed["characteristics"]["controller"] = {"value": 2}
        self.assertTrue(compare.opaque_lki(changed, catalog()))
        changed["characteristics"]["controller"] = {"value": 1}
        self.assertFalse(compare.opaque_lki(changed, catalog()))
        schema = {PREFIX + "CurrentCharacteristics": {"name": {"message": PREFIX + "CardNameId", "map": False, "list": False}},
                  PREFIX + "CardNameId": {"value": {"message": None, "map": False, "list": False}}}
        with self.assertRaisesRegex(ValueError, "unmapped catalog identity"):
            compare.walk(schema, compare.translation(catalog(), catalog(True)), catalog(True),
                         PREFIX + "CurrentCharacteristics", {"name": {}}, opaque=[])

    def test_tooling_is_pinned_in_workflow_repo_not_engine_clone(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            scripts, engine = root / "workflow/scripts", root / "engine"
            scripts.mkdir(parents=True)
            engine.mkdir()
            for name in identity.TOOLS:
                (scripts / name).write_text(name)
            calls = []
            def git(repo, *args):
                calls.append((repo, args))
                if args[0] == "ls-tree":
                    self.assertEqual(repo, scripts.parent)
                    return "100644 blob " + "f" * 40 + "\t" + args[-1]
                if args[0] == "merge-base":
                    self.assertEqual(repo, scripts.parent)
                    return ""
                self.assertEqual(repo, engine)
                return "c" * 40
            def blob(repo, commit, path):
                if path == identity.legacy.BASELINE:
                    self.assertEqual(repo, engine)
                    return b"baseline"
                self.assertEqual(repo, scripts.parent)
                return (scripts / Path(path).name).read_bytes()
            with mock.patch.object(identity, "SCRIPTS", scripts), mock.patch.object(identity.legacy, "git", side_effect=git), \
                    mock.patch.object(identity.legacy, "blob", side_effect=blob):
                self.assertEqual(len(identity.key(engine, BASE, SOURCE, "f" * 40)["tools"]), len(identity.TOOLS))
            self.assertTrue(calls)

    def test_retained_verify_is_pure_and_rejects_mutated_artifact_or_execution(self):
        common = self.prepare()
        native = identity.native_ledger(common)
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            artifacts = {}
            values = {"base_probe": self.before, "source_probe": self.after, "common_input": common, "common_result": native}
            for role in identity.ROLES:
                path = root / (role + ".json")
                if role.endswith("_log"):
                    phase = role.removesuffix("_log")
                    path.write_text(f"test characterization_tests::{identity.TESTS[phase]} ... ok\ntest result: ok. 1 passed; 0 failed; 0 ignored;\n")
                else: path.write_bytes(identity.encoded(values[role]))
                artifacts[role] = reports.describe(path)
            record = {"contract": identity.CONTRACT, "base_commit": BASE, "source_commit": SOURCE,
                      "key": {"workflow_commit": "f" * 40}, "artifacts": artifacts, "invocations": []}
            for phase in ("base", "source", "common"):
                record["invocations"].append({"phase": phase, "commit": SOURCE if phase == "source" else BASE,
                    "command": list((*identity.COMMAND, "characterization_tests::" + identity.TESTS[phase], "--", "--exact")),
                    "exit_code": 0, "input_sha256": artifacts["common_input"]["sha256"] if phase == "common" else None,
                    "output_sha256": artifacts["common_result" if phase == "common" else phase + "_probe"]["sha256"]})
            with mock.patch.object(identity, "boundary", return_value=self.baseline), \
                    mock.patch.object(identity, "key", return_value=record["key"]), \
                    mock.patch.object(correspondence, "selected_printings", return_value={}, create=True), \
                    mock.patch.object(identity.legacy, "bounded_run", side_effect=AssertionError("no native execution during recheck")):
                self.assertEqual(identity.verify(root, record)["summary"]["cases"], 1)
                record["invocations"][-1]["exit_code"] = 1
                with self.assertRaisesRegex(ValueError, "execution receipt"):
                    identity.verify(root, record)
                record["invocations"][-1]["exit_code"] = 0
                Path(artifacts["source_probe"]["path"]).write_text("{}")
                with self.assertRaisesRegex(ValueError, "artifact changed"):
                    identity.verify(root, record)


if __name__ == "__main__":
    unittest.main()
