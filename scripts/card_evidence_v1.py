"""Strict Magic evidence v1 transport and card-scoped merge ownership.

The disk document carries one global profile. Worker row caches retain that
profile beside each selected card, so detached receipts cannot lose its epoch.
"""
from __future__ import annotations

import json
import re
from collections import defaultdict
from typing import Iterable

HASH = re.compile(r"[0-9a-f]{64}\Z")
ORACLE = re.compile(r"[0-9a-f]{8}(?:-[0-9a-f]{4}){3}-[0-9a-f]{12}\Z")
MAX_BYTES = 16 * 1024 * 1024


class Records(dict[str, list[str]]):
    def __init__(self, records=(), *, profile=None):
        super().__init__(records)
        self.profile = profile


def object_fields(value, fields, optional=()):
    if (not isinstance(value, dict) or set(value) - set(fields)
            or set(fields) - set(optional) - set(value)):
        raise ValueError("invalid evidence object fields")
    return {field: value.get(field) for field in fields}


def string(value):
    if not isinstance(value, str) or not value:
        raise ValueError("invalid evidence string")
    value.encode("utf-8")
    return value


def digest(value):
    if not isinstance(value, str) or HASH.fullmatch(value) is None:
        raise ValueError("invalid evidence hash")
    return value


def uint(value):
    if type(value) is not int or not 0 <= value <= 0xffffffff:
        raise ValueError("invalid evidence integer")
    return value


def array(value):
    if not isinstance(value, list):
        raise ValueError("invalid evidence array")
    return value


def unique_object(pairs):
    result = {}
    for key, value in pairs:
        if key in result:
            raise ValueError(f"duplicate evidence object field: {key}")
        result[key] = value
    return result


def loads(text):
    if len(text.encode("utf-8")) > MAX_BYTES:
        raise ValueError("evidence document exceeds capacity")
    return json.loads(text, object_pairs_hook=unique_object)


def compact(value):
    return json.dumps(value, ensure_ascii=False, separators=(",", ":"))


def profile(value):
    value = object_fields(value, ("base_ruleset_hash", "registrations"))
    digest(value["base_ruleset_hash"])
    forms = {}
    for item in array(value["registrations"]):
        form = object_fields(item, ("id", "mechanic", "fixtures"))
        identity = string(form["id"])
        string(form["mechanic"])
        fixtures = [string(f) for f in array(form["fixtures"])]
        if not fixtures or len(set(fixtures)) != len(fixtures) or identity in forms:
            raise ValueError("duplicate or empty evidence registration")
        forms[identity] = form
    value["registrations"] = [forms[key] for key in sorted(forms)]
    return value


def card_record(value):
    value = object_fields(value, ("oracle_id", "structured_import_hash", "catalog_hash", "semantic_catalog_hash", "ruleset_hash"))
    if ORACLE.fullmatch(string(value["oracle_id"])) is None:
        raise ValueError("invalid evidence Oracle identity")
    for key in ("structured_import_hash", "catalog_hash", "semantic_catalog_hash", "ruleset_hash"):
        digest(value[key])
    return value


def binding(value):
    if not isinstance(value, dict):
        raise ValueError("invalid evidence binding")
    if value.get("kind") == "ability":
        fields = ("kind", "definition", "face_index", "ordinal", "clause_index", "syntax_form", "mechanic_id", "occurrence")
        value = object_fields(value, fields, ("clause_index",))
        for key in ("definition", "face_index", "ordinal", "occurrence"):
            uint(value[key])
        if value["clause_index"] is not None:
            uint(value["clause_index"])
        string(value["syntax_form"])
        string(value["mechanic_id"])
    elif value.get("kind") == "frame":
        value = object_fields(value, ("kind", "card", "face", "face_index", "clause_index", "occurrence"))
        for key in ("card", "face", "face_index", "clause_index", "occurrence"):
            uint(value[key])
    else:
        raise ValueError("unknown evidence binding kind")
    return value


def use_record(value, cards, forms):
    value = object_fields(value, ("subject", "syntax", "carrier_hash", "location", "span"), ("span",))
    subject = object_fields(value["subject"], ("oracle_id", "binding"))
    subject["binding"] = binding(subject["binding"])
    oracle = subject["oracle_id"]
    if not isinstance(oracle, str) or oracle not in cards:
        raise ValueError("foreign evidence subject")
    if string(value["syntax"]) not in forms:
        raise ValueError("unknown evidence registration")
    if digest(value["carrier_hash"]) != cards[oracle]["catalog_hash"]:
        raise ValueError("foreign evidence carrier")
    string(value["location"])
    if value["span"] is not None:
        span = object_fields(value["span"], ("start", "end", "text"))
        if (uint(span["end"]) <= uint(span["start"])
                or span["end"] - span["start"] != len(string(span["text"]).encode("utf-8"))):
            raise ValueError("invalid evidence byte span")
        value["span"] = span
    value["subject"] = subject
    return value


def use_order(value):
    subject = value["subject"]
    key = subject["binding"]
    if key["kind"] == "ability":
        clause = key["clause_index"]
        tail = (0, key["definition"], key["face_index"], key["ordinal"],
                (0, 0) if clause is None else (1, clause),
                key["syntax_form"], key["mechanic_id"], key["occurrence"])
    else:
        tail = (1, key["card"], key["face"], key["face_index"], key["clause_index"], key["occurrence"])
    return subject["oracle_id"], tail


def parse_document(value):
    value = object_fields(value, ("version", "game", "base_ruleset_hash", "cards", "syntax"))
    if type(value["version"]) is not int or value["version"] != 1 or value["game"] != "magic":
        raise ValueError("unsupported evidence envelope")
    syntax = object_fields(value["syntax"], ("registrations", "uses"))
    metadata = profile({"base_ruleset_hash": value["base_ruleset_hash"], "registrations": syntax["registrations"]})
    cards = {}
    for item in array(value["cards"]):
        item = card_record(item)
        oracle = item["oracle_id"]
        if oracle in cards:
            raise ValueError("duplicate evidence card")
        cards[oracle] = item
    forms = {form["id"] for form in metadata["registrations"]}
    uses = defaultdict(list)
    seen = set()
    for item in array(syntax["uses"]):
        item = use_record(item, cards, forms)
        key = use_order(item)
        if key in seen:
            raise ValueError("duplicate evidence binding")
        seen.add(key)
        uses[item["subject"]["oracle_id"]].append(item)
    profile_row = compact({"kind": "profile", **metadata})
    return Records({oracle: [profile_row, compact({"kind": "card", **cards[oracle]})]
                    + [compact({"kind": "use", **use}) for use in sorted(uses[oracle], key=use_order)]
                    for oracle in sorted(cards)}, profile=metadata)


def parse_text(text):
    return parse_document(loads(text))


def parse_rows(lines: Iterable[str]):
    metadata = None
    cards, uses = [], []
    for line in lines:
        row = loads(line)
        if not isinstance(row, dict):
            raise ValueError("invalid cached evidence row")
        kind = row.pop("kind", None)
        if kind == "profile":
            candidate = profile(row)
            if metadata is not None and metadata != candidate:
                raise ValueError("mixed evidence profiles")
            metadata = candidate
        elif kind == "card":
            cards.append(row)
        elif kind == "use":
            uses.append(row)
        else:
            raise ValueError("unknown cached evidence row")
    if metadata is None:
        raise ValueError("cached evidence lacks its profile")
    return parse_document({"version": 1, "game": "magic", "base_ruleset_hash": metadata["base_ruleset_hash"],
                           "cards": cards, "syntax": {"registrations": metadata["registrations"], "uses": uses}})


def assemble_bytes(records):
    metadata = getattr(records, "profile", None)
    cards, uses = [], []
    for oracle in sorted(records):
        selected = parse_rows(records[oracle])
        if set(selected) != {oracle}:
            raise ValueError("cached evidence Oracle identity differs")
        if metadata is not None and selected.profile != metadata:
            raise ValueError("mixed evidence profiles")
        metadata = selected.profile
        for line in selected[oracle][1:]:
            row = loads(line)
            kind = row.pop("kind")
            if kind == "card":
                cards.append(row)
            elif kind == "use":
                uses.append(row)
    if metadata is None:
        raise ValueError("empty evidence lacks its profile")
    document = {"version": 1, "game": "magic", "base_ruleset_hash": metadata["base_ruleset_hash"],
                "cards": cards, "syntax": {"registrations": metadata["registrations"], "uses": sorted(uses, key=use_order)}}
    data = (json.dumps(document, ensure_ascii=False, indent=2) + "\n").encode("utf-8")
    if len(data) > MAX_BYTES:
        raise ValueError("evidence document exceeds capacity")
    return data


def require_same_profile(*sides):
    profiles = [side.profile for side in sides]
    if any(item != profiles[0] for item in profiles):
        raise ValueError("evidence profile changed; refresh the shared baseline before selected-card merges")


def merge_selected(current, parent, incoming, selected):
    require_same_profile(current, parent, incoming)
    identities = list(selected)
    if not identities or len(set(identities)) != len(identities):
        raise ValueError("selected evidence update requires unique Oracle IDs")
    assigned = set(identities)
    if ({k: v for k, v in incoming.items() if k not in assigned}
            != {k: v for k, v in parent.items() if k not in assigned}):
        raise ValueError("candidate aggregate evidence changed an unassigned Oracle identity")
    combined = Records(current, profile=current.profile)
    for oracle in identities:
        if oracle not in incoming:
            raise ValueError("candidate aggregate evidence omits assigned Oracle identity")
        combined[oracle] = incoming[oracle]
    return combined


def merge_rows(ours, base, theirs, source):
    require_same_profile(ours, base, theirs)
    result = Records(profile=ours.profile)
    from_theirs = 0
    for oracle in set(ours) | set(base) | set(theirs):
        mine, old, other = ours.get(oracle), base.get(oracle), theirs.get(oracle)
        if mine == other or other == old:
            value = mine
        elif mine == old:
            value = other
            from_theirs += int(value is not None)
        else:
            raise ValueError(f"complete evidence for {oracle} conflicts: {source}")
        if value is not None:
            result[oracle] = value
    return result, from_theirs


def semantic_evidence(lines):
    records = parse_rows(lines)
    if len(records) != 1:
        raise ValueError("semantic comparison requires one complete card")
    row = loads(next(iter(records.values()))[1])
    return (compact(records.profile), row["semantic_catalog_hash"], row["ruleset_hash"])
