"""Typed, human-readable compliance expectation files."""

from __future__ import annotations

from collections.abc import Set
from dataclasses import dataclass
from functools import lru_cache
import json
import re

from .messages import (
    ActionOutcome,
    CompareOperator,
    ComparePredicate,
    ComplianceExpectation,
    ComplianceObservation,
    ExpectedResult,
    FactFamily,
    FactKind,
    FactReference,
    Predicate,
    Presence,
    PresencePredicate,
    TypedValue,
    ZoneReference,
)
from .syntax import Limits, Span, SyntaxFailure, Token, lex


_PLAYER_FIELDS = {
    "life": (FactKind.PLAYER_LIFE, "integer"),
    "participation": (FactKind.PLAYER_PARTICIPATION, "participation"),
    "lands_played": (FactKind.PLAYER_LANDS_PLAYED, "integer"),
    "cards_drawn": (FactKind.PLAYER_CARDS_DRAWN, "integer"),
    "spells_cast": (FactKind.PLAYER_SPELLS_CAST, "integer"),
    "attacks_declared": (FactKind.PLAYER_ATTACKS_DECLARED, "integer"),
    "decision_authority": (FactKind.PLAYER_DECISION_AUTHORITY, "player"),
    "outside_game": (FactKind.PLAYER_OUTSIDE_GAME, "objectList"),
}

_OBJECT_FIELDS = {
    "definition": (FactFamily.OBJECT, FactKind.OBJECT_DEFINITION, "string"),
    "owner": (FactFamily.OBJECT, FactKind.OBJECT_OWNER, "player"),
    "controller": (FactFamily.OBJECT, FactKind.OBJECT_CONTROLLER, "player"),
    "zone": (FactFamily.OBJECT, FactKind.OBJECT_ZONE, "zone"),
    "role": (FactFamily.OBJECT, FactKind.OBJECT_ROLE, "objectRole"),
    "face": (FactFamily.OBJECT, FactKind.OBJECT_FACE, "string"),
    "face_down": (FactFamily.OBJECT, FactKind.OBJECT_FACE_DOWN, "boolean"),
    "orientation": (FactFamily.OBJECT, FactKind.OBJECT_ORIENTATION, "string"),
    "can_be_commander": (FactFamily.OBJECT, FactKind.OBJECT_CAN_BE_COMMANDER, "boolean"),
    "unlimited_copies": (FactFamily.OBJECT, FactKind.OBJECT_UNLIMITED_COPIES, "boolean"),
    "tapped": (FactFamily.OBJECT, FactKind.OBJECT_TAPPED, "boolean"),
    "phased_out": (FactFamily.OBJECT, FactKind.OBJECT_PHASED_OUT, "boolean"),
    "controlled_since": (FactFamily.OBJECT, FactKind.OBJECT_CONTROLLED_SINCE, "integer"),
    "damage": (FactFamily.OBJECT, FactKind.OBJECT_DAMAGE, "integer"),
    "copy_source": (FactFamily.OBJECT, FactKind.OBJECT_COPY_SOURCE, "object"),
    "cast_method": (FactFamily.OBJECT, FactKind.OBJECT_CAST_METHOD, "string"),
    "components": (FactFamily.OBJECT, FactKind.OBJECT_COMPONENTS, "objectList"),
    "component_arrangement": (
        FactFamily.OBJECT,
        FactKind.OBJECT_COMPONENT_ARRANGEMENT,
        "string",
    ),
    "colors": (FactFamily.CHARACTERISTICS, FactKind.CHARACTERISTICS_COLORS, "colorList"),
    "name": (FactFamily.CHARACTERISTICS, FactKind.CHARACTERISTICS_NAME, "string"),
    "supertypes": (
        FactFamily.CHARACTERISTICS,
        FactKind.CHARACTERISTICS_SUPERTYPES,
        "stringSet",
    ),
    "card_types": (
        FactFamily.CHARACTERISTICS,
        FactKind.CHARACTERISTICS_CARD_TYPES,
        "stringSet",
    ),
    "subtypes": (
        FactFamily.CHARACTERISTICS,
        FactKind.CHARACTERISTICS_SUBTYPES,
        "stringSet",
    ),
    "power": (FactFamily.CHARACTERISTICS, FactKind.CHARACTERISTICS_POWER, "integer"),
    "toughness": (
        FactFamily.CHARACTERISTICS,
        FactKind.CHARACTERISTICS_TOUGHNESS,
        "integer",
    ),
    "loyalty": (FactFamily.CHARACTERISTICS, FactKind.CHARACTERISTICS_LOYALTY, "integer"),
    "defense": (FactFamily.CHARACTERISTICS, FactKind.CHARACTERISTICS_DEFENSE, "integer"),
}

_GLOBAL_FIELDS = {
    ("topology", "players"): (
        FactFamily.TOPOLOGY,
        FactKind.TOPOLOGY_PLAYERS,
        "orderedPlayerList",
    ),
    ("topology", "turn_order"): (
        FactFamily.TOPOLOGY,
        FactKind.TOPOLOGY_TURN_ORDER,
        "orderedPlayerList",
    ),
    ("topology", "teams"): (
        FactFamily.TOPOLOGY,
        FactKind.TOPOLOGY_TEAMS,
        "orderedStringList",
    ),
    ("stack", "objects"): (
        FactFamily.STACK,
        FactKind.STACK_OBJECTS,
        "orderedObjectList",
    ),
    ("turn", "upcoming_players"): (
        FactFamily.TURN,
        FactKind.TURN_UPCOMING_PLAYERS,
        "orderedPlayerList",
    ),
    ("turn", "number"): (FactFamily.TURN, FactKind.TURN_NUMBER, "integer"),
    ("turn", "active_player"): (
        FactFamily.TURN,
        FactKind.TURN_ACTIVE_PLAYER,
        "player",
    ),
    ("turn", "phase"): (FactFamily.TURN, FactKind.TURN_PHASE, "phase"),
    ("turn", "step"): (FactFamily.TURN, FactKind.TURN_STEP, "step"),
    ("turn", "cleanup_iteration"): (
        FactFamily.TURN,
        FactKind.TURN_CLEANUP_ITERATION,
        "integer",
    ),
    ("priority", "holder"): (
        FactFamily.PRIORITY,
        FactKind.PRIORITY_HOLDER,
        "player",
    ),
    ("priority", "started_with"): (
        FactFamily.PRIORITY,
        FactKind.PRIORITY_STARTED_WITH,
        "player",
    ),
    ("priority", "passed"): (
        FactFamily.PRIORITY,
        FactKind.PRIORITY_PASSED,
        "orderedPlayerList",
    ),
    ("priority", "available"): (
        FactFamily.PRIORITY,
        FactKind.PRIORITY_AVAILABLE,
        "boolean",
    ),
    ("stack", "resolving"): (
        FactFamily.STACK,
        FactKind.STACK_RESOLVING,
        "object",
    ),
    ("stack", "pending_triggers"): (
        FactFamily.STACK,
        FactKind.STACK_PENDING_TRIGGERS,
        "orderedObjectList",
    ),
    ("combat", "present"): (
        FactFamily.COMBAT,
        FactKind.COMBAT_PRESENT,
        "boolean",
    ),
    ("combat", "stage"): (
        FactFamily.COMBAT,
        FactKind.COMBAT_STAGE,
        "combatStage",
    ),
    ("combat", "attacking_players"): (
        FactFamily.COMBAT,
        FactKind.COMBAT_ATTACKING_PLAYERS,
        "playerSet",
    ),
    ("combat", "defending_players"): (
        FactFamily.COMBAT,
        FactKind.COMBAT_DEFENDING_PLAYERS,
        "playerSet",
    ),
    ("result", "ended"): (
        FactFamily.RESULT,
        FactKind.RESULT_ENDED,
        "boolean",
    ),
    ("result", "reason"): (
        FactFamily.RESULT,
        FactKind.RESULT_REASON,
        "matchEndReason",
    ),
}

_ZONE_KINDS = {
    "library": "ZONE_KIND_LIBRARY",
    "hand": "ZONE_KIND_HAND",
    "battlefield": "ZONE_KIND_BATTLEFIELD",
    "graveyard": "ZONE_KIND_GRAVEYARD",
    "stack": "ZONE_KIND_STACK",
    "exile": "ZONE_KIND_EXILE",
    "command": "ZONE_KIND_COMMAND",
    "ante": "ZONE_KIND_ANTE",
    "scheme_deck": "ZONE_KIND_SCHEME_DECK",
    "planar_deck": "ZONE_KIND_PLANAR_DECK",
    "attraction_deck": "ZONE_KIND_ATTRACTION_DECK",
}
_SCOPED_ZONES = {
    "library",
    "hand",
    "graveyard",
    "scheme_deck",
    "planar_deck",
    "attraction_deck",
}
# Only a player of a variant game has this zone, so no observation requires it.
_VARIANT_DECKS = {"scheme_deck", "planar_deck", "attraction_deck"}
_ORDERED_ZONES = {"library", "stack", *_VARIANT_DECKS}
_UNSCOPED_ZONES = set(_ZONE_KINDS) - _SCOPED_ZONES

_ENUMS = {
    "participation": {
        "playing": "PARTICIPATION_PLAYING",
        "lost": "PARTICIPATION_LOST",
        "conceded": "PARTICIPATION_CONCEDED",
        "left": "PARTICIPATION_LEFT",
    },
    "objectRole": {
        "zone_card": "OBJECT_ROLE_ZONE_CARD",
        "permanent": "OBJECT_ROLE_PERMANENT",
        "spell": "OBJECT_ROLE_SPELL",
        "stack_ability": "OBJECT_ROLE_STACK_ABILITY",
        "emblem": "OBJECT_ROLE_EMBLEM",
    },
    "zoneOrder": {
        "unordered": "ZONE_ORDER_UNORDERED",
        "bottom_to_top": "ZONE_ORDER_BOTTOM_TO_TOP",
        "top_to_bottom": "ZONE_ORDER_TOP_TO_BOTTOM",
        "cyclic": "ZONE_ORDER_CYCLIC",
    },
    "visibility": {
        "public": "VISIBILITY_PUBLIC",
        "owner_only": "VISIBILITY_OWNER_ONLY",
        "hidden": "VISIBILITY_HIDDEN",
        "top_public": "VISIBILITY_TOP_PUBLIC",
    },
    "matchEndReason": {
        "life_total": "MATCH_END_REASON_KIND_LIFE_TOTAL",
        "empty_library": "MATCH_END_REASON_KIND_EMPTY_LIBRARY",
        "concession": "MATCH_END_REASON_KIND_CONCESSION",
        "rule": "MATCH_END_REASON_KIND_RULE",
    },
    "playerResult": {
        "win": "PLAYER_RESULT_KIND_WIN",
        "loss": "PLAYER_RESULT_KIND_LOSS",
        "draw": "PLAYER_RESULT_KIND_DRAW",
    },
    "color": {
        "white": "COLOR_WHITE",
        "blue": "COLOR_BLUE",
        "black": "COLOR_BLACK",
        "red": "COLOR_RED",
        "green": "COLOR_GREEN",
    },
    "manaKind": {
        "white": "MANA_KIND_WHITE",
        "blue": "MANA_KIND_BLUE",
        "black": "MANA_KIND_BLACK",
        "red": "MANA_KIND_RED",
        "green": "MANA_KIND_GREEN",
        "colorless": "MANA_KIND_COLORLESS",
    },
    "manaExpiry": {
        "step": "MANA_EXPIRY_STEP",
        "phase": "MANA_EXPIRY_PHASE",
        "turn": "MANA_EXPIRY_TURN",
        "never": "MANA_EXPIRY_NEVER",
    },
    "phase": {
        "beginning": "PHASE_BEGINNING",
        "precombat_main": "PHASE_PRECOMBAT_MAIN",
        "combat": "PHASE_COMBAT",
        "postcombat_main": "PHASE_POSTCOMBAT_MAIN",
        "ending": "PHASE_ENDING",
    },
    "step": {
        "none": "STEP_NONE",
        "untap": "STEP_UNTAP",
        "upkeep": "STEP_UPKEEP",
        "draw": "STEP_DRAW",
        "beginning_of_combat": "STEP_BEGINNING_OF_COMBAT",
        "declare_attackers": "STEP_DECLARE_ATTACKERS",
        "declare_blockers": "STEP_DECLARE_BLOCKERS",
        "first_strike_combat_damage": "STEP_FIRST_STRIKE_COMBAT_DAMAGE",
        "combat_damage": "STEP_COMBAT_DAMAGE",
        "end_of_combat": "STEP_END_OF_COMBAT",
        "end": "STEP_END",
        "cleanup": "STEP_CLEANUP",
    },
    "combatStage": {
        "beginning": "COMBAT_STAGE_BEGINNING",
        "attackers_declared": "COMBAT_STAGE_ATTACKERS_DECLARED",
        "blockers_declared": "COMBAT_STAGE_BLOCKERS_DECLARED",
        "damage": "COMBAT_STAGE_DAMAGE",
        "complete": "COMBAT_STAGE_COMPLETE",
    },
    "actionResult": {
        "committed": "ACTION_RESULT_COMMITTED",
        "suspended": "ACTION_RESULT_SUSPENDED",
        "cancelled": "ACTION_RESULT_CANCELLED",
        "rejected": "ACTION_RESULT_REJECTED",
        "faulted": "ACTION_RESULT_FAULTED",
    },
}

_TEAM_FIELDS = {
    "members": (FactKind.TEAM_MEMBERS, "playerSet"),
    "shared_life": (FactKind.TEAM_SHARED_LIFE, "integer"),
    "participation": (FactKind.TEAM_PARTICIPATION, "participation"),
}

_MANA_FIELDS = {
    "kind": (FactKind.MANA_KIND, "manaKind"),
    "amount": (FactKind.MANA_AMOUNT, "integer"),
    "source": (FactKind.MANA_SOURCE, "object"),
    "snow": (FactKind.MANA_SNOW, "boolean"),
    "restrictions": (FactKind.MANA_RESTRICTIONS, "stringSet"),
    "riders": (FactKind.MANA_RIDERS, "stringSet"),
    "expires": (FactKind.MANA_EXPIRES, "manaExpiry"),
}
_ENUM_NAMES = {
    kind: {schema_value: source_value for source_value, schema_value in values.items()}
    for kind, values in _ENUMS.items()
}
_ZONE_NAMES = {schema_value: source_value for source_value, schema_value in _ZONE_KINDS.items()}
_PLAYER_PATHS = {kind: field for field, (kind, _) in _PLAYER_FIELDS.items()}
_OBJECT_PATHS = {
    (family, kind): field
    for field, (family, kind, _) in _OBJECT_FIELDS.items()
}
_GLOBAL_PATHS = {
    (family, kind): ".".join(path)
    for path, (family, kind, _) in _GLOBAL_FIELDS.items()
}
_IDENTIFIER_TEXT = re.compile(r"[A-Za-z_][A-Za-z0-9_]*\Z")
_PLAYER_TEXT = re.compile(r"[A-Z][A-Za-z0-9_]*\Z")
_JSON_PATH_STRING = r'"(?:[^"\\]|\\.)*"'
_COUNTER_PATH = re.compile(
    rf"(?P<subject>[A-Z][A-Za-z0-9_]*|\$[A-Za-z_][A-Za-z0-9_]*)"
    rf"\.counter\[(?P<key>{_JSON_PATH_STRING})\]\Z"
)
_TEAM_PATH = re.compile(
    rf"team\[(?P<team>{_JSON_PATH_STRING})\]\.(?P<field>[A-Za-z_][A-Za-z0-9_]*)\Z"
)
_MANA_PATH = re.compile(
    r"(?P<player>[A-Z][A-Za-z0-9_]*)\.mana\[(?P<index>[0-9]+)\]\."
    r"(?P<field>[A-Za-z_][A-Za-z0-9_]*)\Z"
)
_ACTION_PATH = re.compile(r"action\[(?P<index>[0-9]+)\]\.(?P<field>result|reason)\Z")


@dataclass(frozen=True)
class _FactSpec:
    reference: FactReference
    value_kind: str
    empty_is_presence: bool = False


def deserialize_check(
    source: bytes,
    name: str,
    limits: Limits | None = None,
    aliases: Set[str] | None = None,
) -> ComplianceExpectation:
    """Parse a paired ``.check`` fixture into the existing predicate model."""

    active_limits = limits or Limits()
    try:
        text = source.decode("utf-8")
    except UnicodeDecodeError as error:
        raise SyntaxFailure(Span(name, 1, 1, 0), "input is not UTF-8") from error
    parser = _CheckParser(lex(text, name, active_limits), active_limits, aliases)
    return parser.parse()


def deserialize_observation(
    source: bytes,
    name: str,
    limits: Limits | None = None,
) -> ComplianceObservation:
    """Parse a complete version-1 adapter observation fact stream."""

    active_limits = limits or Limits(input_bytes=8 * 1024 * 1024)
    try:
        text = source.decode("utf-8")
    except UnicodeDecodeError as error:
        raise SyntaxFailure(Span(name, 1, 1, 0), "observation is not UTF-8") from error
    fast = _deserialize_canonical_observation(text, name, active_limits)
    if fast is not None:
        return fast
    parser = _ObservationParser(lex(text, name, active_limits), active_limits, None)
    return parser.parse_observation()


def _deserialize_canonical_observation(
    text: str,
    name: str,
    limits: Limits,
) -> ComplianceObservation | None:
    """Parse the adapter's canonical one-fact-per-line form without token churn."""

    if not text.isascii() or len(text.encode()) > limits.input_bytes:
        return None
    lines = text.split("\n")
    if len(lines) < 2 or lines[0] != "observation = 1;" or lines[1] != "legal;":
        return None
    facts: dict[FactReference, TypedValue] = {}
    action_fields: dict[int, dict[str, str]] = {}
    statement_count = 2
    list_item_count = 0
    offset = len(lines[0]) + len(lines[1]) + 2
    for line_number, line in enumerate(lines[2:], start=3):
        span = Span(name, line_number, 1, offset)
        offset += len(line) + 1
        if not line:
            continue
        if line != line.strip() or not line.endswith(";"):
            return None
        path, separator, value_text = line[:-1].partition(" = ")
        if not separator or not path or not value_text:
            return None
        statement_count += 1
        if statement_count > limits.statements:
            return None
        action = _fast_action_path(path)
        if action is not None:
            index, field = action
            if field == "result":
                value = _ENUMS["actionResult"].get(value_text)
            else:
                value = _fast_string(value_text)
            if value is None:
                return None
            fields = action_fields.setdefault(index, {})
            if field in fields:
                raise SyntaxFailure(span, "duplicate action outcome fact")
            fields[field] = value
            continue
        spec = _fast_observation_spec(path)
        if spec is None:
            return None
        parsed = _fast_value(spec.value_kind, value_text)
        if parsed is None:
            return None
        value, item_count = parsed
        list_item_count += item_count
        if list_item_count > limits.list_items:
            return None
        if spec.reference in facts:
            raise SyntaxFailure(span, "duplicate observation fact")
        facts[spec.reference] = value

    eof = Token("eof", "", Span(name, len(lines), 1, len(text)))
    validator = _ObservationParser([eof], limits, None)
    validator._apply_zone_order(facts)
    validator._require_complete(facts)
    outcomes = []
    for index, fields in sorted(action_fields.items()):
        if "result" not in fields:
            raise SyntaxFailure(eof.span, f"action[{index}] omitted result")
        outcomes.append(ActionOutcome(index, fields["result"], fields.get("reason")))
    return ComplianceObservation(facts, tuple(outcomes))


def _fast_action_path(path: str) -> tuple[int, str] | None:
    match = _ACTION_PATH.fullmatch(path)
    if match is None:
        return None
    return (int(match.group("index")), match.group("field"))


def _fast_observation_spec(path: str) -> _FactSpec | None:
    # A path's typed meaning depends only on the version-1 grammar, not the
    # observation, its values, aliases, limits or source location. Bound both
    # key size and entry count; large valid identifiers still use the parser.
    if len(path) > 256:
        return _parse_observation_spec(path)
    return _cached_observation_spec(path)


@lru_cache(maxsize=4_096)
def _cached_observation_spec(path: str) -> _FactSpec | None:
    return _parse_observation_spec(path)


def _parse_observation_spec(path: str) -> _FactSpec | None:
    match = _COUNTER_PATH.fullmatch(path)
    if match is not None:
        key = _fast_string(match.group("key"))
        if key is None:
            return None
        subject = match.group("subject")
        if subject.startswith("$"):
            return _FactSpec(
                FactReference(FactFamily.OBJECT, FactKind.OBJECT_COUNTER, subject[1:], key),
                "integer",
            )
        return _FactSpec(
            FactReference(FactFamily.PLAYER, FactKind.PLAYER_COUNTER, subject, key),
            "integer",
        )

    match = _TEAM_PATH.fullmatch(path)
    if match is not None:
        team = _fast_string(match.group("team"))
        field = _TEAM_FIELDS.get(match.group("field"))
        if team is None or field is None:
            return None
        kind, value_kind = field
        return _FactSpec(FactReference(FactFamily.TEAM, kind, team), value_kind)

    match = _MANA_PATH.fullmatch(path)
    if match is not None:
        field = _MANA_FIELDS.get(match.group("field"))
        if field is None:
            return None
        kind, value_kind = field
        return _FactSpec(
            FactReference(
                FactFamily.MANA,
                kind,
                (match.group("player"), int(match.group("index"))),
            ),
            value_kind,
        )

    parts = path.split(".")
    values = tuple(parts)
    if len(parts) == 2 and parts[0].startswith("$"):
        alias = parts[0][1:]
        field = _OBJECT_FIELDS.get(parts[1])
        if _IDENTIFIER_TEXT.fullmatch(alias) is None or field is None:
            return None
        family, kind, value_kind = field
        return _FactSpec(FactReference(family, kind, alias), value_kind)
    if len(parts) == 2 and values in _GLOBAL_FIELDS:
        family, kind, value_kind = _GLOBAL_FIELDS[values]
        return _FactSpec(FactReference(family, kind), value_kind, values == ("stack", "objects"))
    if len(parts) == 2 and parts[0] == "result" and _PLAYER_TEXT.fullmatch(parts[1]):
        return _FactSpec(
            FactReference(FactFamily.RESULT, FactKind.RESULT_PLAYER, parts[1]),
            "playerResult",
        )
    if len(parts) == 2 and _PLAYER_TEXT.fullmatch(parts[0]):
        field = _PLAYER_FIELDS.get(parts[1])
        if field is not None:
            kind, value_kind = field
            return _FactSpec(FactReference(FactFamily.PLAYER, kind, parts[0]), value_kind)
    if len(parts) == 3 and _PLAYER_TEXT.fullmatch(parts[0]) and parts[1] in _SCOPED_ZONES:
        zone = ZoneReference(_ZONE_KINDS[parts[1]], parts[0])
        return _fast_zone_spec(parts[2], zone, parts[1])
    if len(parts) == 2 and parts[0] in _UNSCOPED_ZONES:
        zone = ZoneReference(_ZONE_KINDS[parts[0]])
        return _fast_zone_spec(parts[1], zone, parts[0])
    return None


def _fast_zone_spec(field: str, zone: ZoneReference, zone_name: str) -> _FactSpec | None:
    if field == "objects":
        ordering = "orderedObjectList" if zone_name in _ORDERED_ZONES else "objectList"
        return _FactSpec(FactReference(FactFamily.ZONE, FactKind.ZONE_OBJECTS, zone), ordering)
    values = {
        "order": (FactKind.ZONE_ORDER, "zoneOrder"),
        "visibility": (FactKind.ZONE_VISIBILITY, "visibility"),
        "identity_epoch": (FactKind.ZONE_IDENTITY_EPOCH, "integer"),
    }
    spec = values.get(field)
    if spec is None:
        return None
    kind, value_kind = spec
    return _FactSpec(FactReference(FactFamily.ZONE, kind, zone), value_kind)


def _fast_value(kind: str, source: str) -> tuple[TypedValue, int] | None:
    if kind == "string":
        value = _fast_string(source)
        return None if value is None else (TypedValue("string", value), 0)
    if kind == "integer":
        if re.fullmatch(r"-?[0-9]+", source) is None:
            return None
        return (TypedValue("integer", int(source)), 0)
    if kind == "boolean":
        if source not in {"true", "false"}:
            return None
        return (TypedValue("boolean", source == "true"), 0)
    if kind == "player":
        if _PLAYER_TEXT.fullmatch(source) is None:
            return None
        return (TypedValue("player", source), 0)
    if kind == "object":
        if not source.startswith("$") or _IDENTIFIER_TEXT.fullmatch(source[1:]) is None:
            return None
        return (TypedValue("object", source[1:]), 0)
    if kind == "zone":
        zone = _fast_zone(source)
        return None if zone is None else (TypedValue("zone", zone), 0)
    if kind == "matchEndReason":
        rule = re.fullmatch(r"rule\(([0-9]+)\)", source)
        if rule is not None:
            return (
                TypedValue(kind, (_ENUMS[kind]["rule"], int(rule.group(1)))),
                0,
            )
        value = _ENUMS[kind].get(source)
        return None if value is None else (TypedValue(kind, (value, None)), 0)
    if kind in _ENUMS:
        value = _ENUMS[kind].get(source)
        return None if value is None else (TypedValue(kind, value), 0)
    list_kinds = {
        "colorList": ("color", False, "color"),
        "orderedObjectList": ("object", True, None),
        "objectList": ("object", False, None),
        "orderedPlayerList": ("player", True, None),
        "playerSet": ("player", False, None),
        "orderedStringList": ("string", True, None),
        "stringSet": ("string", False, None),
    }
    list_spec = list_kinds.get(kind)
    if list_spec is None:
        return None
    item_kind, ordered, enum_kind = list_spec
    items = _fast_list(source, item_kind, enum_kind)
    if items is None:
        return None
    return (TypedValue("list", (items, ordered)), len(items))


def _fast_string(source: str) -> str | None:
    if len(source) < 2 or source[0] != '"' or source[-1] != '"':
        return None
    try:
        value = json.loads(source)
    except json.JSONDecodeError:
        return None
    return value if isinstance(value, str) else None


def _fast_zone(source: str) -> ZoneReference | None:
    parts = source.split(".")
    if len(parts) == 2 and _PLAYER_TEXT.fullmatch(parts[0]) and parts[1] in _SCOPED_ZONES:
        return ZoneReference(_ZONE_KINDS[parts[1]], parts[0])
    if len(parts) == 1 and parts[0] in _UNSCOPED_ZONES:
        return ZoneReference(_ZONE_KINDS[parts[0]])
    return None


def _fast_list(source: str, item_kind: str, enum_kind: str | None) -> tuple[TypedValue, ...] | None:
    if len(source) < 2 or source[0] != "[" or source[-1] != "]":
        return None
    inner = source[1:-1]
    if not inner:
        return ()
    parts = []
    start = 0
    quoted = False
    escaped = False
    for index, character in enumerate(inner):
        if quoted:
            if character == '"' and not escaped:
                quoted = False
            escaped = character == "\\" and not escaped
            if character != "\\":
                escaped = False
            continue
        if character == '"':
            quoted = True
        elif character == ",":
            if inner[index : index + 2] != ", ":
                return None
            parts.append(inner[start:index])
            start = index + 2
    if quoted:
        return None
    parts.append(inner[start:])
    items = []
    for part in parts:
        if item_kind == "object" and part.startswith("$") and _IDENTIFIER_TEXT.fullmatch(part[1:]):
            items.append(TypedValue("object", part[1:]))
        elif item_kind == "player" and _PLAYER_TEXT.fullmatch(part):
            items.append(TypedValue("player", part))
        elif item_kind == "string":
            value = _fast_string(part)
            if value is None:
                return None
            items.append(TypedValue("string", value))
        elif enum_kind is not None and part in _ENUMS[enum_kind]:
            items.append(TypedValue(item_kind, _ENUMS[enum_kind][part]))
        else:
            return None
    return tuple(items)


def serialize_check(expectation: ComplianceExpectation) -> bytes:
    """Render typed predicates in the canonical ``.check`` syntax."""

    result = "legal" if expectation.result is ExpectedResult.LEGAL else "illegal"
    lines = [f"{result};"]
    lines.extend(_render_predicate(predicate) for predicate in expectation.final_assertions)
    return ("\n".join(lines) + "\n").encode()


def _render_predicate(predicate: Predicate) -> str:
    if isinstance(predicate, ComparePredicate):
        if predicate.operator is not CompareOperator.EQUAL:
            raise ValueError(".check version 1 does not support inequality")
        return f"{_render_fact(predicate.fact)} = {_render_value(predicate.expected)};"
    if isinstance(predicate, PresencePredicate):
        if predicate.expected is Presence.ABSENT:
            return f"{_render_fact(predicate.fact)} = absent;"
        if predicate.expected is not Presence.EMPTY:
            raise ValueError(".check version 1 supports only absent or empty presence checks")
        if predicate.fact.kind not in {FactKind.STACK_OBJECTS, FactKind.ZONE_OBJECTS}:
            raise ValueError("empty presence requires a collection fact")
        return f"{_render_fact(predicate.fact)} = [];"
    raise ValueError(f".check version 1 cannot render {type(predicate).__name__}")


def _render_fact(reference: FactReference) -> str:
    if reference.kind in {FactKind.PLAYER_COUNTER, FactKind.OBJECT_COUNTER}:
        if not isinstance(reference.subject, str) or not isinstance(reference.key, str):
            raise ValueError("counter fact requires a subject and key")
        subject = (
            f"${reference.subject}"
            if reference.kind is FactKind.OBJECT_COUNTER
            else reference.subject
        )
        return f"{subject}.counter[{json.dumps(reference.key, ensure_ascii=False)}]"
    if reference.family is FactFamily.MANA:
        if not isinstance(reference.subject, tuple) or len(reference.subject) != 2:
            raise ValueError("mana fact requires a player and unit index")
        player, index = reference.subject
        field = next(
            (name for name, (kind, _) in _MANA_FIELDS.items() if kind is reference.kind),
            None,
        )
        if field is not None and isinstance(player, str) and isinstance(index, int) and index >= 0:
            return f"{player}.mana[{index}].{field}"
    if reference.family is FactFamily.PLAYER:
        field = _PLAYER_PATHS.get(reference.kind)
        if field is not None and isinstance(reference.subject, str):
            return f"{reference.subject}.{field}"
    if reference.family in {FactFamily.OBJECT, FactFamily.CHARACTERISTICS}:
        field = _OBJECT_PATHS.get((reference.family, reference.kind))
        if field is not None and isinstance(reference.subject, str):
            return f"${reference.subject}.{field}"
    global_path = _GLOBAL_PATHS.get((reference.family, reference.kind))
    if global_path is not None and reference.subject is None:
        return global_path
    if reference.family is FactFamily.RESULT and reference.kind is FactKind.RESULT_PLAYER:
        if isinstance(reference.subject, str):
            return f"result.{reference.subject}"
    if reference.family is FactFamily.ZONE and isinstance(reference.subject, ZoneReference):
        fields = {
            FactKind.ZONE_OBJECTS: "objects",
            FactKind.ZONE_ORDER: "order",
            FactKind.ZONE_VISIBILITY: "visibility",
            FactKind.ZONE_IDENTITY_EPOCH: "identity_epoch",
        }
        field = fields.get(reference.kind)
        if field is not None:
            return f"{_render_zone(reference.subject)}.{field}"
    raise ValueError(f".check version 1 cannot render fact {reference!r}")


def _render_value(value: TypedValue) -> str:
    if value.kind == "string":
        return json.dumps(value.value, ensure_ascii=False)
    if value.kind == "integer":
        return str(value.value)
    if value.kind == "boolean":
        return "true" if value.value else "false"
    if value.kind == "player":
        return str(value.value)
    if value.kind == "object":
        return f"${value.value}"
    if value.kind == "zone" and isinstance(value.value, ZoneReference):
        return _render_zone(value.value)
    if value.kind == "matchEndReason":
        if not isinstance(value.value, tuple) or len(value.value) != 2:
            raise ValueError("invalid match-end reason value")
        reason, rule_tag = value.value
        rendered = _render_enum(value.kind, reason)
        return rendered if rule_tag is None else f"{rendered}({rule_tag})"
    if value.kind in _ENUM_NAMES:
        return _render_enum(value.kind, value.value)
    if value.kind == "list":
        if (
            not isinstance(value.value, tuple)
            or len(value.value) != 2
            or not isinstance(value.value[0], tuple)
        ):
            raise ValueError("invalid list value")
        items = value.value[0]
        return "[" + ", ".join(_render_list_item(item) for item in items) + "]"
    raise ValueError(f".check version 1 cannot render value {value!r}")


def _render_list_item(value: TypedValue) -> str:
    if value.kind == "object":
        return f"${value.value}"
    if value.kind == "player":
        return str(value.value)
    if value.kind == "color":
        return _render_enum("color", value.value)
    if value.kind == "string":
        return json.dumps(value.value, ensure_ascii=False)
    raise ValueError(f".check version 1 cannot render list item {value!r}")


def _render_enum(kind: str, value: object) -> str:
    try:
        return _ENUM_NAMES[kind][str(value)]
    except KeyError as error:
        raise ValueError(f"unknown {kind} schema value {value!r}") from error


def _render_zone(zone: ZoneReference) -> str:
    try:
        name = _ZONE_NAMES[zone.kind]
    except KeyError as error:
        raise ValueError(f"unknown zone kind {zone.kind!r}") from error
    if name in _SCOPED_ZONES:
        if zone.player is None:
            raise ValueError(f"zone {name!r} requires a player")
        return f"{zone.player}.{name}"
    if zone.player is not None or zone.team is not None or zone.extension_key is not None:
        raise ValueError(f"zone {name!r} cannot carry a scope")
    return name


class _CheckParser:
    def __init__(
        self,
        tokens: list[Token],
        limits: Limits,
        aliases: Set[str] | None,
    ) -> None:
        self.tokens = tokens
        self.limits = limits
        self.aliases = aliases
        self.index = 0
        self.statement_count = 0
        self.list_item_count = 0

    def parse(self) -> ComplianceExpectation:
        result_token = self._word("expected legal or illegal")
        if result_token.value == "legal":
            result = ExpectedResult.LEGAL
        elif result_token.value == "illegal":
            result = ExpectedResult.ILLEGAL
        else:
            self._fail(result_token, "expected legal or illegal")
        self._symbol(";")
        self._count_statement(result_token)

        assertions = []
        seen: set[FactReference] = set()
        while self._current().kind != "eof":
            start = self._current()
            spec = self._fact_spec(self._path())
            self._symbol("=")
            absent = self._current().kind == "word" and self._current().value == "absent"
            if absent:
                self.index += 1
                expected = None
            else:
                expected = self._value(spec)
            self._symbol(";")
            self._count_statement(start)
            if spec.reference in seen:
                self._fail(start, "duplicate fact check")
            seen.add(spec.reference)
            if absent:
                assertions.append(PresencePredicate(spec.reference, Presence.ABSENT))
            elif spec.empty_is_presence and expected == TypedValue("list", ((), True)):
                assertions.append(PresencePredicate(spec.reference, Presence.EMPTY))
            else:
                assertions.append(
                    ComparePredicate(spec.reference, CompareOperator.EQUAL, expected)
                )

        if result is ExpectedResult.ILLEGAL and assertions:
            self._fail(result_token, "illegal expectation cannot contain assertions")
        if result is ExpectedResult.LEGAL and not assertions:
            self._fail(result_token, "legal expectation requires at least one assertion")
        return ComplianceExpectation(result, tuple(assertions))

    def _path(self) -> tuple[Token, ...]:
        parts = [self._name("expected a fact path")]
        while self._accept(".") is not None:
            parts.append(self._word("expected a path component after '.'"))
        if self._accept("[") is not None:
            if len(parts) == 2 and parts[1].value == "mana":
                parts.append(self._current())
                self.index += 1
                self._symbol("]")
                self._symbol(".")
                parts.append(self._word("expected a mana fact"))
            else:
                parts.append(self._string("expected a quoted fact key"))
                self._symbol("]")
        return tuple(parts)

    def _mana_fact_spec(self, player: Token, index: Token, field: Token) -> _FactSpec:
        self._player(first=player)
        if index.kind != "integer" or int(index.value) < 0:
            self._fail(index, "expected a nonnegative mana unit index")
        entry = _MANA_FIELDS.get(str(field.value))
        if entry is None:
            self._fail(field, f"unknown mana fact {field.value!r}")
        kind, value_kind = entry
        return _FactSpec(
            FactReference(FactFamily.MANA, kind, (str(player.value), int(index.value))),
            value_kind,
        )

    def _fact_spec(self, parts: tuple[Token, ...]) -> _FactSpec:
        values = tuple(str(part.value) for part in parts)
        first = parts[0]
        if len(parts) == 4 and values[1] == "mana":
            return self._mana_fact_spec(first, parts[2], parts[3])
        if len(parts) == 3 and values[1] == "counter" and parts[2].kind == "string":
            if first.kind == "alias":
                family = FactFamily.OBJECT
                kind = FactKind.OBJECT_COUNTER
                subject = self._alias(first)
            else:
                family = FactFamily.PLAYER
                kind = FactKind.PLAYER_COUNTER
                subject = str(self._player(first=first).value)
            return _FactSpec(
                FactReference(family, kind, subject, values[2]),
                "integer",
            )
        if first.kind == "alias" and len(parts) == 2:
            alias = self._alias(first)
            field = _OBJECT_FIELDS.get(values[1])
            if field is None:
                self._fail(parts[1], f"unknown object fact {values[1]!r}")
            family, kind, value_kind = field
            return _FactSpec(FactReference(family, kind, alias), value_kind)

        if len(parts) == 2 and values in _GLOBAL_FIELDS:
            family, kind, value_kind = _GLOBAL_FIELDS[values]
            return _FactSpec(
                FactReference(family, kind),
                value_kind,
                values == ("stack", "objects"),
            )

        if len(parts) == 2 and values[0] == "result":
            self._player(first=parts[1])
            return _FactSpec(
                FactReference(FactFamily.RESULT, FactKind.RESULT_PLAYER, values[1]),
                "playerResult",
            )

        if len(parts) == 2 and values[1] in _PLAYER_FIELDS:
            self._player(first=first)
            kind, value_kind = _PLAYER_FIELDS[values[1]]
            return _FactSpec(
                FactReference(FactFamily.PLAYER, kind, values[0]),
                value_kind,
            )

        if len(parts) == 3 and values[1] in _SCOPED_ZONES:
            self._player(first=first)
            zone = ZoneReference(_ZONE_KINDS[values[1]], values[0])
            return self._zone_fact(parts[2], zone, values[1])

        if len(parts) == 2 and values[0] in _UNSCOPED_ZONES:
            zone = ZoneReference(_ZONE_KINDS[values[0]])
            return self._zone_fact(parts[1], zone, values[0])

        self._fail(first, f"unknown fact path {'.'.join(values)!r}")

    def _zone_fact(self, field: Token, zone: ZoneReference, zone_name: str) -> _FactSpec:
        if field.value == "objects":
            ordering = "orderedObjectList" if zone_name in _ORDERED_ZONES else "objectList"
            return _FactSpec(
                FactReference(FactFamily.ZONE, FactKind.ZONE_OBJECTS, zone),
                ordering,
            )
        if field.value == "order":
            return _FactSpec(
                FactReference(FactFamily.ZONE, FactKind.ZONE_ORDER, zone),
                "zoneOrder",
            )
        if field.value == "visibility":
            return _FactSpec(
                FactReference(FactFamily.ZONE, FactKind.ZONE_VISIBILITY, zone),
                "visibility",
            )
        if field.value == "identity_epoch":
            return _FactSpec(
                FactReference(FactFamily.ZONE, FactKind.ZONE_IDENTITY_EPOCH, zone),
                "integer",
            )
        self._fail(field, f"unknown zone fact {field.value!r}")

    def _value(self, spec: _FactSpec) -> TypedValue:
        kind = spec.value_kind
        token = self._current()
        if kind == "string":
            return TypedValue("string", self._string("expected a string").value)
        if kind == "integer":
            if token.kind != "integer":
                self._fail(token, "expected an integer")
            self.index += 1
            return TypedValue("integer", token.value)
        if kind == "boolean":
            word = self._word("expected true or false")
            if word.value not in {"true", "false"}:
                self._fail(word, "expected true or false")
            return TypedValue("boolean", word.value == "true")
        if kind == "player":
            return TypedValue("player", self._player().value)
        if kind == "object":
            return TypedValue("object", self._alias(self._name("expected an object alias")))
        if kind == "zone":
            return TypedValue("zone", self._zone_value())
        if kind == "matchEndReason":
            reason = self._enum_value(kind)
            rule_tag = None
            if reason == "MATCH_END_REASON_KIND_RULE":
                self._symbol("(")
                token = self._current()
                if token.kind != "integer" or int(token.value) < 0:
                    self._fail(token, "expected a nonnegative rule tag")
                rule_tag = int(token.value)
                self.index += 1
                self._symbol(")")
            return TypedValue(kind, (reason, rule_tag))
        if kind in _ENUMS:
            return TypedValue(kind, self._enum_value(kind))
        if kind == "colorList":
            return self._list("color", False, "color")
        if kind == "orderedObjectList":
            return self._list("object", True, None)
        if kind == "objectList":
            return self._list("object", False, None)
        if kind == "orderedPlayerList":
            return self._list("player", True, None)
        if kind == "playerSet":
            return self._list("player", False, None)
        if kind == "orderedStringList":
            return self._list("string", True, None)
        if kind == "stringSet":
            return self._list("string", False, None)
        self._fail(token, f"unsupported value type {kind!r}")

    def _list(self, item_kind: str, ordered: bool, enum_kind: str | None) -> TypedValue:
        self._symbol("[")
        items = []
        if self._accept("]") is None:
            while True:
                item = self._list_item(item_kind, enum_kind)
                items.append(item)
                self.list_item_count += 1
                if self.list_item_count > self.limits.list_items:
                    self._fail(self._current(), "list item count exceeds the limit")
                if self._accept("]") is not None:
                    break
                self._symbol(",")
        return TypedValue("list", (tuple(items), ordered))

    def _list_item(self, item_kind: str, enum_kind: str | None) -> TypedValue:
        if item_kind == "object":
            return TypedValue("object", self._alias(self._name("expected an object alias")))
        if item_kind == "player":
            return TypedValue("player", self._player().value)
        if item_kind == "string":
            return TypedValue("string", self._string("expected a string").value)
        if enum_kind is not None:
            return TypedValue(item_kind, self._enum_value(enum_kind))
        return TypedValue(item_kind, self._word("expected a list value").value)

    def _zone_value(self) -> ZoneReference:
        first = self._word("expected a zone")
        if self._accept(".") is not None:
            player = self._player(first=first).value
            zone = self._word("expected a player-scoped zone")
            if zone.value not in _SCOPED_ZONES:
                self._fail(zone, f"zone {zone.value!r} is not player-scoped")
            return ZoneReference(_ZONE_KINDS[str(zone.value)], str(player))
        if first.value not in _UNSCOPED_ZONES:
            self._fail(first, f"zone {first.value!r} requires a player")
        return ZoneReference(_ZONE_KINDS[str(first.value)])

    def _enum_value(self, kind: str) -> str:
        token = self._word(f"expected a {kind} value")
        values = _ENUMS[kind]
        try:
            return values[str(token.value)]
        except KeyError:
            self._fail(token, f"unknown {kind} value {token.value!r}")

    def _alias(self, token: Token) -> str:
        if token.kind != "alias":
            self._fail(token, "expected an object alias")
        value = str(token.value)[1:]
        generated = re.fullmatch(
            r"(?:created_token|created_emblem|created_conjured|created_ability|materialized_component)_[1-9][0-9]*", value
        ) is not None
        if self.aliases is not None and value not in self.aliases and not generated:
            self._fail(token, f"unknown object alias ${value}")
        return value

    def _player(self, first: Token | None = None) -> Token:
        token = first or self._word("expected a player label")
        if token.kind != "word" or not str(token.value)[0].isupper():
            self._fail(token, "player label must start with an uppercase letter")
        return token

    def _count_statement(self, token: Token) -> None:
        self.statement_count += 1
        if self.statement_count > self.limits.statements:
            self._fail(token, "statement count exceeds the limit")

    def _current(self) -> Token:
        return self.tokens[self.index]

    def _accept(self, value: str) -> Token | None:
        if self._current().value != value:
            return None
        token = self._current()
        self.index += 1
        return token

    def _symbol(self, value: str) -> Token:
        token = self._accept(value)
        if token is None:
            self._fail(self._current(), f"expected {value!r}")
        return token

    def _word(self, reason: str) -> Token:
        token = self._current()
        if token.kind != "word":
            self._fail(token, reason)
        self.index += 1
        return token

    def _name(self, reason: str) -> Token:
        token = self._current()
        if token.kind not in {"word", "alias"}:
            self._fail(token, reason)
        self.index += 1
        return token

    def _string(self, reason: str) -> Token:
        token = self._current()
        if token.kind != "string":
            self._fail(token, reason)
        self.index += 1
        return token

    @staticmethod
    def _fail(token: Token, reason: str):
        raise SyntaxFailure(token.span, reason)


class _ObservationParser(_CheckParser):
    def parse_observation(self) -> ComplianceObservation:
        header = self._word("expected observation header")
        if header.value != "observation":
            self._fail(header, "expected observation header")
        self._symbol("=")
        version = self._current()
        if version.kind != "integer" or version.value != 1:
            self._fail(version, "unsupported observation version")
        self.index += 1
        self._symbol(";")
        self._count_statement(header)

        result = self._word("expected legal observation result")
        if result.value != "legal":
            self._fail(result, "adapter observation must be legal")
        self._symbol(";")
        self._count_statement(result)

        facts: dict[FactReference, TypedValue] = {}
        action_fields: dict[int, dict[str, str]] = {}
        while self._current().kind != "eof":
            start = self._current()
            path = self._assignment_path()
            self._symbol("=")
            action = self._action_path(path)
            if action is not None:
                index, field = action
                if field == "result":
                    value = self._enum_value("actionResult")
                else:
                    value = str(self._string("expected an action reason string").value)
                fields = action_fields.setdefault(index, {})
                if field in fields:
                    self._fail(start, "duplicate action outcome fact")
                fields[field] = value
            else:
                spec = self._observation_fact_spec(path)
                value = self._value(spec)
                if spec.reference in facts:
                    self._fail(start, "duplicate observation fact")
                facts[spec.reference] = value
            self._symbol(";")
            self._count_statement(start)

        self._apply_zone_order(facts)
        self._require_complete(facts)
        outcomes = []
        for index, fields in sorted(action_fields.items()):
            if "result" not in fields:
                self._fail(self._current(), f"action[{index}] omitted result")
            outcomes.append(ActionOutcome(index, fields["result"], fields.get("reason")))
        return ComplianceObservation(facts, tuple(outcomes))

    def _assignment_path(self) -> tuple[Token, ...]:
        tokens = []
        while self._current().value != "=":
            token = self._current()
            if token.kind == "eof" or token.value == ";":
                self._fail(token, "observation fact requires '='")
            tokens.append(token)
            self.index += 1
        if not tokens:
            self._fail(self._current(), "expected an observation fact path")
        return tuple(tokens)

    def _observation_fact_spec(self, path: tuple[Token, ...]) -> _FactSpec:
        if (
            len(path) == 6
            and path[1].value == "."
            and path[2].value == "counter"
            and path[3].value == "["
            and path[4].kind == "string"
            and path[5].value == "]"
        ):
            if path[0].kind == "alias":
                family = FactFamily.OBJECT
                kind = FactKind.OBJECT_COUNTER
                subject = self._alias(path[0])
            else:
                family = FactFamily.PLAYER
                kind = FactKind.PLAYER_COUNTER
                subject = str(self._player(first=path[0]).value)
            return _FactSpec(
                FactReference(family, kind, subject, str(path[4].value)),
                "integer",
            )
        if (
            len(path) == 6
            and path[0].value == "team"
            and path[1].value == "["
            and path[2].kind == "string"
            and path[3].value == "]"
            and path[4].value == "."
            and path[5].kind == "word"
        ):
            field = _TEAM_FIELDS.get(str(path[5].value))
            if field is None:
                self._fail(path[5], f"unknown team fact {path[5].value!r}")
            kind, value_kind = field
            return _FactSpec(
                FactReference(FactFamily.TEAM, kind, str(path[2].value)),
                value_kind,
            )
        if (
            len(path) == 8
            and path[0].kind == "word"
            and path[1].value == "."
            and path[2].value == "mana"
            and path[3].value == "["
            and path[4].kind == "integer"
            and path[5].value == "]"
            and path[6].value == "."
            and path[7].kind == "word"
        ):
            return self._mana_fact_spec(path[0], path[4], path[7])
        parts = self._plain_path(path)
        return self._fact_spec(parts)

    def _plain_path(self, path: tuple[Token, ...]) -> tuple[Token, ...]:
        parts = []
        for index, token in enumerate(path):
            if index % 2 == 0:
                if token.kind not in {"word", "alias"}:
                    self._fail(token, "expected a fact path component")
                parts.append(token)
            elif token.value != ".":
                self._fail(token, "expected '.' between fact path components")
        if len(path) % 2 == 0:
            self._fail(path[-1], "fact path cannot end with '.'")
        return tuple(parts)

    def _action_path(self, path: tuple[Token, ...]) -> tuple[int, str] | None:
        if path[0].value != "action":
            return None
        if not (
            len(path) == 6
            and path[1].value == "["
            and path[2].kind == "integer"
            and int(path[2].value) >= 0
            and path[3].value == "]"
            and path[4].value == "."
            and path[5].value in {"result", "reason"}
        ):
            self._fail(path[0], "invalid action outcome path")
        return (int(path[2].value), str(path[5].value))

    def _apply_zone_order(self, facts: dict[FactReference, TypedValue]) -> None:
        for reference, value in tuple(facts.items()):
            if reference.family is not FactFamily.ZONE or reference.kind is not FactKind.ZONE_OBJECTS:
                continue
            order = facts.get(
                FactReference(FactFamily.ZONE, FactKind.ZONE_ORDER, reference.subject)
            )
            if order is None:
                self._fail(self._current(), f"zone {reference.subject!r} omitted order")
            items, _ = value.value
            facts[reference] = TypedValue(
                "list",
                (
                    items,
                    order.value in {"ZONE_ORDER_BOTTOM_TO_TOP", "ZONE_ORDER_TOP_TO_BOTTOM"},
                ),
            )

    def _require_complete(self, facts: dict[FactReference, TypedValue]) -> None:
        required = (
            (FactFamily.TOPOLOGY, FactKind.TOPOLOGY_PLAYERS),
            (FactFamily.TOPOLOGY, FactKind.TOPOLOGY_TURN_ORDER),
            (FactFamily.TOPOLOGY, FactKind.TOPOLOGY_TEAMS),
            (FactFamily.TURN, FactKind.TURN_NUMBER),
            (FactFamily.TURN, FactKind.TURN_PHASE),
            (FactFamily.TURN, FactKind.TURN_STEP),
            (FactFamily.TURN, FactKind.TURN_CLEANUP_ITERATION),
            (FactFamily.TURN, FactKind.TURN_UPCOMING_PLAYERS),
            (FactFamily.PRIORITY, FactKind.PRIORITY_PASSED),
            (FactFamily.PRIORITY, FactKind.PRIORITY_AVAILABLE),
            (FactFamily.STACK, FactKind.STACK_OBJECTS),
            (FactFamily.STACK, FactKind.STACK_PENDING_TRIGGERS),
            (FactFamily.COMBAT, FactKind.COMBAT_PRESENT),
            (FactFamily.COMBAT, FactKind.COMBAT_ATTACKING_PLAYERS),
            (FactFamily.COMBAT, FactKind.COMBAT_DEFENDING_PLAYERS),
            (FactFamily.RESULT, FactKind.RESULT_ENDED),
        )
        for family, kind in required:
            if FactReference(family, kind) not in facts:
                self._fail(self._current(), f"complete observation omitted {family.value}.{kind.name.lower()}")

        players = facts[FactReference(FactFamily.TOPOLOGY, FactKind.TOPOLOGY_PLAYERS)]
        player_items = players.value[0]
        player_kinds = (
            FactKind.PLAYER_LIFE,
            FactKind.PLAYER_PARTICIPATION,
            FactKind.PLAYER_DECISION_AUTHORITY,
            FactKind.PLAYER_OUTSIDE_GAME,
            FactKind.PLAYER_LANDS_PLAYED,
            FactKind.PLAYER_CARDS_DRAWN,
            FactKind.PLAYER_SPELLS_CAST,
            FactKind.PLAYER_ATTACKS_DECLARED,
        )
        for item in player_items:
            for kind in player_kinds:
                reference = FactReference(FactFamily.PLAYER, kind, str(item.value))
                if reference not in facts:
                    self._fail(self._current(), f"complete observation omitted {item.value}.{kind.name.lower()}")

        teams = facts[FactReference(FactFamily.TOPOLOGY, FactKind.TOPOLOGY_TEAMS)]
        for item in teams.value[0]:
            for kind in (FactKind.TEAM_MEMBERS, FactKind.TEAM_PARTICIPATION):
                reference = FactReference(FactFamily.TEAM, kind, str(item.value))
                if reference not in facts:
                    self._fail(
                        self._current(),
                        f"complete observation omitted team[{item.value!r}].{kind.name.lower()}",
                    )

        zones = {
            reference.subject
            for reference in facts
            if reference.family is FactFamily.ZONE and reference.kind is FactKind.ZONE_ORDER
        }
        required_zones = {
            ZoneReference(_ZONE_KINDS[zone], str(item.value))
            for item in player_items
            for zone in _SCOPED_ZONES - _VARIANT_DECKS
        }
        required_zones.update(
            ZoneReference(_ZONE_KINDS[zone]) for zone in _UNSCOPED_ZONES
        )
        missing_zones = required_zones - zones
        if missing_zones:
            self._fail(
                self._current(),
                f"complete observation omitted zone {sorted(map(repr, missing_zones))[0]}",
            )
        for zone in zones:
            for kind in (FactKind.ZONE_VISIBILITY, FactKind.ZONE_IDENTITY_EPOCH):
                if FactReference(FactFamily.ZONE, kind, zone) not in facts:
                    self._fail(self._current(), f"complete observation omitted {zone!r}.{kind.name.lower()}")
            if (
                isinstance(zone, ZoneReference)
                and zone.kind != _ZONE_KINDS["stack"]
                and FactReference(FactFamily.ZONE, FactKind.ZONE_OBJECTS, zone) not in facts
            ):
                self._fail(self._current(), f"complete observation omitted {zone!r}.objects")

        object_aliases = set()
        for reference, value in facts.items():
            if reference.kind not in {FactKind.ZONE_OBJECTS, FactKind.STACK_OBJECTS}:
                continue
            object_aliases.update(str(item.value) for item in value.value[0])
        object_kinds = (
            FactKind.OBJECT_OWNER,
            FactKind.OBJECT_ZONE,
            FactKind.OBJECT_ROLE,
            FactKind.OBJECT_TAPPED,
            FactKind.OBJECT_PHASED_OUT,
            FactKind.OBJECT_CONTROLLED_SINCE,
            FactKind.OBJECT_DAMAGE,
            FactKind.OBJECT_COMPONENTS,
        )
        for alias in object_aliases:
            for kind in object_kinds:
                if FactReference(FactFamily.OBJECT, kind, alias) not in facts:
                    self._fail(self._current(), f"complete observation omitted ${alias}.{kind.name.lower()}")

        mana_units = {
            reference.subject
            for reference in facts
            if reference.family is FactFamily.MANA
        }
        for subject in mana_units:
            for kind in (
                FactKind.MANA_KIND,
                FactKind.MANA_AMOUNT,
                FactKind.MANA_SNOW,
                FactKind.MANA_RESTRICTIONS,
                FactKind.MANA_RIDERS,
                FactKind.MANA_EXPIRES,
            ):
                if FactReference(FactFamily.MANA, kind, subject) not in facts:
                    self._fail(self._current(), f"complete observation omitted mana fact {kind.name.lower()}")
