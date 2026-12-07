import copy
import unittest
from unittest import mock

import card_agent_catalog_correspondence as proof


def row(key=None, residual="complete fields", references=()):
    return {"key": key, "residual": proof.digest(residual), "references": [list(edge) for edge in references]}


def printing(index=0, card=0):
    return {**row(references=[("PrintingId", index), ("CardDefinitionId", card)]),
        "printing": {"id": index, "card": card, "source_schema_version": 1, "printing_id": None,
                     "set_code": "OLD", "collector_number": "1", "games": ["paper"], "source_uri": None},
        "printing_invariant": proof.digest("all non-set/collector fields")}


def fixture():
    domains = {kind: [] for kind in proof.DOMAINS}
    for kind in proof.DOMAINS[8:]:
        domains[kind] = [row([1, "original-" + kind])]
    domains["CardDefinitionId"] = [row("oracle-one", references=[(kind, 0) for kind in proof.DOMAINS])]
    for kind in proof.DOMAINS[1:8]:
        domains[kind] = [row(references=[("CardDefinitionId", 0)])]
    domains["AbilityDefinitionId"] = [row(references=[("AbilityDefinitionId", 0), ("FaceDefinitionId", 0)])]
    domains["PrintingId"] = [printing()]
    descriptor = {"namespace": "CardName", "external_id": "original", "schema_version": 1,
                  "content_hash": "1" * 64, "capabilities": "{}"}
    return {"contract": proof.CONTRACT, "residual_encoding": proof.RESIDUAL_ENCODING, "domains": domains,
            "ruleset": {"version": 0, "hash": "0" * 64, "native_registry": "native",
                        "capabilities": "caps", "descriptors": [descriptor]}}


def expanded(old):
    new = copy.deepcopy(old)
    for kind, rows in new["domains"].items():
        for value in rows:
            value["references"] = [[domain, index + 1] for domain, index in value["references"]]
            if kind == "PrintingId":
                value["printing"]["id"] += 1
                value["printing"]["card"] += 1
        key = "oracle-new" if kind == "CardDefinitionId" else [1, "new-" + kind] if kind in proof.ANCHORS else None
        rows.insert(0, row(key, "new definition"))
        if kind == "PrintingId":
            rows[0] = printing()
    new["ruleset"]["hash"] = "2" * 64
    new["domains"]["AbilityDefinitionId"][0]["references"] = [["AbilityDefinitionId", 0], ["FaceDefinitionId", 0]]
    new["ruleset"]["descriptors"].append({**new["ruleset"]["descriptors"][0], "external_id": "new"})
    return new


class CatalogCorrespondenceTests(unittest.TestCase):
    def test_full_catalog_reordering_is_bijective_and_does_not_mutate(self):
        old, new = fixture(), expanded(fixture())
        originals = copy.deepcopy((old, new))
        result = proof.compare(old, new)
        for kind in proof.DOMAINS:
            self.assertEqual(result["mapping"][proof.PREFIX + kind], {"0": 1})
            self.assertEqual(result["correspondence"][proof.PREFIX + kind], {"0": None, "1": 0})
            self.assertEqual(result["summary"]["definitions"][kind], {"retained": 1, "added": 1})
        self.assertEqual(result["summary"]["added_descriptors"], 1)
        self.assertEqual((old, new), originals)

    def test_every_existing_definition_body_is_checked(self):
        for kind in proof.DOMAINS:
            with self.subTest(kind=kind):
                new = expanded(fixture())
                new["domains"][kind][1]["residual"] = proof.digest("changed non-ID field")
                with self.assertRaises(ValueError):
                    proof.compare(fixture(), new)

    def test_alias_split_merge_and_typed_reference_changes_reject(self):
        old = fixture()
        old["domains"]["CardDefinitionId"][0]["references"].append(["ProgramId", 0])
        new = expanded(old)
        new["domains"]["CardDefinitionId"][1]["references"][-1][1] = 0
        with self.assertRaisesRegex(ValueError, "alias was split"):
            proof.compare(old, new)
        old["domains"]["ProgramId"].append(copy.deepcopy(old["domains"]["ProgramId"][0]))
        old["domains"]["CardDefinitionId"][0]["references"][-1][1] = 1
        new = expanded(old)
        new["domains"]["CardDefinitionId"][1]["references"][-1][1] = 1
        with self.assertRaisesRegex(ValueError, "identities were merged"):
            proof.compare(old, new)
        new = expanded(fixture())
        new["domains"]["CardDefinitionId"][1]["references"][1][0] = "ProgramId"
        with self.assertRaisesRegex(ValueError, "changed type"):
            proof.compare(fixture(), new)

    def test_ruleset_native_capabilities_and_existing_descriptor_are_exact(self):
        for field in ("version", "native_registry", "capabilities"):
            with self.subTest(field=field):
                new = expanded(fixture())
                new["ruleset"][field] = "changed"
                with self.assertRaisesRegex(ValueError, "execution contract"):
                    proof.compare(fixture(), new)
        for field in ("content_hash", "schema_version", "capabilities"):
            with self.subTest(field=field):
                new = expanded(fixture())
                new["ruleset"]["descriptors"][0][field] = 2 if field == "schema_version" else "changed"
                with self.assertRaises(ValueError):
                    proof.compare(fixture(), new)
        new = expanded(fixture())
        new["ruleset"]["descriptors"].append(copy.deepcopy(new["ruleset"]["descriptors"][0]))
        with self.assertRaisesRegex(ValueError, "duplicate"):
            proof.compare(fixture(), new)

    def test_detached_ability_ownership_is_complete_and_exact(self):
        old = fixture()
        old["domains"]["CardDefinitionId"][0]["references"] = [edge for edge in
            old["domains"]["CardDefinitionId"][0]["references"] if edge[0] != "AbilityDefinitionId"]
        self.assertEqual(proof.compare(old, expanded(old))["mapping"][proof.PREFIX + "AbilityDefinitionId"], {"0": 1})
        for owner in (["TokenDefinitionId", 1], ["FaceDefinitionId", 0], ["ProgramId", 1]):
            new = expanded(old)
            new["domains"]["AbilityDefinitionId"][1]["references"][1] = owner
            with self.assertRaises(ValueError):
                proof.compare(old, new)

    def test_ambiguous_missing_dangling_and_unowned_definitions_reject(self):
        for kind in proof.ANCHORS:
            with self.subTest(kind=kind):
                new = expanded(fixture())
                new["domains"][kind][0]["key"] = new["domains"][kind][1]["key"]
                with self.assertRaisesRegex(ValueError, "ambiguous"):
                    proof.compare(fixture(), new)
        new = expanded(fixture())
        new["domains"]["CardDefinitionId"][1]["key"] = "not-original"
        with self.assertRaisesRegex(ValueError, "disappeared"):
            proof.compare(fixture(), new)
        for bad in (-1, 200, True):
            new = expanded(fixture())
            new["domains"]["CardDefinitionId"][1]["references"][1][1] = bad
            with self.assertRaisesRegex(ValueError, "dangling"):
                proof.compare(fixture(), new)
        old = fixture()
        old["domains"]["ProgramId"].append(row())
        with self.assertRaisesRegex(ValueError, "unowned"):
            proof.compare(old, expanded(old))

    def test_unknown_export_shape_or_extra_field_rejects(self):
        for path in ((), ("domains",), ("ruleset",), ("domains", "ProgramId", 0)):
            new = expanded(fixture())
            value = new
            for key in path:
                value = value[key]
            value["unreviewed"] = True
            with self.assertRaises(ValueError):
                proof.compare(fixture(), new)
        for kind in proof.DOMAINS:
            with self.subTest(missing=kind):
                new = expanded(fixture())
                del new["domains"][kind]
                with self.assertRaisesRegex(ValueError, "unknown compiled catalog"):
                    proof.compare(fixture(), new)
        new = expanded(fixture())
        new["domains"]["PrintingId"].pop()
        with self.assertRaisesRegex(ValueError, "dangling"):
            proof.compare(fixture(), new)

    def test_printing_changes_require_exact_source_backing_and_keep_all_fields(self):
        old, new = fixture(), expanded(fixture())
        changed = new["domains"]["PrintingId"][1]
        changed["printing"].update(set_code="ICE", collector_number="19")
        changed["residual"] = proof.digest("changed presentation only")
        def selection(value):
            rows = value["domains"]
            return {"commit": "1" * 40, "inputs": {"input.jsonl": "2" * 64}, "selected": {
                rows["CardDefinitionId"][entry["printing"]["card"]]["key"]: {
                    "path": "input.jsonl", "line": 1, "source_sha256": "3" * 64,
                    "printing": {key: val for key, val in entry["printing"].items() if key not in {"id", "card"}}}
                for entry in rows["PrintingId"]}}
        before, after = selection(old), selection(new)
        with self.assertRaisesRegex(ValueError, "committed CardSource"):
            proof.compare(old, new)
        result = proof.compare(old, new, base_sources=before, source_sources=after)
        self.assertEqual(result["summary"]["printing_metadata_changes"], 1)
        change = result["printing_changes"][0]
        self.assertEqual(change["allowed_changes"], ["set_code", "collector_number"])
        self.assertEqual(change["before"], old["domains"]["PrintingId"][0]["printing"])
        self.assertEqual(change["after"], changed["printing"])
        for key in ("games", "source_uri", "printing_id", "source_schema_version"):
            with self.subTest(nonpresentation=key):
                bad = copy.deepcopy(new)
                bad["domains"]["PrintingId"][1]["printing"][key] = "changed"
                with self.assertRaisesRegex(ValueError, "non-presentation"):
                    proof.compare(old, bad, base_sources=before, source_sources=after)
        bad = copy.deepcopy(after)
        bad["selected"]["oracle-one"]["printing"]["collector_number"] = "forged"
        with self.assertRaisesRegex(ValueError, "committed CardSource"):
            proof.compare(old, new, base_sources=before, source_sources=bad)
        changed["printing_invariant"] = proof.digest("other hidden field changed")
        with self.assertRaisesRegex(ValueError, "outside set and collector"):
            proof.compare(old, new, base_sources=before, source_sources=after)

    def test_selected_sources_use_pinned_complete_last_wins_order(self):
        import card_agent_characterization as legacy
        sources = {
            "fixtures/cards/vertical-slice.jsonl": {"oracle_id": "one", "set": "sparse"},
            "fixtures/cards/unlimited-candidates.jsonl": {"oracle_id": "one", "set": "2ED"},
            "fixtures/cards/sets/ARN/candidates.jsonl": {"oracle_id": "one", "set": "ARN"},
            "fixtures/cards/sets/ICE/candidates.jsonl": {"oracle_id": "one", "set": "ICE", "collector_number": "19"},
        }
        def git(repo, *args):
            if args[0] == "rev-parse":
                return proof.PRINTING_SOURCES[args[1].split(":", 1)[1]]
            return "fixtures/cards/sets/ICE/candidates.jsonl\nfixtures/cards/sets/ARN/candidates.jsonl"
        def blob(repo, commit, path):
            return (proof.canonical(sources[path]) + "\n").encode()
        with mock.patch.object(legacy, "git", side_effect=git), mock.patch.object(legacy, "blob", side_effect=blob):
            result = proof.selected_printings("repo", "1" * 40)
        self.assertEqual(list(result["inputs"]), list(sources))
        self.assertEqual(result["selected"]["one"]["printing"]["set_code"], "ICE")
        self.assertEqual(result["selected"]["one"]["printing"]["collector_number"], "19")
        with mock.patch.object(legacy, "git", return_value="foreign"):
            with self.assertRaisesRegex(ValueError, "selection or normalization changed"):
                proof.selected_printings("repo", "1" * 40)


if __name__ == "__main__":
    unittest.main()
