"""Pure, descriptor-typed catalog remapping; no baseline writes or subprocess replay."""
import copy
import json
import subprocess

import card_agent_catalog_correspondence as correspondence

def translation(before, after, *, base_sources=None, source_sources=None):
    result = correspondence.compare(before, after, base_sources=base_sources, source_sources=source_sources)["correspondence"]
    # Exact native sentinel, not a catalog index. Both target Git objects retain
    # query_spell_program.rs blob b8437df85121ad3bab1e7ecb3b63c7a4134d9132:
    # CORE_SPELL_PROGRAM: ProgramId = ProgramId::from_index(u32::MAX).
    result["vizier.mtg.v2.ProgramId"][str(2**32-1)] = 2**32-1
    return result


def differences(before, after, path=()):
    if type(before) is not type(after):
        return [(path,before,after)]
    if isinstance(before,dict):
        result = []
        for key in sorted(before.keys()|after.keys()):
            if key not in before or key not in after:
                result.append(((*path,key),before.get(key),after.get(key)))
            else:
                result += differences(before[key],after[key],(*path,key))
        return result
    if isinstance(before,list):
        if len(before) != len(after):
            return [(path,before,after)]
        return [difference for index,(old,new) in enumerate(zip(before,after,strict=True))
                for difference in differences(old,new,(*path,index))]
    return [] if before == after else [(path,before,after)]



def require_pair(baseline, before, after, *, base_sources=None, source_sources=None):
    if (before.get("contract") != "card-catalog-identity-probe-v1"
            or after.get("contract") != before["contract"]
            or before.get("schema") != after.get("schema")
            or before.get("baseline") != baseline or after.get("baseline") != baseline):
        raise ValueError("catalog characterization changed descriptor schema or accepted baseline")
    expected_cases = baseline["cases"]
    if any(len(probe.get("cases", [])) != len(expected_cases) for probe in (before, after)):
        raise ValueError("catalog characterization case count changed")
    for expected, old, new in zip(expected_cases, before["cases"], after["cases"], strict=True):
        keys = ("case", "card", "cluster", "command_trace_hash", "event_chain_hash")
        if {key: old.get(key) for key in keys} != expected:
            raise ValueError("base failed to reproduce retained characterization golden")
        if any(old.get(key) != new.get(key) for key in keys[:4]):
            raise ValueError("catalog characterization identity or raw command sequence changed")
        correspondence.compare(old["catalog"], new["catalog"], base_sources=base_sources, source_sources=source_sources)

PINS = {
    "crates/vizier-magic/src/game/face_down_cast.rs": "b1c58a0ba4ed7d9db11a6f479179ea7ecec454ed",
    "crates/vizier-magic/src/game/query_spell_program.rs": "b8437df85121ad3bab1e7ecb3b63c7a4134d9132",
}


def pinned(repo, base, source):
    for path, expected in PINS.items():
        for commit in (base, source):
            actual = subprocess.check_output(("git", "rev-parse", f"{commit}:{path}"), cwd=repo, text=True).strip()
            if actual != expected:
                raise ValueError("changed native sentinel/profile source: " + path)
    protected = ("crates/vizier-magic", "crates/vizier-magic-wire", "crates/vizier-core",
                 "crates/vizier-rules", "crates/vizier-ir", "crates/vizier-protocol")
    if subprocess.check_output(("git", "diff", "--name-only", base, source, "--", *protected), cwd=repo):
        raise ValueError("catalog-only proof cannot change runtime/serialization/IR/schema")


def opaque_lki(value, owners):
    """Recognize only the pinned native rule's literal opaque-name context.

    Not all zero names, face-down objects, or characteristics are exempt. A
    copied representation, changed profile, name-dependent ability, extra
    characteristic, or different typed rule remains a normal mapped value.
    """
    card = value.get("object", {}).get("representation", {}).get("cardLike", {})
    face = card.get("face", {})
    if (set(card) != {"substrate", "face"}
            or set(card["substrate"]) != {"components"}
            or set(face) != {"face", "faceDownRule", "castMethodRule", "orientation"}
            or face["faceDownRule"] != {"value": 52}
            or face["castMethodRule"] != {"value": 52}
            or face["orientation"] != "FACE_ORIENTATION_NORMAL"):
        return False
    creatures = [index for index, row in enumerate(owners["domains"]["CardTypeId"])
                 if row["key"] == [1, "Creature"]]
    if len(creatures) != 1:
        raise ValueError("ambiguous Creature semantic registry")
    creature = {"value": creatures[0]} if creatures[0] else {}
    expected = {
        "name": {}, "power": "2", "toughness": "2", "typeLine": {"cardTypes": [creature]}}
    role = value["object"].get("role", {})
    if set(role) == {"spell"} and role["spell"].get("castVia") == {"alternativeRule": {"value": 52}}:
        expected["controller"] = role["spell"]["controller"]
    elif role != {"zoneCard": {}}:
        return False
    return value.get("characteristics") == expected


def walk(schema, maps, owners, kind, value, path=(), opaque=None, literal_name=False):
    if not isinstance(value, dict) or kind not in schema:
        raise ValueError("unknown typed message shape")
    if kind in maps:
        if set(value) - {"value"}:
            raise ValueError("extra catalog ID payload")
        index = value.get("value", 0)
        if type(index) is not int or maps[kind].get(str(index)) is None:
            raise ValueError(f"unmapped catalog identity {kind}:{index} at {path}")
        target = maps[kind][str(index)]
        return {"value": target} if target else {}
    profile = kind == "vizier.mtg.v2.LastKnownState" and opaque_lki(value, owners)
    if profile:
        opaque.append(path)
    result = {}
    for key, item in value.items():
        if key not in schema[kind]:
            raise ValueError(f"unknown protobuf field {kind}.{key}")
        field = schema[kind][key]
        if literal_name and key == "name":
            if kind != "vizier.mtg.v2.CurrentCharacteristics" or item != {}:
                raise ValueError("invalid opaque native placeholder")
            result[key] = {}
            continue
        if field["map"]:
            raise ValueError("protobuf maps require an explicit catalog identity proof extension")
        child = field["message"]
        if child is None:
            result[key] = copy.deepcopy(item)
        elif field["list"]:
            result[key] = [walk(schema, maps, owners, child, element, (*path, key, index), opaque)
                           for index, element in enumerate(item)]
        else:
            result[key] = walk(schema, maps, owners, child, item, (*path, key), opaque,
                               literal_name=profile and key == "characteristics")
    return result


def prepare(baseline, before, after, base, source, *, base_sources=None, source_sources=None):
    # Full case, baseline, command, descriptor, and ruleset checks retained.
    require_pair(baseline, before, after, base_sources=base_sources, source_sources=source_sources)
    schema = before["schema"]
    cases = []
    for old, new in zip(before["cases"], after["cases"], strict=True):
        maps = translation(old["catalog"], new["catalog"], base_sources=base_sources, source_sources=source_sources)
        identity = translation(old["catalog"], old["catalog"], base_sources=base_sources, source_sources=base_sources)
        translated = {}
        old_opaque, new_opaque = [], []
        for field, kind in (("boundaries", "MagicStateSnapshot"), ("batches", "CommittedBatch")):
            translated[field] = []
            for index, (left, right) in enumerate(zip(old[field], new[field], strict=True)):
                normalized_old = walk(schema, identity, old["catalog"], "vizier.mtg.v2." + kind,
                                      left, (field, index), old_opaque)
                if normalized_old != left:
                    raise ValueError("baseline identity remapping changed a field")
                changed = walk(schema, maps, new["catalog"], "vizier.mtg.v2." + kind,
                               right, (field, index), new_opaque)
                allowed = {("stateHash", "value"), ("eventChainHash", "value")}
                if field == "boundaries":
                    allowed |= {("header", "cardpackHash", "value"), ("header", "rulesetHash", "value")}
                if any(path not in allowed for path, _, _ in differences(left, changed)):
                    raise ValueError("non-derived field changed after exact semantic remapping")
                translated[field].append(changed)
        if old_opaque != new_opaque:
            raise ValueError("native opaque profile occurrence/context changed")
        if old["boundaries"][0]["eventChainHash"] != translated["boundaries"][0]["eventChainHash"]:
            raise ValueError("initial event history differs; no prior native common replay proof")
        cases.append({"case": old["case"], "base": {key: old[key] for key in ("boundaries", "batches")},
                      "translated": translated, "opaque_contexts": new_opaque})
    return {"contract": "card-catalog-common-replay-v1", "base": base, "source": source,
            "native_source_pins": PINS, "cases": cases}
