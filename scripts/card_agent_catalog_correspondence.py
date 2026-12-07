"""Compare complete compiled catalogs through their typed definition edges.

This is diagnostic evidence, not replay, publication or baseline authority.
The pinned Rust producer retains every record field, replacing only visited
DenseId values with zero and exporting their ordered, explicitly typed edges.
"""

from collections import deque
import hashlib
import json
import re
import card_agent_review as review
from card_agent_review import canonical, digest

CONTRACT = "card-catalog-correspondence-v1"
RESIDUAL_ENCODING = "rust-derived-debug-typed-dense-ids-zeroed-sha256-v1"
PREFIX = "vizier.mtg.v2."
DOMAINS = ("CardDefinitionId", "FaceDefinitionId", "AbilityDefinitionId", "TokenDefinitionId",
           "CostExpressionId", "ProgramId", "ComponentDefinitionId", "PrintingId",
           "SupertypeId", "CardTypeId", "SubtypeId", "KeywordAbilityId", "MechanicId", "CardNameId")
ANCHORS = frozenset((DOMAINS[0], *DOMAINS[8:]))
PRINTING_FIELDS = {"id", "card", "source_schema_version", "printing_id", "set_code", "collector_number", "games", "source_uri"}
PRINTING_SOURCES = {
    "crates/vizier-compliance/src/content.rs": "84fc75cc64c9c3fae93202fe3f2be829a37a36b8",
    "crates/vizier-compliance/build.rs": "ca3a9d250d2437263174aea6e0cd7f1eedd6e056",
    "crates/vizier-content-magic-compiler/src/source.rs": "7cfc6c8f10620daa97adc72f3112e34a3f636cb6",
    "crates/vizier-content-magic-compiler/src/catalog_builder.rs": "1f5d56c0368cde85c48def0f8068ac6e23514bbd",
}

def selected_printings(repo, commit):
    """Reproduce only the pinned adapter's source selection, from Git objects.

No compiler semantics are implemented here: these are the six non-ID printing
fields copied by the unchanged CardSource normalizer/catalog builder.
    """
    import card_agent_characterization as git
    if not re.fullmatch(r"[0-9a-f]{40}", commit):
        raise ValueError("printing source proof needs an exact commit")
    for path, expected in PRINTING_SOURCES.items():
        if git.git(repo, "rev-parse", commit + ":" + path) != expected:
            raise ValueError("printing source selection or normalization changed: " + path)
    names = git.git(repo, "ls-tree", "-r", "--name-only", commit, "fixtures/cards/sets").splitlines()
    paths = ["fixtures/cards/vertical-slice.jsonl", "fixtures/cards/unlimited-candidates.jsonl"]
    paths += sorted(path for path in names if re.fullmatch(r"fixtures/cards/sets/[^/]+/candidates\.jsonl", path))
    selected, inputs = {}, {}
    for path in paths:
        raw = git.blob(repo, commit, path)
        inputs[path] = hashlib.sha256(raw).hexdigest()
        for number, line in enumerate(raw.splitlines(), 1):
            if not line.strip():
                continue
            source = json.loads(line)
            oracle = source.get("oracle_id")
            if not isinstance(oracle, str) or not oracle:
                raise ValueError("source printing lacks its exact Oracle identity")
            selected[oracle] = {"path": path, "line": number, "source_sha256": hashlib.sha256(line).hexdigest(),
                "printing": {"source_schema_version": 1, "printing_id": source.get("id"), "set_code": source.get("set"),
                    "collector_number": source.get("collector_number"), "games": source.get("games", []),
                    "source_uri": source.get("scryfall_uri")}}
    return {"commit": commit, "selection_sources": PRINTING_SOURCES, "inputs": inputs, "selected": selected}


def _catalog(value):
    if (not isinstance(value, dict) or set(value) != {"contract", "residual_encoding", "domains", "ruleset"}
            or value["contract"] != CONTRACT or not isinstance(value["domains"], dict)
            or value["residual_encoding"] != RESIDUAL_ENCODING
            or set(value["domains"]) != set(DOMAINS)):
        raise ValueError("unknown compiled catalog export")
    domains, anchors = value["domains"], {}
    for kind, rows in domains.items():
        if not isinstance(rows, list) or len(rows) > 100000:
            raise ValueError("invalid compiled catalog domain")
        anchors[kind] = {}
        for index, row in enumerate(rows):
            fields = {"key", "residual", "references"} | ({"printing", "printing_invariant"} if kind == "PrintingId" else set())
            if (not isinstance(row, dict) or set(row) != fields
                    or not isinstance(row["residual"], str) or not re.fullmatch(r"[0-9a-f]{64}", row["residual"])
                    or not isinstance(row["references"], list)):
                raise ValueError("invalid complete definition record")
            if kind == "PrintingId":
                facts = row["printing"]
                if (not isinstance(facts, dict) or set(facts) != PRINTING_FIELDS
                        or type(facts["id"]) is not int or facts["id"] != index or type(facts["card"]) is not int
                        or not 0 <= facts["card"] < len(domains["CardDefinitionId"])
                        or row["references"] != [["PrintingId", index], ["CardDefinitionId", facts["card"]]]
                        or not isinstance(row["printing_invariant"], str)
                        or not re.fullmatch(r"[0-9a-f]{64}", row["printing_invariant"])):
                    raise ValueError("invalid complete printing definition")
            if kind in ANCHORS:
                key = row["key"]
                valid = isinstance(key, str) and bool(key) if kind == DOMAINS[0] else (
                    isinstance(key, list) and len(key) == 2 and type(key[0]) is int and key[0] > 0
                    and isinstance(key[1], str) and bool(key[1]))
                if not valid or review.canonical(key) in anchors[kind]:
                    raise ValueError("ambiguous stable catalog identity: " + kind)
                anchors[kind][review.canonical(key)] = index
            elif row["key"] is not None:
                raise ValueError("untrusted definition identity anchor")
            for edge in row["references"]:
                if (not isinstance(edge, list) or len(edge) != 2 or not isinstance(edge[0], str) or edge[0] not in domains
                        or type(edge[1]) is not int or not 0 <= edge[1] < len(domains[edge[0]])):
                    raise ValueError("dangling or untyped compiled catalog edge")
    # The producer visits every ability's typed self ID and owner first. Some
    # compiler-generated abilities are absent from FaceDefinition.abilities;
    # retain the complete per-owner vector, not merely that active-face list.
    ownership = {}
    for index, row in enumerate(domains["AbilityDefinitionId"]):
        refs = row["references"]
        if (len(refs) < 2 or refs[0] != ["AbilityDefinitionId", index]
                or refs[1][0] not in ("FaceDefinitionId", "TokenDefinitionId")):
            raise ValueError("invalid typed ability ownership")
        owned = ownership.setdefault(tuple(refs[1]), {})
        owned[len(owned)] = index
    return domains, anchors, ownership


def _ruleset(before, after):
    fields = {"version", "hash", "native_registry", "capabilities", "descriptors"}
    if any(not isinstance(value, dict) or set(value) != fields for value in (before, after)):
        raise ValueError("unknown ruleset export")
    for value in (before, after):
        if (type(value["version"]) is not int or not 0 <= value["version"] <= 2**32 - 1
                or any(not isinstance(value[key], str) for key in ("hash", "native_registry", "capabilities"))
                or not re.fullmatch(r"[0-9a-f]{64}", value["hash"])):
            raise ValueError("invalid ruleset execution contract")
    if any(before[key] != after[key] for key in ("version", "native_registry", "capabilities")):
        raise ValueError("native or capability execution contract changed")
    def descriptors(value):
        if not isinstance(value, list):
            raise ValueError("invalid semantic descriptors")
        result = {}
        for row in value:
            if (not isinstance(row, dict) or set(row) != {
                    "namespace", "external_id", "schema_version", "content_hash", "capabilities"}
                    or not isinstance(row["namespace"], str) or not isinstance(row["external_id"], str)
                    or not row["namespace"] or not row["external_id"]
                    or not isinstance(row["content_hash"], str) or not re.fullmatch(r"[0-9a-f]{64}", row["content_hash"])
                    or not isinstance(row["capabilities"], str)
                    or type(row["schema_version"]) is not int or row["schema_version"] < 1):
                raise ValueError("invalid semantic descriptor")
            key = (row["namespace"], row["external_id"])
            if key in result:
                raise ValueError("duplicate semantic descriptor")
            result[key] = row
        return result
    old, new = descriptors(before["descriptors"]), descriptors(after["descriptors"])
    if any(new.get(key) != row for key, row in old.items()):
        raise ValueError("existing semantic descriptor changed or disappeared")
    return len(new) - len(old)


def _printing_change(before, after, left, right, base_sources, source_sources):
    if left["printing_invariant"] != right["printing_invariant"]:
        raise ValueError("printing changed fields outside set and collector metadata")
    old, new = left["printing"], right["printing"]
    oracle = before["CardDefinitionId"][old["card"]]["key"]
    if after["CardDefinitionId"][new["card"]]["key"] != oracle:
        raise ValueError("printing changed its Oracle owner")
    if any(old[key] != new[key] for key in PRINTING_FIELDS - {"id", "card", "set_code", "collector_number"}):
        raise ValueError("printing changed non-presentation metadata")
    sources = []
    for facts, selection in ((old, base_sources), (new, source_sources)):
        retained = selection.get("selected", {}).get(oracle) if isinstance(selection, dict) else None
        if (not retained or retained["printing"] != {key: facts[key] for key in PRINTING_FIELDS - {"id", "card"}}
                or retained["path"] not in selection["inputs"]):
            raise ValueError("changed printing lacks its exact committed CardSource metadata")
        sources.append({"commit": selection["commit"], **retained,
                        "input_sha256": selection["inputs"][retained["path"]]})
    return {"oracle_id": oracle, "before": old, "after": new, "sources": sources,
            "allowed_changes": [key for key in ("set_code", "collector_number") if old[key] != new[key]]}


def compare(base_export, source_export, *, base_sources=None, source_sources=None):
    """Return checked source→base maps; new definitions map to None.

Every old vector element must be reached from a unique stable card/registry
anchor. Edges preserve sharing and distinguish equal-bodied cost/program rows;
an unowned old definition is rejected rather than assigned a guessed identity.
    """
    before, old_anchors, old_owners = _catalog(base_export)
    after, new_anchors, new_owners = _catalog(source_export)
    added_descriptors = _ruleset(base_export["ruleset"], source_export["ruleset"])
    forward, reverse = ({kind: {} for kind in DOMAINS} for _ in range(2))
    pending = deque()
    printing_changes = []
    def bind(kind, old, new):
        if old in forward[kind]:
            if forward[kind][old] != new:
                raise ValueError("catalog reference alias was split: " + kind)
            return
        if new in reverse[kind]:
            raise ValueError("catalog definition identities were merged: " + kind)
        forward[kind][old], reverse[kind][new] = new, old
        pending.append((kind, old, new))
    for kind in ANCHORS:
        for key, old in old_anchors[kind].items():
            if key not in new_anchors[kind]:
                raise ValueError("existing stable catalog identity disappeared: " + kind)
            bind(kind, old, new_anchors[kind][key])
    while pending:
        kind, old, new = pending.popleft()
        left, right = before[kind][old], after[kind][new]
        if len(left["references"]) != len(right["references"]):
            raise ValueError(f"existing compiled definition changed: {kind}:{old}")
        if kind == "PrintingId":
            changed = left["residual"] != right["residual"]
            fields_changed = any(left["printing"][key] != right["printing"][key] for key in PRINTING_FIELDS - {"id", "card"})
            if changed != fields_changed or (not changed and left["printing_invariant"] != right["printing_invariant"]):
                raise ValueError("complete printing fields disagree with their native residual")
            if changed:
                printing_changes.append(_printing_change(before, after, left, right, base_sources, source_sources))
        elif left["residual"] != right["residual"]:
            raise ValueError(f"existing compiled definition changed: {kind}:{old}")
        owned_old, owned_new = old_owners.get((kind, old), {}), new_owners.get((kind, new), {})
        if owned_old.keys() != owned_new.keys():
            raise ValueError("existing owner changed its complete ability inventory")
        for owned, identity in owned_old.items():
            bind("AbilityDefinitionId", identity, owned_new[owned])
        for (old_kind, old_id), (new_kind, new_id) in zip(left["references"], right["references"], strict=True):
            if old_kind != new_kind:
                raise ValueError("compiled definition reference changed type")
            bind(old_kind, old_id, new_id)
    missing = {kind: [i for i in range(len(before[kind])) if i not in forward[kind]] for kind in DOMAINS
               if len(forward[kind]) != len(before[kind])}
    if missing:
        raise ValueError("unowned existing compiled definition cannot be mapped: " +
                         str({kind: ids[:8] for kind, ids in missing.items()}))
    correspondence = {PREFIX + kind: {str(i): reverse[kind].get(i) for i in range(len(after[kind]))}
                      for kind in DOMAINS}
    return {"summary": {"contract": CONTRACT, "base_sha256": review.digest(base_export),
            "source_sha256": review.digest(source_export), "added_descriptors": added_descriptors,
            "definitions": {kind: {"retained": len(before[kind]), "added": len(after[kind]) - len(before[kind])}
                            for kind in DOMAINS}, "printing_metadata_changes": len(printing_changes)},
            "printing_changes": sorted(printing_changes, key=lambda change: change["oracle_id"]),
            "correspondence": correspondence,
            "mapping": {PREFIX + kind: {str(old): new for old, new in sorted(forward[kind].items())}
                        for kind in DOMAINS}}
