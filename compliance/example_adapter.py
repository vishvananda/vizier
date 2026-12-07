#!/usr/bin/env python3
"""Independent reference adapter for the named portability seed suite."""

from __future__ import annotations

from dataclasses import dataclass, field
import json
from pathlib import Path
import sys
import tomllib


ROOT = Path(__file__).resolve().parent
sys.path.insert(0, str(ROOT / "runner"))

from mtg_compliance.oracle_materialize import published_oracle_ids
from mtg_compliance.protocol import ProtocolError, read_case, write_ready, write_result
from mtg_compliance.syntax import Document, Statement, SyntaxFailure, parse_document


METADATA = {
    "protocol": 2,
    "grammar_versions": [3, 5],
    "default_profiles": ["isolated_action_v3"],
    "rules_release": "mcr-2026-08-07",
    "oracle_release": "oracle-2026-08-22",
    "capabilities": ["fixture_v1", "observation_text_v1", "portability_seed_v1", "oracle_id_v1"],
    "batch": True,
    "engine": "compliance-example-adapter",
}

LANDS = {"Plains", "Island", "Swamp", "Mountain", "Forest"}
COLORS = ("white", "blue", "black", "red", "green")
CATALOG = tomllib.loads((ROOT / "catalog/oracle.conf").read_text(encoding="utf-8"))
ORACLE_NAMES = {row["oracle_id"]: row["name"] for row in CATALOG["cards"]}
PUBLISHED_ORACLE_IDS = published_oracle_ids(ROOT)


@dataclass
class Definition:
    name: str
    card_types: tuple[str, ...] = ()
    power: int | None = None
    toughness: int | None = None
    colors: tuple[str, ...] = ()
    ability: tuple[str | int, ...] = ()


PRINTED_CARDS = {
    **{name: Definition(name, ("land",)) for name in LANDS},
    "Grizzly Bears": Definition("Grizzly Bears", ("creature",), 2, 2, ("green",)),
    "Grizzled Outrider": Definition("Grizzled Outrider", ("creature",), 5, 5, ("green",)),
    "Transguild Courier": Definition("Transguild Courier", ("artifact", "creature"), 3, 3, COLORS),
    "Alchor's Tomb": Definition("Alchor's Tomb", ("artifact",), ability=("activate", "set_color")),
    "Lightning Bolt": Definition("Lightning Bolt", ("instant",), ability=("spell", "damage", 3)),
    "Stream of Life": Definition("Stream of Life", ("sorcery",), ability=("spell", "gain_life", "chosen_x")),
    "Counterspell": Definition("Counterspell", ("instant",), ability=("spell", "counter_target_spell")),
    "Time Walk": Definition("Time Walk", ("sorcery",), ability=("spell", "grant_extra_turn", "source_controller")),
}


@dataclass
class ObjectState:
    alias: str
    name: str
    owner: str
    controller: str | None
    zone: str
    card_types: tuple[str, ...] = ()
    power: int | None = None
    toughness: int | None = None
    colors: tuple[str, ...] = ()
    damage: int = 0
    tapped: bool = False


@dataclass
class SeedState:
    definitions: dict[str, Definition]
    players: dict[str, int] = field(default_factory=lambda: {"A": 20, "B": 20})
    objects: dict[str, ObjectState] = field(default_factory=dict)
    stack: list[str] = field(default_factory=list)
    pending_blockers: dict[str, list[str]] = field(default_factory=dict)
    upcoming_players: list[str] = field(default_factory=list)
    spells_cast: dict[str, int] = field(default_factory=dict)
    action_count: int = 0
    pending_color: tuple[str, str] | None = None


class UnsupportedFixture(ValueError):
    pass


def words(statement: Statement) -> list[str | int]:
    return [token.value for token in statement.head]


def block(document: Document, name: str, optional: bool = False) -> Statement | None:
    for statement in document.statements:
        if words(statement) == [name] and statement.children is not None:
            return statement
    if optional:
        return None
    raise UnsupportedFixture(f"fixture has no {name} block")


def assignment(children: tuple[Statement, ...] | None, name: str, default=None):
    for child in children or ():
        value = words(child)
        if len(value) == 3 and value[:2] == [name, "="]:
            return value[2]
    return default


def list_value(value: list[str | int]) -> tuple[str, ...]:
    return tuple(str(item) for item in value if item not in {"[", "]", ","})


def definitions(document: Document) -> dict[str, Definition]:
    result: dict[str, Definition] = {}
    definitions_block = block(document, "definitions", optional=True)
    for card in () if definitions_block is None else definitions_block.children or ():
        head = words(card)
        if len(head) != 2 or head[0] != "card" or not str(head[1]).startswith("@"):
            raise UnsupportedFixture(f"unsupported definition {head!r}")
        fields = {str(words(child)[0]): child for child in card.children or () if words(child)}
        name = assignment(card.children, "name")
        if not isinstance(name, str):
            raise UnsupportedFixture("local card needs a name")
        ability_block = fields.get("abilities")
        abilities = () if ability_block is None else ability_block.children or ()
        if len(abilities) > 1:
            raise UnsupportedFixture("portability model supports one ability per local card")
        result[str(head[1]).removeprefix("@")] = Definition(
            name=name,
            card_types=list_value(words(fields["types"])[2:]) if "types" in fields else (),
            power=assignment(card.children, "power"),
            toughness=assignment(card.children, "toughness"),
            colors=list_value(words(fields["colors"])[2:]) if "colors" in fields else (),
            ability=tuple(words(abilities[0])) if abilities else (),
        )
    return result


def card_reference(head: list[str | int], start: int, local: dict[str, Definition]) -> tuple[Definition, int]:
    source = str(head[start])
    if source == "oracle":
        oracle_id = str(head[start + 1])
        if oracle_id not in PUBLISHED_ORACLE_IDS:
            raise ValueError(f"Oracle ID {oracle_id} is absent from the pinned fixture catalog")
        definition = PRINTED_CARDS.get(ORACLE_NAMES.get(oracle_id, ""))
        if definition is None:
            raise UnsupportedFixture(f"no prebuilt card for Oracle ID {oracle_id}")
        return definition, start + 2
    if source.startswith("@"):
        return local[source[1:]], start + 1
    return PRINTED_CARDS.get(source, Definition(source)), start + 1


def initial_state(document: Document, local: dict[str, Definition]) -> SeedState:
    result = SeedState(local)
    state_block = block(document, "state")
    assert state_block is not None
    for statement in state_block.children or ():
        head = words(statement)
        if head[:1] == ["player"] and len(head) == 2:
            result.players[str(head[1])] = int(assignment(statement.children, "life", 20))
        elif head[:1] == ["mana"]:
            continue
        elif head[:1] == ["card"]:
            definition, after = card_reference(head, 1, local)
            if len(head) != after + 2 or head[after] != "as":
                raise UnsupportedFixture(f"card declaration needs an alias: {head!r}")
            object_alias = alias(head[after + 1])
            owner = str(assignment(statement.children, "owner", "A"))
            controller = str(assignment(statement.children, "controller", owner))
            zone = str(assignment(statement.children, "zone", "battlefield"))
            result.objects[object_alias] = ObjectState(
                object_alias,
                definition.name,
                owner,
                controller if zone == "battlefield" else None,
                zone,
                definition.card_types,
                definition.power,
                definition.toughness,
                definition.colors,
                tapped=assignment(statement.children, "tapped", "false") == "true",
            )
        else:
            raise UnsupportedFixture(f"unsupported initial state {head!r}")
    return result


def alias(value: str | int) -> str:
    return str(value).removeprefix("$")


def execute(document: Document) -> tuple[int, bytes]:
    local = definitions(document)
    state = initial_state(document, local)
    actions = block(document, "actions")
    assert actions is not None
    action_statements = actions.children or ()
    for statement in action_statements:
        head = words(statement)
        if head in (["checkpoint"], ["assert_replay"], ["A", "pass", "priority"]):
            continue
        if len(head) >= 2 and head[1] == "cast":
            result = cast(state, statement)
            if result is not None:
                return result
        elif len(head) >= 2 and head[1] == "attack":
            continue
        elif len(head) >= 2 and head[1] == "block":
            declare_blockers(state, head)
        elif len(head) >= 3 and head[1:3] == ["assign", "combat_damage"]:
            assign_combat_damage(state, head)
        elif len(head) >= 2 and head[1] == "activate":
            activate(state, statement)
        elif len(head) >= 2 and head[1] == "choose":
            resolve_color(state, head)
        else:
            raise UnsupportedFixture(f"unsupported portability action {head!r}")
    state.action_count = len(action_statements)
    return (0, observation(state))


def cast(state: SeedState, statement: Statement) -> tuple[int, bytes] | None:
    head = words(statement)
    actor = str(head[0])
    definition, _ = card_reference(head, 2, state.definitions)
    if "land" in definition.card_types:
        return (1, b"lands are played, not cast\n")
    state.spells_cast[actor] = state.spells_cast.get(actor, 0) + 1
    try:
        cast_alias = alias(head[head.index("as") + 1])
    except (ValueError, IndexError) as error:
        raise UnsupportedFixture("cast action needs an alias") from error
    ability = definition.ability
    if not ability or ability[0] != "spell":
        raise UnsupportedFixture(f"unsupported portability spell {definition.name!r}")
    spell = ObjectState(cast_alias, definition.name, actor, None, "stack")
    state.objects[cast_alias] = spell
    state.stack.append(cast_alias)
    operation = str(ability[1])
    if "hold" in head:
        return None
    if operation == "damage":
        target = str(head[head.index("targeting") + 1])
        state.players[target] -= int(ability[2])
    elif operation == "gain_life" and ability[2:] == ("chosen_x",):
        target = choice_target(statement)
        state.players[target] += choice_x(statement)
    elif operation == "set_color":
        target = state.objects[alias(head[head.index("targeting") + 1])]
        target.colors = (str(ability[2]),)
    elif operation == "counter_target_spell":
        target = alias(head[head.index("targeting") + 1])
        move_to_graveyard(state, target)
    elif operation == "grant_extra_turn" and ability[2:] == ("source_controller",):
        state.upcoming_players.append(actor)
    else:
        raise UnsupportedFixture(f"unsupported portability ability {ability!r}")
    move_to_graveyard(state, cast_alias)
    state.stack.clear()
    return None


def activate(state: SeedState, statement: Statement) -> None:
    head = words(statement)
    source = state.objects[alias(head[2])]
    definition = PRINTED_CARDS.get(source.name)
    if definition is None or definition.ability != ("activate", "set_color"):
        raise UnsupportedFixture(f"unsupported portability activation {head!r}")
    if head[3:6] != ["ability", "printed", 1] or source.tapped or source.controller != head[0]:
        raise UnsupportedFixture(f"unsupported color activation {head!r}")
    target = state.objects[alias(choice_target(statement))]
    if target.controller != head[0] or target.zone != "battlefield":
        raise UnsupportedFixture(f"color activation needs a controlled permanent: {head!r}")
    source.tapped = True
    state.pending_color = (source.alias, target.alias)


def resolve_color(state: SeedState, head: list[str | int]) -> None:
    selection = head[-1]
    if (state.pending_color is None or head[2:4] != ["for", "$" + state.pending_color[0]]
            or head[4:7] != ["choice", 0, "="]
            or type(selection) is not int or not 1 <= selection <= len(COLORS)):
        raise UnsupportedFixture(f"unsupported portability choice {head!r}")
    state.objects[state.pending_color[1]].colors = (COLORS[selection - 1],)
    state.pending_color = None


def choice_target(statement: Statement) -> str:
    for child in statement.children or ():
        value = words(child)
        if value[:3] == ["target_group", 1, "="]:
            targets = list_value(value[3:])
            if len(targets) == 1:
                return targets[0]
    raise UnsupportedFixture("chosen-X seed needs one target")


def choice_x(statement: Statement) -> int:
    for child in statement.children or ():
        value = words(child)
        if len(value) == 4 and value[:3] == ["variable", "x", "="]:
            return int(value[3])
    raise UnsupportedFixture("chosen-X seed needs a value for X")


def declare_blockers(state: SeedState, head: list[str | int]) -> None:
    values = head[head.index("[") + 1 : head.index("]")]
    for index in range(0, len(values), 4):
        blocker, arrow, attacker = values[index : index + 3]
        if arrow != "->":
            raise UnsupportedFixture("invalid blocker mapping")
        state.pending_blockers.setdefault(alias(attacker), []).append(alias(blocker))


def assign_combat_damage(state: SeedState, head: list[str | int]) -> None:
    attacker = alias(head[head.index("from") + 1])
    values = head[head.index("[") + 1 : head.index("]")]
    for index in range(0, len(values), 4):
        target, colon, amount = values[index : index + 3]
        if colon != ":":
            raise UnsupportedFixture("invalid combat damage division")
        state.objects[alias(target)].damage += int(amount)
    for blocker in state.pending_blockers.get(attacker, []):
        state.objects[attacker].damage += state.objects[blocker].power or 0
    for card in state.objects.values():
        if card.toughness is not None and card.damage >= card.toughness:
            card.zone = "graveyard"
            card.controller = None


def move_to_graveyard(state: SeedState, object_alias: str) -> None:
    card = state.objects[object_alias]
    card.zone = "graveyard"
    card.controller = None
    if object_alias in state.stack:
        state.stack.remove(object_alias)


def observation(state: SeedState) -> bytes:
    players = sorted(state.players)
    teams = [f"team_{player}" for player in players]
    lines = [
        "observation = 1;",
        "legal;",
        "",
        f"topology.players = {word_list(players)};",
        f"topology.turn_order = {word_list(players)};",
        f"topology.teams = {string_list(teams)};",
        "",
    ]
    for player in players:
        lines.extend(
            [
                f"{player}.life = {state.players[player]};",
                f"{player}.participation = playing;",
                f"{player}.decision_authority = {player};",
                f"{player}.outside_game = [];",
                f"{player}.lands_played = 0;",
                f"{player}.cards_drawn = 0;",
                f"{player}.spells_cast = {state.spells_cast.get(player, 0)};",
                f"{player}.attacks_declared = 0;",
                "",
            ]
        )
    for player, team in zip(players, teams, strict=True):
        lines.extend(
            [
                f"team[{json.dumps(team)}].members = [{player}];",
                f"team[{json.dumps(team)}].participation = playing;",
                "",
            ]
        )
    render_zones(lines, state, players)
    for card in sorted(state.objects.values(), key=lambda card: card.alias):
        render_object(lines, card)
    lines.extend(
        [
            "turn.number = 1;",
            "turn.active_player = B;",
            "turn.phase = precombat_main;",
            "turn.step = none;",
            "turn.cleanup_iteration = 0;",
            f"turn.upcoming_players = {word_list(state.upcoming_players)};",
            "priority.holder = B;",
            "priority.passed = [];",
            "priority.available = true;",
            f"stack.objects = {object_list(state.stack)};",
            "stack.pending_triggers = [];",
            "combat.present = false;",
            "combat.attacking_players = [];",
            "combat.defending_players = [];",
            "",
            "result.ended = false;",
            "",
        ]
    )
    lines.extend(f"action[{index}].result = committed;" for index in range(state.action_count))
    return ("\n".join(lines) + "\n").encode()


def render_zones(lines: list[str], state: SeedState, players: list[str]) -> None:
    zones = [(player, zone) for player in players for zone in ("library", "hand", "graveyard")]
    zones.extend((None, zone) for zone in ("battlefield", "stack", "exile", "command", "ante"))
    for player, zone in zones:
        root = f"{player}.{zone}" if player is not None else zone
        order = "bottom_to_top" if zone in {"library", "stack"} else "unordered"
        visibility = (
            "hidden"
            if zone == "library"
            else "owner_only"
            if zone == "hand"
            else "public"
        )
        aliases = sorted(
            card.alias
            for card in state.objects.values()
            if card.zone == zone and (player is None or card.owner == player)
        )
        lines.extend(
            [
                f"{root}.order = {order};",
                f"{root}.visibility = {visibility};",
                *( [] if zone == "stack" else [f"{root}.objects = {object_list(aliases)};"] ),
                f"{root}.identity_epoch = 0;",
                "",
            ]
        )


def render_object(lines: list[str], card: ObjectState) -> None:
    root = f"${card.alias}"
    zone = (
        f"{card.owner}.{card.zone}"
        if card.zone in {"graveyard", "hand", "library"}
        else card.zone
    )
    role = "permanent" if card.zone == "battlefield" else "zone_card"
    lines.extend(
        [
            f"{root}.definition = {json.dumps(card.name)};",
            f"{root}.owner = {card.owner};",
            *([] if card.controller is None else [f"{root}.controller = {card.controller};"]),
            f"{root}.zone = {zone};",
            f"{root}.role = {role};",
            f'{root}.face = "front";',
            f"{root}.face_down = false;",
            f'{root}.orientation = "normal";',
            f"{root}.tapped = {str(card.tapped).lower()};",
            f"{root}.phased_out = false;",
            f"{root}.controlled_since = -1;",
            f"{root}.damage = {card.damage};",
            f"{root}.components = [];",
            f"{root}.colors = {word_list(sorted(card.colors))};",
            f"{root}.supertypes = [];",
            f"{root}.card_types = {string_list(sorted(card.card_types))};",
            f"{root}.subtypes = [];",
            *([] if card.power is None else [f"{root}.power = {card.power};"]),
            *([] if card.toughness is None else [f"{root}.toughness = {card.toughness};"]),
            "",
        ]
    )


def word_list(values) -> str:
    return "[" + ", ".join(values) + "]"


def string_list(values) -> str:
    return "[" + ", ".join(json.dumps(value) for value in values) + "]"


def object_list(values) -> str:
    return "[" + ", ".join(f"${value}" for value in values) + "]"


def run_source(source: bytes) -> tuple[int, bytes]:
    try:
        document = parse_document(source.decode("utf-8"), "input", "<adapter-input>")
        if document.header["compliance"] == 5 and document.header["oracle"] != METADATA["oracle_release"]:
            raise ValueError("wrong Oracle release for an Oracle ID fixture")
        if document.header.get("oracle_id_outside_game"):
            raise UnsupportedFixture("outside-game card setup")
        return execute(document)
    except UnsupportedFixture as error:
        return (3, f"unsupported portability fixture: {error}\n".encode())
    except (UnicodeDecodeError, SyntaxFailure, ValueError, KeyError, IndexError) as error:
        return (2, f"invalid fixture: {error}\n".encode())


def run_batch() -> int:
    if sys.stdin.buffer.readline() != b"MTCB 2\n":
        return 2
    write_ready(sys.stdout.buffer, METADATA)
    try:
        while True:
            request = read_case(sys.stdin.buffer, 4096, 1_048_576)
            if request is None:
                return 0
            request_id, source = request
            code, output = run_source(source)
            write_result(sys.stdout.buffer, request_id, code, output)
    except ProtocolError as error:
        print(error, file=sys.stderr)
        return 2


def main() -> int:
    command = sys.argv[1:]
    if command == ["capabilities"]:
        print(json.dumps(METADATA, sort_keys=True))
        return 0
    if command == ["run"]:
        code, output = run_source(sys.stdin.buffer.read())
        sys.stdout.buffer.write(output)
        return code
    if command == ["batch"]:
        return run_batch()
    print("usage: example_adapter.py capabilities|run|batch", file=sys.stderr)
    return 2


if __name__ == "__main__":
    raise SystemExit(main())
