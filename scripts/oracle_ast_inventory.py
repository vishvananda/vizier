#!/usr/bin/env python3
"""Inventory typed Oracle Grammar forms in a pinned export without compiling cards."""

from __future__ import annotations

import argparse
from collections import Counter, defaultdict
import gzip
import hashlib
import json
from pathlib import Path

import card_support


ROOT = Path(__file__).resolve().parents[1]
SOURCES = ROOT / "fixtures/cards/supported-playtest.jsonl"
SUPPORT = ROOT / "fixtures/card-support"
SCALARS = {"bool", "i32", "i64", "u16", "u32", "String"}
PROGRAM_ABILITIES = {"Activated", "Replacement", "Spell", "Triggered"}
EFFECT_AMOUNTS = {"amount", "power", "toughness", "times"}
FIXED_STRUCTURE = {
    "affected", "announcement", "condition", "conditions", "constraints", "cost",
    "count", "distribute", "filter", "limits", "max", "maximum", "min", "minimum",
    "objects", "players", "target",
}


def json_lines(path):
    opener = gzip.open if path.suffix == ".gz" else open
    with opener(path, "rt", encoding="utf-8") as stream:
        for line in stream:
            yield json.loads(line)


def sha256(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


class SchemaInventory:
    def __init__(self, types):
        self.enums = {
            name: (kind["Enum"]["adjacent"], dict(kind["Enum"]["variants"]))
            for name, kind in types.items() if "Enum" in kind
        }
        self.structs = {
            name: kind["Struct"] for name, kind in types.items() if "Struct" in kind
        }
        self.forms = {
            f"{name}::{variant}": []
            for name, (_, variants) in self.enums.items() for variant in variants
        }
        self.unexpanded_types = set()
        self.examples = {}
        self.admitted_examples = {}

    def _fields(self, fields, value, path, parent):
        if fields == "Unit":
            return
        if "Tuple" in fields:
            items = fields["Tuple"]
            if len(items) == 1:
                yield from self._walk(items[0], value, path, parent)
            else:
                yield from self._walk({"Tuple": items}, value, path, parent)
            return
        for key, spec in fields["Named"]:
            yield from self._walk(spec, value[key], f"{path}.{key}", parent)

    def _walk(self, spec, value, path, parent):
        if spec == "Opaque":
            self.unexpanded_types.add("Opaque")
        elif "Option" in spec:
            if value is not None:
                yield from self._walk(spec["Option"], value, path, parent)
        elif "Vec" in spec:
            for index, item in enumerate(value):
                yield from self._walk(spec["Vec"], item, f"{path}[{index}]", parent)
        elif "Tuple" in spec:
            for index, (item_spec, item) in enumerate(zip(spec["Tuple"], value, strict=True)):
                yield from self._walk(item_spec, item, f"{path}[{index}]", parent)
        else:
            yield from self.occurrences(spec["Named"], value, path, parent)

    def walk_named(self, name, value, path, present):
        for form, location, _ in self.occurrences(name, value, path):
            present.setdefault(form, location)

    def occurrences(self, name, value, path, parent=None):
        """Keep the typed parent even when tuple wrappers share one field path."""
        if name in self.enums:
            adjacent, variants = self.enums[name]
            if adjacent:
                variant, payload = value["kind"], value.get("args")
            elif isinstance(value, str):
                variant, payload = value, None
            else:
                (variant, payload), = value.items()
            form = f"{name}::{variant}"
            yield form, path, parent
            parent = (form, path)
            if variant == "Primitive" and isinstance(payload, dict):
                yield f"{form}/{payload['name']}", path, parent
            yield from self._fields(variants[variant], payload, path, parent)
        elif name in self.structs:
            if name == "Named":
                form = f"Named::{value['source_type']}/{value['form']}"
                yield form, path, parent
                parent = (form, path)
            yield from self._fields(self.structs[name], value, path, parent)
        elif name not in SCALARS:
            self.unexpanded_types.add(name)

    def record(self, index, row, *, admitted=False, exact_verified=False):
        root = "UnifiedCard" if row.get("record_kind") == "sticker_sheet" else "Card"
        present = {}
        for reading_index, reading in enumerate(row["readings"]):
            self.walk_named(root, reading["card"], f"readings[{reading_index}].card", present)
        for form, path in present.items():
            self.forms.setdefault(form, []).append(index)
            example = {"face": index, "path": path}
            self.examples.setdefault(form, example)
            if admitted:
                current = self.admitted_examples.get(form)
                if current is None or (exact_verified and not current["exact_verified"]):
                    self.admitted_examples[form] = {**example, "exact_verified": exact_verified}


def verified_cards():
    cards = {}
    for source in json_lines(SOURCES):
        oracle_id = source["oracle_id"]
        if oracle_id in cards:
            raise ValueError(f"duplicate verified Oracle ID {oracle_id}")
        cards[oracle_id] = {
            "name": source["name"],
            "oracle_text": [face.get("oracle_text", "") for face in source["card_faces"] or [source]],
            "cases": set(),
        }
    for collection in sorted(SUPPORT.glob("*/collection.json")):
        for record in card_support.load_records(root=collection.parent / "cards"):
            if record["verification_status"] != "verified":
                continue
            card = cards[record["oracle_id"]]
            card["cases"].update(record["foundation_cases"])
            card["cases"].update(record["set_cases"])
    return cards


def compiler_outcomes(audit):
    outcomes = {}
    for row in json_lines(audit):
        card = row["card"]
        oracle_id = card["oracle_id"]
        if oracle_id in outcomes:
            raise ValueError(f"duplicate compiler audit Oracle ID {oracle_id}")
        if "unsupported" in row:
            outcome = {"status": "refused", "diagnostic": row["unsupported"][0]}
        elif "catalog_error" in row:
            outcome = {"status": "catalog_error", "error": row["catalog_error"]}
        else:
            outcome = {"status": "compiled", "catalog_hash": row["catalog_hash"]}
            if path := row.get("lowering", {}).get("path"):
                outcome["lowering_path"] = path
        outcomes[oracle_id] = {"name": card["name"], **outcome}
    return outcomes


def ability_shape(ability):
    """Group refusals by the top-level instructions, preserving their order."""
    kind = ability["kind"]
    if kind not in PROGRAM_ABILITIES:
        return kind
    instructions = ability["args"]["body"]["instructions"]
    operations = [
        step["args"]["operation"]["kind"] if step["kind"] == "Effect" else step["kind"]
        for step in instructions
    ]
    return f"{kind}: {' → '.join(operations)}" if operations else kind


def ability_digest(ability):
    canonical = json.dumps(ability, ensure_ascii=False, sort_keys=True, separators=(",", ":"))
    return hashlib.sha256(canonical.encode("utf-8")).hexdigest()


def cohort_body(value, amount=False):
    """Abstract the magnitude of fixed effect amounts while keeping zero and sign."""
    if isinstance(value, list):
        return [cohort_body(item) for item in value]
    if not isinstance(value, dict):
        return value
    count = value.get("args")
    if amount and value.get("kind") == "Constant" and type(count) is int and count:
        return {"kind": "Constant", "args": "positive" if count > 0 else "negative"}
    return {
        name: item if name in FIXED_STRUCTURE else cohort_body(item, name in EFFECT_AMOUNTS)
        for name, item in value.items()
    }


def ability_amount_cohort(ability):
    if ability["kind"] not in PROGRAM_ABILITIES:
        return None
    arguments = ability["args"]
    body = cohort_body(arguments["body"])
    return ability_digest({**ability, "args": {**arguments, "body": body}})


def bind_blocker(visitor, outcome, row, index):
    diagnostic = outcome.get("diagnostic")
    if (diagnostic is None or diagnostic["reason"] != "unsupported_syntax"
            or diagnostic.get("face") != row["identity"]["face_index"] or row["status"] != "unique"):
        return
    ordinal = diagnostic.get("ability")
    abilities = row["readings"][0]["card"]["abilities"]
    if type(ordinal) is not int or not 0 <= ordinal < len(abilities):
        return
    ability = abilities[ordinal]
    path = f"readings[0].card.abilities[{ordinal}]"
    while ability["kind"] == "WithPresentation":
        ability = ability["args"]["ability"]
        path += ".args.ability"
    forms = {}
    visitor.walk_named("Ability", ability, path, forms)
    outcome["published_node"] = {
        "face": index, "path": path, "kind": ability["kind"],
        "shape": ability_shape(ability), "forms": forms,
        "ability_sha256": ability_digest(ability),
        "amount_cohort_sha256": ability_amount_cohort(ability),
    }


def card_counts(indices, faces, outcomes):
    """Count each Oracle ID once even if several unique faces contain the form."""
    cards = {faces[index]["oracle_id"] for index in indices if faces[index]["status"] == "unique"}
    statuses, paths = Counter(), Counter()
    for oracle_id in cards:
        outcome = outcomes.get(oracle_id, {})
        status = outcome.get("status", "unaudited")
        statuses[status] += 1
        if status == "compiled":
            paths[outcome.get("lowering_path", "unknown")] += 1
    return dict(sorted(statuses.items())), dict(sorted(paths.items()))


def load_schema(schema_path):
    schema = json.loads(schema_path.read_text(encoding="utf-8"))
    version = schema["schema_version"]
    types = schema["schema"]["types"]
    inputs = {"schema": schema_path}
    vocabulary_path = ROOT / f"research/oracle-ast-vocabulary-{version}.json"
    if vocabulary_path.is_file():
        vocabulary = json.loads(vocabulary_path.read_text(encoding="utf-8"))
        for name, variants in vocabulary["types"].items():
            types.setdefault(name, {"Enum": {"adjacent": False,
                                              "variants": [(variant, "Unit") for variant in variants]}})
        inputs["vocabulary"] = vocabulary_path
    return version, SchemaInventory(types), inputs


def inventory(export, schema_path, supplements=(), compiler_audit=None):
    version, visitor, inputs = load_schema(schema_path)
    inputs.update(export=export, verified_sources=SOURCES)
    verified = verified_cards()
    outcomes = compiler_outcomes(compiler_audit) if compiler_audit is not None else {}
    faces = []
    by_id = defaultdict(dict)
    exports = (export, *supplements)
    rows = ((input_index, row) for input_index, path in enumerate(exports) for row in json_lines(path))
    for index, (input_index, row) in enumerate(rows):
        identity = row["identity"]
        oracle_id, face_index = identity["provider_id"], identity["face_index"]
        if row["schema_version"] != version or face_index in by_id[oracle_id]:
            raise ValueError(f"schema mismatch or duplicate face for {oracle_id}/{face_index}")
        by_id[oracle_id][face_index] = index
        card = verified.get(oracle_id)
        source_match = (
            card is not None and face_index < len(card["oracle_text"])
            and row["source"].get("oracle_text", "") == card["oracle_text"][face_index]
        )
        status = row["status"]
        if status not in {"unique", "ambiguous", "refused", "limit"}:
            raise ValueError(f"unknown export status {status!r} on {oracle_id}/{face_index}")
        faces.append({
            "oracle_id": oracle_id, "face_index": face_index, "name": row["name"],
            "status": status, "verified": card is not None, "exact_text": source_match,
            "export_index": input_index,
            "semantic_readings": row.get("semantic_readings", 0),
            "stage": row.get("stage"), "message": row.get("message"),
        })
        admitted = status == "unique" and outcomes.get(oracle_id, {}).get("status") == "compiled"
        try:
            visitor.record(index, row, admitted=admitted, exact_verified=source_match)
            if oracle_id in outcomes:
                bind_blocker(visitor, outcomes[oracle_id], row, index)
        except (KeyError, ValueError, TypeError) as error:
            raise ValueError(f"invalid schema structure at {oracle_id}/{face_index}: {error}") from error

    verified_report = {}
    for oracle_id, card in sorted(verified.items()):
        indices = by_id.get(oracle_id, {})
        verified_report[oracle_id] = {
            "name": card["name"], "case_ids": sorted(card["cases"]),
            "faces": [indices.get(index) for index in range(len(card["oracle_text"]))],
            "extra_faces": [indices[index] for index in sorted(indices) if index >= len(card["oracle_text"])],
        }
    forms = {}
    for form, indices in sorted(visitor.forms.items()):
        forms[form] = {
            "faces": indices,
            "verified_faces": sum(faces[index]["verified"] for index in indices),
            "exact_verified_unique_faces": sum(
                faces[index]["exact_text"] and faces[index]["status"] == "unique" for index in indices
            ),
            "example": visitor.examples.get(form),
        }
        if compiler_audit is not None:
            counts, paths = card_counts(indices, faces, outcomes)
            forms[form]["unique_card_outcomes"] = counts
            forms[form]["compiled_card_paths"] = paths
            forms[form]["admitted_example"] = visitor.admitted_examples.get(form)
    report = {
        "schema_version": version,
        "inputs": {role: sha256(path) for role, path in inputs.items()},
        "supplements": [sha256(path) for path in supplements],
        "status_counts": dict(Counter(face["status"] for face in faces)),
        "unexpanded_types": sorted(visitor.unexpanded_types),
        "faces": faces, "verified_cards": verified_report, "forms": forms,
    }
    if compiler_audit is not None:
        first_nodes = [outcome["published_node"] for outcome in outcomes.values()
                       if "published_node" in outcome]
        report["compiler_audit"] = {
            "sha256": sha256(compiler_audit),
            "status_counts": dict(Counter(outcome["status"] for outcome in outcomes.values())),
            "first_ability_counts": dict(Counter(node["kind"] for node in first_nodes)),
            "first_ability_shape_counts": dict(sorted(Counter(
                node["shape"] for node in first_nodes
            ).items())),
            "first_ability_form_counts": dict(sorted(Counter(
                form for node in first_nodes for form in node["forms"]
            ).items())),
            "outcomes": outcomes,
        }
    return report


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("export", type=Path, help="native face or outcome JSONL, optionally gzipped")
    parser.add_argument("schema", type=Path, help="Oracle Grammar frozen JSON schema")
    parser.add_argument("output", type=Path, help="write the inventory JSON to this path")
    parser.add_argument("--supplement", type=Path, action="append", default=[],
                        help="additional outcomes with distinct face identities and the same schema")
    parser.add_argument("--compiler-audit", type=Path,
                        help="join catalog admission and first diagnostics from oracle-grammar-audit")
    args = parser.parse_args()
    report = inventory(args.export, args.schema, args.supplement, args.compiler_audit)
    with args.output.open("w", encoding="utf-8") as stream:
        json.dump(report, stream, ensure_ascii=False, separators=(",", ":"))
        stream.write("\n")


if __name__ == "__main__":
    main()
