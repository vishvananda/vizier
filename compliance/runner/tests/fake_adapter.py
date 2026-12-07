#!/usr/bin/env python3
"""Deterministic fake engine for runner consistency tests."""

from __future__ import annotations

import json
import os
from pathlib import Path
import sys
import time


sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

from mtg_compliance.protocol import ProtocolError, read_case, write_ready, write_result
from mtg_compliance.syntax import SyntaxFailure, parse_document


METADATA = {
    "protocol": 2,
    "grammar_versions": [3, 5],
    "default_profiles": ["isolated_action_v3"],
    "rules_release": "mcr-2026-08-07",
    "oracle_release": "oracle-2026-08-22",
    "capabilities": ["fixture_v1", "observation_text_v1", "paired_boundaries_v1", "oracle_id_v1"],
    "batch": True,
    "engine": "compliance-fake-adapter",
}


def _observation(case_id: str) -> bytes:
    states = {
        "foundation.life.bolt_damages_player": {
            "players": [{"player": "A", "life": "17"}],
            "objects": [
                {
                    "alias": "bolt",
                    "zone": {"kind": "ZONE_KIND_GRAVEYARD", "player": "B"},
                }
            ],
            "stack": {},
        },
        "foundation.casting.bolt_targets_controller": {
            "players": [{"player": "A", "life": "17"}],
            "objects": [
                {
                    "alias": "bolt",
                    "zone": {"kind": "ZONE_KIND_GRAVEYARD", "player": "A"},
                }
            ],
        },
        "foundation.combat.bear_damages_player": {
            "players": [{"player": "B", "life": "18"}],
            "objects": [
                {
                    "alias": "bear",
                    "zone": {"kind": "ZONE_KIND_BATTLEFIELD"},
                    "tapped": True,
                }
            ],
            "combat": {},
        },
        "foundation.combat.divide_damage_without_blocker_order": {
            "objects": [
                {
                    "alias": "attacker",
                    "zone": {"kind": "ZONE_KIND_BATTLEFIELD"},
                    "damage": "4",
                },
                {
                    "alias": "first_blocker",
                    "zone": {"kind": "ZONE_KIND_BATTLEFIELD"},
                    "damage": "1",
                },
                {
                    "alias": "second_blocker",
                    "zone": {"kind": "ZONE_KIND_GRAVEYARD", "player": "B"},
                },
            ],
        },
        "foundation.combat.flying_blocks_flying": {
            "objects": [
                {
                    "alias": "attacker",
                    "zone": {"kind": "ZONE_KIND_GRAVEYARD", "player": "A"},
                },
                {
                    "alias": "blocker",
                    "zone": {"kind": "ZONE_KIND_GRAVEYARD", "player": "B"},
                },
            ],
            "combat": {"present": False},
        },
        "foundation.combat.first_strike_kills_before_return_damage": {
            "objects": [
                {
                    "alias": "first_striker",
                    "zone": {"kind": "ZONE_KIND_BATTLEFIELD"},
                },
                {
                    "alias": "blocker",
                    "zone": {"kind": "ZONE_KIND_GRAVEYARD", "player": "B"},
                },
            ],
        },
        "foundation.combat.landwalk_allows_nonmatching_land_blocker": {
            "objects": [
                {
                    "alias": "walker",
                    "zone": {"kind": "ZONE_KIND_GRAVEYARD", "player": "A"},
                },
                {
                    "alias": "blocker",
                    "zone": {"kind": "ZONE_KIND_GRAVEYARD", "player": "B"},
                },
            ],
        },
        "foundation.combat.reach_blocks_flying": {
            "objects": [
                {
                    "alias": "flyer",
                    "zone": {"kind": "ZONE_KIND_GRAVEYARD", "player": "A"},
                },
                {
                    "alias": "reacher",
                    "zone": {"kind": "ZONE_KIND_BATTLEFIELD"},
                },
            ],
        },
        "foundation.combat.trample_damages_defending_player": {
            "players": [{"player": "B", "life": "17"}],
            "objects": [
                {
                    "alias": "tramper",
                    "zone": {"kind": "ZONE_KIND_BATTLEFIELD"},
                    "damage": "2",
                },
                {
                    "alias": "blocker",
                    "zone": {"kind": "ZONE_KIND_GRAVEYARD", "player": "B"},
                },
            ],
        },
        "foundation.combat.trample_damages_player_after_blocker_leaves": {
            "players": [{"player": "B", "life": "15"}],
            "objects": [
                {
                    "alias": "tramper",
                    "zone": {"kind": "ZONE_KIND_BATTLEFIELD"},
                    "damage": "0",
                },
                {
                    "alias": "blocker",
                    "zone": {"kind": "ZONE_KIND_GRAVEYARD", "player": "B"},
                },
            ],
        },
        "foundation.combat.trample_counts_marked_damage": {
            "players": [{"player": "B", "life": "18"}],
            "objects": [
                {
                    "alias": "tramper",
                    "zone": {"kind": "ZONE_KIND_BATTLEFIELD"},
                    "damage": "2",
                },
                {
                    "alias": "blocker",
                    "zone": {"kind": "ZONE_KIND_GRAVEYARD", "player": "B"},
                },
            ],
        },
        "foundation.combat.trample_divides_through_multiple_blockers": {
            "players": [{"player": "B", "life": "18"}],
            "objects": [
                {
                    "alias": "tramper",
                    "zone": {"kind": "ZONE_KIND_BATTLEFIELD"},
                    "damage": "4",
                },
                {
                    "alias": "first_blocker",
                    "zone": {"kind": "ZONE_KIND_GRAVEYARD", "player": "B"},
                },
                {
                    "alias": "second_blocker",
                    "zone": {"kind": "ZONE_KIND_GRAVEYARD", "player": "B"},
                },
            ],
        },
        "foundation.combat.trample_has_no_effect_while_blocking": {
            "players": [{"player": "B", "life": "20"}],
            "objects": [
                {
                    "alias": "attacker",
                    "zone": {"kind": "ZONE_KIND_BATTLEFIELD"},
                    "damage": "3",
                },
                {
                    "alias": "tramper",
                    "zone": {"kind": "ZONE_KIND_GRAVEYARD", "player": "B"},
                },
            ],
        },
        "foundation.combat.vigilance_attacks_untapped": {
            "players": [{"player": "B", "life": "18"}],
            "objects": [
                {
                    "alias": "vigilant",
                    "zone": {"kind": "ZONE_KIND_BATTLEFIELD"},
                    "tapped": False,
                }
            ],
        },
        "foundation.mana.basic_land_pays_for_spell": {
            "objects": [
                {
                    "alias": "plains",
                    "zone": {"kind": "ZONE_KIND_BATTLEFIELD"},
                    "tapped": True,
                },
                {
                    "alias": "creature",
                    "zone": {"kind": "ZONE_KIND_BATTLEFIELD"},
                },
            ],
        },
        "foundation.mana.dual_land_pays_either_color": {
            "objects": [
                {
                    "alias": alias,
                    "zone": {"kind": "ZONE_KIND_BATTLEFIELD"},
                    "tapped": True,
                }
                for alias in ("white_source", "blue_source")
            ],
            "stack": {},
        },
        "foundation.mana.creature_mana_ability_pays_for_spell": {
            "objects": [
                {
                    "alias": "mana_creature",
                    "zone": {"kind": "ZONE_KIND_BATTLEFIELD"},
                    "tapped": True,
                },
                {
                    "alias": "green_spell",
                    "zone": {"kind": "ZONE_KIND_BATTLEFIELD"},
                },
            ],
        },
        "foundation.effects.pump_until_end_of_turn": {
            "objects": [
                {
                    "alias": "creature",
                    "zone": {"kind": "ZONE_KIND_BATTLEFIELD"},
                    "characteristics": {"power": "5", "toughness": "5"},
                },
                {
                    "alias": "pump",
                    "zone": {"kind": "ZONE_KIND_GRAVEYARD", "player": "A"},
                },
            ],
            "stack": {},
        },
        "foundation.effects.pump_blocking_creature": {
            "objects": [
                {
                    "alias": "attacker",
                    "zone": {"kind": "ZONE_KIND_GRAVEYARD", "player": "A"},
                },
                {
                    "alias": "first_blocker",
                    "zone": {"kind": "ZONE_KIND_BATTLEFIELD"},
                    "damage": "2",
                    "characteristics": {"power": "9", "toughness": "9"},
                },
                {
                    "alias": "second_blocker",
                    "zone": {"kind": "ZONE_KIND_GRAVEYARD", "player": "B"},
                },
                {
                    "alias": "pump",
                    "zone": {"kind": "ZONE_KIND_GRAVEYARD", "player": "B"},
                },
            ],
        },
        "foundation.effects.pump_blocking_creature_fizzles": {
            "players": [{"player": "B", "life": "20"}],
            "objects": [
                {
                    "alias": "attacker",
                    "zone": {"kind": "ZONE_KIND_BATTLEFIELD"},
                    "damage": "4",
                },
                {
                    "alias": "blocker",
                    "zone": {"kind": "ZONE_KIND_GRAVEYARD", "player": "B"},
                },
                {
                    "alias": "second_blocker",
                    "zone": {"kind": "ZONE_KIND_GRAVEYARD", "player": "B"},
                },
                {
                    "alias": "third_blocker",
                    "zone": {"kind": "ZONE_KIND_GRAVEYARD", "player": "B"},
                },
                {
                    "alias": "pump",
                    "zone": {"kind": "ZONE_KIND_GRAVEYARD", "player": "A"},
                },
                {
                    "alias": "bolt",
                    "zone": {"kind": "ZONE_KIND_GRAVEYARD", "player": "B"},
                },
            ],
            "stack": {},
        },
        "foundation.effects.set_color": {
            "objects": [
                {
                    "alias": "target",
                    "zone": {"kind": "ZONE_KIND_BATTLEFIELD"},
                    "characteristics": {"colors": ["COLOR_BLUE"]},
                },
                {
                    "alias": "tomb",
                    "zone": {"kind": "ZONE_KIND_BATTLEFIELD"},
                    "tapped": True,
                },
            ],
        },
        "foundation.effects.set_color_spell_target": {
            "players": [{"player": "B", "life": "17"}],
            "objects": [
                {
                    "alias": "bolt",
                    "zone": {"kind": "ZONE_KIND_GRAVEYARD", "player": "A"},
                },
                {
                    "alias": "set_color",
                    "zone": {"kind": "ZONE_KIND_GRAVEYARD", "player": "B"},
                },
            ],
        },
        "foundation.effects.set_color_fizzles": {
            "objects": [
                {
                    "alias": alias,
                    "zone": {"kind": "ZONE_KIND_GRAVEYARD", "player": player},
                }
                for alias, player in (
                    ("target", "B"),
                    ("set_color", "A"),
                    ("bolt", "B"),
                )
            ],
            "stack": {},
        },
        "foundation.effects.destroy_target_land": {
            "objects": [
                {
                    "alias": "target_land",
                    "zone": {"kind": "ZONE_KIND_GRAVEYARD", "player": "B"},
                },
                {
                    "alias": "destroy_spell",
                    "zone": {"kind": "ZONE_KIND_GRAVEYARD", "player": "A"},
                },
                {
                    "alias": "swamp",
                    "zone": {"kind": "ZONE_KIND_BATTLEFIELD"},
                    "tapped": True,
                },
            ],
            "stack": {},
        },
        "foundation.effects.destroy_target_artifact": {
            "objects": [
                {
                    "alias": "artifact_creature",
                    "zone": {"kind": "ZONE_KIND_GRAVEYARD", "player": "B"},
                }
            ],
            "stack": {},
        },
        "foundation.effects.destroy_target_artifact_or_enchantment": {
            "objects": [
                {
                    "alias": alias,
                    "zone": {"kind": "ZONE_KIND_GRAVEYARD", "player": "B"},
                }
                for alias in ("artifact", "enchantment")
            ],
            "stack": {},
        },
        "foundation.effects.destroy_target_land_fizzles": {
            "objects": [
                {
                    "alias": "target_land",
                    "zone": {"kind": "ZONE_KIND_GRAVEYARD", "player": "B"},
                },
                {
                    "alias": "first_destroy",
                    "zone": {"kind": "ZONE_KIND_GRAVEYARD", "player": "A"},
                },
                {
                    "alias": "second_destroy",
                    "zone": {"kind": "ZONE_KIND_GRAVEYARD", "player": "B"},
                },
                {
                    "alias": "swamp_a",
                    "zone": {"kind": "ZONE_KIND_BATTLEFIELD"},
                    "tapped": True,
                },
                {
                    "alias": "swamp_b",
                    "zone": {"kind": "ZONE_KIND_BATTLEFIELD"},
                    "tapped": True,
                },
            ],
            "stack": {},
        },
        "foundation.stack.counter_target_spell": {
            "players": [{"player": "B", "life": "20"}],
            "objects": [
                {
                    "alias": "bolt",
                    "zone": {"kind": "ZONE_KIND_GRAVEYARD", "player": "A"},
                },
                {
                    "alias": "counter",
                    "zone": {"kind": "ZONE_KIND_GRAVEYARD", "player": "B"},
                },
            ],
            "stack": {},
        },
        "set.2ED.bolt_kills_bear": {
            "objects": [
                {
                    "alias": "bear",
                    "zone": {"kind": "ZONE_KIND_GRAVEYARD", "player": "A"},
                },
                {
                    "alias": "bolt",
                    "zone": {"kind": "ZONE_KIND_GRAVEYARD", "player": "B"},
                },
            ],
            "stack": {},
        },
        "set.2ED.basic_lands_produce_mana": {
            "objects": [
                {
                    "alias": alias,
                    "zone": {"kind": "ZONE_KIND_BATTLEFIELD"},
                    "tapped": True,
                }
                for alias in ("plains", "island", "swamp", "mountain", "forest")
            ],
            "stack": {},
        },
        "set.2ED.vanilla_creatures_attack": {
            "players": [{"player": "B", "life": "58"}],
        },
        "set.2ED.moxen_produce_mana": {
            "objects": [
                {
                    "alias": alias,
                    "zone": {"kind": "ZONE_KIND_BATTLEFIELD"},
                    "tapped": True,
                }
                for alias in (
                    "mox_pearl",
                    "mox_sapphire",
                    "mox_jet",
                    "mox_ruby",
                    "mox_emerald",
                )
            ],
            "stack": {},
        },
        **{
            case_id: {
                "objects": [
                    {
                        "alias": alias,
                        "zone": {"kind": "ZONE_KIND_BATTLEFIELD"},
                        "tapped": True,
                    }
                    for alias in aliases
                ],
                "stack": {},
            }
            for case_id, aliases in (
                ("set.2ED.badlands_produces_black_and_red", ("black_source", "red_source")),
                ("set.2ED.bayou_produces_black_and_green", ("black_source", "green_source")),
                ("set.2ED.plateau_produces_red_and_white", ("red_source", "white_source")),
                ("set.2ED.savannah_produces_green_and_white", ("green_source", "white_source")),
                ("set.2ED.scrubland_produces_white_and_black", ("white_source", "black_source")),
                ("set.2ED.taiga_produces_red_and_green", ("red_source", "green_source")),
                (
                    "set.2ED.tropical_island_produces_green_and_blue",
                    ("green_source", "blue_source"),
                ),
                ("set.2ED.tundra_produces_white_and_blue", ("white_source", "blue_source")),
                (
                    "set.2ED.underground_sea_produces_blue_and_black",
                    ("blue_source", "black_source"),
                ),
                (
                    "set.2ED.volcanic_island_produces_blue_and_red",
                    ("blue_source", "red_source"),
                ),
            )
        },
        "set.2ED.green_spell_operations": {
            "objects": [
                {
                    "alias": "forest",
                    "zone": {"kind": "ZONE_KIND_BATTLEFIELD"},
                    "tapped": True,
                },
                {
                    "alias": "bear",
                    "zone": {"kind": "ZONE_KIND_BATTLEFIELD"},
                    "characteristics": {"power": "5", "toughness": "5"},
                },
                {
                    "alias": "llanowar_elves",
                    "zone": {"kind": "ZONE_KIND_BATTLEFIELD"},
                    "tapped": True,
                },
                {
                    "alias": "giant_growth",
                    "zone": {"kind": "ZONE_KIND_GRAVEYARD", "player": "A"},
                },
                {
                    "alias": "green_spell",
                    "zone": {"kind": "ZONE_KIND_BATTLEFIELD"},
                },
            ],
            "stack": {},
        },
        "set.2ED.land_destruction_spells": {
            "objects": [
                {
                    "alias": alias,
                    "zone": {"kind": "ZONE_KIND_GRAVEYARD", "player": player},
                }
                for alias, player in (
                    ("ice_storm_target", "B"),
                    ("stone_rain_target", "B"),
                    ("sinkhole_target", "B"),
                    ("ice_storm", "A"),
                    ("stone_rain", "A"),
                    ("sinkhole", "A"),
                )
            ],
            "stack": {},
        },
        "set.2ED.artifact_enchantment_destruction": {
            "objects": [
                {
                    "alias": alias,
                    "zone": {"kind": "ZONE_KIND_GRAVEYARD", "player": player},
                }
                for alias, player in (
                    ("artifact", "B"),
                    ("enchantment", "B"),
                )
            ],
            "stack": {},
        },
        "set.2ED.war_mammoth_trample": {
            "players": [{"player": "B", "life": "19"}],
            "objects": [
                {
                    "alias": "mammoth",
                    "zone": {"kind": "ZONE_KIND_BATTLEFIELD"},
                    "damage": "2",
                },
                {
                    "alias": "bear",
                    "zone": {"kind": "ZONE_KIND_GRAVEYARD", "player": "B"},
                },
            ],
        },
        "set.2ED.righteousness_pumps_blocker": {
            "objects": [
                {
                    "alias": "attacker",
                    "zone": {"kind": "ZONE_KIND_GRAVEYARD", "player": "A"},
                },
                {
                    "alias": "first_bear",
                    "zone": {"kind": "ZONE_KIND_BATTLEFIELD"},
                    "characteristics": {"power": "9", "toughness": "9"},
                },
                {
                    "alias": "second_bear",
                    "zone": {"kind": "ZONE_KIND_GRAVEYARD", "player": "B"},
                },
                {
                    "alias": "righteousness",
                    "zone": {"kind": "ZONE_KIND_GRAVEYARD", "player": "B"},
                },
            ],
        },
        "set.2ED.laces_change_colors": {
            "objects": [
                {
                    "alias": alias,
                    "zone": {"kind": "ZONE_KIND_BATTLEFIELD"},
                    "characteristics": {"colors": [color]},
                }
                for alias, color in (
                    ("white_target", "COLOR_WHITE"),
                    ("blue_target", "COLOR_BLUE"),
                    ("black_target", "COLOR_BLACK"),
                    ("red_target", "COLOR_RED"),
                    ("green_target", "COLOR_GREEN"),
                )
            ],
        },
        "set.2ED.wall_of_air_blocks_flyer": {
            "objects": [
                {
                    "alias": "flyer",
                    "zone": {"kind": "ZONE_KIND_BATTLEFIELD"},
                    "damage": "1",
                },
                {
                    "alias": "wall",
                    "zone": {"kind": "ZONE_KIND_BATTLEFIELD"},
                    "damage": "2",
                },
            ],
        },
    }
    state = states.get(case_id, {"players": [{"player": "A", "life": "17"}]})
    return _render_observation(state)


def _render_observation(state: dict) -> bytes:
    life = {"A": 20, "B": 20}
    life.update({str(player["player"]): int(player.get("life", 20)) for player in state.get("players", [])})
    objects = state.get("objects", [])
    lines = [
        "observation = 1;",
        "legal;",
        "topology.players = [A, B];",
        "topology.turn_order = [A, B];",
        'topology.teams = ["team_A", "team_B"];',
    ]
    for player in ("A", "B"):
        lines.extend(
            [
                f"{player}.life = {life[player]};",
                f"{player}.participation = playing;",
                f"{player}.decision_authority = {player};",
                f"{player}.outside_game = [];",
                f"{player}.lands_played = 0;",
                f"{player}.cards_drawn = 0;",
                f"{player}.spells_cast = 0;",
                f"{player}.attacks_declared = 0;",
            ]
        )
    lines.extend(
        [
            'team["team_A"].members = [A];',
            'team["team_A"].participation = playing;',
            'team["team_B"].members = [B];',
            'team["team_B"].participation = playing;',
        ]
    )
    zones = [(player, zone) for player in ("A", "B") for zone in ("library", "hand", "graveyard")]
    zones.extend((None, zone) for zone in ("battlefield", "stack", "exile", "command", "ante"))
    for player, zone in zones:
        root = f"{player}.{zone}" if player else zone
        order = "bottom_to_top" if zone in {"library", "stack"} else "unordered"
        visibility = "hidden" if zone == "library" else "owner_only" if zone == "hand" else "public"
        aliases = []
        for item in objects:
            location = item.get("zone", {})
            kind = str(location.get("kind", "")).removeprefix("ZONE_KIND_").lower()
            if kind == zone and (player is None or location.get("player") == player):
                aliases.append(str(item["alias"]))
        lines.extend(
            [
                f"{root}.order = {order};",
                f"{root}.visibility = {visibility};",
                *([] if zone == "stack" else [f"{root}.objects = {_object_list(aliases)};"]),
                f"{root}.identity_epoch = 0;",
            ]
        )
    for item in objects:
        alias = str(item["alias"])
        root = f"${alias}"
        location = item.get("zone", {})
        zone = str(location.get("kind", "ZONE_KIND_BATTLEFIELD")).removeprefix("ZONE_KIND_").lower()
        zone_path = f"{location['player']}.{zone}" if "player" in location else zone
        lines.extend(
            [
                f"{root}.owner = {location.get('player', 'A')};",
                f"{root}.zone = {zone_path};",
                f"{root}.role = {'permanent' if zone == 'battlefield' else 'zone_card'};",
                f"{root}.tapped = {str(bool(item.get('tapped', False))).lower()};",
                f"{root}.phased_out = false;",
                f"{root}.controlled_since = -1;",
                f"{root}.damage = {int(item.get('damage', 0))};",
                f"{root}.components = [];",
            ]
        )
        characteristics = item.get("characteristics", {})
        colors = [str(color).removeprefix("COLOR_").lower() for color in characteristics.get("colors", [])]
        lines.extend(
            [
                f"{root}.colors = [{', '.join(colors)}];",
                f"{root}.supertypes = [];",
                f"{root}.card_types = [];",
                f"{root}.subtypes = [];",
            ]
        )
        for field in ("power", "toughness"):
            if field in characteristics:
                lines.append(f"{root}.{field} = {int(characteristics[field])};")
    combat = state.get("combat", {})
    lines.extend(
        [
            "turn.number = 1;",
            "turn.active_player = B;",
            "turn.phase = precombat_main;",
            "turn.step = none;",
            "turn.cleanup_iteration = 0;",
            "turn.upcoming_players = [];",
            "priority.holder = B;",
            "priority.passed = [];",
            "priority.available = true;",
            "stack.objects = [];",
            "stack.pending_triggers = [];",
            f"combat.present = {str(bool(combat.get('present', False))).lower()};",
            "combat.attacking_players = [];",
            "combat.defending_players = [];",
            "result.ended = false;",
            "action[0].result = committed;",
        ]
    )
    return ("\n".join(lines) + "\n").encode()


def _object_list(values: list[str]) -> str:
    return "[" + ", ".join(f"${value}" for value in sorted(values)) + "]"


def _execute(payload: bytes) -> tuple[int, bytes]:
    try:
        source = payload.decode("utf-8")
        document = parse_document(source, "input", "<fake-adapter>")
    except (UnicodeDecodeError, SyntaxFailure) as error:
        return (2, str(error).encode())
    case_id = str(document.header["id"])
    if case_id == "fake.hostile_diagnostic":
        return (2, b"activation choice must be a mana kind\n\x1b[31mFORGED\r\x00\t\xff"
                + "\u202e".encode() + b"x" * 3000)
    if case_id in {
        "foundation.casting.cannot_cast_land",
        "foundation.combat.combat_damage_must_total_power",
        "foundation.combat.defender_rejects_attacker",
        "foundation.combat.flying_rejects_ground_blocker",
        "foundation.combat.landwalk_rejects_matching_land_blocker",
        "foundation.combat.trample_requires_lethal_blocker_damage",
        "foundation.mana.summoning_sick_creature_cannot_pay",
        "foundation.effects.destroy_target_land_rejects_creature",
        "foundation.effects.destroy_target_artifact_rejects_enchantment",
        "foundation.effects.destroy_target_artifact_or_enchantment_rejects_land",
        "foundation.effects.pump_blocking_creature_rejects_nonblocker",
        "foundation.effects.set_color_rejects_player",
        "set.2ED.wall_of_air_defender",
    } or case_id.endswith(".illegal"):
        return (1, b"fake typed rejection")
    if case_id.endswith(".invalid"):
        return (2, b"fake invalid fixture")
    if case_id.endswith(".unsupported"):
        return (3, b"fake unsupported capability")
    if case_id.endswith(".fault"):
        return (4, b"fake engine fault")
    if case_id.endswith(".malformed"):
        return (0, b"{")
    if case_id.endswith(".crash"):
        os._exit(17)
    if case_id.endswith(".hang"):
        time.sleep(60)
    if case_id.endswith(".hang-once"):
        marker = os.environ.get("FAKE_ADAPTER_HANG_ONCE")
        if marker and not os.path.exists(marker):
            open(marker, "w").close()
            time.sleep(60)
    return (0, _observation(case_id))


def _batch(metadata: dict, paired: bool) -> int:
    hello = sys.stdin.buffer.readline()
    if hello != b"MTCB 2\n":
        return 2
    write_ready(sys.stdout.buffer, metadata)
    try:
        while True:
            request = read_case(sys.stdin.buffer, 4096, 1_048_576)
            if request is None:
                return 0
            request_id, payload = request
            if paired:
                boundary, separator, payload = payload.partition(b"\n")
                if not separator or boundary not in (b"native", b"player-view"):
                    raise ProtocolError("invalid paired boundary")
            result_code, output = _execute(payload)
            write_result(sys.stdout.buffer, request_id, result_code, output)
    except ProtocolError as error:
        print(error, file=sys.stderr)
        return 2


def main() -> int:
    if len(sys.argv) < 2:
        return 2
    metadata = METADATA
    if "--legacy" in sys.argv:
        metadata = {**METADATA, "grammar_versions": [3],
                    "capabilities": [value for value in METADATA["capabilities"] if value != "oracle_id_v1"]}
    arguments = [arg for arg in sys.argv[1:]
                 if arg not in ("--paired-boundaries", "--player-view", "--legacy")]
    command = arguments[0]
    if command == "capabilities":
        print(json.dumps(metadata, sort_keys=True))
        return 0
    if command == "run":
        result_code, output = _execute(sys.stdin.buffer.read())
        sys.stdout.buffer.write(output)
        return result_code
    if command == "batch":
        return _batch(metadata, "--paired-boundaries" in sys.argv)
    if command == "expand":
        sys.stdout.buffer.write(sys.stdin.buffer.read())
        return 0
    if command == "abilities":
        print("intrinsic basic_land_mana red")
        return 0
    return 2


if __name__ == "__main__":
    raise SystemExit(main())
