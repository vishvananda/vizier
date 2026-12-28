#!/usr/bin/env python3
"""Check AST-derived bindings for existing and proposed compliance instances."""

from __future__ import annotations

import argparse
from collections import Counter, defaultdict
import json
from pathlib import Path
import re
import sys
import unicodedata

import card_support
from oracle_ast_inventory import ROOT, SOURCES, SUPPORT, json_lines

sys.path.insert(0, str(ROOT / "compliance/runner"))
from mtg_compliance import corpus, template


def slugify(value: str) -> str:
    normalized = unicodedata.normalize("NFKD", value).encode("ascii", "ignore").decode()
    return re.sub(r"[^a-z0-9]+", "-", normalized.lower()).strip("-")


MANA_CONSUMERS = {
    "white": ("Suntail Hawk", 0),
    "blue": ("Flying Men", 0),
    "black": ("Typhoid Rats", 0),
    "red": ("Raging Goblin", 0),
    "green": ("Elvish Mystic", 0),
    "colorless": ("Eldrazi Ravager", 5),
}


FOUNDATION = ROOT / "compliance/cases/foundation/05-effects"
SUPPORTED_SCHEMAS = {228, 229, 230, 231, 233, 235, 236}
TEMPLATES = {
    "foundation.effects.spell_damage_any_target_damages_player":
        "spell-damage-any-target-damages-player",
    "foundation.effects.spell_pump_target_changes_stats":
        "spell-pump-target-changes-stats",
    "foundation.effects.self_pump_activation_changes_printed_stats":
        "self-pump-activation-changes-printed-stats",
    "foundation.effects.self_pump_once_each_turn_rejects_second_activation":
        "self-pump-once-each-turn-rejects-second-activation",
    "foundation.effects.self_regenerate_activation_survives_destruction":
        "self-regenerate-activation-survives-destruction",
    "foundation.effects.cycling_generic_two": "cycling-generic-two",
}
CHOSEN_SOURCE_TYPE_TEMPLATES = {
    "foundation.effects.chosen_source_type_replaces": "chosen-source-type-replaces",
}
DESTRUCTION_TEMPLATES = {
    "foundation.effects.destroy_target_artifact": "destroy-target-artifact",
    "foundation.effects.destroy_target_artifact_rejects_enchantment":
        "destroy-target-artifact-rejects-enchantment",
    "foundation.effects.destroy_target_artifact_or_enchantment_resolves":
        "destroy-target-artifact-or-enchantment-resolves",
    "foundation.effects.destroy_target_artifact_or_enchantment_rejects_land":
        "destroy-target-artifact-or-enchantment-rejects-land",
}
OWNER_HAND_TEMPLATES = {
    "foundation.effects.move_target_to_owner_hand": "move-target-to-owner-hand",
    "foundation.effects.move_target_to_owner_hand_rejects_land": "move-target-to-owner-hand-rejects-land",
}
TOKEN_CREATION_TEMPLATES = {
    "foundation.effects.spell_creates_two_creature_tokens": "spell-creates-two-creature-tokens",
    "foundation.effects.entry_creates_one_creature_token": "entry-creates-one-creature-token",
    "foundation.effects.entry_map_explores": "entry-map-explores",
}
AURA_TEMPLATES = {
    "foundation.effects.aura_attaches_and_buffs": "aura-attaches-and-buffs",
    "foundation.effects.aura_rejects_noncreature_target": "aura-rejects-noncreature-target",
    "foundation.effects.aura_protection_keeps_granting_aura": "aura-protection-keeps-granting-aura",
    "foundation.effects.aura_adds_color_and_subtype": "aura-adds-color-and-subtype",
    "foundation.effects.aura_overrides_creature_characteristics": "aura-overrides-creature-characteristics",
    "foundation.effects.aura_land_transformation_keeps_subtypes": "aura-land-transformation-keeps-subtypes",
    "foundation.effects.aura_granted_damage_rejects_aura_controller":
        "aura-granted-damage-rejects-aura-controller",
    "foundation.effects.aura_granted_damage_uses_holder": "aura-granted-damage-uses-holder",
    "foundation.effects.aura_granted_poison_uses_host": "aura-granted-poison-uses-host",
    "foundation.effects.aura_exile_uses_attached_creature": "aura-exile-uses-attached-creature",
    "foundation.effects.aura_pump_removes_host_abilities": "aura-pump-removes-host-abilities",
}
ORDERED_SPELL_TEMPLATES = {
    "foundation.effects.library_selection_before_draw": "library-selection-before-draw",
    "foundation.effects.target_pump_then_draw": "target-pump-then-draw",
}
FLASHBACK_TEMPLATES = {
    "foundation.casting.flashback_draw_from_graveyard": "flashback-draw-from-graveyard",
    "foundation.casting.flashback_draw_countered": "flashback-draw-countered",
}
SUSPEND_TEMPLATES = {
    "foundation.casting.suspend_printed_cost_and_counters": "suspend-printed-cost-and-counters",
}
GRAVEYARD_KEYWORD_COPY_TEMPLATES = {
    "foundation.effects.graveyard_keyword_copy": "graveyard-keyword-copy",
}
ANTHEM_TEMPLATES = {
    "foundation.effects.static_pump_changes_controlled_creatures":
        "static-pump-changes-controlled-creatures",
    "foundation.effects.static_pump_counts_controlled_artifacts":
        "static-pump-counts-controlled-artifacts",
    "foundation.effects.static_pump_counts_distinct_basic_land_types":
        "static-pump-counts-distinct-basic-land-types",
}
ATTACK_PUMP_TEMPLATES = {
    "foundation.effects.attack_pump_source_and_expiry": "attack-pump-source-and-expiry",
    "foundation.effects.attack_pump_counts_matching_attackers": "attack-pump-counts-matching-attackers",
}
ENTRY_COUNTER_TEMPLATES = {
    "foundation.effects.entry_counter_chosen_creature": "entry-counter-chosen-creature",
}
TYPECYCLING_TEMPLATES = {
    "foundation.effects.typecycling_basic_land": "typecycling-basic-land",
}
SURVEIL_TEMPLATES = {
    "foundation.effects.surveil_activated_single": "surveil-activated-single",
    "foundation.effects.destroy_then_surveil_indestructible": "destroy-then-surveil-indestructible",
}
EXPLORE_TEMPLATES = {
    f"foundation.effects.enters_explore_{outcome}_template": f"enters-explore-{outcome}-template"
    for outcome in ("land", "bin", "keep", "empty")
}
PREVENTION_TEMPLATES = {
    "foundation.effects.fog_prevents_combat_damage": "fog-prevents-combat-damage",
    "foundation.effects.chosen_source_next_damage": "chosen-source-next-damage",
    "foundation.effects.spell_next_damage_shield_depletes": "spell-next-damage-shield-depletes",
    "foundation.effects.chosen_source_half_keeps_zero": "chosen-source-half-keeps-zero",
    "foundation.effects.artifact_creature_shield_depletes": "artifact-creature-shield-depletes",
    "foundation.effects.artifact_creature_shield_rejects_nonartifact":
        "artifact-creature-shield-rejects-nonartifact",
}
MODAL_TEMPLATES = {
    "foundation.effects.spell_modal_damage_keeps_artifact": "spell-modal-damage-keeps-artifact",
    "foundation.effects.spell_modal_destroy_keeps_creature": "spell-modal-destroy-keeps-creature",
    "foundation.effects.spell_modal_damage_rejects_artifact": "spell-modal-damage-rejects-artifact",
}
SACRIFICE_DAMAGE_TEMPLATES = {
    "foundation.effects.spell_sacrifice_damage_uses_controller":
        "spell-sacrifice-damage-uses-controller",
    "foundation.effects.spell_sacrifice_damage_rejects_foreign_controller":
        "spell-sacrifice-damage-rejects-foreign-controller",
    "foundation.effects.activated_sacrifice_damage_uses_controller":
        "activated-sacrifice-damage-uses-controller",
    "foundation.effects.activated_sacrifice_damage_rejects_foreign_controller":
        "activated-sacrifice-damage-rejects-foreign-controller",
}
DIVIDED_DAMAGE_TEMPLATES = {
    "foundation.effects.chosen_divided_damage_target_departure":
        "chosen-divided-damage-target-departure",
    "foundation.effects.chosen_divided_damage_rejects_wrong_total":
        "chosen-divided-damage-rejects-wrong-total",
}
THRESHOLD_PUMP_TEMPLATES = {
    "foundation.effects.threshold_buff_seven": "threshold-buff-seven",
    "foundation.effects.threshold_buff_six_opponent_seven": "threshold-buff-six-opponent-seven",
}
UPKEEP_SACRIFICE_TEMPLATES = {
    "foundation.turn.upkeep_payment_preserves_source": "upkeep-payment-preserves-source",
    "foundation.turn.upkeep_declined_payment_sacrifices_source":
        "upkeep-declined-payment-sacrifices-source",
    "foundation.turn.granted_artifact_upkeep_payer": "granted-artifact-upkeep-payer",
}
UPKEEP_TRANSFORM_SCENARIOS = {"zero": 1, "two": 0, "opponent-two": 0, "split-one-each": 1}
UPKEEP_TRANSFORM_TEMPLATES = {
    f"foundation.turn.upkeep_transform_{scenario.replace('-', '_')}": f"upkeep-transform-{scenario}"
    for scenario in UPKEEP_TRANSFORM_SCENARIOS
}
SAGA_TRANSFORM_TEMPLATES = {
    "foundation.effects.saga_final_chapter_transform": "saga-final-chapter-transform",
    "foundation.effects.saga_departed_source_stays_away": "saga-departed-source-stays-away",
}
LEVELER_TEMPLATES = {"foundation.leveler.enter_upper_band": "leveler-enter-upper-band"}
PROTOTYPE_TEMPLATES = {"foundation.prototype.stack": "prototype-stack"}
MELD_TEMPLATES = {"foundation.meld.owned_partner_choice": "owned-partner-choice"}
MUTATE_TEMPLATES = {
    "foundation.casting.mutate_over": "mutate-over",
    "foundation.casting.mutate_reject_wrong_owner": "mutate-reject-wrong-owner",
}
OVERLOAD_TEMPLATES = {
    "foundation.overload.all_controlled": "overload-all-controlled",
    "foundation.overload.normal_single_target": "overload-normal-single-target",
}
LICID_TEMPLATES = {"foundation.effects.licid_paid_form": "licid-paid-form"}
TEMPORARY_EXILE_TEMPLATES = {
    "foundation.temporary_exile.return_owner": "return-owner",
    "foundation.temporary_exile.source_left_before_resolution": "source-left-before-resolution",
}
ENTRY_SPELL_RETURN_TEMPLATES = {
    "foundation.entry_spell_return.instant": "instant",
    "foundation.entry_spell_return.sorcery": "sorcery",
    "foundation.entry_spell_return.rejects_opponent_graveyard": "rejects-opponent-graveyard",
    "foundation.entry_spell_return.target_leaves": "target-leaves",
}
ATTACHMENT_RETURN_TEMPLATES = {
    "foundation.effects.attachment_group_return": "attachment-group-return",
    "foundation.effects.attachment_group_return_illegal_aura": "attachment-group-return-illegal-aura",
    "foundation.effects.attachment_group_return_departed_host": "attachment-group-return-departed-host",
}
ENTRY_TAPPED_TEMPLATES = {
    "foundation.effects.permanents_enter_tapped_all_types": ("permanents-enter-tapped-all-types", False),
    "foundation.entry.opponents-selected-tapped": ("opponents-selected-enter-tapped", True),
}
LIFE_ENTRY_TAPPED_TEMPLATES = {
    "foundation.effects.conditional_enters_tapped_high_life": "conditional-enters-tapped-high-life",
    "foundation.effects.conditional_enters_tapped_any_player_low_life": "conditional-enters-tapped-any-player-low-life",
}
HISTORY_ENTRY_COUNTER_TEMPLATES = {
    "foundation.morbid.entry_counters": "morbid-entry-counters",
    "foundation.morbid.entry_counters_no_death": "morbid-entry-counters-no-death",
    "foundation.revolt.entry_counters": "revolt-entry-counters",
    "foundation.revolt.counters_no_departure": "revolt-counters-no-departure",
}
ADAMANT_ENTRY_COUNTER_TEMPLATES = {
    "foundation.adamant.entry_blue": "entry-blue",
    "foundation.adamant.entry_two_blue": "entry-two-blue",
    "foundation.adamant.entry_uncast_return": "entry-uncast-return",
}
CHOSEN_ENTRY_MANA_TEMPLATES = {
    "foundation.chosen_entry_mana.recorded_color": "recorded-color",
    "foundation.chosen_entry_mana.fixed_and_chosen": "fixed-and-chosen",
    "foundation.chosen_entry_mana.excluded_color": "excluded-color",
}
CHOSEN_AURA_PROTECTION_TEMPLATES = {
    "foundation.chosen_aura_protection.keeps_source_only": "keeps-source-only",
    "foundation.chosen_aura_protection.rejects_target": "rejects-target",
}
STORED_NUMBER_TEMPLATES = {
    "foundation.stored_number.upkeep_choice": "upkeep-choice",
    "foundation.stored_number.upkeep_decline": "upkeep-decline",
}
CONTROLLER_CREATURE_COUNT_TEMPLATES = {
    "foundation.characteristic_count.controller_creatures": "controller-creatures",
}
MANA_UNTAP_TEMPLATES = {
    "foundation.mana_untap.colored_output": "colored-output",
}
PUMP_SCRY_TEMPLATES = {
    "foundation.effects.target_pump_keyword_scry": "target-pump-keyword-scry",
}
DELAYED_UPKEEP_DRAW_TEMPLATES = {
    "foundation.turn.target_keyword_next_upkeep_draw": "target-keyword-next-upkeep-draw",
}
SOURCE_SACRIFICE_REANIMATION_TEMPLATES = {
    "foundation.effects.source_sacrifice_reanimation": "source-sacrifice-reanimation",
}
ENTRY_SUPPORT_TEMPLATES = {
    "foundation.support.entry_selected_creatures": "entry-selected-creatures",
}
COUNTER_BASE_MANA_TEMPLATES = {
    "foundation.mana.counter_base_output": "counter-base-output",
}
SACRIFICE_MANA_COMBINATION_TEMPLATES = {
    "foundation.mana.sacrifice_mana_combination": "sacrifice-mana-combination",
}
BEHOLD_TEMPLATES = {
    "foundation.behold.payment_routes": "payment-routes",
}
VANISHING_ENTRY_TEMPLATES = {
    "foundation.vanishing.printed_entry": "printed-entry",
}
SOULBOND_PUMP_TEMPLATES = {
    "foundation.effects.soulbond_printed_pump": "soulbond-printed-pump",
}
TRANSMUTE_VALUE_TEMPLATES = {
    "foundation.effects.transmute_printed_value": "transmute-printed-value",
}
MANA_REPLACEMENT_SUBTYPE_TEMPLATES = {
    "foundation.mana.mana_replacement_matching_subtypes": "mana-replacement-matching-subtypes",
}
ENTRY_CHARACTERISTIC_PROFILE_TEMPLATES = {
    "foundation.effects.entry_characteristic_selected_profile": "entry-characteristic-selected-profile",
}
REVEALED_DRAW_PAYMENT_TEMPLATES = {
    "foundation.turn.revealed_draw_payment_outcome": "revealed-draw-payment-outcome",
}
LANDWALK_TEMPLATES = {
    "foundation.combat.basic_landwalk_defender_controls_matching_land":
        "basic-landwalk-defender-controls-matching-land",
    "foundation.combat.basic_landwalk_only_attacker_controls_matching_land":
        "basic-landwalk-only-attacker-controls-matching-land",
}
ACTIVATED_LANDWALK_DAMAGE_TEMPLATES = {
    f"foundation.combat.activated_landwalk_damage_{controller}": f"activated-landwalk-damage-{controller}"
    for controller in ("attacker", "defender")
}
FLYING_PROTECTION_TEMPLATES = {
    "foundation.combat.flying_protection_rejects_matching_flyer":
        "flying-protection-rejects-matching-flyer",
}
INGEST_TEMPLATES = {
    "foundation.ingest.combat_player_template": "combat-player-template",
}
DAMAGE_DEATH_RIDER_TEMPLATES = {
    "foundation.effects.damage_death_rider_targeted_later_death": "damage-death-rider-targeted-later-death",
}
DAMAGE_OBSERVER_TEMPLATES = {
    "foundation.effects.land_entry_damage_subject_controller": "land-entry-damage-subject-controller",
    "foundation.effects.attached_controller_upkeep_damage": "attached-controller-upkeep-damage",
    "foundation.effects.damage_recipient_creature_returns_to_owner":
        "damage-recipient-creature-returns-to-owner",
}
POISON_OBSERVER_TEMPLATES = {
    "foundation.combat.unblocked_poison_without_damage": "unblocked-poison-without-damage",
    "foundation.combat.source_damage_player_poison": "source-damage-player-poison",
}
COUNTER_HISTORY_TEMPLATES = {
    "foundation.turn.creature_death_history_counters": "creature-death-history-counters",
}
SACRIFICE_LAND_DESTRUCTION_TEMPLATES = {
    "foundation.effects.sacrifice_land_to_destroy_target_land": "sacrifice-land-to-destroy-target-land",
}
ACTIVATED_MILL_TEMPLATES = {
    "foundation.effects.activated_mill_two": "activated-mill-two",
    "foundation.effects.activated_mill_own_short_library": "activated-mill-own-short-library",
}
ACTIVATED_TAP_TYPE_UNION_TEMPLATES = {
    "foundation.effects.activated_tap_type_union": "activated-tap-type-union",
    "foundation.effects.activated_tap_type_union_rejects_enchantment": "activated-tap-type-union-rejects-enchantment",
}
EXILE_TYPE_UNION_TEMPLATES = {
    "foundation.effects.exile_type_union_resolves": "exile-type-union-resolves",
    "foundation.effects.exile_type_union_rejects_type": "exile-type-union-rejects-type",
}
COMBAT_DAMAGE_DRAW_TEMPLATES = {
    "foundation.combat.source_combat_draw_unblocked": "source-combat-draw-unblocked",
    "foundation.combat.source_combat_draw_blocked": "source-combat-draw-blocked",
}
DEFENDING_PLAYER_DRAW_TEMPLATES = {
    f"foundation.effects.attack_defending_player_optional_draw_{case.replace('-', '_')}":
        f"attack-defending-player-optional-draw-{case}"
    for case in ("accept", "decline", "rejects-attacking-player-choice")
}
PARLEY_TEMPLATES = {
    "foundation.parley.mixed": "mixed",
    "foundation.parley.all_lands": "all-lands",
}
MAGECRAFT_COUNTER_TEMPLATES = {
    "foundation.magecraft.counter_cast_copy_template": "magecraft-counter-cast-copy-template",
    "foundation.magecraft.nonmatching_actions": "magecraft-nonmatching-actions",
}
FIREBENDING_TEMPLATES = {
    "foundation.firebending.fixed": "firebending-fixed",
    "foundation.firebending.not_attacking": "firebending-not-attacking",
}
TARGET_COUNT_DIVISION_TEMPLATES = {
    "foundation.mana.target_count_cost_increase": "target-count-cost-increase",
    "foundation.mana.target_count_cost_rejects_underpayment": "target-count-cost-rejects-underpayment",
}
GLOBAL_LAND_MANA_TEMPLATES = {
    "foundation.mana.global_land_triggered_mana_matches_produced_kind":
        "global-land-triggered-mana-matches-produced-kind",
    "foundation.mana.global_land_triggered_mana_ignores_nonland":
        "global-land-triggered-mana-ignores-nonland",
}
OTHER_CREATURE_ENTRY_LIFE_TEMPLATES = {
    "foundation.effects.unrestricted_creature_entry_life": "unrestricted-creature-entry-life",
}
DEPLETION_LAND_TEMPLATES = {"foundation.effects.depletion_land_untap": "depletion-land-untap"}
SACRIFICE_TOUGHNESS_LIFE_TEMPLATES = {
    "foundation.life.sacrifice_toughness_life": "sacrifice-toughness-life",
}
BOUNDED_RECRUITMENT_TEMPLATES = {
    "foundation.effects.bounded-recruitment.inclusive": "bounded-recruitment-inclusive",
    "foundation.effects.bounded-recruitment.too-expensive": "bounded-recruitment-too-expensive",
}
INSTANT_SORCERY_DISCOUNT_TEMPLATES = {
    f"foundation.casting.instant_sorcery_cost_{case}": f"instant-sorcery-cost-{case.replace('_', '-')}"
    for case in ("instant", "sorcery", "opponent", "exact_amount")
}
MORPH_COST_INCREASE_TEMPLATES = {
    f"foundation.effects.morph_cost_increase_{case}": f"morph-cost-increase-{case.replace('_', '-')}"
    for case in ("rejects_underpayment", "megamorph", "megamorph_underpayment", "excludes_disguise",
                 "face_down_cast")
}
TARGET_BASE_STATS_TEMPLATES = {
    f"foundation.effects.set_base_power_toughness_{case}": f"set-base-power-toughness-{case.replace('_', '-')}"
    for case in ("until_end_of_turn", "rejects_source")
}
PROVOKE_TEMPLATES = {
    "foundation.combat.provoke_untaps_target": "provoke-untaps-target",
}
BLOCK_CAPACITY_TEMPLATES = {
    "foundation.combat.additional_block_capacity_admits_declaration": "additional-block-capacity-admits-declaration",
    "foundation.combat.additional_block_capacity_rejects_three_attackers": "additional-block-capacity-rejects-three-attackers",
    "foundation.combat.unlimited_block_capacity_admits_three": "unlimited-block-capacity-admits-three",
}
AFTERLIFE_TEMPLATES = {
    f"foundation.afterlife.quantity-{amount}": f"quantity-{amount}"
    for amount in (1, 2, 3)
}
REINFORCE_TEMPLATES = {
    "foundation.reinforce.two_counters": "two-counters",
    "foundation.reinforce.reject_graveyard": "reject-graveyard",
    "foundation.reinforce.reject_noncreature": "reject-noncreature",
}
FABRICATE_TEMPLATES = {"foundation.fabricate.departed-source": "departed-source"}
BESTOW_TEMPLATES = {
    "foundation.bestow.attaches": "bestow-attaches",
    "foundation.bestow.noncreature_target": "bestow-noncreature-target",
}
DREDGE_TEMPLATES = {f"foundation.dredge.number_{n}": f"number-{n}" for n in (1, 2, 3, 6)}
VALIANT_COUNTER_TEMPLATES = {
    "foundation.valiant.counter_variant": "counter-variant",
    "foundation.valiant.spell_first_only": "spell-first-only",
}
DEATH_KEYWORD_TEMPLATES = {
    "foundation.effects.bolster_dies_controller": "bolster-dies-controller",
    "foundation.effects.incubate_death": "incubate-death",
    "foundation.effects.incubate_death_near_miss": "incubate-death-near-miss",
}
CAST_PAYMENT_TEMPLATES = {
    "foundation.effects.spell_cast_payment_by_opponent_gains_life": "spell-cast-payment-by-opponent-gains-life",
    "foundation.effects.spell_cast_declined_payment_gains_no_life": "spell-cast-declined-payment-gains-no-life",
    "foundation.effects.spell_cast_wrong_color_does_not_trigger": "spell-cast-wrong-color-does-not-trigger",
    "foundation.effects.spell_cast_card_type_payment_gains_life": "spell-cast-card-type-payment-gains-life",
}
GRAVEYARD_COUNTER_TEMPLATES = {
    "foundation.renew.two_counters": "two-counters",
    "foundation.renew.rejects_battlefield": "rejects-battlefield",
}
FORECAST_TEMPLATES = {
    f"foundation.forecast.{stem.replace('-', '_')}": stem
    for stem in ("card-reveal", "creature-reveal", "wrong-step", "opponents-upkeep")
}
END_STEP_ABSENCE_TEMPLATES = {
    "foundation.turn.end_step_no_creatures_sacrifices_source": "end-step-no-creatures-sacrifices-source",
    "foundation.turn.end_step_creature_token_preserves_source": "end-step-creature-token-preserves-source",
}
RELATIVE_BLOCKER_TEMPLATES = {
    "foundation.combat.relative_power_below": "below",
    "foundation.combat.relative_power_equal": "equal",
}
BOUNDED_SPELL_TEMPLATES = {
    "foundation.effects.return_up_to_two_zero": "return-up-to-two-zero",
    "foundation.effects.return_up_to_two_two": "return-up-to-two-two",
    "foundation.effects.return_up_to_two_rejects_opponent": "return-up-to-two-rejects-opponent",
}
PERMANENT_RETURN_TEMPLATES = {
    f"foundation.effects.permanent_card_return_rejects_{case}": f"permanent-card-return-rejects-{case}"
    for case in ("battlefield", "instant", "opponent", "sorcery")
}
ACTIVATION_CAP_TEMPLATES = {
    f"foundation.effects.self_pump_twice_each_turn_{case.replace('-', '_')}": f"self-pump-twice-each-turn-{case}"
    for case in ("rejects-third-activation", "stacks-and-resets")
}
SOURCE_CONTROL_TEMPLATES = {
    "foundation.effects.control_while_source_controlled": "control-while-source-controlled",
}
ATTACHED_DAMAGE_CONTROL_TEMPLATES = {
    "foundation.effects.attached_damage_control_ends_with_source": "attached-damage-control-ends-with-source",
}
DELAYED_COMBAT_DESTROY_TEMPLATES = {
    "foundation.combat.delayed_combat_destruction_selects_nonwall": "delayed-combat-destruction-selects-nonwall",
}
DELAYED_SACRIFICE_TOKEN_TEMPLATES = {
    "foundation.effects.activated_sacrifice_schedules_token": "activated-sacrifice-schedules-token",
}
MANDATORY_CREATURE_SACRIFICE_TEMPLATES = {
    "foundation.effects.mandatory_creature_sacrifice_paid": "mandatory-creature-sacrifice-paid",
    "foundation.effects.mandatory_creature_sacrifice_unavailable": "mandatory-creature-sacrifice-unavailable",
}
DECLINED_UPKEEP_SACRIFICE_TEMPLATES = {
    "foundation.effects.declined_upkeep_tap_before_land_choice": "declined-upkeep-tap-before-land-choice",
    "foundation.effects.declined_upkeep_tap_without_land": "declined-upkeep-tap-without-land",
}
DELAYED_OPPONENT_CONTROL_TEMPLATES = {
    f"foundation.effects.delayed_opponent_control_{scenario}": f"delayed-opponent-control-{scenario}"
    for scenario in ("select", "concession", "reentry")
}
PER_OBJECT_ACTIVATION_TEMPLATES = {
    "foundation.effects.per_object_activation_persists_next_turn": "per-object-activation-persists-next-turn",
}
ENLIST_TEMPLATES = {
    "foundation.enlist.power": "power",
    "foundation.enlist.tapped_rejected": "tapped-rejected",
}
ASSIGN_AS_UNBLOCKED_TEMPLATES = {
    "foundation.assign-as-unblocked.accepted": "accepted",
    "foundation.assign-as-unblocked.declined": "declined",
}
ACTIVATED_COIN_FLIP_PUMP_TEMPLATES = {
    "foundation.effects.activated_coin_flip_target_pump": "activated-coin-flip-target-pump",
}
SOURCE_PUMP_DAMAGE_TEMPLATES = {
    "foundation.effects.source_pump_damages_activator": "source-pump-damages-activator",
}
UPKEEP_DAMAGE_TAP_TEMPLATES = {
    "foundation.effects.unpaid_upkeep_damage_taps_source": "unpaid-upkeep-damage-taps-source",
}
ENTRY_CASTING_COLORS_TEMPLATES = {
    "foundation.converge.entry_casting_colors": "entry-casting-colors",
}
ATTACHED_FIXED_LAND_TYPE_TEMPLATES = {
    "foundation.effects.attached_basic_land_type_mana_restores": "attached-basic-land-type-mana-restores",
}
ENTRY_TAP_STUN_TEMPLATES = {
    "foundation.effects.entry_tap_stun_selected_permanent": "entry-tap-stun-selected-permanent",
}
SUBTYPE_ENTRY_COUNTER_TEMPLATES = {
    "foundation.effects.subtype_entry_optional_source_counter": "subtype-entry-optional-source-counter",
}
LAND_ENTRY_LIFE_TEMPLATES = {
    "foundation.effects.controlled_land_entry_life": "controlled-land-entry-life",
}
LIBRARY_TOP_LAND_TEMPLATES = {
    "foundation.effects.library_top_play_current_land": "library-top-play-current-land",
    "foundation.effects.library_top_land_reject_nonland": "library-top-land-reject-nonland",
}
LIBRARY_REORDER_TEMPLATES = {
    "foundation.effects.library_reorder_decline_shuffle": "library-reorder-decline-shuffle",
}
SEARCH_TEMPLATES = {
    "foundation.effects.basic_land_search_delivers_and_shuffles":
        "basic-land-search-delivers-and-shuffles",
    "foundation.effects.basic_land_search_selects_a_single_card":
        "basic-land-search-selects-a-single-card",
    "foundation.effects.entry_basic_land_search_accept":
        "entry-basic-land-search-accept",
}
PAYMENT_TEMPLATES = {
    "foundation.stack.counter_payment_preserves_target_spell": "counter-payment-preserves-target-spell",
    "foundation.stack.counter_payment_decline_counters_target_spell": "counter-payment-decline-counters-target-spell",
}
SACRIFICE_DISCARD_TEMPLATES = {
    "foundation.effects.unblocked_source_sacrifice_discards_defender":
        "unblocked-source-sacrifice-discards-defender",
}
MANA_TEMPLATES = {
    "foundation.mana.tap_mana_choice_damages_controller": "tap-mana-choice-damages-controller",
}
OPPONENT_LAND_MANA_TEMPLATES = {
    "foundation.mana.opponent_land_mana_color": "opponent-land-mana-color",
    "foundation.mana.opponent_land_mana_color_rejected": "opponent-land-mana-color-rejected",
}
LIBRARY_MANIFEST_TEMPLATES = {
    "foundation.effects.manifest_library_one": "manifest-library-one",
    "foundation.effects.manifest_library_two": "manifest-library-two",
}
AURA_ENTRY_TAP_TEMPLATES = {
    "foundation.effects.aura_entry_taps_attached_creature": "aura-entry-taps-attached-creature",
}
AURA_ABILITY_LOSS_TEMPLATES = {
    "foundation.effects.aura_removes_host_death_trigger": "aura-removes-host-death-trigger",
}
RESTRICTED_X_MANA_TEMPLATES = {
    "foundation.mana.drain_life_x_requires_actual_black": "drain-life-x-requires-actual-black",
}
CLASH_ENTRY_TEMPLATES = {
    "foundation.effects.clash_entry_counters": "clash-entry-counters",
    "foundation.effects.clash_entry_counters_tie": "clash-entry-counters-tie",
}
CONTROLLER_TURN_DISCARD_TEMPLATES = {
    "foundation.effects.controller_turn_discard": "controller-turn-discard",
    "foundation.effects.activated_chosen_discard_empty_hand": "activated-chosen-discard-empty-hand",
    "foundation.effects.activated_chosen_discard_rejects_opponent_turn":
        "activated-chosen-discard-rejects-opponent-turn",
}
SEPARATE_PUMP_TEMPLATES = {
    "foundation.effects.separate_target_pumps_target_departure": "separate-target-pumps-target-departure",
    "foundation.effects.three_target_pumps_reuse_target": "three-target-pumps-reuse-target",
}
DESTRUCTION_VALUE_TEMPLATES = {
    "foundation.effects.destruction_value_previous_controller":
        "destruction-value-previous-controller",
    "foundation.effects.destruction_value_indestructible_target":
        "destruction-value-indestructible-target",
}
LEAST_POWER_DESTRUCTION_TEMPLATES = {
    "foundation.effects.upkeep_least_power_indestructible_minimum":
        "upkeep-least-power-indestructible-minimum",
    "foundation.effects.upkeep_least_power_indestructible_tie":
        "upkeep-least-power-indestructible-tie",
}
RECIPROCAL_POWER_DAMAGE_TEMPLATES = {
    "foundation.effects.reciprocal_power_damage": "reciprocal-power-damage",
    "foundation.effects.reciprocal_power_damage_target_departs": "reciprocal-power-damage-target-departs",
}
MANA_KINDS = ("white", "blue", "black", "red", "green", "colorless")
SOURCE = {"kind": "Source"}
ANY_TARGET = {"kind": "DamageRecipient", "filter": {"kind": "Any"}}
TARGET_PERMANENT = {"Object": {"kind": "Permanent", "zones": ["Battlefield"]}}
ONE_TARGET = {"kind": "One", "args": {"kind": "Target", "args": {"slot": 0, "index": 0}}}
ONE_SOURCE = {"kind": "One", "args": SOURCE}
ABILITY_CONTROLLER = {"kind": "One", "args": {"kind": "AbilityController"}}
NO_ANNOUNCEMENT = {"modes": None, "targets": []}
SOURCE_ENTRY_EVENT = {"ZoneChange": {"from": None, "to": "Battlefield",
                                    "objects": {"kind": "SameObject", "args": SOURCE}}}
CREATURE_TARGET = {
    "kind": TARGET_PERMANENT,
    "filter": {"kind": "CardType", "args": "Creature"},
}


def operands(value, kind):
    return value["args"] if isinstance(value, dict) and value.get("kind") == kind else None


def literal(value):
    amount = operands(value, "Constant")
    return amount if type(amount) is int else None


def keyword_leaf(keyword):
    while (wrapper := operands(keyword, "WithReminder")) is not None:
        keyword = wrapper["keyword"]
    return keyword


def mana_pool(symbols, copies=1, *, choose_hybrid_color=False):
    """Supply colored requirements plus colorless mana for generic costs."""
    if not isinstance(symbols, list):
        return None
    pool = Counter()
    for symbol in symbols:
        if isinstance(symbol, dict) and set(symbol) == {"Color"} and symbol["Color"].lower() in MANA_KINDS:
            pool[symbol["Color"].lower()] += 1
        elif isinstance(symbol, dict) and set(symbol) == {"Generic"} and type(symbol["Generic"]) is int:
            pool["colorless"] += symbol["Generic"]
        elif (choose_hybrid_color and isinstance(symbol, dict) and set(symbol) == {"Hybrid"}
              and len(symbol["Hybrid"]) == 2 and all(color.lower() in MANA_KINDS[:-1] for color in symbol["Hybrid"])):
            pool[symbol["Hybrid"][0].lower()] += 1
        else:
            return None
    return template.render(template.Counts(tuple(
        (color, copies * pool[color]) for color in MANA_KINDS if pool[color]
    )))


def sole_spell_effect(card):
    """Return the announcements and operation of an entire single-effect spell."""
    program = spell_operations(card)
    if program is None:
        return None
    targets, effects = program
    return (targets, effects[0]) if len(effects) == 1 else None


def spell_operations(card):
    """Return target declarations and ordered effects of an entire nonmodal spell."""
    if card["characteristics"]["card_types"] not in (["Instant"], ["Sorcery"]):
        return None
    abilities = card["abilities"]
    if len(abilities) != 1 or (ability := operands(without_presentation(abilities[0]), "Spell")) is None:
        return None
    announcement = ability["announcement"]
    targets, instructions = announcement["targets"], ability["body"]["instructions"]
    if announcement["modes"] is not None:
        return None
    effects = [operands(instruction, "Effect") for instruction in instructions]
    if any(effect is None for effect in effects):
        return None
    return targets, [effect["operation"] for effect in effects]


def spell(card):
    """Return one complete effect and its single unrestricted target declaration."""
    decoded = sole_spell_effect(card)
    if decoded is None:
        return None
    targets, operation = decoded
    target = one_fixed_target(targets)
    return (target, operation) if target is not None else None


def one_fixed_target(targets):
    return one_target_slot(targets, {"Exactly": {"kind": "Constant", "args": 1}})


def one_target_slot(targets, count):
    if len(targets) != 1:
        return None
    target = targets[0]
    target_requirements = {
        "slot": 0, "count": count,
        "chooser": None, "constraints": [], "distribute": None, "players": None,
    }
    if any(target.get(field) != value for field, value in target_requirements.items()):
        return None
    return {"kind": target["kind"], "filter": target["filter"]}


def derive(card):
    decoded = spell(card)
    pool = mana_pool(card["characteristics"]["mana_cost"]) if decoded is not None else None
    if decoded is None or pool is None:
        return None
    target, operation = decoded
    if target == ANY_TARGET and (amount := constant_source_damage(operation)) is not None:
        return "foundation.effects.spell_damage_any_target_damages_player", {
            "amount": amount, "pool": pool,
        }
    if target == CREATURE_TARGET and (effect := operands(operation, "CreateContinuousEffect")) is not None:
        return pump(effect, pool)
    return None


def constant_source_damage(operation):
    damage = operands(operation, "DealDamage")
    amount = literal(damage["amount"]) if damage is not None else None
    if amount is not None and amount > 0 and damage == {
        "amount": {"kind": "Constant", "args": amount}, "source": SOURCE,
        "recipients": {"kind": "Targets", "args": 0}, "preventable": True,
    }:
        return amount
    return None


def without_presentation(ability):
    while (presented := operands(ability, "WithPresentation")) is not None:
        ability = presented["ability"]
    return ability


def unannounced_activation(ability, origin):
    ability = operands(ability, "Activated")
    if ability is None or ability["origin"] != origin or ability["announcement"] != NO_ANNOUNCEMENT:
        return None
    once = ability["limits"]["once_each_turn"]
    if type(once) is not bool or ability["limits"] != ordinary_activation_limits(once):
        return None
    return ability


def ordinary_activation_limits(once_each_turn=False):
    return {
        "activators": None, "condition": None, "keyword": None, "modifiers": [],
        "once": False, "once_each_turn": once_each_turn, "sorcery": False,
    }


def activation_effect(ability, origin):
    ability = unannounced_activation(ability, origin)
    if ability is None:
        return None
    instructions = ability["body"]["instructions"]
    effect = operands(instructions[0], "Effect") if len(instructions) == 1 else None
    return (ability["cost"]["parts"], ability["limits"]["once_each_turn"],
            effect["operation"]) if effect is not None else None


def cycling_bindings(first_ability):
    scoped = operands(first_ability, "Scoped")
    if scoped is None or scoped["zones"] != ["Hand"] or scoped["condition"] is not None:
        return None
    activation = activation_effect(scoped["ability"], {"Cycling": {"search": None}})
    if activation is None:
        return None
    parts, once, operation = activation
    if not once and len(parts) == 2 and parts[1] == {"Discard": {
        "count": {"kind": "Constant", "args": 1},
        "filter": {"kind": "SameObject", "args": SOURCE}, "random": False,
    }} and operands(operation, "Draw") == {
        "amount": {"kind": "Constant", "args": 1}, "players": ABILITY_CONTROLLER,
    }:
        pool = mana_pool(parts[0].get("Mana")) if isinstance(parts[0], dict) else None
        if pool is not None:
            return {"pool": pool}
    return None


def basic_landcycling_instances(card, source):
    matching = []
    for position, ability in enumerate(printed_abilities(card, source["oracle_text"]), 1):
        pool = basic_landcycling_pool(ability)
        if pool is not None:
            matching.append((position, pool))
    if len(matching) != 1:
        return []
    position, pool = matching[0]
    return proposed_instances(source, pool, [
        ("basic-landcycling", "typecycling_basic_land", {"position": position}),
    ])


def basic_landcycling_pool(ability):
    scoped = operands(ability, "Scoped")
    if scoped is None or scoped["zones"] != ["Hand"] or scoped["condition"] is not None:
        return None
    activated = without_presentation(scoped["ability"])
    origin = operands(activated, "Activated")
    if origin is None or not isinstance(origin["origin"], dict):
        return None
    cycling = origin["origin"].get("Cycling")
    if cycling is None or not basic_land_filter(cycling["search"]):
        return None
    activation = unannounced_activation(activated, origin["origin"])
    if activation is None or activation["limits"]["once_each_turn"]:
        return None
    one = {"kind": "Constant", "args": 1}
    parts = activation["cost"]["parts"]
    if len(parts) != 2 or not isinstance(parts[0], dict) or parts[1] != {"Discard": {
        "count": one, "filter": {"kind": "SameObject", "args": SOURCE}, "random": False,
    }}:
        return None
    effects = [operands(instruction, "Effect") for instruction in activation["body"]["instructions"]]
    if len(effects) != 4 or any(effect is None for effect in effects):
        return None
    search, reveal, move, shuffle = (effect["operation"] for effect in effects)
    search = operands(search, "Search")
    if search is None or search != {
        "searcher": ABILITY_CONTROLLER["args"], "library_owner": ABILITY_CONTROLLER["args"],
        "top": None, "choices": search["choices"], "also": [], "either": False, "outside": False,
    } or len(search["choices"]) != 1:
        return None
    choice = search["choices"][0]
    if (choice["count"] != {"UpTo": one} or choice["constraints"]
            or not basic_land_filter(choice["filter"])):
        return None
    selected = {"kind": "Selected", "args": effects[0]["result"]}
    if (operands(reveal, "Reveal") != {"objects": selected}
            or operands(move, "Move") != {
                "objects": selected, "qualifiers": [],
                "destination": {"OwnersHand": {"counters": [], "states": []}},
            } or operands(shuffle, "Shuffle") != {"players": ABILITY_CONTROLLER, "excluding": None}):
        return None
    return mana_pool(parts[0].get("Mana"))


def basic_land_filter(value):
    filters = operands(value, "AllOf")
    return filters is not None and len(filters) == 2 and all(
        test in filters for test in (
            {"kind": "Supertype", "args": "Basic"}, {"kind": "CardType", "args": "Land"},
        )
    )


def printed_abilities(card, oracle_text):
    # The export orders abilities but carries no source spans. Use printed
    # line boundaries to count keyword lists as a single printed position.
    # The AST supplies every semantic operand.
    text = re.sub(r"\([^()]*\)", "", oracle_text)
    if "(" in text or ")" in text:
        return []
    abilities = [without_presentation(ability) for ability in card["abilities"]]
    cursor = 0
    result = []
    for line in (line.strip() for line in text.splitlines() if line.strip()):
        if cursor == len(abilities):
            return []
        ability = abilities[cursor]
        count = len(re.split(r"[,;]", line)) if ability["kind"] == "Keyword" else 1
        if len(abilities) - cursor < count or (count > 1 and any(
                part["kind"] != "Keyword" for part in abilities[cursor:cursor + count])):
            return []
        cursor += count
        result.append(ability)
    return result if cursor == len(abilities) else []


def chosen_source_type_instances(card, source):
    """Bind a mana-only resolution choice that sets the source's creature type."""
    characteristics = card["characteristics"]
    stats = characteristics["power_toughness"]
    if ("Creature" not in characteristics["card_types"] or not isinstance(stats, list)
            or len(stats) != 2 or any(type(stat) is not int for stat in stats)):
        return []
    choice = {
        "choosers": ABILITY_CONTROLLER, "kind": "CreatureType",
        "terms": {"count": {"Exactly": {"kind": "Constant", "args": 1}},
                  "options": [], "except": [], "secret": False,
                  "unchosen": False, "random": False, "ordered": False},
    }
    change = {
        "source": SOURCE, "affected": {"Objects": ONE_SOURCE},
        "changes": [{"kind": "ChosenType", "args": {"kind": "CreatureType", "mode": "Set"}}],
        "duration": "EndOfTurn", "evaluation": "Snapshot",
    }
    limits = {
        "activators": None, "condition": None, "keyword": None, "modifiers": [],
        "once": False, "once_each_turn": False, "sorcery": False,
    }
    proposals = []
    for position, node in enumerate(printed_abilities(card, source["oracle_text"]), 1):
        ability = operands(node, "Activated")
        if (ability is None or ability["origin"] != "Ordinary" or ability["limits"] != limits
                or ability["announcement"] != NO_ANNOUNCEMENT):
            continue
        instructions = [operands(instruction, "Effect") for instruction in ability["body"]["instructions"]]
        if len(instructions) != 2 or any(effect is None for effect in instructions):
            continue
        first, second = (effect["operation"] for effect in instructions)
        if operands(first, "ChooseValue") != choice or operands(second, "CreateContinuousEffect") != change:
            continue
        parts = ability["cost"]["parts"]
        if len(parts) != 1 or not isinstance(parts[0], dict):
            continue
        pool = mana_pool(parts[0].get("Mana"), copies=2)
        if pool is not None:
            proposals.extend(proposed_instances(source, pool, [
                (f"chosen-source-type-{position}", "chosen_source_type_replaces",
                 {"position": position, "power": stats[0], "toughness": stats[1]}),
            ]))
    return proposals


def destruction_surveil_instances(card, source):
    abilities = card["abilities"]
    if len(abilities) == 2 and operands(without_presentation(abilities[0]), "Mechanic") == {
        "mechanic": "Convoke", "amount": None, "cost": None, "filter": None,
    }:
        # The scenario supplies the full printed mana cost.
        card = {**card, "abilities": abilities[1:]}
    program = spell_operations(card)
    if program is None:
        return []
    targets, effects = program
    target = one_fixed_target(targets)
    if target is None or target["kind"] != TARGET_PERMANENT or len(effects) != 2:
        return []
    creature = CREATURE_TARGET["filter"]
    walker = {"kind": "CardType", "args": "Planeswalker"}
    restriction = target["filter"]
    if restriction != creature and operands(restriction, "AnyOf") not in (
        [creature, walker], [walker, creature],
    ):
        return []
    if operands(effects[0], "Destroy") != {"objects": ONE_TARGET, "regeneration": True}:
        return []
    surveil = operands(effects[1], "Surveil")
    if surveil is None or surveil["players"] != ABILITY_CONTROLLER:
        return []
    count = literal(surveil["amount"])
    pool = mana_pool(card["characteristics"]["mana_cost"])
    if count is None or not 1 <= count <= 16 or pool is None:
        return []
    return proposed_instances(source, pool, [
        ("destroy-then-surveil-indestructible", "destroy_then_surveil_indestructible", {}),
    ])


def activated_surveil_instances(card, source):
    matching = []
    for position, ability in enumerate(printed_abilities(card, source["oracle_text"]), 1):
        activation = activation_effect(ability, "Ordinary")
        if activation is None:
            continue
        parts, once, operation = activation
        if once or operands(operation, "Surveil") != {
            "players": ABILITY_CONTROLLER, "amount": {"kind": "Constant", "args": 1},
        }:
            continue
        if parts == ["TapSymbol"]:
            symbols = []
        elif len(parts) == 2 and isinstance(parts[0], dict) and parts[1] == "TapSymbol":
            symbols = parts[0].get("Mana")
        else:
            continue
        pool = mana_pool(symbols)
        if pool is not None:
            matching.append((position, pool))
    if len(matching) != 1:
        return []
    position, pool = matching[0]
    return proposed_instances(source, pool, [
        ("activated-surveil-one", "surveil_activated_single", {"position": position}),
    ])


def fixed_self_activation_bindings(card, template_name, oracle_text):
    if "Creature" not in card["characteristics"]["card_types"]:
        return None
    matching = []
    for position, ability in enumerate(printed_abilities(card, oracle_text), 1):
        activation = activation_effect(ability, "Ordinary")
        if activation is not None:
            bindings = self_activation_bindings(card, template_name, position, activation)
            if bindings is not None:
                matching.append(bindings)
    return matching[0] if len(matching) == 1 else None


def self_activation_bindings(card, template_name, position, activation):
    parts, once, operation = activation
    if len(parts) != 1 or not isinstance(parts[0], dict):
        return None
    rejects_repeat = template_name == "self-pump-once-each-turn-rejects-second-activation"
    if rejects_repeat and not once:
        return None
    pool = mana_pool(parts[0].get("Mana"), copies=2 if rejects_repeat else 1)
    if pool is None:
        return None
    if template_name == "self-regenerate-activation-survives-destruction":
        if not once and operands(operation, "CreateRegenerationShields") == {"objects": ONE_SOURCE}:
            return {"pool": pool, "position": position}
        return None
    continuous = operands(operation, "CreateContinuousEffect")
    if continuous is None or continuous != {
        "affected": {"Objects": ONE_SOURCE}, "changes": continuous["changes"],
        "duration": "EndOfTurn", "evaluation": "Snapshot", "source": SOURCE,
    }:
        return None
    changes = continuous["changes"]
    modifier = operands(changes[0], "Pump") if len(changes) == 1 else None
    stats = card["characteristics"]["power_toughness"]
    if modifier is None or stats is None:
        return None
    power, toughness = stats
    power_change, toughness_change = literal(modifier["power"]), literal(modifier["toughness"])
    if power_change is None or toughness_change is None or toughness + toughness_change <= 0:
        return None
    return {
        "pool": pool, "position": position, "power": power, "toughness": toughness,
        "power_change": power_change, "toughness_change": toughness_change,
    }


def retained_bindings(card, case_id, oracle_text):
    template_name = TEMPLATES[case_id]
    if template_name == "cycling-generic-two":
        if card["abilities"]:
            return cycling_bindings(without_presentation(card["abilities"][0]))
        return None
    if template_name.startswith(("self-pump-", "self-regenerate-")):
        return fixed_self_activation_bindings(card, template_name, oracle_text)
    result = derive(card)
    return result[1] if result is not None and result[0] == case_id else None


def pump(effect, pool):
    affected = {"Objects": {"kind": "One", "args": {"kind": "Target", "args": {"slot": 0, "index": 0}}}}
    if len(effect["changes"]) != 1 or (change := operands(effect["changes"][0], "Pump")) is None:
        return None
    power, toughness = literal(change["power"]), literal(change["toughness"])
    if power is None or toughness is None or effect != {
        "affected": affected, "changes": effect["changes"], "duration": "EndOfTurn",
        "evaluation": "Snapshot", "source": SOURCE,
    }:
        return None
    return "foundation.effects.spell_pump_target_changes_stats", {
        "power_change": power, "toughness_change": toughness, "pool": pool,
    }


def destruction_instances(card, source):
    decoded = spell(card)
    if decoded is None:
        return []
    target, operation = decoded
    destruction = {"objects": ONE_TARGET, "regeneration": True}
    if target["kind"] != TARGET_PERMANENT or operands(operation, "Destroy") != destruction:
        return []
    pool = mana_pool(card["characteristics"]["mana_cost"])
    if pool is None:
        return []
    restriction = target["filter"]
    artifact = {"kind": "CardType", "args": "Artifact"}
    enchantment = {"kind": "CardType", "args": "Enchantment"}
    if restriction == artifact:
        proposals = [
            ("destroy-artifact", "destroy_target_artifact", {}),
            ("destroy-artifact-rejects-enchantment", "destroy_target_artifact_rejects_enchantment", {}),
        ]
    elif operands(restriction, "AnyOf") in ([artifact, enchantment], [enchantment, artifact]):
        proposals = [
            ("destroy-union-artifact", "destroy_target_artifact_or_enchantment_resolves",
             {"target": "artifact", "other": "enchantment"}),
            ("destroy-union-enchantment", "destroy_target_artifact_or_enchantment_resolves",
             {"target": "enchantment", "other": "artifact"}),
            ("destroy-union-rejects-land", "destroy_target_artifact_or_enchantment_rejects_land", {}),
        ]
    else:
        return []
    return proposed_instances(source, pool, proposals)


def owner_hand_instances(card, source):
    decoded = spell(card)
    if decoded is None:
        return []
    target, operation = decoded
    move = {
        "objects": ONE_TARGET, "destination": {"OwnersHand": {"counters": [], "states": []}},
        "qualifiers": [],
    }
    if target["kind"] != TARGET_PERMANENT or operands(operation, "Move") != move:
        return []
    pool = mana_pool(card["characteristics"]["mana_cost"])
    if pool is None:
        return []
    plain = {"kind": "Any"}
    nonland = {"kind": "Not", "args": {"kind": "CardType", "args": "Land"}}
    if target["filter"] not in (plain, nonland, CREATURE_TARGET["filter"]):
        return []
    proposals = [("owner-hand-creature", "move_target_to_owner_hand", {})]
    if target["filter"] == plain:
        proposals.append(("owner-hand-land", "move_target_to_owner_hand",
                          {"target": "island", "other": "bears"}))
    else:
        proposals.append(("owner-hand-rejects-land", "move_target_to_owner_hand_rejects_land", {}))
    return proposed_instances(source, pool, proposals)


def exile_type_union_instances(card, source):
    decoded = spell(card)
    if decoded is None:
        return []
    target, operation = decoded
    exile = {
        "objects": ONE_TARGET,
        "destination": {"Exile": {"visibility": "FaceUp", "arrival": {"counters": [], "states": []}}},
        "qualifiers": [],
    }
    alternatives = operands(target["filter"], "AnyOf")
    if target["kind"] != TARGET_PERMANENT or operands(operation, "Move") != exile or alternatives is None:
        return []
    witness_types = {"Artifact", "Creature", "Enchantment", "Land"}
    allowed = {operands(part, "CardType") for part in alternatives}
    if not 1 < len(allowed) == len(alternatives) or not allowed <= witness_types:
        return []
    pool = mana_pool(card["characteristics"]["mana_cost"])
    if pool is None:
        return []
    kinds = sorted(kind.lower() for kind in allowed)
    proposals = [
        (f"exile-type-union-{kind}", "exile_type_union_resolves", {"target_type": kind})
        for kind in kinds
    ]
    for kind in sorted(witness_types - allowed):
        excluded = kind.lower()
        proposals.append((f"exile-type-union-rejects-{excluded}", "exile_type_union_rejects_type", {
            "legal_type": kinds[0], "illegal_type": excluded,
        }))
    return proposed_instances(source, pool, proposals)


def combat_damage_draw_instances(card, source):
    characteristics = card["characteristics"]
    stats = characteristics["power_toughness"]
    if (characteristics["card_types"] != ["Creature"] or not isinstance(stats, list)
            or len(stats) != 2 or any(type(stat) is not int for stat in stats)):
        return []
    power, toughness = stats
    if not 1 <= power < 5 or toughness <= 0:
        return []
    abilities = [without_presentation(ability) for ability in card["abilities"]]
    triggers = []
    for ability in abilities:
        if (trigger := operands(ability, "Triggered")) is not None:
            triggers.append(trigger)
        elif keyword_leaf(operands(ability, "Keyword")) != {"kind": "Prowess"}:
            return []
    if len(triggers) != 1:
        return []
    trigger = triggers[0]
    damage = {"Damage": {
        "source_kind": "Permanent", "sources": {"kind": "SameObject", "args": SOURCE},
        "recipients": {"Players": {"kind": "All"}}, "kind": "Combat",
        "grouping": "SourceRecipient", "subject": "Source",
    }}
    if (trigger["event"] != damage or trigger["intervening_if"] is not None
            or trigger["limits"] != {"per_turn": None, "total": None}
            or trigger["announcement"] != {"modes": None, "targets": []}):
        return []
    instructions = trigger["body"]["instructions"]
    effect = operands(instructions[0], "Effect") if len(instructions) == 1 else None
    if effect is None or operands(effect["operation"], "Draw") != {
            "players": ABILITY_CONTROLLER, "amount": {"kind": "Constant", "args": 1}}:
        return []
    return proposed_instances(source, None, [
        ("source-combat-draw-unblocked", "source_combat_draw_unblocked", {"life_after": 20 - power}),
        ("source-combat-draw-blocked", "source_combat_draw_blocked", {"blocker_damage": power}),
    ], section="combat")


def sole_entry_effect(card):
    if len(card["abilities"]) != 1:
        return None
    trigger = operands(without_presentation(card["abilities"][0]), "Triggered")
    if trigger is None or trigger["event"] != {"ZoneChange": {
        "from": None, "to": "Battlefield", "objects": {"kind": "SameObject", "args": SOURCE},
    }} or trigger["announcement"]["modes"] is not None or trigger["intervening_if"] is not None:
        return None
    if trigger["limits"] != {"per_turn": None, "total": None}:
        return None
    instructions = trigger["body"]["instructions"]
    effect = operands(instructions[0], "Effect") if len(instructions) == 1 else None
    return (trigger["announcement"], effect["operation"]) if effect is not None else None


def clash_combat_only_static(ability):
    static = operands(ability, "Static")
    if static is None or static["kind"] != "Ordinary" or static["affected"] != {"Objects": ONE_SOURCE}:
        return False
    changes = static["changes"]
    if len(changes) != 1:
        return False
    return operands(changes[0], "Rule") in (
        {"Prohibit": {"Block": {"kind": "Any"}}},
        {"RequireCombat": {
            "action": {"BeBlocked": {"kind": "CardType", "args": "Creature"}}, "amount": "Each",
        }},
    )


def clash_entry_instances(card, source):
    characteristics = card["characteristics"]
    if characteristics["card_types"] != ["Creature"]:
        return []
    power_toughness = characteristics["power_toughness"]
    pool = mana_pool(characteristics["mana_cost"])
    if power_toughness is None or power_toughness[1] <= 0 or pool is None:
        return []
    abilities = [without_presentation(ability) for ability in card["abilities"]]
    triggers = [ability for ability in abilities if not clash_combat_only_static(ability)]
    entry = sole_entry_effect({"abilities": triggers})
    if entry is None or entry[0] != NO_ANNOUNCEMENT:
        return []
    clash = operands(entry[1], "Clash")
    if (clash is None or clash["actor"] != ABILITY_CONTROLLER
            or clash["opponents"] != {"kind": "OpponentsOf", "args": ABILITY_CONTROLLER["args"]}
            or clash["lost"] != [{"instructions": []}] or len(clash["won"]) != 1):
        return []
    instructions = clash["won"][0]["instructions"]
    effect = operands(instructions[0], "Effect") if len(instructions) == 1 else None
    placement = operands(effect["operation"], "PutCounters") if effect is not None else None
    if placement is None or len(placement["placements"]) != 1:
        return []
    counter = placement["placements"][0]
    count = literal(counter["amount"])
    if (count is None or count <= 0 or counter["kind"] != {"PowerToughness": [1, 1]}
            or counter["recipients"] != {"kind": "Objects", "args": ONE_SOURCE}
            or counter["selection"] is not None):
        return []
    return proposed_instances(source, pool, [
        ("clash-entry-counters", "clash_entry_counters", {"counters": count}),
        ("clash-entry-counters-tie", "clash_entry_counters_tie", {"power": power_toughness[0]}),
    ])


def controller_turn_discard_instances(card, source):
    controller = ABILITY_CONTROLLER["args"]
    limits = {**ordinary_activation_limits(),
              "condition": {"kind": "PlayerIsActive", "args": controller}}
    one = {"kind": "Constant", "args": 1}
    announcement = {"modes": None, "targets": [{
        "chooser": None, "constraints": [], "count": {"Exactly": one}, "distribute": None,
        "filter": {"kind": "Any"}, "kind": "Player", "players": {"kind": "All"}, "slot": 0,
    }]}
    discard = {"players": {"kind": "One", "args": {"kind": "Target", "args": {"slot": 0, "index": 0}}},
               "amount": one, "random": False}
    for ordinal, node in enumerate(printed_abilities(card, source["oracle_text"]), 1):
        ability = operands(node, "Activated")
        if (ability is None or ability["origin"] != "Ordinary" or ability["limits"] != limits
                or ability["announcement"] != announcement):
            continue
        instructions = ability["body"]["instructions"]
        effect = operands(instructions[0], "Effect") if len(instructions) == 1 else None
        if effect is None or operands(effect["operation"], "Discard") != discard:
            continue
        costs = ability["cost"]["parts"]
        if costs == ["TapSymbol"]:
            pool = mana_pool([])
        elif (len(costs) == 2 and costs[1] == "TapSymbol"
              and isinstance(costs[0], dict) and set(costs[0]) == {"Mana"}):
            pool = mana_pool(costs[0]["Mana"])
        else:
            continue
        if pool is not None:
            return proposed_instances(source, pool, [
                (scenario, case_id.rsplit(".", maxsplit=1)[1], {"ordinal": ordinal})
                for case_id, scenario in CONTROLLER_TURN_DISCARD_TEMPLATES.items()
            ])
    return []


def separate_pump_instances(card, source):
    spell = spell_operations(card)
    if spell is None:
        return []
    targets, operations = spell
    if len(targets) not in (2, 3) or len(targets) != len(operations):
        return []
    if len(targets) == 2 and card["characteristics"]["card_types"] != ["Instant"]:
        return []
    modifiers = []
    for slot, (target, operation) in enumerate(zip(targets, operations)):
        required = {"slot": slot, "count": {"Exactly": {"kind": "Constant", "args": 1}},
                    "chooser": None, "constraints": [], "distribute": None, "players": None,
                    **CREATURE_TARGET}
        if target != required:
            return []
        effect = operands(operation, "CreateContinuousEffect")
        object_ref = {"kind": "Target", "args": {"slot": slot, "index": 0}}
        if (effect is None or effect["source"] != SOURCE or effect["duration"] != "EndOfTurn"
                or effect["evaluation"] != "Snapshot"
                or effect["affected"] != {"Objects": {"kind": "One", "args": object_ref}}
                or len(effect["changes"]) != 1):
            return []
        pump = operands(effect["changes"][0], "Pump")
        if pump is None or any(literal(pump[stat]) is None for stat in ("power", "toughness")):
            return []
        modifiers.append((literal(pump["power"]), literal(pump["toughness"])))
    pool = mana_pool(card["characteristics"]["mana_cost"])
    if pool is None:
        return []
    if len(targets) == 2:
        power, toughness = modifiers[0]
        name = "separate-target-pumps-target-departure"
    else:
        power, toughness = map(sum, zip(*modifiers))
        name = "three-target-pumps-reuse-target"
    if 10 + toughness <= 0:
        return []
    return proposed_instances(source, pool, [
        (name, name.replace("-", "_"), {"power": 10 + power, "toughness": 10 + toughness}),
    ])


def destruction_value_instances(card, source):
    program = spell_operations(card)
    if program is None:
        return []
    targets, operations = program
    target = one_fixed_target(targets)
    if target is None or target["kind"] != TARGET_PERMANENT or len(operations) != 2:
        return []
    if operands(operations[0], "Destroy") != {"objects": ONE_TARGET, "regeneration": False}:
        return []
    controller = {"kind": "One", "args": {"kind": "ControllerOf", "args": ONE_TARGET["args"]}}
    mana_value = {"kind": "ObjectProperty", "args": {
        "object": ONE_TARGET["args"], "property": "ManaValue", "information": "CurrentOrLastKnown",
    }}
    if (target["filter"] == {"kind": "CardType", "args": "Artifact"}
            and operands(operations[1], "GainLife") == {"players": controller, "amount": mana_value}):
        life = 23
    elif (target["filter"] == {"kind": "Subtype", "args": "Wall"}
          and operands(operations[1], "DealDamage") == {
              "source": SOURCE, "recipients": {"kind": "Players", "args": controller},
              "amount": mana_value, "preventable": True,
          }):
        life = 17
    else:
        return []
    pool = mana_pool(card["characteristics"]["mana_cost"])
    if pool is None:
        return []
    return proposed_instances(source, pool, [
        (filename, case_id.rsplit(".", maxsplit=1)[1], {"life": life})
        for case_id, filename in DESTRUCTION_VALUE_TEMPLATES.items()
    ])


def least_power_destruction_instances(card, source):
    creature = {"kind": "CardType", "args": "Creature"}

    def creatures(predicate):
        return {"kind": "Zone", "args": {
            "scope": {"Shared": "Battlefield"}, "kind": "Permanent", "filter": predicate,
        }}

    minimum = {"kind": "Aggregate", "args": {
        "aggregation": "Minimum", "objects": creatures(creature), "property": "Power",
    }}
    by_power = {"kind": "Property", "args": {
        "property": "Power", "test": {"kind": "Compare", "args": {
            "comparison": "Equal", "value": minimum,
        }},
    }}
    destroyable = {"kind": "Not", "args": {"kind": "HasKeyword", "args": {"kind": "Indestructible"}}}
    event = {"Turn": {"point": "UpkeepBegins", "players": ABILITY_CONTROLLER}}
    for node in card["abilities"]:
        trigger = operands(without_presentation(node), "Triggered")
        if (trigger is None or trigger["event"] != event
                or trigger["announcement"] != NO_ANNOUNCEMENT
                or trigger["intervening_if"] is not None
                or trigger["limits"] != {"per_turn": None, "total": None}):
            continue
        steps = [operands(instruction, "Effect") for instruction in trigger["body"]["instructions"]]
        if len(steps) != 2 or any(step is None for step in steps):
            continue
        selection, destruction = steps
        choice = operands(selection["operation"], "ChooseObjects")
        if (choice is None or choice["player"] != ABILITY_CONTROLLER["args"]
                or choice["count"] != {"AsManyAsCan": {"kind": "Constant", "args": 1}}
                or choice["constraints"]):
            continue
        matching = operands(choice["objects"], "Matching")
        if (matching is None or matching["filter"] != destroyable
                or matching["objects"] not in (
                    creatures({"kind": "AllOf", "args": [creature, by_power]}),
                    creatures({"kind": "AllOf", "args": [by_power, creature]}),
                )):
            continue
        if operands(destruction["operation"], "Destroy") != {
            "objects": {"kind": "Selected", "args": selection["result"]}, "regeneration": False,
        }:
            continue
        return proposed_instances(source, None, [
            (filename, case_id.rsplit(".", maxsplit=1)[1], {})
            for case_id, filename in LEAST_POWER_DESTRUCTION_TEMPLATES.items()
        ])
    return []


def reciprocal_power_damage_instances(card, source):
    characteristics = card["characteristics"]
    stats = characteristics["power_toughness"]
    if ("Creature" not in characteristics["card_types"] or not isinstance(stats, list)
            or len(stats) != 2 or any(type(number) is not int for number in stats)
            or not 1 <= stats[0] < 8 or stats[1] <= 1):
        return []

    def damage(damager, recipient):
        return {
            "source": damager,
            "recipients": {"kind": "Objects", "args": {"kind": "One", "args": recipient}},
            "amount": {"kind": "ObjectProperty", "args": {
                "object": damager, "property": "Power", "information": "CurrentOrLastKnown",
            }},
            "preventable": True,
        }

    target_object = ONE_TARGET["args"]
    sequence = [damage(SOURCE, target_object), damage(target_object, SOURCE)]
    unrestricted = {
        "activators": None, "condition": None, "keyword": None, "modifiers": [],
        "once": False, "once_each_turn": False, "sorcery": False,
    }
    for position, node in enumerate(printed_abilities(card, source["oracle_text"]), 1):
        ability = operands(node, "Activated")
        if ability is None or ability["origin"] != "Ordinary" or ability["limits"] != unrestricted:
            continue
        announcement = ability["announcement"]
        target = one_fixed_target(announcement["targets"])
        if (announcement["modes"] is not None or target is None or target["kind"] != TARGET_PERMANENT
                or target["filter"] != {"kind": "CardType", "args": "Creature"}):
            continue
        parts = ability["cost"]["parts"]
        if parts == ["TapSymbol"]:
            pool = mana_pool([])
        elif len(parts) == 2 and parts[1] == "TapSymbol" and isinstance(parts[0], dict):
            pool = mana_pool(parts[0].get("Mana"))
        else:
            continue
        effects = [operands(step, "Effect") for step in ability["body"]["instructions"]]
        if pool is None or any(step is None for step in effects):
            continue
        if [operands(step["operation"], "DealDamage") for step in effects] != sequence:
            continue
        return proposed_instances(source, pool, [
            ("reciprocal-power-damage", "reciprocal_power_damage",
             {"position": position, "power": stats[0]}),
            ("reciprocal-power-damage-target-departs", "reciprocal_power_damage_target_departs",
             {"position": position}),
        ])
    return []


def defending_player_draw_instances(card, source):
    if "Creature" not in card["characteristics"]["card_types"]:
        return []
    triggers = [without_presentation(ability) for ability in card["abilities"]]
    triggers = [ability for ability in triggers if ability["kind"] != "Keyword"]
    if len(triggers) != 1:
        return []
    trigger = operands(triggers[0], "Triggered")
    event = {"Object": {"event": "Attacks", "objects": {"kind": "SameObject", "args": SOURCE}}}
    if (trigger is None or trigger["event"] != event
            or trigger["intervening_if"] is not None or trigger["announcement"] != NO_ANNOUNCEMENT
            or trigger["limits"] != {"per_turn": None, "total": None}):
        return []
    instructions = trigger["body"]["instructions"]
    optional = operands(instructions[0], "Optional") if len(instructions) == 1 else None
    defender = {"kind": "DefendingPlayerOf", "args": SOURCE}
    if optional is None or optional["decider"] != defender:
        return []
    instructions = optional["body"]["instructions"]
    effect = operands(instructions[0], "Effect") if len(instructions) == 1 else None
    if effect is None or operands(effect["operation"], "Draw") != {
        "players": {"kind": "One", "args": defender}, "amount": {"kind": "Constant", "args": 1},
    }:
        return []
    return proposed_instances(source, None, [
        (filename, case_id.rsplit(".", maxsplit=1)[1], {})
        for case_id, filename in DEFENDING_PLAYER_DRAW_TEMPLATES.items()
    ])


def parley_instances(card, source):
    """Check that a single nonland top yields one typed token, then both players draw."""
    if card["characteristics"]["card_types"] not in (["Sorcery"], ["Instant"]):
        return []
    abilities = card["abilities"]
    if len(abilities) != 1 or (spell := operands(without_presentation(abilities[0]), "Spell")) is None:
        return []
    if spell["announcement"] != {"targets": [], "modes": None}:
        return []
    effects = [operands(node, "Effect") for node in spell["body"]["instructions"]]
    if len(effects) != 3 or any(effect is None for effect in effects):
        return []
    reveal, reward, draw = effects
    all_players = {"kind": "All"}
    if operands(reveal["operation"], "Reveal") != {
        "objects": {"kind": "LibraryTops", "args": all_players},
    } or operands(draw["operation"], "Draw") != {
        "players": all_players, "amount": {"kind": "Constant", "args": 1},
    }:
        return []
    creation = operands(reward["operation"], "CreateTokens")
    if creation is None or creation["players"] != ABILITY_CONTROLLER or creation["entry"] != {
        "controller": None, "counters": [], "states": [], "tapped": False,
    } or len(creation["tokens"]) != 1:
        return []
    token = creation["tokens"][0]
    if token["words"] != "CreatingEffect" or operands(token["amount"], "CountObjects") != {
        "kind": "Matching", "args": {
            "objects": {"kind": "Observed", "args": reveal["result"]},
            "filter": {"kind": "Not", "args": {"kind": "CardType", "args": "Land"}},
        },
    }:
        return []
    definition = token["recipe"].get("Defined")
    if definition is None or definition["name"] != "FromSubtypes" or definition["supertypes"]:
        return []
    if definition["card_types"] != ["Creature"] or definition["chosen_color"]             or definition["chosen_creature_type"] or definition["abilities_of"] is not None:
        return []
    stats = definition["power_toughness"]
    if stats is None:
        return []
    power, toughness = map(literal, stats)
    if power is None or toughness is None or toughness <= 0:
        return []
    colors, subtypes = definition["colors"], definition["subtypes"]
    if any(color.lower() not in MANA_KINDS[:-1] for color in colors):
        return []
    pool = mana_pool(card["characteristics"]["mana_cost"])
    if pool is None:
        return []
    return proposed_instances(source, pool, [
        ("parley-mixed", "mixed", {
            "power": power, "toughness": toughness,
            "colors": template.render(template.Items(tuple(template.Word(color.lower()) for color in colors))),
            "subtypes": template.render(template.Items(tuple(subtypes))),
        }),
        ("parley-all-lands", "all_lands", {}),
    ], section="parley")


def magecraft_counter_instances(card, source):
    """Bind an unrestricted source-counter trigger for matching casts and copies."""
    characteristics = card["characteristics"]
    if characteristics["card_types"] != ["Creature"]:
        return []
    stats = characteristics["power_toughness"]
    if not isinstance(stats, list) or len(stats) != 2 or any(type(stat) is not int for stat in stats):
        return []
    power, toughness = stats
    if toughness <= 0:
        return []
    abilities = card["abilities"]
    if len(abilities) != 1:
        return []
    trigger = operands(without_presentation(abilities[0]), "Triggered")
    if trigger is None or trigger["announcement"] != {"targets": [], "modes": None}:
        return []
    if trigger["intervening_if"] is not None or trigger["limits"] != {"per_turn": None, "total": None}:
        return []
    spells = {"kind": "AnyOf", "args": [
        {"kind": "CardType", "args": "Instant"}, {"kind": "CardType", "args": "Sorcery"},
    ]}
    events = [{"Spell": {"event": event, "players": ABILITY_CONTROLLER, "spells": spells}}
              for event in ("Cast", "Copy")]
    if trigger["event"] != {"AnyOf": events}:
        return []
    steps = trigger["body"]["instructions"]
    placement = operands(steps[0], "Effect") if len(steps) == 1 else None
    counters = operands(placement["operation"], "PutCounters") if placement is not None else None
    if counters is None or len(counters["placements"]) != 1:
        return []
    [counter] = counters["placements"]
    if counter["kind"] != {"PowerToughness": [1, 1]} or counter["selection"] is not None:
        return []
    if counter["recipients"] != {"kind": "Objects", "args": {"kind": "One", "args": {"kind": "Source"}}}:
        return []
    amount = literal(counter["amount"])
    if amount is None or not 1 <= amount <= 31:
        return []
    gained = 4 * amount
    return proposed_instances(source, None, [
        ("magecraft-counter-cast-copy", "counter_cast_copy_template", {
            "counters": gained, "power": power + gained, "toughness": toughness + gained,
        }),
        ("magecraft-nonmatching-actions", "nonmatching_actions", {
            "power": power, "toughness": toughness,
        }),
    ], section="magecraft")


def firebending_instances(card, source):
    """Spend the printed fixed attack mana and check the idle near miss."""
    creature = "Creature" in card["characteristics"]["card_types"]
    if not creature:
        return []
    mechanics = [
        operands(without_presentation(node), "Mechanic")
        for node in card["abilities"]
    ]
    firebending = [node for node in mechanics if node and node["mechanic"] == "Firebending"]
    if len(firebending) != 1:
        return []
    mechanic = firebending[0]
    amount = operands(mechanic["amount"], "Constant") if mechanic["amount"] else None
    if mechanic["cost"] is not None or mechanic["filter"] is not None:
        return []
    if not isinstance(amount, int) or not 1 <= amount <= 127:
        return []
    return proposed_instances(source, None, [
        ("firebending-printed-mana", "fixed", {"amount": amount}),
        ("firebending-idle", "not_attacking", {"amount": 1}),
    ], section="firebending")


def target_count_division_instances(card, source):
    """Bind the two-target payment and underpayment cases to evenly divided X."""
    if card["characteristics"]["mana_cost"] != ["X", {"Color": "Red"}]:
        return []
    abilities = list(printed_abilities(card, source["oracle_text"]))
    if len(abilities) != 2:
        return []
    cost = operands(abilities[0], "Casting")
    spell = operands(abilities[1], "Spell")
    if cost is None or spell is None:
        return []
    additional = cost.get("AdditionalCost")
    if additional is None or additional["optional"] or additional["repetition"] != {"TargetsBeyond": 1}:
        return []
    parts = additional["cost"]["parts"]
    if len(parts) != 1 or list(parts[0]) != ["Mana"]:
        return []
    mana = parts[0]["Mana"]
    if len(mana) != 1 or not isinstance(mana[0], dict):
        return []
    amount = mana[0].get("Generic")
    if not isinstance(amount, int) or amount < 1 or amount > 127:
        return []
    if spell["announcement"] != {"modes": None, "targets": [{
        "chooser": None, "constraints": [], "count": "AnyNumber", "distribute": None,
        "filter": {"kind": "Any"}, "kind": "DamageRecipient", "players": None, "slot": 0,
    }]}:
        return []
    instructions = spell["body"]["instructions"]
    effect = operands(instructions[0], "Effect") if len(instructions) == 1 else None
    if effect is None or operands(effect["operation"], "DealDamageWith") != {
        "amount": {"kind": "AnnouncedX"}, "recipients": {"kind": "Targets", "args": 0},
        "rider": {"DividedEvenly": "Down"}, "source": SOURCE,
    }:
        return []
    return [
        *proposed_instances(source, "{ red: 1, colorless: " + str(3 + amount) + " }", [
            ("two-targets-paid", "target_count_cost_increase", {}),
        ], section="mana"),
        *proposed_instances(source, "{ red: 1, colorless: " + str(2 + amount) + " }", [
            ("two-targets-underpaid", "target_count_cost_rejects_underpayment", {}),
        ], section="mana"),
    ]


def library_manifest_instances(card, source):
    spell = sole_spell_effect(card)
    if spell is None or spell[0]:
        return []
    manifest = operands(spell[1], "Manifest")
    if (manifest is None or manifest["actor"] != ABILITY_CONTROLLER or manifest["cloak"]
            or manifest["entry"] != {"controller": None, "counters": [], "states": [], "tapped": False}):
        return []
    library_top = manifest["source"].get("TopOfLibrary") if isinstance(manifest["source"], dict) else None
    if library_top is None or library_top["player"] != ABILITY_CONTROLLER["args"]:
        return []
    count = literal(library_top["count"])
    pool = mana_pool(card["characteristics"]["mana_cost"])
    if count not in (1, 2) or pool is None:
        return []
    quantity = {1: "one", 2: "two"}[count]
    return proposed_instances(source, pool, [
        (f"manifest-library-{quantity}", f"manifest_library_{quantity}", {}),
    ])


def aura_entry_tap_instances(card, source):
    """Use a red 2/2 without flying as an eligible host and leave a second one untapped."""
    if source["layout"] != "normal" or "Aura" not in card["characteristics"]["subtypes"]:
        return []
    abilities = [without_presentation(node) for node in card["abilities"]]
    enchants = [operands(node, "Enchant") for node in abilities if node["kind"] == "Enchant"]
    triggers = [operands(node, "Triggered") for node in abilities if node["kind"] == "Triggered"]
    if len(enchants) != 1 or len(triggers) != 1:
        return []
    host = enchants[0]["hosts"].get("Permanents")
    creature = {"kind": "CardType", "args": "Creature"}
    if host != creature:
        filters = operands(host, "AllOf") if isinstance(host, dict) else None
        if filters is None or len(filters) != 2 or creature not in filters:
            return []
        qualifier = next(part for part in filters if part != creature)
        colors = operands(qualifier, "AnyOf")
        no_flying = {"kind": "Not", "args": {"kind": "HasKeyword", "args": {"kind": "Flying"}}}
        power_three = {"kind": "Property", "args": {"property": "Power", "test": {
            "kind": "Compare", "args": {"comparison": "LessOrEqual", "value": {"kind": "Constant", "args": 3}},
        }}}
        if (qualifier not in (no_flying, power_three)
                and not (colors and {"kind": "Color", "args": "Red"} in colors
                         and all(part["kind"] == "Color" for part in colors))):
            return []
    trigger = triggers[0]
    source_ref = {"kind": "Source"}
    entry = {"ZoneChange": {"from": None, "to": "Battlefield",
                            "objects": {"kind": "SameObject", "args": source_ref}}}
    if (trigger["event"] != entry or trigger["announcement"] != NO_ANNOUNCEMENT
            or trigger["intervening_if"] is not None
            or trigger["limits"] != {"per_turn": None, "total": None}):
        return []
    instructions = trigger["body"]["instructions"]
    step = operands(instructions[0], "Effect") if len(instructions) == 1 else None
    attached = {"kind": "One", "args": {"kind": "AttachedTo", "args": source_ref}}
    if step is None or operands(step["operation"], "SetTapped") != {"objects": attached, "tapped": True}:
        return []
    pool = mana_pool(card["characteristics"]["mana_cost"])
    return proposed_instances(source, pool, [
        ("entry-taps-attached-creature", "aura_entry_taps_attached_creature", {}),
    ]) if pool is not None else []


def aura_ability_loss_instances(card, source):
    if (source["layout"] != "normal" or "Aura" not in card["characteristics"]["subtypes"]
            or len(card["abilities"]) != 2):
        return []
    enchant, modifier = map(without_presentation, card["abilities"])
    creature = {"kind": "CardType", "args": "Creature"}
    if operands(enchant, "Enchant") != {"hosts": {"Permanents": creature}}:
        return []
    effects = operands(modifier, "Static")
    attached = {"kind": "One", "args": {"kind": "AttachedTo", "args": {"kind": "Source"}}}
    if (effects is None or effects["kind"] != "Ordinary"
            or effects["affected"] != {"Objects": attached}
            or sum(change["kind"] == "RemoveAllAbilities" for change in effects["changes"]) != 1):
        return []
    for change in effects["changes"]:
        kind = change["kind"]
        if kind == "SetBasePowerToughness":
            values = change["args"]
            power, toughness = literal(values["power"]), literal(values["toughness"])
            if power is None or toughness is None or not 1 <= toughness <= 9:
                return []
        elif kind == "SetCardTypes":
            if change["args"] != ["Creature"]:
                return []
        elif kind == "GrantKeyword":
            if change["args"] != {"kind": "Defender"}:
                return []
        elif kind not in {"RemoveAllAbilities", "CreatureTypes", "Colors", "SetName"}:
            return []
    pool = mana_pool(card["characteristics"]["mana_cost"])
    return proposed_instances(source, pool, [
        ("aura-removes-host-death-trigger", "aura_removes_host_death_trigger", {}),
    ]) if pool is not None else []


def restricted_x_mana_instances(card, source):
    """Expose actual mana type requirements on X despite spend-as permission."""
    if len(card["abilities"]) != 2:
        return []
    prefix, body = map(without_presentation, card["abilities"])
    casting = operands(prefix, "Casting")
    rule = casting.get("RestrictMana") if isinstance(casting, dict) else None
    colors = rule["filter"].get("Colors") if rule and isinstance(rule["filter"], dict) else None
    if not colors or rule["portion"] != "X" or "Black" not in colors or "White" in colors:
        return []
    program = spell_operations({**card, "abilities": [body]})
    if program is None or len(program[1]) != 2:
        return []
    targets, [damage, gain] = program
    target = one_fixed_target(targets)
    dealt = operands(damage, "DealDamage")
    gained = operands(gain, "GainLife")
    if (target is None or target["kind"] != "DamageRecipient" or target["filter"] != {"kind": "Any"}
            or dealt != {"source": {"kind": "Source"}, "amount": {"kind": "AnnouncedX"},
                         "recipients": {"kind": "Targets", "args": 0}, "preventable": True}
            or gained is None or gained["players"] != ABILITY_CONTROLLER):
        return []
    symbols = card["characteristics"]["mana_cost"]
    if symbols.count("X") != 1:
        return []
    rendered = mana_pool([symbol for symbol in symbols if symbol != "X"])
    if rendered is None:
        return []
    pool = dict(template.parse_binding(rendered).entries)
    # Count every eligible mana unit, even one initially intended for a printed symbol.
    amount = 1 + sum(pool.get(color.lower(), 0) for color in colors)
    pool["white"] = pool.get("white", 0) + amount
    return proposed_instances(source, template.render(template.Counts(tuple(pool.items()))), [
        ("x-requires-actual-mana", "drain_life_x_requires_actual_black", {"amount": amount}),
    ], section="mana")


def opponent_land_mana_instances(card, source):
    land = {"kind": "CardType", "args": "Land"}
    opponent = {"kind": "ControlledBy", "args": {
        "kind": "OpponentsOf", "args": ABILITY_CONTROLLER["args"],
    }}
    for position, node in enumerate(printed_abilities(card, source["oracle_text"]), 1):
        ability = operands(node, "Activated")
        if (ability is None or ability["origin"] != "Ordinary"
                or ability["announcement"] != NO_ANNOUNCEMENT
                or ability["cost"]["parts"] != ["TapSymbol"]
                or ability["limits"] != {
                    "activators": None, "condition": None, "keyword": None, "modifiers": [],
                    "once": False, "once_each_turn": False, "sorcery": False,
                }):
            continue
        instructions = ability["body"]["instructions"]
        effect = operands(instructions[0], "Effect") if len(instructions) == 1 else None
        mana = operands(effect["operation"], "AddMana") if effect is not None else None
        if mana is None or mana["players"] != ABILITY_CONTROLLER or mana["restriction"] is not None:
            continue
        production = mana["mana"].get("CouldProduce") if isinstance(mana["mana"], dict) else None
        if production is None or production["colors_only"] is not True:
            continue
        objects = operands(production["objects"], "Zone")
        if (objects is None or objects["scope"] != {"Shared": "Battlefield"}
                or objects["kind"] != "Permanent"
                or operands(objects["filter"], "AllOf") not in ([land, opponent], [opponent, land])):
            continue
        return proposed_instances(source, None, [
            ("opponent-land-color", "opponent_land_mana_color", {"position": position}),
            ("own-land-color-rejected", "opponent_land_mana_color_rejected",
             {"position": position, "color": "red"}),
            ("colorless-rejected", "opponent_land_mana_color_rejected",
             {"position": position, "color": "colorless"}),
        ], section="mana")
    return []


def global_land_mana_instances(card, source):
    """Reuse payment and nonland controls for extra mana of the actual produced type."""
    abilities = [node for node in printed_abilities(card, source["oracle_text"])
                 if node["kind"] != "Keyword"]
    if len(abilities) != 1:
        return []
    trigger = operands(abilities[0], "Triggered")
    event = {"Player": {
        "event": "TapsForMana", "players": {"kind": "All"},
        "objects": {"kind": "CardType", "args": "Land"},
    }}
    if (trigger is None or trigger["event"] != event or trigger["announcement"] != NO_ANNOUNCEMENT
            or trigger["intervening_if"] is not None
            or trigger["limits"] != {"per_turn": None, "total": None}):
        return []
    instructions = trigger["body"]["instructions"]
    effect = operands(instructions[0], "Effect") if len(instructions) == 1 else None
    if effect is None or operands(effect["operation"], "AddMana") != {
        "players": {"kind": "One", "args": {"kind": "EventSubject"}},
        "mana": "SameTypeAsProduced", "restriction": None,
    }:
        return []
    return proposed_instances(source, None, [
        (filename, case_id.rsplit(".", maxsplit=1)[-1], {})
        for case_id, filename in GLOBAL_LAND_MANA_TEMPLATES.items()
    ], section="mana")


def other_creature_entry_life_instances(card, source):
    """Bind life from unqualified creature entries that exclude the source."""
    if "Creature" not in card["characteristics"]["card_types"]:
        return []
    abilities = list(printed_abilities(card, source["oracle_text"]))
    if len(abilities) != 1:
        return []
    trigger = operands(abilities[0], "Triggered")
    if (trigger is None or trigger["announcement"] != NO_ANNOUNCEMENT
            or trigger["intervening_if"] is not None
            or trigger["limits"] != {"per_turn": None, "total": None}):
        return []
    entry = trigger["event"].get("ZoneChange")
    if entry is None or entry["from"] is not None or entry["to"] != "Battlefield":
        return []
    other = {"kind": "Not", "args": {"kind": "SameObject", "args": SOURCE}}
    creature = {"kind": "CardType", "args": "Creature"}
    filters = operands(entry["objects"], "AllOf")
    if filters not in ([other, creature], [creature, other]):
        return []
    instructions = trigger["body"]["instructions"]
    effect = operands(instructions[0], "Effect") if len(instructions) == 1 else None
    gain = operands(effect["operation"], "GainLife") if effect is not None else None
    if gain is None or gain["players"] != ABILITY_CONTROLLER:
        return []
    amount = literal(gain["amount"])
    if amount is None or not 0 < amount <= (2**31 - 21) // 2:
        return []
    return proposed_instances(source, None, [
        ("other-creature-entry-life", "unrestricted_creature_entry_life", {"amount": amount}),
    ])


def depletion_land_instances(card, source):
    if "Land" not in card["characteristics"]["card_types"]:
        return []
    abilities = list(printed_abilities(card, source["oracle_text"]))
    if len(abilities) != 3:
        return []
    guard, upkeep, mana = (operands(node, kind) for node, kind in zip(
        abilities, ("Conditional", "Triggered", "Activated"), strict=True,
    ))
    if guard is None or upkeep is None or mana is None:
        return []

    one_source = {"kind": "One", "args": SOURCE}
    counter = {"Named": "DepletionCounter"}
    condition = operands(guard["condition"], "ObjectMatches")
    if condition is None or condition["object"] != SOURCE or guard["otherwise"] or len(guard["then"]) != 1:
        return []
    if operands(condition["filter"], "Counters") != {
        "comparison": "Greater", "kind": counter, "value": {"kind": "Constant", "args": 0},
    }:
        return []
    static = operands(guard["then"][0], "Static")
    affected_controller = {"kind": "ControllerOf", "args": {"kind": "Affected"}}
    if static != {
        "kind": "Ordinary", "affected": {"Objects": one_source},
        "changes": [{"kind": "Rule", "args": {"UntapStep": {
            "behavior": "Skip", "players": {"kind": "One", "args": affected_controller},
        }}}],
    }:
        return []

    players = ABILITY_CONTROLLER
    one = {"kind": "Constant", "args": 1}
    recipients = {"kind": "Objects", "args": one_source}
    removal = {"player": ABILITY_CONTROLLER["args"], "recipients": recipients, "kind": counter,
               "amount": {"Count": {"Exactly": one}}, "selection": None}
    if (upkeep["announcement"] != NO_ANNOUNCEMENT or upkeep["intervening_if"] is not None
            or upkeep["limits"] != {"per_turn": None, "total": None}
            or upkeep["event"] != {"Turn": {"point": "UpkeepBegins", "players": players}}):
        return []
    instructions = upkeep["body"]["instructions"]
    effect = operands(instructions[0], "Effect") if len(instructions) == 1 else None
    if effect is None or operands(effect["operation"], "RemoveCounters") != {"removals": [removal]}:
        return []

    if (mana["origin"] != "Ordinary" or mana["announcement"] != NO_ANNOUNCEMENT
            or mana["cost"]["parts"] != ["TapSymbol"] or mana["limits"] != {
                "activators": None, "condition": None, "keyword": None, "modifiers": [],
                "once": False, "once_each_turn": False, "sorcery": False,
            }):
        return []
    instructions = mana["body"]["instructions"]
    if len(instructions) != 2:
        return []
    produce, put = (operands(instruction, "Effect") for instruction in instructions)
    if produce is None or put is None or operands(put["operation"], "PutCounters") != {
        "placements": [{"kind": counter, "amount": one, "recipients": recipients, "selection": None}],
    }:
        return []
    add = operands(produce["operation"], "AddMana")
    if add is None or add["players"] != players or add["restriction"] is not None:
        return []
    choices = add["mana"].get("ChooseOne", []) if isinstance(add["mana"], dict) else []
    colors = [choice.get("Amount", {}).get("color", "").lower() for choice in choices
              if choice.get("Amount", {}).get("amount") == one]
    if len(choices) != 2 or len(set(colors)) != 2 or any(color not in MANA_KINDS[:-1] for color in colors):
        return []
    return proposed_instances(source, None, [
        (f"depletion-untap-{color}", "depletion_land_untap", {"color": color, "position": 3})
        for color in colors
    ])


def entry_token_operation(card):
    decoded = sole_entry_effect(card)
    return decoded[1] if decoded is not None and decoded[0] == NO_ANNOUNCEMENT else None


def explore_instances(card, source):
    characteristics = card["characteristics"]
    if characteristics["card_types"] != ["Creature"]:
        return []
    if operands(entry_token_operation(card), "Keyword") != {
        "actor": ABILITY_CONTROLLER, "action": {"Explore": {"object": SOURCE, "times": None}},
    }:
        return []
    pool = mana_pool(characteristics["mana_cost"])
    stats = characteristics["power_toughness"]
    if pool is None or stats is None:
        return []
    power, toughness = stats
    if type(power) is not int or type(toughness) is not int or toughness <= 0:
        return []
    return proposed_instances(source, pool, [
        (f"enters-explore-{outcome}", f"enters_explore_{outcome}_template",
         {"power": power, "toughness": toughness} if outcome == "land" else {})
        for outcome in ("land", "bin", "keep", "empty")
    ])


def entry_counter_instances(card, source):
    if "Creature" not in card["characteristics"]["card_types"]:
        return []
    decoded = sole_entry_effect(card)
    if decoded is None or one_fixed_target(decoded[0]["targets"]) != CREATURE_TARGET:
        return []
    placement = operands(decoded[1], "PutCounters")
    if placement is None or len(placement["placements"]) != 1:
        return []
    row = placement["placements"][0]
    if row["selection"] is not None or row["recipients"] != {"kind": "Objects", "args": ONE_TARGET}:
        return []
    count = literal(row["amount"])
    if row["kind"] != {"PowerToughness": [1, 1]} or count is None or count <= 0:
        return []
    pool = mana_pool(card["characteristics"]["mana_cost"])
    if pool is None:
        return []
    return proposed_instances(source, pool, [
        ("entry-counter-chosen-creature", "entry_counter_chosen_creature",
         {"count": count}),
    ])


def token_creation_instances(card, source):
    spell = sole_spell_effect(card)
    if spell is not None and not spell[0]:
        operation = spell[1]
        count, suffix, foundation = 2, "two-creature-tokens", "spell_creates_two_creature_tokens"
    elif (operation := entry_token_operation(card)) is not None:
        count, suffix, foundation = 1, "entry-creature-token", "entry_creates_one_creature_token"
    else:
        return []
    effect = operands(operation, "CreateTokens")
    if effect is None:
        return []
    if effect["players"] != ABILITY_CONTROLLER or effect["entry"] != {
        "controller": None, "tapped": False, "counters": [], "states": [],
    } or len(effect["tokens"]) != 1:
        return []
    token = effect["tokens"][0]
    if literal(token["amount"]) != count or token["words"] != "CreatingEffect":
        return []
    definition = token["recipe"].get("Defined")
    if definition is None:
        return []
    stats = definition["power_toughness"]
    if stats is None:
        return []
    power, toughness = map(literal, stats)
    colors, subtypes = definition["colors"], definition["subtypes"]
    if power is None or toughness is None or toughness <= 0:
        return []
    if any(color.lower() not in MANA_KINDS[:-1] for color in colors):
        return []
    if definition != {
        "name": "FromSubtypes", "colors": colors, "chosen_color": False,
        "chosen_creature_type": False, "supertypes": [], "card_types": ["Creature"],
        "subtypes": subtypes, "power_toughness": stats, "abilities": [], "abilities_of": None,
    }:
        return []
    pool = mana_pool(card["characteristics"]["mana_cost"])
    if pool is None:
        return []
    colors = template.Items(tuple(template.Word(color.lower()) for color in colors))
    printed_subtypes = {"AssemblyWorker": "Assembly-Worker"}
    subtypes = template.Items(tuple(printed_subtypes.get(subtype, subtype) for subtype in subtypes))
    return proposed_instances(source, pool, [(
        suffix, foundation, {
            "token_colors": template.render(colors),
            "token_subtypes": template.render(subtypes),
            "token_power": power, "token_toughness": toughness,
        },
    )])


def entry_map_instances(card, source):
    """Bind the creature's casting payment and the Map's own activation payment."""
    characteristics = card["characteristics"]
    if "Creature" not in characteristics["card_types"]:
        return []
    abilities = [without_presentation(ability) for ability in card["abilities"]]
    triggers = [ability for ability in abilities if ability["kind"] != "Keyword"]
    effect = operands(entry_token_operation({**card, "abilities": triggers}), "CreateTokens")
    if (effect is None or effect["players"] != ABILITY_CONTROLLER
            or effect["entry"] != {"controller": None, "tapped": False, "counters": [], "states": []}
            or len(effect["tokens"]) != 1):
        return []
    token = effect["tokens"][0]
    definition = token["recipe"].get("Defined")
    if (literal(token["amount"]) != 1 or token["words"] != "Rules" or not definition
            or definition["subtypes"] != ["Map"] or definition["card_types"] != ["Artifact"]
            or len(definition["abilities"]) != 1):
        return []
    activation = operands(definition["abilities"][0], "Activated")
    if (activation is None or activation["origin"] != "Ordinary"
            or activation["limits"] != {**ordinary_activation_limits(False), "sorcery": True}
            or activation["announcement"]["modes"] is not None):
        return []
    target = one_fixed_target(activation["announcement"]["targets"])
    if target is None or target["kind"] != TARGET_PERMANENT:
        return []
    target_filters = operands(target["filter"], "AllOf")
    required = [{"kind": "CardType", "args": "Creature"},
                {"kind": "ControlledBy", "args": ABILITY_CONTROLLER}]
    if target_filters not in (required, required[::-1]):
        return []
    parts = activation["cost"]["parts"]
    if parts != [{"Mana": [{"Generic": 1}]}, "TapSymbol",
                 {"Sacrifice": {"objects": ONE_SOURCE, "choose": None}}]:
        return []
    body = activation["body"]["instructions"]
    instruction = operands(body[0], "Effect") if len(body) == 1 else None
    operation = operands(instruction["operation"], "Keyword") if instruction else None
    if operation != {"actor": ABILITY_CONTROLLER, "action": {"Explore": {
        "object": {"kind": "Target", "args": {"slot": 0, "index": 0}}, "times": None,
    }}}:
        return []
    cost = characteristics["mana_cost"]
    pool = mana_pool(cost + parts[0]["Mana"]) if isinstance(cost, list) else None
    if pool is None:
        return []
    return proposed_instances(source, pool, [("entry-map-explores", "entry_map_explores", {})])


def delayed_sacrifice_token_instances(card, source):
    if card["characteristics"]["card_types"] != ["Creature"]:
        return []
    abilities = printed_abilities(card, source["oracle_text"])
    instances = []
    for position, node in enumerate(abilities, 1):
        activation = operands(node, "Activated")
        if (activation is None or activation["origin"] != "Ordinary"
                or activation["announcement"] != NO_ANNOUNCEMENT
                or activation["limits"] != {"activators": None, "condition": None, "keyword": None,
                                             "modifiers": [], "once": False, "once_each_turn": False,
                                             "sorcery": False}):
            continue
        parts = activation["cost"]["parts"]
        if len(parts) != 2 or parts[1] != {"Sacrifice": {
            "choose": None, "objects": {"kind": "One", "args": SOURCE},
        }} or (pool := mana_pool(parts[0].get("Mana") if isinstance(parts[0], dict) else None)) is None:
            continue
        instructions = activation["body"]["instructions"]
        effect = operands(instructions[0], "Effect") if len(instructions) == 1 else None
        schedule = operands(effect["operation"], "CreateDelayedTrigger") if effect is not None else None
        if schedule is None or schedule != {
            "event": {"Turn": {"point": "EndStepBegins", "players": {"kind": "All"}}},
            "start": "Immediately", "expires": None, "intervening_if": None, "body": schedule["body"],
        }:
            continue
        instructions = schedule["body"]["instructions"]
        effect = operands(instructions[0], "Effect") if len(instructions) == 1 else None
        creation = operands(effect["operation"], "CreateTokens") if effect is not None else None
        if creation is None or len(creation["tokens"]) != 1 or creation["players"] != ABILITY_CONTROLLER:
            continue
        if creation["entry"] != {"controller": None, "tapped": False, "counters": [], "states": []}:
            continue
        token = creation["tokens"][0]
        definition = token["recipe"].get("Defined")
        if definition is None or token["words"] != "CreatingEffect" or literal(token["amount"]) != 1:
            continue
        colors, subtypes = definition["colors"], definition["subtypes"]
        name, stats = definition["name"], definition["power_toughness"]
        if not subtypes or stats is None or any(color.lower() not in MANA_KINDS[:-1] for color in colors):
            continue
        power, toughness = map(literal, stats)
        if power is None or toughness is None or toughness <= 0 or definition != {
            "name": name, "colors": colors, "chosen_color": False, "chosen_creature_type": False,
            "supertypes": [], "card_types": ["Creature"], "subtypes": subtypes,
            "power_toughness": stats, "abilities": [{"kind": "Keyword", "args": {"kind": "Flying"}}],
            "abilities_of": None,
        }:
            continue
        subtype_names = {"AssemblyWorker": "Assembly-Worker"}
        instances.extend(proposed_instances(source, pool, [
            (f"activated-sacrifice-schedules-token-{position}", "activated_sacrifice_schedules_token", {
                "position": position, "token_power": power, "token_toughness": toughness,
                "token_colors": template.render(template.Items(tuple(template.Word(c.lower()) for c in colors))),
                "token_subtypes": template.render(template.Items(tuple(subtype_names.get(s, s) for s in subtypes))),
            }),
        ]))
    return instances


def per_object_activation_instances(card, source):
    if card["characteristics"]["card_types"] not in (["Creature"], ["Artifact", "Creature"]):
        return []
    instances = []
    for position, node in enumerate(printed_abilities(card, source["oracle_text"]), 1):
        ability = operands(node, "Activated")
        if ability is None or ability["origin"] != "Ordinary" or ability["announcement"] != NO_ANNOUNCEMENT:
            continue
        limits = ability["limits"]
        keyword = limits["keyword"]
        if keyword not in (None, "Exhaust", "PowerUp") or limits != {
            "activators": None, "condition": None, "keyword": keyword,
            "modifiers": [], "once": True, "once_each_turn": False, "sorcery": False,
        }:
            continue
        parts = ability["cost"]["parts"]
        if len(parts) != 1 or not isinstance(parts[0], dict):
            continue
        mana = mana_pool(parts[0].get("Mana"))
        if mana is None:
            continue
        payment = dict(template.parse_binding(mana).entries)
        colored = [color for color in payment if color != "colorless"]
        # The fixture floats eight mana of one chosen color on both turns.
        if len(colored) > 1 or sum(payment.values()) > 8 or any(
            symbol == {"Color": "Colorless"} for symbol in parts[0]["Mana"]
        ):
            continue
        instructions = ability["body"]["instructions"]
        effect = operands(instructions[0], "Effect") if len(instructions) == 1 else None
        counters = operands(effect["operation"], "PutCounters") if effect is not None else None
        if counters is None or len(counters["placements"]) != 1:
            continue
        placement = counters["placements"][0]
        count = literal(placement["amount"])
        if count is None or count < 1 or placement != {
            "amount": placement["amount"], "kind": {"PowerToughness": [1, 1]}, "selection": None,
            "recipients": {"kind": "Objects", "args": {"kind": "One", "args": SOURCE}},
        }:
            continue
        instances.extend(proposed_instances(source, None, [
            (f"per-object-activation-{position}", "per_object_activation_persists_next_turn", {
                "position": position, "color": colored[0] if colored else "red",
            }),
        ]))
    return instances


def aura_instances(card, source):
    characteristics = card["characteristics"]
    if characteristics["card_types"] != ["Enchantment"] or "Aura" not in characteristics["subtypes"]:
        return []
    abilities = card["abilities"]
    if exile := aura_activated_exile_instances(card, source):
        return exile
    if poison := aura_granted_poison_instances(abilities, characteristics, source):
        return poison
    if ability_loss := aura_pump_removes_abilities_instances(abilities, characteristics, source):
        return ability_loss
    if len(abilities) != 2:
        return []
    enchant = operands(without_presentation(abilities[0]), "Enchant")
    if enchant is None:
        return []
    attached = {"Objects": {"kind": "One", "args": {"kind": "AttachedTo", "args": SOURCE}}}
    static = operands(without_presentation(abilities[1]), "Static")
    if static is None or static["kind"] != "Ordinary" or static["affected"] != attached:
        return []
    changes = static["changes"]
    pool = mana_pool(characteristics["mana_cost"])
    if pool is None:
        return []
    if aura_land_mana_transformation(enchant, changes):
        return proposed_instances(source, pool, [
            ("aura-land-keeps-subtypes", "aura_land_transformation_keeps_subtypes", {}),
        ])
    if enchant != {"hosts": {"Permanents": CREATURE_TARGET["filter"]}}:
        return []
    if bindings := additive_aura_bindings(changes):
        return proposed_instances(source, pool, [
            ("aura-adds-color-and-subtype", "aura_adds_color_and_subtype", bindings),
        ])
    if bindings := aura_override_bindings(changes):
        return proposed_instances(source, pool, [
            ("aura-overrides-characteristics", "aura_overrides_creature_characteristics", bindings),
        ])
    if changes and (grant := operands(changes[-1], "GrantAbility")) is not None:
        if len(changes) == 1 and (color := fixed_aura_protection_color(grant)) is not None:
            return proposed_instances(source, pool, [
                ("aura-protection-keeps-source", "aura_protection_keeps_granting_aura", {"color": color}),
            ])
        return aura_granted_damage_instances(changes[:-1], grant, source, pool)
    if len(changes) != 1 or (pump := operands(changes[0], "Pump")) is None:
        return []
    power, toughness = literal(pump["power"]), literal(pump["toughness"])
    if power is None or toughness is None:
        return []
    proposals = [("aura-rejects-land", "aura_rejects_noncreature_target", {})]
    if 2 + toughness > 0:
        proposals.append(("aura-attaches-and-buffs", "aura_attaches_and_buffs",
                          {"power_change": power, "toughness_change": toughness}))
    return proposed_instances(source, pool, proposals)


def aura_pump_removes_abilities_instances(abilities, characteristics, source):
    abilities = [without_presentation(ability) for ability in abilities]
    if len(abilities) == 3:
        keyword = operands(abilities[0], "Keyword")
        if keyword is None or keyword_leaf(keyword) != {"kind": "Flash"}:
            return []
        abilities = abilities[1:]
    if len(abilities) != 2:
        return []
    enchant, static = abilities
    if operands(enchant, "Enchant") != {"hosts": {"Permanents": CREATURE_TARGET["filter"]}}:
        return []
    static = operands(static, "Static")
    attached = {"Objects": {"kind": "One", "args": {"kind": "AttachedTo", "args": SOURCE}}}
    if static is None or static["kind"] != "Ordinary" or static["affected"] != attached:
        return []
    changes = static["changes"]
    if len(changes) != 2 or changes[1] != {"kind": "RemoveAllAbilities"}:
        return []
    pump = operands(changes[0], "Pump")
    if pump is None:
        return []
    power, toughness = literal(pump["power"]), literal(pump["toughness"])
    pool = mana_pool(characteristics["mana_cost"])
    if power is None or toughness is None or toughness <= -6 or pool is None:
        return []
    return proposed_instances(source, pool, [
        ("aura-pump-removes-host-abilities", "aura_pump_removes_host_abilities",
         {"power_change": power, "toughness_change": toughness}),
    ])


def aura_activated_exile_instances(card, source):
    """Bind a fixed-cost activation that exiles the enchanted creature."""
    abilities = printed_abilities(card, source["oracle_text"])
    if not abilities or operands(abilities[0], "Enchant") != {
        "hosts": {"Permanents": CREATURE_TARGET["filter"]},
    }:
        return []
    host = {"kind": "One", "args": {"kind": "AttachedTo", "args": SOURCE}}
    source_sacrifice = {"Sacrifice": {
        "choose": None, "objects": {"kind": "One", "args": SOURCE},
    }}
    cast_symbols = card["characteristics"]["mana_cost"]
    if not isinstance(cast_symbols, list):
        return []
    instances = []
    for position, node in enumerate(abilities, 1):
        if (activation := activation_effect(node, "Ordinary")) is None:
            continue
        parts, once, operation = activation
        if once or operands(operation, "Move") != {
            "objects": host, "qualifiers": [],
            "destination": {"Exile": {"visibility": "FaceUp", "arrival": {"counters": [], "states": []}}},
        }:
            continue
        if parts[-1:] == [source_sacrifice]:
            parts = parts[:-1]
        if not parts:
            activation_symbols = []
        elif len(parts) == 1 and isinstance(parts[0], dict) and set(parts[0]) == {"Mana"}:
            activation_symbols = parts[0]["Mana"]
        else:
            continue
        pool = mana_pool(cast_symbols + activation_symbols)
        if pool is not None:
            instances.extend(proposed_instances(source, pool, [
                (f"aura-exile-attached-{position}", "aura_exile_uses_attached_creature", {
                    "position": position,
                }),
            ]))
    return instances


def aura_granted_poison_instances(abilities, characteristics, source):
    if len(abilities) not in (2, 3):
        return []
    enchant = operands(without_presentation(abilities[0]), "Enchant")
    static = operands(without_presentation(abilities[1]), "Static")
    if enchant is None or static is None:
        return []
    creature = CREATURE_TARGET["filter"]
    controlled = {"kind": "ControlledBy", "args": ABILITY_CONTROLLER}
    if enchant["hosts"] not in [
        {"Permanents": creature},
        {"Permanents": {"kind": "AllOf", "args": [creature, controlled]}},
        {"Permanents": {"kind": "AllOf", "args": [controlled, creature]}},
    ]:
        return []
    attached = {"kind": "AttachedTo", "args": SOURCE}
    if (static["kind"] != "Ordinary"
            or static["affected"] != {"Objects": {"kind": "One", "args": attached}}
            or len(static["changes"]) != 1):
        return []
    grant = operands(static["changes"][0], "GrantAbility")
    mechanic = operands(grant, "Mechanic")
    if (mechanic is None or mechanic["mechanic"] not in ("Poisonous", "Toxic")
            or mechanic["cost"] is not None or mechanic["filter"] is not None):
        return []
    if len(abilities) == 3:
        death = operands(without_presentation(abilities[2]), "Triggered")
        if death is None or death["event"] != {"ZoneChange": {
            "from": "Battlefield", "to": "Graveyard", "objects": {"kind": "SameObject", "args": attached},
        }}:
            return []
    poison = literal(mechanic["amount"])
    pool = mana_pool(characteristics["mana_cost"])
    if poison is None or not 0 < poison < 8 or pool is None:
        return []
    return proposed_instances(source, pool, [
        ("aura-granted-poison-uses-host", "aura_granted_poison_uses_host", {"poison": poison}),
    ])


def aura_land_mana_transformation(enchant, changes):
    hosts = enchant["hosts"].get("Permanents", {}) if isinstance(enchant["hosts"], dict) else {}
    land = {"kind": "CardType", "args": "Land"}
    union = operands(hosts, "AnyOf")
    if hosts not in ({"kind": "Any"}, land) and not (
        union is not None and land in union and all(operands(item, "CardType") is not None for item in union)
    ):
        return False
    if len(changes) != 4 or changes[:3] != [
        {"kind": "Colors", "args": {"mode": "Set", "colors": []}},
        {"kind": "SetCardTypes", "args": ["Land"]},
        {"kind": "RemoveAllAbilities"},
    ]:
        return False
    grant = operands(changes[3], "GrantAbility")
    if grant is None:
        return False
    return activation_effect(grant, "Ordinary") == (
        ["TapSymbol"], False,
        {"kind": "AddMana", "args": {
            "players": ABILITY_CONTROLLER, "restriction": None,
            "mana": {"Amount": {"amount": {"kind": "Constant", "args": 1}, "color": "Colorless"}},
        }},
    )


def additive_aura_bindings(changes):
    if len(changes) != 3:
        return None
    pump = operands(changes[0], "Pump")
    color_change = operands(changes[1], "Colors")
    type_change = operands(changes[2], "CreatureTypes")
    if any(change is None for change in (pump, color_change, type_change)):
        return None
    power, toughness = literal(pump["power"]), literal(pump["toughness"])
    if power is None or toughness is None or 3 + toughness <= 0:
        return None
    colors = color_change["colors"]
    types = type_change["types"]
    subtypes = types.get("Listed", []) if isinstance(types, dict) else []
    if (color_change["mode"] != "Add" or type_change["mode"] != "Add"
            or len(colors) != 1 or len(subtypes) != 1
            or colors[0] not in {kind.capitalize() for kind in MANA_KINDS[:-1]}
            or not isinstance(subtypes[0], str)):
        return None
    color = colors[0].lower()
    subtype = subtypes[0]
    return {
        "base_color": "white" if color == "green" else "green",
        "base_subtype": json.dumps("Wizard" if subtype == "Human" else "Human"),
        "added_color": color, "added_subtype": json.dumps(subtype),
        "power_change": power, "toughness_change": toughness,
    }


def aura_override_bindings(changes):
    if len(changes) < 3 or changes[0] != {"kind": "RemoveAllAbilities"}:
        return None
    stats = operands(changes[-1], "SetBasePowerToughness")
    if stats is None:
        return None
    power, toughness = literal(stats["power"]), literal(stats["toughness"])
    if power is None or toughness is None or toughness <= 0:
        return None
    changes = changes[1:-1]
    color = "green"
    if (color_change := operands(changes[0], "Colors")) is not None:
        colors = color_change["colors"]
        if (color_change["mode"] != "Set" or len(colors) != 1
                or colors[0] not in {kind.capitalize() for kind in MANA_KINDS[:-1]}):
            return None
        color, changes = colors[0].lower(), changes[1:]
    if not changes or (type_change := operands(changes[0], "CreatureTypes")) is None:
        return None
    types = type_change["types"]
    subtypes = types.get("Listed", []) if isinstance(types, dict) else []
    if (type_change["mode"] != "Set" or len(subtypes) != 1 or not isinstance(subtypes[0], str)
            or changes[1:] not in ([], [{"kind": "SetCardTypes", "args": ["Creature"]}])):
        return None
    return {
        "card_types": json.dumps(["Creature"] if changes[1:] else ["Artifact", "Creature"]),
        "color": color, "subtype": json.dumps(subtypes[0]), "power": power, "toughness": toughness,
    }


def fixed_aura_protection_color(ability):
    exception = operands(ability, "ProtectionExcept")
    if exception is None or exception["keeps"] != {"kind": "One", "args": SOURCE}:
        return None
    protected = operands(exception["from"], "Term")
    if (protected is None or protected["family"] != "Protectable" or protected["form"] != "FromColor"
            or len(protected["operands"]) != 1):
        return None
    colors = operands(protected["operands"][0], "Term")
    if (colors is None or colors["family"] != "ProtectableColor" or colors["form"] != "Colors"
            or len(colors["operands"]) != 1):
        return None
    color = operands(colors["operands"][0], "Vocabulary")
    if (color is not None and color["family"] == "Color"
            and color["form"] in {kind.capitalize() for kind in MANA_KINDS[:-1]}):
        return color["form"].lower()
    return None


def aura_granted_damage_instances(prefix, grant, source, pool):
    if prefix and prefix != [{"kind": "GrantKeyword", "args": {"kind": "Haste"}}]:
        pump = operands(prefix[0], "Pump")
        if len(prefix) != 1 or pump is None or literal(pump["power"]) is None:
            return []
        toughness = literal(pump["toughness"])
        if toughness is None or 2 + toughness <= 0:
            return []
    activated = operands(without_presentation(grant), "Activated")
    if (activated is None or activated["origin"] != "Ordinary"
            or activated["limits"] != ordinary_activation_limits()):
        return []
    if activated["cost"]["parts"] != ["TapSymbol"] or activated["announcement"]["modes"] is not None:
        return []
    if one_fixed_target(activated["announcement"]["targets"]) != ANY_TARGET:
        return []
    instructions = activated["body"]["instructions"]
    effect = operands(instructions[0], "Effect") if len(instructions) == 1 else None
    amount = constant_source_damage(effect["operation"]) if effect is not None else None
    if amount is None or amount >= 20:
        return []
    return proposed_instances(source, pool, [
        ("aura-granted-damage", "aura_granted_damage_uses_holder", {"amount": amount}),
        ("aura-grant-rejects-aura-controller", "aura_granted_damage_rejects_aura_controller", {}),
    ])


def ordered_spell_instances(card, source):
    program = spell_operations(card)
    if program is None or len(program[1]) != 2:
        return []
    targets, (first, second) = program
    if operands(second, "Draw") != {
        "players": ABILITY_CONTROLLER, "amount": {"kind": "Constant", "args": 1},
    }:
        return []
    pool = mana_pool(card["characteristics"]["mana_cost"])
    if pool is None:
        return []
    if not targets:
        destinations = {"Scry": "library", "Surveil": "graveyard"}
        destination = destinations.get(first["kind"])
        selection = first.get("args")
        if destination is not None and selection["players"] == ABILITY_CONTROLLER and literal(selection["amount"]) in (1, 2):
            return proposed_instances(source, pool, [(
                "select-library-before-draw", "library_selection_before_draw", {"destination": destination},
            )])
    elif one_fixed_target(targets) == CREATURE_TARGET:
        effect = operands(first, "CreateContinuousEffect")
        result = pump(effect, pool) if effect is not None else None
        if result is not None and 10 + result[1]["toughness_change"] > 0:
            bindings = {name: result[1][name] for name in ("power_change", "toughness_change")}
            return proposed_instances(source, pool, [("target-pump-then-draw", "target_pump_then_draw", bindings)])
    return []


def flashback_instances(card, source):
    if card["characteristics"]["card_types"] not in (["Instant"], ["Sorcery"]):
        return []
    abilities = [without_presentation(ability) for ability in card["abilities"]]
    if len(abilities) != 2 or {ability["kind"] for ability in abilities} != {"Spell", "Casting"}:
        return []
    by_kind = {ability["kind"]: ability["args"] for ability in abilities}
    spell = by_kind["Spell"]
    instructions = spell["body"]["instructions"]
    if spell["announcement"] != NO_ANNOUNCEMENT or len(instructions) != 1:
        return []
    effect = operands(instructions[0], "Effect")
    draw = operands(effect["operation"], "Draw") if effect is not None else None
    if draw is None or draw["players"] != ABILITY_CONTROLLER or (count := literal(draw["amount"])) not in (1, 2, 3):
        return []
    permission = by_kind["Casting"].get("Permission")
    owner = {"kind": "OwnerOf", "args": SOURCE}
    spell_types = [{"kind": "CardType", "args": kind} for kind in ("Instant", "Sorcery")]
    if permission is None or permission.get("require") not in (
        {"kind": "AnyOf", "args": spell_types}, {"kind": "AnyOf", "args": spell_types[::-1]},
    ) or permission != {
        "origin": "Flashback", "player": owner, "leave_stack": "Exile",
        "from": {"Players": {"zone": "Graveyard", "players": {"kind": "One", "args": owner}}},
        "require": permission["require"], "cost": permission["cost"],
    }:
        return []
    parts = permission["cost"]["parts"]
    pool = mana_pool(parts[0].get("Mana")) if len(parts) == 1 and isinstance(parts[0], dict) else None
    if pool is None:
        return []
    return proposed_instances(source, pool, [
        ("flashback-draw", "flashback_draw_from_graveyard", {
            "count": count, "second_zone": "hand" if count >= 2 else "library",
            "third_zone": "hand" if count == 3 else "library",
        }),
        ("flashback-countered", "flashback_draw_countered", {}),
    ], section="casting")


def anthem_instances(card, source):
    characteristics = card["characteristics"]
    if characteristics["card_types"] not in (["Artifact"], ["Creature"], ["Enchantment"]):
        return []
    abilities = [without_presentation(ability) for ability in card["abilities"]]
    if len(abilities) != 1 or (static := operands(abilities[0], "Static")) is None:
        return []
    filters = [{"kind": "CardType", "args": "Creature"},
               {"kind": "ControlledBy", "args": ABILITY_CONTROLLER}]
    subject = operands(static["affected"].get("Objects"), "Zone")
    if static["kind"] != "Ordinary" or subject is None or subject != {
        "scope": {"Shared": "Battlefield"}, "kind": "Permanent", "filter": subject["filter"],
    } or subject["filter"] not in (
        {"kind": "AllOf", "args": filters}, {"kind": "AllOf", "args": filters[::-1]},
    ):
        return []
    changes = static["changes"]
    if len(changes) != 1 or (pump := operands(changes[0], "Pump")) is None:
        return []
    power, toughness = literal(pump["power"]), literal(pump["toughness"])
    pool = mana_pool(characteristics["mana_cost"])
    if pool is None or power is None or toughness is None or 5 + toughness <= 0:
        return []
    return proposed_instances(source, pool, [(
        "pump-controlled-creatures", "static_pump_changes_controlled_creatures",
        {"power_change": power, "toughness_change": toughness},
    )])


def controller_permanent_count(card_type):
    filters = [{"kind": "CardType", "args": card_type},
               {"kind": "ControlledBy", "args": ABILITY_CONTROLLER}]
    return [
        {"kind": "Zone", "args": {
            "scope": {"Shared": "Battlefield"}, "kind": "Permanent",
            "filter": {"kind": "AllOf", "args": order},
        }}
        for order in (filters, filters[::-1])
    ]


def counted_static_coefficient(expr, counts):
    if literal(expr) == 0:
        return 0
    if expr in counts:
        return 1
    if (factors := operands(expr, "Multiply")) is not None and len(factors) == 2:
        for factor, count in (factors, factors[::-1]):
            if count in counts and (value := literal(factor)) is not None:
                return value
    return None


def counted_static_pump_instances(card, source):
    characteristics = card["characteristics"]
    stats = characteristics["power_toughness"]
    card_types = characteristics["card_types"]
    if (card_types not in (["Creature"], ["Artifact", "Creature"]) or not isinstance(stats, list)
            or len(stats) != 2 or not all(type(value) is int for value in stats) or stats[1] <= 0):
        return []
    abilities = [without_presentation(ability) for ability in card["abilities"]]
    statics = [ability for ability in abilities if ability["kind"] == "Static"]
    if len(statics) != 1 or any(ability["kind"] not in ("Static", "Keyword", "Activated")
                                for ability in abilities):
        return []
    static = operands(statics[0], "Static")
    if (static["kind"] != "Ordinary" or static["affected"] != {"Objects": {"kind": "One", "args": SOURCE}}
            or len(static["changes"]) != 1 or (pump := operands(static["changes"][0], "Pump")) is None):
        return []

    for mechanic, count, counts in (
        ("controlled_artifacts", 2 + int("Artifact" in card_types), [
            {"kind": "CountObjects", "args": objects} for objects in controller_permanent_count("Artifact")
        ]),
        ("distinct_basic_land_types", 3, [
            {"kind": "CountDistinct", "args": {"objects": objects, "property": "BasicLandTypes"}}
            for objects in controller_permanent_count("Land")
        ]),
    ):
        power = counted_static_coefficient(pump["power"], counts)
        toughness = counted_static_coefficient(pump["toughness"], counts)
        if (power is None or toughness is None or (power == 0 and toughness == 0)
                or stats[1] + count * toughness <= 0):
            continue
        return proposed_instances(source, None, [
            ("counts-" + mechanic.replace("_", "-"), "static_pump_counts_" + mechanic, {
                "base_power": stats[0], "base_toughness": stats[1],
                "power_change": count * power, "toughness_change": count * toughness,
            }),
        ])
    return []


def landwalk_instances(card, source):
    characteristics = card["characteristics"]
    if "Creature" not in characteristics["card_types"] or len(card["abilities"]) != 1:
        return []
    stats = characteristics["power_toughness"]
    if not isinstance(stats, list) or len(stats) != 2 or not all(
        type(value) is int and 0 < value < 100 for value in stats
    ):
        return []
    keyword = keyword_leaf(operands(without_presentation(card["abilities"][0]), "Keyword"))
    subtype = operands(operands(keyword, "Landwalk"), "Subtype")
    if subtype not in ("Plains", "Island", "Swamp", "Mountain", "Forest"):
        return []
    bindings = {"land_types": f"[{subtype}]", "land_card": json.dumps(subtype)}
    return proposed_instances(source, None, [
        ("landwalk-defender-controls-land", "basic_landwalk_defender_controls_matching_land", bindings),
        ("landwalk-attacker-controls-land", "basic_landwalk_only_attacker_controls_matching_land", bindings),
    ], section="combat")

def activated_landwalk_damage_instances(card, source):
    """Bind a temporary basic landwalk grant followed by damage to its activator."""
    characteristics = card["characteristics"]
    stats = characteristics["power_toughness"]
    if ("Creature" not in characteristics["card_types"] or not isinstance(stats, list)
            or len(stats) != 2 or not all(type(value) is int and 0 < value < 100 for value in stats)):
        return []
    instances = []
    for position, node in enumerate(printed_abilities(card, source["oracle_text"]), 1):
        ability = operands(node, "Activated")
        if (ability is None or ability["origin"] != "Ordinary" or ability["limits"] != ordinary_activation_limits()
                or ability["announcement"] != NO_ANNOUNCEMENT):
            continue
        parts = ability["cost"]["parts"]
        steps = ability["body"]["instructions"]
        if len(parts) != 1 or not isinstance(parts[0], dict) or set(parts[0]) != {"Mana"} or len(steps) != 2:
            continue
        grant, hurt = (operands(step, "Effect") for step in steps)
        if grant is None or hurt is None:
            continue
        effect = operands(grant["operation"], "CreateContinuousEffect")
        damage = operands(hurt["operation"], "DealDamage")
        if (effect is None or effect != {
            "source": SOURCE, "affected": {"Objects": ONE_SOURCE}, "changes": effect["changes"],
            "duration": "EndOfTurn", "evaluation": "Snapshot",
        } or len(effect["changes"]) != 1 or damage is None or damage != {
            "source": SOURCE, "recipients": {"kind": "Players", "args": ABILITY_CONTROLLER},
            "preventable": True, "amount": damage["amount"],
        }):
            continue
        keyword = operands(effect["changes"][0], "GrantKeyword")
        subtype = operands(operands(keyword_leaf(keyword), "Landwalk"), "Subtype")
        amount = literal(damage["amount"])
        pool = mana_pool(parts[0]["Mana"])
        if (subtype not in ("Island", "Swamp", "Mountain", "Forest")
                or pool is None or amount is None or not 0 < amount < 20):
            continue
        bindings = {"land_types": f"[{subtype}]", "land_card": json.dumps(subtype), "position": position}
        instances.extend(proposed_instances(source, pool, [
            (f"activated-landwalk-damage-defender-{position}", "activated_landwalk_damage_defender", bindings),
            (f"activated-landwalk-damage-attacker-{position}", "activated_landwalk_damage_attacker",
             {**bindings, "damage": amount}),
        ], section="combat"))
    return instances


def controller_basic_land_search(operation):
    search = operands(operation, "Search")
    controller = ABILITY_CONTROLLER["args"]
    basic_land = [{"kind": "CardType", "args": "Land"}, {"kind": "Supertype", "args": "Basic"}]
    choice = {"count": {"UpTo": {"kind": "Constant", "args": 1}}, "constraints": []}
    return any(search == {
        "searcher": controller, "library_owner": controller,
        "top": None, "also": [], "either": False, "outside": False,
        "choices": [{**choice, "filter": {"kind": "AllOf", "args": filters}}],
    } for filters in (basic_land, basic_land[::-1]))


def basic_land_search_instances(card, source):
    program = spell_operations(card)
    if program is None or program[0] or len(program[1]) != 3:
        return []
    search_op, move_op, shuffle_op = program[1]
    ability = operands(without_presentation(card["abilities"][0]), "Spell")
    result = operands(ability["body"]["instructions"][0], "Effect")["result"]
    move = operands(move_op, "Move")
    if (not controller_basic_land_search(search_op) or move is None
            or operands(shuffle_op, "Shuffle") != {"players": ABILITY_CONTROLLER, "excluding": None}):
        return []
    destination = move["destination"].get("Battlefield")
    if destination is None or move["qualifiers"] or move["objects"] != {"kind": "Selected", "args": result}:
        return []
    arrival = destination["arrival"]
    if destination["controller"] != {"Player": ABILITY_CONTROLLER["args"]} or arrival != {
        "tapped": arrival["tapped"], "controller": None, "states": [], "counters": [],
    }:
        return []
    pool = mana_pool(card["characteristics"]["mana_cost"])
    if pool is None:
        return []
    if arrival["tapped"] or source["oracle_text"].startswith(
        "Search your library for a basic land card, put it onto the battlefield"
    ):
        foundation = "basic_land_search_delivers_and_shuffles"
        bindings = {"tapped": "true" if arrival["tapped"] else "false"}
    else:
        foundation = "basic_land_search_selects_a_single_card"
        bindings = {}
    return proposed_instances(source, pool, [("basic-land-search", foundation, bindings)])


def entry_basic_land_search_instances(card, source):
    controller = ABILITY_CONTROLLER["args"]
    abilities = list(map(without_presentation, card["abilities"]))
    if any(ability["kind"] not in {"Triggered", "Activated", "Keyword"} for ability in abilities):
        return []
    triggers = [ability["args"] for ability in abilities if ability["kind"] == "Triggered"]
    if len(triggers) != 1:
        return []
    trigger = triggers[0]
    if (trigger["event"] != SOURCE_ENTRY_EVENT or trigger["announcement"] != NO_ANNOUNCEMENT
            or trigger["intervening_if"] is not None
            or trigger["limits"] != {"per_turn": None, "total": None}):
        return []
    instructions = trigger["body"]["instructions"]
    optional = operands(instructions[0], "Optional") if len(instructions) == 1 else None
    if optional is None or optional["decider"] != controller:
        return []
    effects = [operands(instruction, "Effect") for instruction in optional["body"]["instructions"]]
    if len(effects) != 4 or any(effect is None for effect in effects):
        return []
    search_op, reveal_op, move_op, shuffle_op = [effect["operation"] for effect in effects]
    if not controller_basic_land_search(search_op):
        return []
    selected = {"kind": "Selected", "args": effects[0]["result"]}
    if (operands(reveal_op, "Reveal") != {"objects": selected}
            or operands(move_op, "Move") != {
                "objects": selected, "qualifiers": [],
                "destination": {"OwnersHand": {"counters": [], "states": []}},
            }
            or operands(shuffle_op, "Shuffle") != {"players": ABILITY_CONTROLLER, "excluding": None}):
        return []
    pool = mana_pool(card["characteristics"]["mana_cost"])
    if pool is None:
        return []
    return proposed_instances(source, pool, [("entry-basic-land-search", "entry_basic_land_search_accept", {})])


def counter_payment_instances(card, source):
    if card["characteristics"]["card_types"] != ["Instant"] or len(card["abilities"]) != 1:
        return []
    ability = operands(without_presentation(card["abilities"][0]), "Spell")
    if ability is None or ability["announcement"]["modes"] is not None:
        return []
    target = one_fixed_target(ability["announcement"]["targets"])
    if target != {"kind": {"Object": {"kind": "Spell", "zones": ["Stack"]}}, "filter": {"kind": "Any"}}:
        return []
    instructions = ability["body"]["instructions"]
    if len(instructions) != 2 or (payment := operands(instructions[0], "Effect")) is None:
        return []
    pay = operands(payment["operation"], "PayCost")
    branch = operands(instructions[1], "If")
    if pay is None or branch is None or branch["otherwise"]["instructions"]:
        return []
    if pay["optional"] is not True or pay["player"] != {"kind": "ControllerOf", "args": ONE_TARGET["args"]}:
        return []
    if operands(operands(branch["condition"], "Not"), "PaymentChosen") != payment["result"]:
        return []
    declined = branch["then"]["instructions"]
    if len(declined) != 1 or (effect := operands(declined[0], "Effect")) is None:
        return []
    if operands(effect["operation"], "Counter") != {
        "objects": ONE_TARGET, "destination_when": None,
        "destination": {"OwnersGraveyard": {"counters": [], "states": []}},
    }:
        return []
    parts = pay["cost"]["parts"]
    symbols = parts[0].get("Mana", []) if len(parts) == 1 and isinstance(parts[0], dict) else []
    price = symbols[0].get("Generic") if len(symbols) == 1 and isinstance(symbols[0], dict) else None
    pool = mana_pool(card["characteristics"]["mana_cost"])
    if pool is None or type(price) is not int or not 0 < price <= 16:
        return []
    payer_pool = mana_pool([{"Color": "Red"}, {"Generic": price}])
    return proposed_instances(source, pool, [
        ("counter-target-payment", "counter_payment_preserves_target_spell", {"payer_pool": payer_pool}),
        ("counter-target-decline", "counter_payment_decline_counters_target_spell", {"payer_pool": payer_pool}),
    ], section="stack")


def unblocked_sacrifice_discard_instances(card, source):
    if "Creature" not in card["characteristics"]["card_types"]:
        return []
    abilities = [without_presentation(node) for node in card["abilities"]]
    triggers = [node["args"] for node in abilities if node["kind"] == "Triggered"]
    if len(triggers) != 1 or any(node["kind"] not in ("Keyword", "Triggered") for node in abilities):
        return []
    trigger = triggers[0]
    if (trigger["event"] != {"Object": {
            "event": "AttacksAndIsNotBlocked", "objects": {"kind": "SameObject", "args": SOURCE},
        }} or trigger["announcement"] != NO_ANNOUNCEMENT or trigger["intervening_if"] is not None
            or trigger["limits"] != {"per_turn": None, "total": None}):
        return []
    instructions = trigger["body"]["instructions"]
    if len(instructions) != 2:
        return []
    payment = operands(instructions[0], "Effect")
    branch = operands(instructions[1], "If")
    if payment is None or branch is None or branch["otherwise"]["instructions"]:
        return []
    if operands(branch["condition"], "PaymentChosen") != payment["result"]:
        return []
    if operands(payment["operation"], "PayCost") != {
        "optional": True, "player": ABILITY_CONTROLLER["args"],
        "cost": {"parts": [{"Sacrifice": {"objects": {"kind": "One", "args": SOURCE}, "choose": None}}]},
    }:
        return []
    paid = branch["then"]["instructions"]
    effect = operands(paid[0], "Effect") if len(paid) == 1 else None
    if effect is None or operands(effect["operation"], "Discard") != {
        "players": {"kind": "One", "args": {"kind": "DefendingPlayerOf", "args": SOURCE}},
        "amount": {"kind": "Constant", "args": 3}, "random": False,
    }:
        return []
    return proposed_instances(source, None, [
        ("unblocked-sacrifice-discards-defender", "unblocked_source_sacrifice_discards_defender", {}),
    ])


def unpaid_upkeep_branch(node, optional):
    trigger = operands(node, "Triggered")
    if (trigger is None or trigger["announcement"] != NO_ANNOUNCEMENT
            or trigger["event"] != {"Turn": {"players": ABILITY_CONTROLLER, "point": "UpkeepBegins"}}
            or trigger["limits"] != {"per_turn": None, "total": None}
            or trigger["intervening_if"] is not None):
        return None
    instructions = trigger["body"]["instructions"]
    if len(instructions) != 2:
        return None
    payment = operands(instructions[0], "Effect")
    branch = operands(instructions[1], "If")
    if payment is None or branch is None or branch["otherwise"] != {"instructions": []}:
        return None
    if branch["condition"] != {
        "kind": "Not", "args": {"kind": "PaymentChosen", "args": payment["result"]},
    }:
        return None
    pay = operands(payment["operation"], "PayCost")
    if pay is None or pay["player"] != ABILITY_CONTROLLER["args"] or pay["optional"] is not optional:
        return None
    return pay["cost"], branch["then"]


def upkeep_damage_tap_instances(card, source):
    """Compare an empty upkeep payment when the controller is shielded or hit."""
    one = {"kind": "Constant", "args": 1}
    discard = {"Discard": {"count": one, "filter": {"kind": "Any"}, "random": False}}
    creature = {"kind": "CardType", "args": "Creature"}
    other = {"kind": "Not", "args": {"kind": "SameObject", "args": SOURCE}}
    eligible_costs = [[discard]] + [[{"Sacrifice": {
        "choose": {"Exactly": one},
        "objects": {"kind": "Zone", "args": {
            "kind": "Permanent", "scope": {"Shared": "Battlefield"},
            "filter": {"kind": "AllOf", "args": filters},
        }},
    }}] for filters in ([creature, other], [other, creature])]
    instances = []
    for position, node in enumerate(printed_abilities(card, source["oracle_text"]), 1):
        unpaid = unpaid_upkeep_branch(node, True)
        if unpaid is None:
            continue
        cost, branch = unpaid
        if cost["parts"] not in eligible_costs or len(branch["instructions"]) != 2:
            continue
        damage_result = operands(branch["instructions"][0], "Effect")
        tap_branch = operands(branch["instructions"][1], "If")
        if damage_result is None or tap_branch is None or tap_branch["otherwise"] != {"instructions": []}:
            continue
        damage = operands(damage_result["operation"], "DealDamage")
        if damage is None or damage != {
            "source": SOURCE, "recipients": {"kind": "Players", "args": ABILITY_CONTROLLER},
            "preventable": True, "amount": damage["amount"],
        } or (amount := literal(damage["amount"])) is None or not 0 < amount <= 5:
            continue
        condition = operands(tap_branch["condition"], "Compare")
        if condition is None or operands(condition["test"], "Compare") != {
            "comparison": "Greater", "value": {"kind": "Constant", "args": 0},
        }:
            continue
        players = operands(operands(condition["left"], "CountPlayers"), "Intersection")
        hit = {"kind": "DamagedBy", "args": damage_result["result"]}
        if players not in ([hit, ABILITY_CONTROLLER], [ABILITY_CONTROLLER, hit]):
            continue
        tapped = tap_branch["then"]["instructions"]
        tap = operands(tapped[0], "Effect") if len(tapped) == 1 else None
        if tap is None or operands(tap["operation"], "SetTapped") != {"objects": ONE_SOURCE, "tapped": True}:
            continue
        instances.extend(proposed_instances(source, None, [
            (f"unpaid-upkeep-{position}-damage-prevented", "unpaid_upkeep_damage_taps_source", {
                "protected": "A", "lost_life": 0, "tapped": "false",
            }),
            (f"unpaid-upkeep-{position}-damage-dealt", "unpaid_upkeep_damage_taps_source", {
                "protected": "B", "lost_life": amount, "tapped": "true",
            }),
        ]))
    return instances


def upkeep_source_transform_conditions(card):
    conditions = []
    for node in card["abilities"]:
        trigger = operands(without_presentation(node), "Triggered")
        if (trigger is None or trigger["announcement"] != NO_ANNOUNCEMENT
                or trigger["event"] != {"Turn": {"players": {"kind": "All"}, "point": "UpkeepBegins"}}
                or trigger["limits"] != {"per_turn": None, "total": None}):
            continue
        body = trigger["body"]["instructions"]
        effect = operands(body[0], "Effect") if len(body) == 1 else None
        if effect is not None and operands(effect["operation"], "Keyword") == {
            "actor": ABILITY_CONTROLLER, "action": {"Transform": {"object": SOURCE}},
        }:
            conditions.append(trigger["intervening_if"])
    return conditions


def previous_turn_cast_count(condition, players, comparison, count):
    return operands(condition, "Compare") == {
        "left": {"kind": "EventHistory", "args": {
            "event": {"Spell": {"event": "Cast", "players": players, "spells": {"kind": "Any"}}},
            "window": "LastTurn", "measure": "Occurrences",
        }},
        "test": {"kind": "Compare", "args": {
            "comparison": comparison, "value": {"kind": "Constant", "args": count},
        }},
    }


def transform_face(row, source):
    """Bind one published reading to the same face of the verified printing."""
    identity = row["identity"]
    index = identity["face_index"]
    faces = source["card_faces"]
    if (len(faces) != 2 or index not in (0, 1) or identity["layout"] != "transform"
            or identity["record_name"] != source["name"] or row["name"] != faces[index]["name"]
            or row["source"].get("oracle_text", "") != faces[index]["oracle_text"]
            or row["status"] != "unique" or row["semantic_readings"] != 1 or len(row["readings"]) != 1):
        return None
    return row["readings"][0]["card"]


def transform_pair(readings):
    if len(readings) != 2 or {reading[0] for reading in readings} != {0, 1}:
        return None
    (_, front_record, front), (_, back_record, back) = sorted(readings)
    return (front, back) if front_record == back_record and front is not None and back is not None else None


def single_layout_face(row, source):
    identity = row["identity"]
    if (identity["face_index"] != 0 or identity["layout"] != source["layout"]
            or identity["record_name"] != source["name"] or row["name"] != source["name"]
            or source["card_faces"] or row["source"].get("oracle_text", "") != source["oracle_text"]
            or row["status"] != "unique" or row["semantic_readings"] != 1 or len(row["readings"]) != 1):
        return None
    return row["readings"][0]["card"]


def mutate_instances(card, source):
    characteristics = card["characteristics"]
    if "Creature" not in characteristics["card_types"]:
        return []
    costs = []
    for ability in card["abilities"]:
        mechanic = operands(without_presentation(ability), "Mechanic")
        if mechanic is not None and mechanic["mechanic"] == "Mutate":
            costs.append(mechanic)
    if len(costs) != 1:
        return []
    cost = costs[0]
    if cost["amount"] is not None or cost["filter"] is not None or cost["cost"] is None:
        return []
    parts = cost["cost"]["parts"]
    if len(parts) != 1 or not isinstance(parts[0], dict) or not parts[0].get("Mana"):
        return []
    pool = mana_pool(parts[0]["Mana"], choose_hybrid_color=True)
    stats = characteristics["power_toughness"]
    if pool is None or stats is None or not all(type(value) is int for value in stats):
        return []
    return proposed_instances(source, pool, [
        ("mutate-over", "mutate_over", {
            "name": template.binding(source["name"]), "power": stats[0], "toughness": stats[1],
        }),
        ("mutate-reject-wrong-owner", "mutate_reject_wrong_owner", {}),
    ], section="casting")


def overload_instances(card, source):
    abilities = card["abilities"]
    if len(abilities) != 1:
        return []
    branch = operands(without_presentation(abilities[0]), "CostBranch")
    if branch is None or branch["keyword"] != "Overload":
        return []
    normal, paid = (operands(branch[key], "Spell") for key in ("unpaid", "paid"))
    if normal is None or paid is None or paid["announcement"] != NO_ANNOUNCEMENT:
        return []
    announcement = normal["announcement"]
    target = one_fixed_target(announcement["targets"])
    filters = [
        {"kind": "CardType", "args": "Creature"},
        {"kind": "ControlledBy", "args": ABILITY_CONTROLLER},
    ]
    if (announcement["modes"] is not None or target is None or target["kind"] != TARGET_PERMANENT
            or operands(target["filter"], "AllOf") != filters):
        return []
    normal_effect = overload_pump(normal, ONE_TARGET)
    paid_effect = overload_pump(paid, {"kind": "Zone", "args": {
        "kind": "Permanent", "scope": {"Shared": "Battlefield"}, "filter": target["filter"],
    }})
    if normal_effect is None or paid_effect != normal_effect:
        return []
    parts = branch["cost"]["parts"]
    if len(parts) != 1 or not isinstance(parts[0], dict):
        return []
    paid_pool = mana_pool(parts[0].get("Mana"), choose_hybrid_color=True)
    normal_pool = mana_pool(card["characteristics"]["mana_cost"], choose_hybrid_color=True)
    if paid_pool is None or normal_pool is None:
        return []
    (power, toughness), _ = normal_effect
    stats = {"power": 1 + power, "toughness": 1 + toughness}
    return (
        proposed_instances(source, paid_pool, [("overload-all-controlled", "all_controlled", stats)],
                           section="overload")
        + proposed_instances(source, normal_pool, [("overload-single-target", "normal_single_target", stats)],
                             section="overload")
    )


def licid_instances(card, source):
    """Exercise a reversible Aura's first activation using both printed costs."""
    if "Creature" not in card["characteristics"]["card_types"] or not card["abilities"]:
        return []
    ability = operands(without_presentation(card["abilities"][0]), "Activated")
    if ability is None or ability["origin"] != "Ordinary" or ability["limits"] != {
        "activators": None, "condition": None, "keyword": None, "modifiers": [],
        "once": False, "once_each_turn": False, "sorcery": False,
    }:
        return []
    announcement = ability["announcement"]
    if announcement["modes"] is not None or one_fixed_target(announcement["targets"]) != CREATURE_TARGET:
        return []
    instructions = ability["body"]["instructions"]
    if len(instructions) != 2:
        return []
    form, attach = (operands(instruction, "Effect") for instruction in instructions)
    if form is None or attach is None or operands(attach["operation"], "Attach") != {
        "attachments": ONE_SOURCE, "host": {"kind": "Target", "args": {"slot": 0, "index": 0}},
    }:
        return []
    effect = operands(form["operation"], "CreateContinuousEffect")
    if (effect is None or effect["evaluation"] != "Snapshot" or effect["source"] != SOURCE
            or effect["affected"] != {"Objects": ONE_SOURCE} or len(effect["changes"]) != 4):
        return []
    lost, types, subtype, grant = effect["changes"]
    if (operands(lost, "LosesAbility") != {"kind": "Term", "args": {
            "family": "CheckHasable", "form": "ThisAbility", "operands": [],
        }} or operands(types, "SetCardTypes") != ["Enchantment"]
        or operands(subtype, "SetEnchantmentTypes") != ["Aura"]
        or operands(grant, "GrantAbility") != {"kind": "Enchant", "args": {
            "hosts": {"Permanents": CREATURE_TARGET["filter"]},
        }}):
        return []
    duration = effect["duration"]
    paid = duration.get("UntilPaid") if isinstance(duration, dict) else None
    if paid is None or paid["player"] != ABILITY_CONTROLLER["args"]:
        return []
    cost, ending = ability["cost"]["parts"], paid["cost"]["parts"]
    if not cost or len(ending) != 1 or not isinstance(ending[0], dict):
        return []
    taps = cost[-1] == "TapSymbol"
    mana = cost[:-1] if taps else cost
    if mana and (len(mana) != 1 or not isinstance(mana[0], dict) or set(mana[0]) != {"Mana"}):
        return []
    start_symbols, end_symbols = mana[0]["Mana"] if mana else [], ending[0].get("Mana")
    if (not end_symbols or len(end_symbols) != 1
            or not isinstance(end_symbols[0], dict) or set(end_symbols[0]) != {"Color"}):
        return []
    pool = mana_pool(start_symbols + end_symbols, choose_hybrid_color=True)
    return [] if pool is None else proposed_instances(
        source, pool, [("licid-paid-form", "licid_paid_form", {"tapped": str(taps).lower()})],
    )


def overload_pump(spell, subjects):
    instructions = spell["body"]["instructions"]
    effect = operands(instructions[0], "Effect") if len(instructions) == 1 else None
    pump = operands(effect["operation"], "CreateContinuousEffect") if effect is not None else None
    if (pump is None or pump["source"] != SOURCE or pump["affected"] != {"Objects": subjects}
            or pump["duration"] != "EndOfTurn" or pump["evaluation"] != "Snapshot"):
        return None
    changes = pump["changes"]
    if len(changes) != 1 and (len(changes) != 2 or operands(changes[1], "GrantKeyword") is None):
        return None
    stats = operands(changes[0], "Pump")
    if stats is None:
        return None
    power, toughness = literal(stats["power"]), literal(stats["toughness"])
    if power is None or toughness is None or toughness < 0:
        return None
    return (power, toughness), changes


def meld_components(source):
    return sorted((part["component"], part["name"]) for part in source["all_parts"]
                  if part["component"] in {"meld_part", "meld_result"})


def owned_meld_instances(source, cards):
    names = meld_components(source)
    parts = [name for kind, name in names if kind == "meld_part"]
    results = [name for kind, name in names if kind == "meld_result"]
    if (source["name"] not in parts or len(parts) != 2 or len(results) != 1 or len({name for _, name in names}) != 3
            or any(name not in cards or meld_components(cards[name][0]) != names for _, name in names)):
        return []
    partner = next(name for name in parts if name != source["name"])
    result = results[0]
    card = cards[source["name"]][1]
    for ability in card["abilities"]:
        trigger = operands(without_presentation(ability), "Triggered")
        if trigger is None or trigger["announcement"] != NO_ANNOUNCEMENT or trigger["limits"] != {"per_turn": None, "total": None}:
            continue
        event = trigger["event"].get("Turn")
        if event is None or event["players"] != ABILITY_CONTROLLER:
            continue
        before = {"CombatBegins": "precombat_main", "EndStepBegins": "postcombat_main"}.get(event["point"])
        if before is None or not meld_owned_body(trigger, partner, result):
            continue
        return proposed_instances(source, None, [("owned-partner-choice", "owned_partner_choice", {
            "before_trigger": before, "partner": template.binding(partner), "result": template.binding(result),
        })], section="meld")
    return []


def meld_owned_body(trigger, partner, result):
    def all_of(value, expected):
        values = operands(value, "AllOf")
        return values is not None and len(values) == len(expected) and all(item in values for item in expected)

    ownership = [{"kind": kind, "args": ABILITY_CONTROLLER} for kind in ("ControlledBy", "OwnedBy")]
    counterpart = [{"kind": "CardType", "args": "Creature"}, {"kind": "Name", "args": partner}]

    def named_zone(zone, filters):
        zone = operands(zone, "Zone")
        return (zone is not None and zone["scope"] == {"Shared": "Battlefield"} and zone["kind"] == "Permanent"
                and all_of(zone["filter"], filters))

    guard = operands(trigger["intervening_if"], "AllOf")
    if guard is None or len(guard) != 2:
        return False
    origin = next((args for item in guard if (args := operands(item, "ObjectMatches")) is not None), None)
    exists = next((args for item in guard if (args := operands(item, "Compare")) is not None), None)
    if (origin is None or origin["object"] != SOURCE or not all_of(origin["filter"], ownership)
            or exists is None or not named_zone(operands(exists["left"], "CountObjects"), [*counterpart, *ownership])
            or exists["test"] != {"kind": "Compare", "args": {"comparison": "GreaterOrEqual", "value": {"kind": "Constant", "args": 1}}}):
        return False
    effects = [operands(instruction, "Effect") for instruction in trigger["body"]["instructions"]]
    if len(effects) != 3 or any(effect is None for effect in effects):
        return False
    choose, move, join = (operands(effect["operation"], kind)
                          for effect, kind in zip(effects, ("ChooseObjects", "Move", "Meld"), strict=True))
    if (choose is None or choose["player"] != ABILITY_CONTROLLER["args"] or choose["constraints"]
            or literal(choose["count"].get("AsManyAsCan")) != 1
            or not (named_zone(choose["objects"], counterpart) or named_zone(choose["objects"], [*counterpart, *ownership]))):
        return False
    return effects[0]["result"] != effects[1]["result"] and move == {
        "objects": {"kind": "Union", "args": [{"kind": "One", "args": SOURCE},
                                               {"kind": "Selected", "args": effects[0]["result"]}]},
        "destination": {"Exile": {"visibility": "FaceUp", "arrival": {"counters": [], "states": []}}},
        "qualifiers": [],
    } and join == {
        "objects": {"kind": "Transition", "args": {"result": effects[1]["result"], "phase": "After"}},
        "into": result, "entry": {"controller": None, "tapped": False, "counters": [], "states": []},
    }


def upkeep_transform_instances(source, readings):
    pair = transform_pair(readings)
    if pair is None:
        return []
    front, back = map(upkeep_source_transform_conditions, pair)
    if len(front) != 1 or len(back) != 1:
        return []
    if not previous_turn_cast_count(front[0], {"kind": "All"}, "Equal", 0):
        return []
    scoped = operands(back[0], "ExistsPlayer")
    if scoped is None or scoped["players"] != {"kind": "All"}:
        return []
    caster = {"kind": "One", "args": {"kind": "Bound", "args": scoped["binding"]}}
    if not previous_turn_cast_count(scoped["condition"], caster, "GreaterOrEqual", 2):
        return []
    return proposed_instances(source, None, [
        (f"upkeep-transform-{scenario}", f"upkeep_transform_{scenario.replace('-', '_')}", {
            "resulting_face": template.binding(source["card_faces"][expected_face]["name"]),
        })
        for scenario, expected_face in UPKEEP_TRANSFORM_SCENARIOS.items()
    ], section="turn")


def returns_saga_transformed(body):
    instructions = body["instructions"]
    if len(instructions) != 2:
        return False
    exile, reenter = (operands(instruction, "Effect") for instruction in instructions)
    if exile is None or reenter is None:
        return False
    return operands(exile["operation"], "Move") == {
        "objects": {"kind": "One", "args": SOURCE}, "qualifiers": [],
        "destination": {"Exile": {"visibility": "FaceUp", "arrival": {"counters": [], "states": []}}},
    } and operands(reenter["operation"], "Move") == {
        "objects": {"kind": "InZone", "args": {"zone": "Exile", "objects": {
            "kind": "Transition", "args": {"phase": "After", "result": exile["result"]},
        }}},
        "qualifiers": [],
        "destination": {"Battlefield": {
            "controller": {"Player": ABILITY_CONTROLLER["args"]},
            "arrival": {"controller": None, "tapped": False, "counters": [], "states": ["Transformed"]},
        }},
    }


def saga_transform_instances(source, readings):
    pair = transform_pair(readings)
    if pair is None:
        return []
    front, back = pair
    if "Saga" not in front["characteristics"]["subtypes"]:
        return []
    sagas = [saga for node in front["abilities"] if (saga := operands(without_presentation(node), "Saga"))]
    if len(sagas) != 1:
        return []
    chapters = defaultdict(list)
    for node in sagas[0]["chapters"]:
        trigger = operands(without_presentation(node), "Triggered")
        number = trigger["event"].get("SagaChapter") if trigger is not None else None
        if type(number) is not int or not 1 <= number <= 32:
            return []
        chapters[number].append(trigger)
    final_chapter = max(chapters, default=0)
    if final_chapter < 2 or len(chapters[final_chapter]) != 1:
        return []
    final = chapters[final_chapter][0]
    if (final["announcement"] != NO_ANNOUNCEMENT or final["intervening_if"] is not None
            or final["limits"] != {"per_turn": None, "total": None}
            or not returns_saga_transformed(final["body"])):
        return []
    characteristics = back["characteristics"]
    stats = characteristics["power_toughness"]
    if stats is None or not all(type(value) is int for value in stats):
        return []
    bindings = {"final_chapter": final_chapter}
    return proposed_instances(source, None, [
        ("saga-final-chapter-transform", "saga_final_chapter_transform", {
            **bindings, "back_face": template.binding(source["card_faces"][1]["name"]),
            "power": stats[0], "toughness": stats[1],
            "subtypes": json.dumps(characteristics["subtypes"]),
        }),
        ("saga-departed-source-stays-away", "saga_departed_source_stays_away", bindings),
    ])


def prototype_stack_instances(card, source):
    if card["characteristics"]["card_types"] != ["Artifact", "Creature"]:
        return []
    insets = [inset for node in card["abilities"]
              if (inset := operands(without_presentation(node), "Prototype")) is not None]
    if len(insets) != 1:
        return []
    inset = insets[0]
    mana = inset["mana"]
    pool = mana_pool(mana)
    if pool is None or not mana or not all(type(inset[key]) is int for key in ("power", "toughness")):
        return []
    colors = {symbol["Color"].lower() for symbol in mana if "Color" in symbol}
    return proposed_instances(source, pool, [("prototype-stack", "stack", {
        "power": inset["power"], "toughness": inset["toughness"],
        "colors": template.render(template.Items(tuple(
            template.Word(color) for color in MANA_KINDS[:-1] if color in colors
        ))),
    })], section="prototype")


def leveler_band_instances(card, source):
    characteristics = card["characteristics"]
    abilities = card["abilities"]
    if characteristics["card_types"] != ["Creature"] or len(abilities) != 1:
        return []
    stage_set = operands(without_presentation(abilities[0]), "CounterStages")
    if (stage_set is None or stage_set["counter"] != {"Named": "LevelCounter"}
            or len(stage_set["stages"]) != 2 or stage_set["level_up"] is None):
        return []
    cost = stage_set["level_up"]["parts"]
    if len(cost) != 1 or not isinstance(cost[0], dict):
        return []
    pool = mana_pool(cost[0].get("Mana"))
    first, upper = stage_set["stages"]
    stats = upper["power_toughness"]
    if (pool is None or type(first["maximum"]) is not int or first["maximum"] < max(1, first["minimum"])
            or upper["minimum"] != first["maximum"] + 1 or upper["maximum"] is not None
            or any(stage["animates"] for stage in (first, upper))
            or any(without_presentation(node)["kind"] not in {"Keyword", "Activated"}
                   for stage in (first, upper) for node in stage["abilities"])
            or stats is None or any(type(value) is not int for value in stats)):
        return []
    return proposed_instances(source, pool, [("leveler-enter-upper-band", "enter_upper_band", {
        "upper_min": upper["minimum"], "power": stats[0], "toughness": stats[1],
    })], section="leveler")


def mandatory_creature_sacrifice_instances(card, source):
    if "Creature" not in card["characteristics"]["card_types"]:
        return []
    for node in printed_abilities(card, source["oracle_text"]):
        unpaid = unpaid_upkeep_branch(node, False)
        if unpaid is None:
            continue
        cost, branch = unpaid
        if len(cost["parts"]) != 1 or not isinstance(cost["parts"][0], dict):
            continue
        sacrifice = cost["parts"][0].get("Sacrifice")
        if sacrifice is None or sacrifice["choose"] != {"Exactly": {"kind": "Constant", "args": 1}}:
            continue
        objects = operands(sacrifice["objects"], "Zone")
        if objects is None or objects["kind"] != "Permanent" or objects["scope"] != {"Shared": "Battlefield"}:
            continue
        filters = operands(objects["filter"], "AllOf")
        another_creature = [
            {"kind": "CardType", "args": "Creature"},
            {"kind": "Not", "args": {"kind": "SameObject", "args": SOURCE}},
        ]
        if filters is None or len(filters) != 2 or not all(part in filters for part in another_creature):
            continue
        instructions = branch["instructions"]
        effect = operands(instructions[0], "Effect") if len(instructions) == 1 else None
        damage = operands(effect["operation"], "DealDamage") if effect is not None else None
        if (damage is None or damage["source"] != SOURCE or damage["preventable"] is not True
                or damage["recipients"] != {"kind": "Players", "args": ABILITY_CONTROLLER}):
            continue
        amount = literal(damage["amount"])
        if amount is None or not 0 < amount < 20:
            continue
        return proposed_instances(source, None, [
            ("mandatory-creature-sacrifice-paid", "mandatory_creature_sacrifice_paid", {}),
            ("mandatory-creature-sacrifice-unavailable", "mandatory_creature_sacrifice_unavailable",
             {"life": 20 - amount}),
        ])
    return []


def declined_upkeep_sacrifice_instances(card, source):
    if "Creature" not in card["characteristics"]["card_types"]:
        return []
    for node in printed_abilities(card, source["oracle_text"]):
        unpaid = unpaid_upkeep_branch(node, True)
        if unpaid is None:
            continue
        cost, branch = unpaid
        parts = cost["parts"]
        if len(parts) != 1 or not isinstance(parts[0], dict):
            continue
        mana = parts[0].get("Mana")
        if not mana or mana_pool(mana) is None:
            continue
        body = [operands(instruction, "Effect") for instruction in branch["instructions"]]
        if len(body) != 2 or any(effect is None for effect in body):
            continue
        if operands(body[0]["operation"], "SetTapped") != {"objects": ONE_SOURCE, "tapped": True}:
            continue
        selection = operands(body[1]["operation"], "WithSelections")
        if selection is None or len(selection["steps"]) != 1:
            continue
        step = selection["steps"][0]
        chosen = {
            "kind": "Matching",
            "args": {
                "objects": {"kind": "Zone", "args": {
                    "scope": {"Shared": "Battlefield"}, "kind": "Permanent",
                    "filter": {"kind": "CardType", "args": "Land"},
                }},
                "filter": {"kind": "ControlledBy", "args": ABILITY_CONTROLLER},
            },
        }
        if (step["objects"] != chosen or step["constraints"]
                or step["chooser"] != {"Players": {"kind": "OpponentsOf", "args": ABILITY_CONTROLLER["args"]}}
                or step["count"] != {"Exactly": {"kind": "Constant", "args": 1}}):
            continue
        if operands(selection["action"], "Sacrifice") != {
            "players": ABILITY_CONTROLLER,
            "objects": {"kind": "Prepared", "args": step["binding"]},
            "choose": None,
        }:
            continue
        return proposed_instances(source, None, [
            ("declined-upkeep-land-offer", "declined_upkeep_tap_before_land_choice", {}),
            ("declined-upkeep-no-lands", "declined_upkeep_tap_without_land", {}),
        ])
    return []


def delayed_opponent_control_instances(card, source):
    if card["characteristics"]["card_types"] != ["Land"]:
        return []
    colors = ("White", "Blue", "Black", "Red", "Green")
    expected_mana = [
        {"Amount": {"color": color, "amount": {"kind": "Constant", "args": 1}}}
        for color in colors
    ]
    expected_control = {
        "objects": ONE_SOURCE,
        "players": {"kind": "OpponentsOf", "args": ABILITY_CONTROLLER["args"]},
        "until": None,
    }
    positions = []
    for position, node in enumerate(printed_abilities(card, source["oracle_text"]), 1):
        ability = unannounced_activation(node, "Ordinary")
        if (ability is None or ability["limits"] != ordinary_activation_limits()
                or ability["cost"]["parts"] != ["TapSymbol"]):
            continue
        effects = [operands(instruction, "Effect") for instruction in ability["body"]["instructions"]]
        if len(effects) != 2 or any(effect is None for effect in effects):
            continue
        add = operands(effects[0]["operation"], "AddMana")
        delayed = operands(effects[1]["operation"], "CreateDelayedTrigger")
        if (add is None or add["players"] != ABILITY_CONTROLLER or add["restriction"] is not None
                or delayed is None or delayed["event"] != {
                    "Turn": {"players": {"kind": "All"}, "point": "EndStepBegins"},
                } or delayed["start"] != "Immediately" or delayed["expires"] is not None
                or delayed["intervening_if"] is not None):
            continue
        production = add["mana"]
        alternatives = production.get("ChooseOne", []) if isinstance(production, dict) else []
        if len(alternatives) != len(colors) or not all(option in alternatives for option in expected_mana):
            continue
        body = delayed["body"]["instructions"]
        effect = operands(body[0], "Effect") if len(body) == 1 else None
        if effect is not None and operands(effect["operation"], "GiveControl") == expected_control:
            positions.append(position)
    if len(positions) != 1:
        return []
    return proposed_instances(source, None, [
        (f"delayed-opponent-control-{scenario}", f"delayed_opponent_control_{scenario}",
         {"position": positions[0], "color": color.lower()})
        for scenario, color in zip(("select", "concession", "reentry"), ("Red", "Blue", "Green"))
    ])


def mana_damage_instances(card, source):
    matches = []
    for position, node in enumerate(printed_abilities(card, source["oracle_text"]), 1):
        ability = unannounced_activation(node, "Ordinary")
        if ability is None or ability["limits"]["once_each_turn"] or ability["cost"]["parts"] != ["TapSymbol"]:
            continue
        operations = [operands(instruction, "Effect") for instruction in ability["body"]["instructions"]]
        if len(operations) != 2 or any(effect is None for effect in operations):
            continue
        add = operands(operations[0]["operation"], "AddMana")
        damage = operands(operations[1]["operation"], "DealDamage")
        if add is None or add["players"] != ABILITY_CONTROLLER or add["restriction"] is not None:
            continue
        if damage is None or damage["source"] != SOURCE or damage["preventable"] is not True or (
                damage["recipients"] != {"kind": "Players", "args": ABILITY_CONTROLLER}):
            continue
        amount = literal(damage["amount"])
        if amount is None or not 0 < amount < 10:
            continue
        production = add["mana"]
        choices = production.get("ChooseOne", []) if isinstance(production, dict) else []
        colors = []
        for choice in choices:
            output = choice.get("Amount") if isinstance(choice, dict) else None
            if output is not None and literal(output["amount"]) == 1 and output["color"].lower() in MANA_KINDS[:5]:
                colors.append(output["color"].lower())
        if len(choices) == 2 and len(set(colors)) == 2:
            matches.append((position, colors, amount))
    if len(matches) != 1:
        return []
    position, colors, amount = matches[0]
    return proposed_instances(source, None, [
        (f"tap-{color}-mana-damages-controller", "tap_mana_choice_damages_controller",
         {"position": position, "color": color, "damage": amount,
          "consumer": json.dumps(MANA_CONSUMERS[color][0])})
        for color in colors
    ], section="mana")


def suspend_instances(card, source):
    matches = []
    for position, node in enumerate(printed_abilities(card, source["oracle_text"]), 1):
        mechanic = operands(node, "Mechanic")
        if mechanic is None or mechanic["mechanic"] != "Suspend" or mechanic["filter"] is not None:
            continue
        count = literal(mechanic["amount"])
        cost = mechanic["cost"]
        if count is None or not 0 < count <= 16 or cost is None or len(cost["parts"]) != 1:
            continue
        mana = cost["parts"][0]
        if isinstance(mana, dict) and (pool := mana_pool(mana.get("Mana"))) is not None:
            matches.append((pool, position, count))
    if len(matches) != 1:
        return []
    pool, position, count = matches[0]
    return proposed_instances(source, pool, [
        ("suspend-printed-cost-and-counters", "suspend_printed_cost_and_counters",
         {"position": position, "count": count}),
    ], section="casting")


def graveyard_keyword_copy_instances(card, source):
    characteristics = card["characteristics"]
    stats = characteristics["power_toughness"]
    if characteristics["card_types"] != ["Creature"] or stats is None or any(
            type(stat) is not int for stat in stats):
        return []
    if any(without_presentation(node)["kind"] in {"Triggered", "Replacement", "Static"}
           for node in card["abilities"]):
        return []
    instances = []
    for position, node in enumerate(printed_abilities(card, source["oracle_text"]), 1):
        mechanic = operands(node, "Mechanic")
        if mechanic is None or mechanic["mechanic"] not in {"Embalm", "Eternalize"}:
            continue
        cost = mechanic["cost"]
        if mechanic["amount"] is not None or mechanic["filter"] is not None or (
                cost is None or len(cost["parts"]) != 1):
            continue
        pool = mana_pool(cost["parts"][0].get("Mana"))
        if pool is None:
            continue
        color, (power, toughness) = ("white", stats) if mechanic["mechanic"] == "Embalm" else (
            "black", (4, 4))
        instances.extend(proposed_instances(source, pool, [
            (f"graveyard-keyword-copy-{position}", "graveyard_keyword_copy",
             {"position": position, "color": color, "power": power, "toughness": toughness}),
        ]))
    return instances


# Monocolored, admitted flyers that can block any flying creature without
# additional restrictions. Values are canonical Oracle names in the pinned pack.
FLYING_PROTECTION_BLOCKERS = {
    "white": "Suntail Hawk",
    "blue": "Flying Men",
    "black": "Dusk Imp",
    "red": "Goblin Sky Raider",
    "green": "Scryb Sprites",
}


def flying_protection_instances(card, source):
    if card["characteristics"]["card_types"] != ["Creature"]:
        return []
    keywords = [operands(without_presentation(node), "Keyword") for node in card["abilities"]]
    if any(keyword is None for keyword in keywords):
        return []
    leaves = [keyword_leaf(keyword) for keyword in keywords]
    allowed = {"Flying", "FirstStrike", "DoubleStrike", "Vigilance", "Lifelink", "Haste",
               "Trample", "Protection", "Deathtouch", "Indestructible"}
    kinds = {keyword["kind"] for keyword in leaves}
    if not {"Flying", "Protection"} <= kinds or not kinds <= allowed:
        return []
    colors = set()
    for keyword in leaves:
        protection = operands(keyword, "Protection")
        if protection is None or (objects := protection.get("Objects")) is None:
            continue
        if objects["kind"] == "Any" and (color := operands(objects["filter"], "Color")) is not None:
            if color.lower() in MANA_KINDS[:-1]:
                colors.add(color.lower())
    return proposed_instances(source, None, [
        (f"flying-protection-rejects-{color}-flyer", "flying_protection_rejects_matching_flyer",
         {"color": color, "blocker": json.dumps(FLYING_PROTECTION_BLOCKERS[color])})
        for color in sorted(colors)
    ], section="combat")


def ingest_instances(card, source):
    characteristics = card["characteristics"]
    stats = characteristics["power_toughness"]
    if characteristics["card_types"] != ["Creature"] or stats is None or (
            type(stats[0]) is not int or not 0 < stats[0] < 20):
        return []
    nodes = [without_presentation(node) for node in card["abilities"]]
    ingest = {"mechanic": "Ingest", "amount": None, "cost": None, "filter": None}
    if sum(operands(node, "Mechanic") == ingest for node in nodes) != 1:
        return []
    for node in nodes:
        if operands(node, "Mechanic") == ingest or node["kind"] == "Activated":
            continue
        if operands(node, "Keyword") == {"kind": "Flying"}:
            continue
        static = operands(node, "Static")
        if static is None or static["affected"] != {"Objects": {"kind": "One", "args": SOURCE}}:
            return []
        if static["changes"] not in (
                [{"kind": "Colors", "args": {"mode": "Set", "colors": []}}],
                [{"kind": "Rule", "args": {"Prohibit": {"BeBlocked": {"kind": "Any"}}}}],
        ):
            return []
    return proposed_instances(source, None, [
        ("ingest-combat-player", "combat_player_template", {"power": stats[0]}),
    ], section="ingest")


def damage_death_rider_instances(card, source):
    decoded = spell_operations(card)
    if decoded is None:
        return []
    targets, effects = decoded
    if one_fixed_target(targets) != CREATURE_TARGET or len(effects) != 2:
        return []
    target = {"kind": "Target", "args": {"slot": 0, "index": 0}}
    damage = operands(effects[0], "DealDamage")
    amount = literal(damage["amount"]) if damage is not None else None
    if amount is None or amount <= 0 or damage != {
        "amount": {"kind": "Constant", "args": amount}, "source": SOURCE, "preventable": True,
        "recipients": {"kind": "Objects", "args": {"kind": "One", "args": target}},
    }:
        return []
    rider = operands(effects[1], "CreateReplacement")
    if rider is None or rider != {
        "event": {"ZoneChange": {"objects": {"kind": "SameObject", "args": target},
                                 "from": "Battlefield", "to": "Graveyard"}},
        "limit": "UntilExpired", "duration": "EndOfTurn", "body": rider["body"],
    }:
        return []
    instructions = rider["body"]["instructions"]
    step = operands(instructions[0], "Effect") if len(instructions) == 1 else None
    if step is None or operands(step["operation"], "ModifyEvent") != {
            "change": {"SetDestination": "Exile"}}:
        return []
    pool = mana_pool(card["characteristics"]["mana_cost"])
    if pool is None:
        return []
    return proposed_instances(source, pool, [
        ("damage-death-rider-targeted-later-death", "damage_death_rider_targeted_later_death",
         {"damage": amount}),
    ])


def attack_subtype_pump_instances(card, source):
    characteristics = card["characteristics"]
    if "Creature" not in characteristics["card_types"]:
        return []
    stats = characteristics["power_toughness"]
    if not isinstance(stats, list) or len(stats) != 2 or any(type(value) is not int for value in stats):
        return []
    abilities = [without_presentation(node) for node in card["abilities"]]
    triggers = [node for node in abilities if node["kind"] == "Triggered"]
    if len(triggers) != 1 or any(node["kind"] not in ("Keyword", "Triggered") for node in abilities):
        return []
    trigger = triggers[0]["args"]
    if (trigger["event"] != {"Object": {"event": "Attacks", "objects": {"kind": "SameObject", "args": SOURCE}}}
            or trigger["intervening_if"] is not None
            or trigger["limits"] != {"per_turn": None, "total": None}
            or trigger["announcement"] != NO_ANNOUNCEMENT):
        return []
    instructions = trigger["body"]["instructions"]
    effect = operands(instructions[0], "Effect") if len(instructions) == 1 else None
    change = operands(effect["operation"], "CreateContinuousEffect") if effect is not None else None
    if (change is None or change["source"] != SOURCE or change["duration"] != "EndOfTurn"
            or change["evaluation"] != "Snapshot"
            or change["affected"] != {"Objects": {"kind": "One", "args": SOURCE}}
            or len(change["changes"]) != 1):
        return []
    pump = operands(change["changes"][0], "Pump")
    if pump is None:
        return []
    power = attacking_subtype_scale(pump["power"])
    toughness = attacking_subtype_scale(pump["toughness"])
    if power is None or toughness is None or power[1] != toughness[1]:
        return []
    subtype = power[1]
    if subtype not in characteristics["subtypes"] or stats[1] + toughness[0] <= 0:
        return []
    return proposed_instances(source, None, [
        ("attack-pump-counts-matching-attackers", "attack_pump_counts_matching_attackers", {
            "power": stats[0], "toughness": stats[1], "power_change": power[0],
            "toughness_change": toughness[0], "subtype": json.dumps(subtype),
        }),
    ])


def attacking_subtype_scale(expression):
    scale = 1
    if (factors := operands(expression, "Multiply")) is not None:
        first, second = factors
        if (scale := literal(first)) is not None:
            expression = second
        elif (scale := literal(second)) is not None:
            expression = first
        else:
            return None
    count = operands(expression, "CountObjects")
    zone = operands(count, "Zone") if count is not None else None
    if zone is None or zone["scope"] != {"Shared": "Battlefield"} or zone["kind"] != "Permanent":
        return None
    filters = operands(zone["filter"], "AllOf")
    exclusion = {"kind": "Not", "args": {"kind": "SameObject", "args": SOURCE}}
    attacking = {"kind": "Attacking"}
    if filters is None or len(filters) != 3 or exclusion not in filters or attacking not in filters:
        return None
    subtype = operands(next(item for item in filters if item not in (exclusion, attacking)), "Subtype")
    return (scale, subtype) if isinstance(subtype, str) else None


def attack_pump_instances(card, source):
    characteristics = card["characteristics"]
    abilities = card["abilities"]
    if "Creature" not in characteristics["card_types"] or len(abilities) != 1:
        return []
    trigger = operands(without_presentation(abilities[0]), "Triggered")
    if trigger is None or trigger["announcement"] != NO_ANNOUNCEMENT or trigger["intervening_if"] is not None:
        return []
    if trigger["limits"] != {"per_turn": None, "total": None} or trigger["event"] != {"Object": {
        "event": "Attacks", "objects": {"kind": "SameObject", "args": SOURCE},
    }}:
        return []
    instructions = trigger["body"]["instructions"]
    effect = operands(instructions[0], "Effect") if len(instructions) == 1 else None
    continuous = operands(effect["operation"], "CreateContinuousEffect") if effect is not None else None
    if continuous is None or continuous != {
        "affected": {"Objects": {"kind": "One", "args": SOURCE}},
        "changes": continuous["changes"], "duration": "EndOfTurn",
        "evaluation": "Snapshot", "source": SOURCE,
    }:
        return []
    changes = continuous["changes"]
    pump = operands(changes[0], "Pump") if len(changes) == 1 else None
    stats = characteristics["power_toughness"]
    if pump is None or stats is None or any(type(stat) is not int for stat in stats):
        return []
    power, toughness = stats
    power_change, toughness_change = literal(pump["power"]), literal(pump["toughness"])
    if power_change is None or toughness_change is None or (power_change, toughness_change) == (0, 0):
        return []
    if toughness + toughness_change <= 0 or not 0 <= power + power_change < 1000000:
        return []
    return proposed_instances(source, None, [
        ("attack-pump-source-and-expiry", "attack_pump_source_and_expiry", {
            "power": power, "toughness": toughness,
            "power_change": power_change, "toughness_change": toughness_change,
        }),
    ])


def prevention_instances(card, source):
    decoded = sole_spell_effect(card)
    if decoded is None or card["characteristics"]["card_types"] != ["Instant"]:
        return []
    targets, operation = decoded
    replacement = operands(operation, "CreateReplacement")
    if replacement is None or replacement["duration"] != "EndOfTurn":
        return []
    instructions = replacement["body"]["instructions"]
    if len(instructions) != 1:
        return []
    effect = operands(instructions[0], "Effect")
    if effect is None or operands(effect["operation"], "ModifyEvent") != {"change": "PreventDamage"}:
        return []
    pool = mana_pool(card["characteristics"]["mana_cost"])
    event = replacement["event"].get("Damage")
    if pool is None or event is None:
        return []
    damage = {
        "grouping": "SourceRecipient", "subject": "Recipient",
        "source_kind": "Any", "sources": {"kind": "Any"},
    }
    limit = replacement["limit"]
    if (
        limit == "UntilExpired"
        and not targets
        and event == {**damage, "kind": "Combat", "recipients": "Any"}
    ):
        return proposed_instances(source, pool, [
            ("combat-prevention", "fog_prevents_combat_damage", {}),
        ])
    if (
        not isinstance(limit, dict)
        or one_fixed_target(targets) != {"kind": "DamageRecipient", "filter": {"kind": "Any"}}
        or event != {**damage, "kind": "Any", "recipients": {"Target": {"slot": 0, "index": 0}}}
    ):
        return []
    amount = literal(limit.get("TotalDamage"))
    if amount is None or not 2 <= amount <= 65535:
        return []
    # Two free taps deal one each; Fireball supplies the variable middle hit.
    shield_pool = mana_pool([*card["characteristics"]["mana_cost"], {"Generic": amount}, {"Color": "Red"}])
    return proposed_instances(source, shield_pool, [
        ("shield-depletes", "spell_next_damage_shield_depletes", {"amount": amount}),
    ])


def artifact_creature_shield_instances(card, source):
    artifact = {"kind": "CardType", "args": "Artifact"}
    creature = CREATURE_TARGET["filter"]
    target_ref = {"kind": "Target", "args": {"slot": 0, "index": 0}}
    damage = {
        "grouping": "SourceRecipient", "subject": "Recipient", "kind": "Any",
        "recipients": {"Objects": {"kind": "SameObject", "args": target_ref}},
        "source_kind": "Any", "sources": {"kind": "Any"},
    }
    instances = []
    for position, node in enumerate(printed_abilities(card, source["oracle_text"]), 1):
        ability = operands(node, "Activated")
        if ability is None or ability["origin"] != "Ordinary":
            continue
        announcement = ability["announcement"]
        target = one_fixed_target(announcement["targets"])
        if (ability["limits"] != ordinary_activation_limits()
                or ability["cost"]["parts"] != ["TapSymbol"]
                or announcement["modes"] is not None
                or target is None or target["kind"] != TARGET_PERMANENT
                or operands(target["filter"], "AllOf") not in ([artifact, creature], [creature, artifact])):
            continue
        instructions = ability["body"]["instructions"]
        effect = operands(instructions[0], "Effect") if len(instructions) == 1 else None
        replacement = operands(effect["operation"], "CreateReplacement") if effect is not None else None
        if (replacement is None or replacement["event"] != {"Damage": damage}
                or replacement["duration"] != "EndOfTurn" or not isinstance(replacement["limit"], dict)):
            continue
        body = replacement["body"]["instructions"]
        change = operands(body[0], "Effect") if len(body) == 1 else None
        amount = literal(replacement["limit"].get("TotalDamage"))
        if (change is None or operands(change["operation"], "ModifyEvent") != {"change": "PreventDamage"}
                or amount is None or not 2 <= amount <= 7):
            continue
        instances.extend(proposed_instances(source, None, [
            (f"artifact-creature-shield-depletes-{position}", "artifact_creature_shield_depletes", {
                "amount": amount, "position": position,
            }),
            (f"artifact-creature-shield-rejects-nonartifact-{position}",
             "artifact_creature_shield_rejects_nonartifact", {"position": position}),
        ]))
    return instances


def half_prevention_instances(card, source):
    if not card["abilities"]:
        return []
    activation = operands(without_presentation(card["abilities"][0]), "Activated")
    sacrifice = {"Sacrifice": {"choose": None, "objects": ONE_SOURCE}}
    if (activation is None or activation["origin"] != "Ordinary"
            or activation["announcement"] != NO_ANNOUNCEMENT
            or activation["cost"]["parts"] != ["TapSymbol", sacrifice]
            or activation["limits"] != {
                "activators": None, "condition": None, "keyword": None, "modifiers": [],
                "once": False, "once_each_turn": False, "sorcery": False,
            }):
        return []
    work = chosen_damage_replacement_body(activation["body"]["instructions"])
    if work is None or len(work) != 1:
        return []
    change = operands(work[0], "Effect")
    if change is None or operands(change["operation"], "ModifyEvent") != {"change": {
        "PreventSomeDamage": {"kind": "Divide", "args": {
            "denominator": {"kind": "Constant", "args": 2},
            "numerator": {"kind": "EventAmount"}, "rounding": "Down",
        }},
    }}:
        return []
    return proposed_instances(source, None, [
        ("half-prevention-keeps-zero", "chosen_source_half_keeps_zero", {}),
    ])


def chosen_damage_replacement_body(instructions):
    if len(instructions) != 2:
        return None
    choice, shield = (operands(instruction, "Effect") for instruction in instructions)
    if choice is None or shield is None or operands(choice["operation"], "ChooseObjects") != {
        "constraints": [], "count": {"Exactly": {"kind": "Constant", "args": 1}},
        "objects": {"kind": "DamageSources", "args": {"kind": "Any"}},
        "player": ABILITY_CONTROLLER["args"],
    }:
        return None
    replacement = operands(shield["operation"], "CreateReplacement")
    if replacement is None or replacement["duration"] != "EndOfTurn" or replacement["limit"] != "NextOccurrence":
        return None
    expected_event = {
        "grouping": "SourceRecipient", "kind": "Any", "recipients": {"Players": ABILITY_CONTROLLER},
        "source_kind": "Any", "subject": "Recipient",
        "sources": {"kind": "SameObject", "args": {"kind": "Result", "args": {
            "index": 0, "phase": "Before", "result": choice["result"],
        }}},
    }
    return replacement["body"]["instructions"] if replacement["event"] == {"Damage": expected_event} else None


def chosen_source_next_damage_instances(card, source):
    if card["characteristics"]["card_types"] != ["Instant"] or len(card["abilities"]) != 1:
        return []
    spell = operands(without_presentation(card["abilities"][0]), "Spell")
    if spell is None or spell["announcement"] != NO_ANNOUNCEMENT:
        return []
    work = chosen_damage_replacement_body(spell["body"]["instructions"])
    pool = mana_pool(card["characteristics"]["mana_cost"])
    if not work or pool is None:
        return []
    effects = [operands(instruction, "Effect") for instruction in work]
    if any(effect is None for effect in effects):
        return []
    if (len(effects) == 2
            and operands(effects[0]["operation"], "ModifyEvent") == {"change": "PreventDamage"}
            and operands(effects[1]["operation"], "GainLife") == {
                "players": ABILITY_CONTROLLER,
                "amount": {"kind": "Performed", "args": effects[0]["result"]},
            }):
        shielded_life, source_life = 18, 20
    elif len(effects) == 1 and operands(effects[0]["operation"], "DealDamage") == {
        "source": SOURCE, "amount": {"kind": "EventAmount"}, "preventable": True,
        "recipients": {"kind": "Players", "args": {"kind": "One", "args": {
            "kind": "ControllerOf", "args": {"kind": "Damage", "args": "Source"},
        }}},
    }:
        shielded_life, source_life = 10, 16
    else:
        return []
    return proposed_instances(source, pool, [
        ("chosen-source-next-damage", "chosen_source_next_damage", {
            "shielded_life": shielded_life, "source_life": source_life,
        }),
    ])


def modal_instances(card, source):
    if card["characteristics"]["card_types"] not in (["Instant"], ["Sorcery"]):
        return []
    abilities = card["abilities"]
    if len(abilities) != 1 or (ability := operands(without_presentation(abilities[0]), "Spell")) is None:
        return []
    announcement = ability["announcement"]
    choice = announcement["modes"]
    if choice is None or announcement["targets"] or ability["body"]["instructions"]:
        return []
    if (
        len(choice["options"]) != 2
        or choice["budget"] is not None
        or any(literal(choice["count"][bound]) != 1 for bound in ("minimum", "maximum"))
        or choice["mechanism"] != {"Announced": {"chooser": "Controller", "method": "PlayerChoice"}}
        or choice["rules"] != {
            "acceptance": "Required", "availability": "Any", "repetition": "OnceEach",
            "surcharge": None, "targets": "MayShare",
        }
    ):
        return []
    bindings = {}
    for ordinal, mode in enumerate(choice["options"], 1):
        facts = modal_damage_or_destroy(mode)
        if facts is None:
            return []
        kind, amount = facts
        if kind in bindings:
            return []
        bindings[kind] = ordinal
        if amount is not None:
            bindings["amount"] = amount
    pool = mana_pool(card["characteristics"]["mana_cost"])
    if pool is None:
        return []
    return proposed_instances(source, pool, [
        ("modal-damage", "spell_modal_damage_keeps_artifact",
         {key: bindings[key] for key in ("damage_mode", "amount")}),
        ("modal-destroy", "spell_modal_destroy_keeps_creature",
         {"destroy_mode": bindings["destroy_mode"]}),
        ("modal-rejects-artifact", "spell_modal_damage_rejects_artifact",
         {"damage_mode": bindings["damage_mode"]}),
    ])


def modal_damage_or_destroy(mode):
    announcement = mode["announcement"]
    target = one_fixed_target(announcement["targets"])
    instructions = mode["body"]["instructions"]
    if (
        mode["weight"] != 1 or mode["requires"] is not None
        or announcement["modes"] is not None or target is None or len(instructions) != 1
    ):
        return None
    effect = operands(instructions[0], "Effect")
    if effect is None:
        return None
    operation = effect["operation"]
    permanent = {"Object": {"kind": "Permanent", "zones": ["Battlefield"]}}
    target_object = {"kind": "One", "args": {
        "kind": "Target", "args": {"index": 0, "slot": 0},
    }}
    artifact, enchantment, creature, planeswalker = (
        {"kind": "CardType", "args": kind}
        for kind in ("Artifact", "Enchantment", "Creature", "Planeswalker")
    )
    selector = target["filter"]
    if operands(operation, "Destroy") == {"objects": target_object, "regeneration": True}:
        if target["kind"] == permanent and selector in (
            artifact, {"kind": "Subtype", "args": "Vehicle"},
            {"kind": "AnyOf", "args": [artifact, enchantment]},
        ):
            return "destroy_mode", None
        return None
    damage = operands(operation, "DealDamage")
    if damage is None or not damage["preventable"] or damage["source"] != SOURCE:
        return None
    amount = literal(damage["amount"])
    if amount is None or not 0 < amount < 20:
        return None
    if target["kind"] == "DamageRecipient" and selector == {"kind": "Any"}:
        if damage["recipients"] == {"kind": "Targets", "args": 0}:
            return "damage_mode", amount
    if target["kind"] == permanent and selector in (
        creature, {"kind": "AnyOf", "args": [creature, planeswalker]},
        {"kind": "AllOf", "args": [creature, {"kind": "HasKeyword", "args": {"kind": "Flying"}}]},
    ) and damage["recipients"] == {"kind": "Objects", "args": target_object}:
        return "damage_mode", amount
    return None


def sacrifice_damage_instances(card, source):
    abilities = [without_presentation(ability) for ability in card["abilities"]]
    if len(abilities) != 2:
        return []
    casting = operands(abilities[0], "Casting")
    if not casting or "AdditionalCost" not in casting:
        return []
    cost = casting["AdditionalCost"]
    if cost["optional"] or cost["repetition"] != "Once":
        return []
    parts = cost["cost"]["parts"]
    payment_type = battlefield_sacrifice_type(parts[0]) if len(parts) == 1 else None
    if payment_type not in ("Creature", "Land"):
        return []
    derived = derive({**card, "abilities": [abilities[1]]})
    if derived is None or derived[0] != "foundation.effects.spell_damage_any_target_damages_player":
        return []
    amount = derived[1]["amount"]
    if not 0 < amount < 20:
        return []
    bindings = {"payment_type": payment_type.lower()}
    return proposed_instances(source, derived[1]["pool"], [
        ("sacrifice-controlled", "spell_sacrifice_damage_uses_controller", {**bindings, "amount": amount,
            "payment_card": json.dumps({"Creature": "Grizzly Bears", "Land": "Forest"}[payment_type])}),
        ("reject-foreign-controller", "spell_sacrifice_damage_rejects_foreign_controller",
         {**bindings, "payment_card": json.dumps({"Creature": "Grizzly Bears", "Land": "Forest"}[payment_type])}),
    ])


def battlefield_sacrifice_type(part):
    for payment_type in ("Artifact", "Creature", "Land"):
        if part == {"Sacrifice": {
            "choose": {"Exactly": {"kind": "Constant", "args": 1}},
            "objects": {"kind": "Zone", "args": {
                "kind": "Permanent", "scope": {"Shared": "Battlefield"},
                "filter": {"kind": "CardType", "args": payment_type},
            }},
        }}:
            return payment_type
    return None


def activated_sacrifice_damage_instances(card, source):
    abilities = card["abilities"]
    if len(abilities) != 1:
        return []
    activated = operands(without_presentation(abilities[0]), "Activated")
    if (activated is None or activated["origin"] != "Ordinary"
            or activated["limits"] != ordinary_activation_limits()):
        return []
    if (activated["announcement"]["modes"] is not None
            or one_fixed_target(activated["announcement"]["targets"]) != ANY_TARGET):
        return []
    parts = activated["cost"]["parts"]
    if not parts or (payment_type := battlefield_sacrifice_type(parts[-1])) is None:
        return []
    match parts[:-1]:
        case []:
            mana, taps = [], False
        case ["TapSymbol"]:
            mana, taps = [], True
        case [{"Mana": mana}]:
            taps = False
        case [{"Mana": mana}, "TapSymbol"]:
            taps = True
        case _:
            return []
    pool = mana_pool(mana)
    if pool is None:
        return []
    instructions = activated["body"]["instructions"]
    effect = operands(instructions[0], "Effect") if len(instructions) == 1 else None
    amount = constant_source_damage(effect["operation"]) if effect is not None else None
    if amount is None or amount >= 20:
        return []
    bindings = {"payment_type": payment_type.lower()}
    return proposed_instances(source, pool, [
        ("activate-sacrifice-controlled", "activated_sacrifice_damage_uses_controller",
         {**bindings, "amount": amount, "tapped": "true" if taps else "false"}),
        ("activate-reject-foreign-controller", "activated_sacrifice_damage_rejects_foreign_controller", bindings),
    ])


def divided_damage_instances(card, source):
    decoded = sole_spell_effect(card)
    if decoded is None or len(decoded[0]) != 1:
        return []
    [target], operation = decoded
    total = literal(target["distribute"])
    if total is None or not 3 <= total <= 11:
        return []
    if (target["slot"] != 0 or target["count"] != {"UpTo": target["distribute"]}
            or target["players"] is not None or target["chooser"] is not None
            or target["constraints"]):
        return []
    domain = {"kind": target["kind"], "filter": target["filter"]}
    target_set = {"kind": "Targets", "args": 0}
    if domain == ANY_TARGET:
        recipients = target_set
    elif domain == CREATURE_TARGET:
        recipients = {"kind": "Objects", "args": target_set}
    else:
        return []
    if operands(operation, "DealDamage") != {
        "source": SOURCE, "recipients": recipients, "preventable": True,
        "amount": {"kind": "DistributedShare", "args": 0},
    }:
        return []
    pool = mana_pool(card["characteristics"]["mana_cost"])
    if pool is None:
        return []
    return proposed_instances(source, pool, [
        ("divided-damage-target-departure", "chosen_divided_damage_target_departure", {"total": total}),
        ("divided-damage-wrong-total", "chosen_divided_damage_rejects_wrong_total", {"total": total}),
    ])


def threshold_pump_instances(card, source):
    characteristics = card["characteristics"]
    if "Creature" not in characteristics["card_types"]:
        return []
    base = characteristics["power_toughness"]
    if (not isinstance(base, list) or len(base) != 2
            or any(type(value) is not int for value in base) or base[1] <= 0):
        return []
    conditional = None
    for presented in card["abilities"]:
        ability = without_presentation(presented)
        if ability["kind"] == "Keyword":
            continue
        if conditional is not None or (conditional := operands(ability, "Conditional")) is None:
            return []
    if conditional is None or conditional["otherwise"] or len(conditional["then"]) != 1:
        return []
    guard = operands(conditional["condition"], "Compare")
    if guard != {
        "left": {"kind": "CountObjects", "args": {"kind": "Zone", "args": {
            "kind": "Card", "filter": {"kind": "Any"},
            "scope": {"Players": {"zone": "Graveyard", "players": ABILITY_CONTROLLER}},
        }}},
        "test": {"kind": "Compare", "args": {
            "comparison": "GreaterOrEqual", "value": {"kind": "Constant", "args": 7},
        }},
    }:
        return []
    static = operands(without_presentation(conditional["then"][0]), "Static")
    if static is None or static["kind"] != "Ordinary" or static["affected"] != {"Objects": ONE_SOURCE}:
        return []
    changes = static["changes"]
    if len(changes) != 1 or (pump := operands(changes[0], "Pump")) is None:
        return []
    power, toughness = literal(pump["power"]), literal(pump["toughness"])
    if power is None or toughness is None or base[1] + toughness <= 0 or (power, toughness) == (0, 0):
        return []
    bindings = {"base_power": base[0], "base_toughness": base[1]}
    return proposed_instances(source, None, [
        ("threshold-pump-seven", "threshold_buff_seven",
         {**bindings, "power_delta": power, "toughness_delta": toughness}),
        ("threshold-pump-foreign-graveyard", "threshold_buff_six_opponent_seven", bindings),
    ])


def upkeep_sacrifice_instances(card, source):
    abilities = [without_presentation(ability) for ability in card["abilities"]]
    ordinary = [ability for ability in abilities if ability["kind"] != "Keyword"]
    if len(ordinary) != 1:
        return []
    static = operands(ordinary[0], "Static")
    if static is not None:
        affected = {"Objects": {"kind": "Zone", "args": {
            "scope": {"Shared": "Battlefield"}, "kind": "Permanent",
            "filter": {"kind": "CardType", "args": "Artifact"},
        }}}
        if static["kind"] != "Ordinary" or static["affected"] != affected or len(static["changes"]) != 1:
            return []
        grant = operands(static["changes"][0], "GrantAbility")
        pool = declined_upkeep_mana_pool(operands(grant, "Triggered"))
        if pool is None:
            return []
        return proposed_instances(source, pool, [
            ("granted-artifact-upkeep-payer", "granted_artifact_upkeep_payer", {}),
        ], section="turn")
    pool = declined_upkeep_mana_pool(operands(ordinary[0], "Triggered"))
    if pool is None:
        return []
    return proposed_instances(source, pool, [
        ("upkeep-payment-preserves-source", "upkeep_payment_preserves_source", {}),
        ("upkeep-declined-payment-sacrifices-source", "upkeep_declined_payment_sacrifices_source", {}),
    ], section="turn")


def declined_upkeep_mana_pool(trigger):
    if trigger is None:
        return None
    if (trigger["event"] != {"Turn": {"point": "UpkeepBegins", "players": ABILITY_CONTROLLER}}
            or trigger["intervening_if"] is not None
            or trigger["limits"] != {"per_turn": None, "total": None}
            or trigger["announcement"] != NO_ANNOUNCEMENT):
        return None
    instructions = trigger["body"]["instructions"]
    if len(instructions) != 2 or (instruction := operands(instructions[0], "Effect")) is None:
        return None
    payment = operands(instruction["operation"], "PayCost")
    branch = operands(instructions[1], "If")
    if (payment is None or payment["optional"] is not True
            or payment["player"] != ABILITY_CONTROLLER["args"]
            or branch is None or branch["otherwise"]["instructions"]
            or operands(operands(branch["condition"], "Not"), "PaymentChosen") != instruction["result"]):
        return None
    declined = branch["then"]["instructions"]
    if len(declined) != 1 or (effect := operands(declined[0], "Effect")) is None:
        return None
    if operands(effect["operation"], "Sacrifice") != {
        "choose": None, "objects": ONE_SOURCE, "players": ABILITY_CONTROLLER,
    }:
        return None
    parts = payment["cost"]["parts"]
    if len(parts) != 1 or not isinstance(parts[0], dict):
        return None
    pool = mana_pool(parts[0].get("Mana"))
    return pool if pool is not None and template.parse_binding(pool).entries else None


def temporary_exile_instances(card, source):
    characteristics = card["characteristics"]
    if characteristics["card_types"] != ["Enchantment"] or "Aura" in characteristics["subtypes"]:
        return []
    abilities = [without_presentation(ability) for ability in card["abilities"]]
    ordinary = [ability for ability in abilities if ability["kind"] != "Keyword"]
    if len(ordinary) != 1 or (trigger := operands(ordinary[0], "Triggered")) is None:
        return []
    if (trigger["event"] != SOURCE_ENTRY_EVENT
            or trigger["intervening_if"] is not None
            or trigger["limits"] != {"per_turn": None, "total": None}
            or trigger["announcement"]["modes"] is not None):
        return []
    target = one_fixed_target(trigger["announcement"]["targets"])
    if target is None or target["kind"] != TARGET_PERMANENT:
        return []
    filters = operands(target["filter"], "AllOf")
    opponent = {"kind": "ControlledBy", "args": {"kind": "OpponentsOf", "args": ABILITY_CONTROLLER["args"]}}
    if filters is None or len(filters) != 2 or filters.count(opponent) != 1:
        return []
    selection = next(part for part in filters if part != opponent)
    creature = {"kind": "CardType", "args": "Creature"}
    alternatives = operands(selection, "AnyOf")
    if (selection != creature and selection != {"kind": "Not", "args": {"kind": "CardType", "args": "Land"}}
            and (alternatives is None or creature not in alternatives
                 or any(operands(item, "CardType") is None for item in alternatives))):
        return []
    instructions = trigger["body"]["instructions"]
    if len(instructions) != 2:
        return []
    move, returning = (operands(instruction, "Effect") for instruction in instructions)
    if move is None or returning is None:
        return []
    if (operands(move["operation"], "Move") != {
            "objects": ONE_TARGET, "qualifiers": [],
            "destination": {"Exile": {"visibility": "FaceUp", "arrival": {"counters": [], "states": []}}},
        } or operands(returning["operation"], "ReturnAfter") != {
            "duration": {"WhileOnBattlefield": SOURCE},
            "objects": {"kind": "Transition", "args": {"result": move["result"], "phase": "After"}},
        }):
        return []
    pool = mana_pool(characteristics["mana_cost"])
    if pool is None:
        return []
    cases = [case_id.rsplit(".", maxsplit=1)[1] for case_id in TEMPORARY_EXILE_TEMPLATES]
    return proposed_instances(source, pool, [
        (f"temporary-exile-{case.replace('_', '-')}", case, {}) for case in cases
    ], section="temporary_exile")


def entry_spell_return_instances(card, source):
    if card["characteristics"]["card_types"] != ["Creature"]:
        return []
    abilities = [without_presentation(ability) for ability in card["abilities"]]
    ordinary = [ability for ability in abilities if ability["kind"] != "Keyword"]
    if len(ordinary) != 1 or (trigger := operands(ordinary[0], "Triggered")) is None:
        return []
    if (trigger["event"] != SOURCE_ENTRY_EVENT or trigger["intervening_if"] is not None
            or trigger["limits"] != {"per_turn": None, "total": None}
            or trigger["announcement"]["modes"] is not None):
        return []
    target = one_fixed_target(trigger["announcement"]["targets"])
    if target is None or target["kind"] != {"Object": {"kind": "Card", "zones": ["Graveyard"]}}:
        return []
    own_graveyard = {"kind": "InZone", "args": {"Players": {"zone": "Graveyard", "players": ABILITY_CONTROLLER}}}
    filters = operands(target["filter"], "AllOf")
    if filters is None or len(filters) != 2 or filters.count(own_graveyard) != 1:
        return []
    types = operands(next(part for part in filters if part != own_graveyard), "AnyOf")
    if types is None or len(types) != 2 or {operands(part, "CardType") for part in types} != {"Instant", "Sorcery"}:
        return []
    instructions = trigger["body"]["instructions"]
    if len(instructions) != 1 or (effect := operands(instructions[0], "Effect")) is None:
        return []
    if operands(effect["operation"], "Move") != {
        "objects": ONE_TARGET, "qualifiers": [],
        "destination": {"OwnersHand": {"counters": [], "states": []}},
    }:
        return []
    pool = mana_pool(card["characteristics"]["mana_cost"])
    if pool is None:
        return []
    cases = [case_id.rsplit(".", maxsplit=1)[1] for case_id in ENTRY_SPELL_RETURN_TEMPLATES]
    if len(abilities) != 1:
        # The target-departure script casts noncreature spells while the
        # original trigger is pending and expects no other trigger to stack.
        cases.remove("target_leaves")
    return proposed_instances(source, pool, [
        (f"entry-spell-return-{case.replace('_', '-')}", case, {}) for case in cases
    ], section="entry_spell_return")


def attachment_return_instances(card, source):
    characteristics = card["characteristics"]
    if characteristics["card_types"] != ["Enchantment"] or "Aura" not in characteristics["subtypes"]:
        return []
    abilities = [without_presentation(ability) for ability in card["abilities"]]
    if len(abilities) != 3:
        return []
    enchant, trigger, static = (operands(ability, kind) for ability, kind in
                                zip(abilities, ("Enchant", "Triggered", "Static"), strict=True))
    if enchant is None or trigger is None or static is None:
        return []
    host = {"kind": "AttachedTo", "args": SOURCE}
    host_filter = enchant["hosts"].get("Permanents")
    creature = {"kind": "CardType", "args": "Creature"}
    controlled = {"kind": "ControlledBy", "args": ABILITY_CONTROLLER}
    if host_filter is None or operands(host_filter, "AllOf") not in ([creature, controlled], [controlled, creature]):
        return []
    if (trigger["event"] != SOURCE_ENTRY_EVENT or trigger["intervening_if"] is not None
            or trigger["limits"] != {"per_turn": None, "total": None}
            or trigger["announcement"]["modes"] is not None):
        return []
    target = one_target_slot(trigger["announcement"]["targets"], "AnyNumber")
    if target is None or target["kind"] != {"Object": {"kind": "Card", "zones": ["Graveyard"]}}:
        return []
    own_graveyard = {"kind": "InZone", "args": {"Players": {"zone": "Graveyard", "players": ABILITY_CONTROLLER}}}
    filters = operands(target["filter"], "AllOf")
    if filters is None or len(filters) != 2 or filters.count(own_graveyard) != 1:
        return []
    aura = {"kind": "Subtype", "args": "Aura"}
    equipment = {"kind": "Subtype", "args": "Equipment"}
    attachment_types = [{"kind": "AnyOf", "args": order} for order in ([aura, equipment], [equipment, aura])]
    if next(part for part in filters if part != own_graveyard) not in attachment_types:
        return []
    instructions = trigger["body"]["instructions"]
    if len(instructions) != 1 or (effect := operands(instructions[0], "Effect")) is None:
        return []
    if operands(effect["operation"], "Move") != {
        "objects": {"kind": "Targets", "args": 0}, "qualifiers": [],
        "destination": {"Battlefield": {
            "controller": {"Player": ABILITY_CONTROLLER["args"]},
            "arrival": {"controller": None, "counters": [], "tapped": False, "states": [{"AttachedTo": host}]},
        }},
    }:
        return []
    if static["kind"] != "Ordinary" or static["affected"] != {"Objects": {"kind": "One", "args": host}}:
        return []
    attachment = {"kind": "AttachedTo", "args": {"kind": "SameObject", "args": host}}
    if len(static["changes"]) != 1 or (pump := operands(static["changes"][0], "Pump")) is None:
        return []
    for amount in (pump["power"], pump["toughness"]):
        count = operands(amount, "CountObjects")
        zone = operands(count, "Zone") if count is not None else None
        if zone is None or zone["scope"] != {"Shared": "Battlefield"} or zone["kind"] != "Permanent":
            return []
        filters = operands(zone["filter"], "AllOf")
        if filters is None or len(filters) != 2 or filters.count(attachment) != 1:
            return []
        if next(part for part in filters if part != attachment) not in attachment_types:
            return []
    pool = mana_pool(characteristics["mana_cost"])
    if pool is None:
        return []
    return proposed_instances(source, pool, [
        (filename, case_id.rsplit(".", maxsplit=1)[1], {})
        for case_id, filename in ATTACHMENT_RETURN_TEMPLATES.items()
    ])


def proposed_instances(source, pool, proposals, *, section="effects"):
    case_prefix = f"set.{source['set'].upper()}.{slugify(source['name'])}"
    return [{
        "id": f"{case_prefix}.{suffix}", "card": source["name"],
        "template": f"foundation.{section}.{foundation}",
        "bindings": {"pool": pool, **bindings} if pool is not None else bindings,
    } for suffix, foundation, bindings in proposals]


def sacrifice_land_destruction_instances(card, source):
    """Bind a tap and land sacrifice that destroys one announced land."""
    land = {"kind": "CardType", "args": "Land"}
    not_basic = {"kind": "Not", "args": {"kind": "Supertype", "args": "Basic"}}
    sacrifice = {"Sacrifice": {
        "choose": {"Exactly": {"kind": "Constant", "args": 1}},
        "objects": {"kind": "Zone", "args": {
            "kind": "Permanent", "scope": {"Shared": "Battlefield"}, "filter": land,
        }},
    }}
    unrestricted = {
        "activators": None, "condition": None, "keyword": None, "modifiers": [],
        "once": False, "once_each_turn": False, "sorcery": False,
    }
    instances = []
    for position, node in enumerate(printed_abilities(card, source["oracle_text"]), 1):
        ability = operands(node, "Activated")
        if ability is None or ability["origin"] != "Ordinary" or ability["limits"] != unrestricted:
            continue
        announcement = ability["announcement"]
        target = one_fixed_target(announcement["targets"])
        if announcement["modes"] is not None or target is None or target["kind"] != TARGET_PERMANENT:
            continue
        restriction = target["filter"]
        if restriction != land and operands(restriction, "AllOf") not in (
            [land, not_basic], [not_basic, land],
        ):
            continue
        instructions = ability["body"]["instructions"]
        effect = operands(instructions[0], "Effect") if len(instructions) == 1 else None
        if effect is None or operands(effect["operation"], "Destroy") != {
            "objects": ONE_TARGET, "regeneration": True,
        }:
            continue
        parts = ability["cost"]["parts"]
        if parts[-2:] != ["TapSymbol", sacrifice]:
            continue
        symbols = []
        if len(parts) == 3 and isinstance(parts[0], dict) and set(parts[0]) == {"Mana"}:
            symbols = parts[0]["Mana"]
        elif len(parts) != 2:
            continue
        pool = mana_pool(symbols)
        if pool is not None:
            instances.extend(proposed_instances(source, pool, [
                (f"sacrifice-land-to-destroy-target-land-{position}", "sacrifice_land_to_destroy_target_land",
                 {"position": position}),
            ]))
    return instances


def activated_mill_instances(card, source):
    """Bind fixed-cost milling of one unrestricted player."""
    target_player = {
        "kind": "Player",
        "filter": {"kind": "Any"},
    }
    addressed_player = {"kind": "One", "args": {"kind": "Target", "args": {"slot": 0, "index": 0}}}
    instances = []
    for position, node in enumerate(printed_abilities(card, source["oracle_text"]), 1):
        ability = operands(node, "Activated")
        if ability is None or ability["origin"] != "Ordinary" or ability["limits"] != ordinary_activation_limits():
            continue
        announcement = ability["announcement"]
        targets = announcement["targets"]
        if (announcement["modes"] is not None or len(targets) != 1
                or targets[0]["players"] != {"kind": "All"}):
            continue
        if one_fixed_target([dict(targets[0], players=None)]) != target_player:
            continue
        instructions = ability["body"]["instructions"]
        effect = operands(instructions[0], "Effect") if len(instructions) == 1 else None
        mill = operands(effect["operation"], "Mill") if effect is not None else None
        if mill is None or mill["players"] != addressed_player:
            continue
        amount = literal(mill["amount"])
        if amount is None or not 2 <= amount <= 65535:
            continue
        pool, tapped = fixed_activation_mana_and_tap(ability["cost"]["parts"])
        if pool is None:
            continue
        bindings = {"position": position, "tapped": str(tapped).lower()}
        proposals = [
            (f"activated-mill-own-short-library-{position}", "activated_mill_own_short_library", bindings),
        ]
        if amount == 2:
            proposals.append((f"activated-mill-two-{position}", "activated_mill_two", bindings))
        instances.extend(proposed_instances(source, pool, proposals))
    return instances


def fixed_activation_mana_and_tap(parts):
    tapped = parts[-1:] == ["TapSymbol"]
    mana = parts[:-1] if tapped else parts
    if len(mana) == 1 and isinstance(mana[0], dict) and set(mana[0]) == {"Mana"}:
        return mana_pool(mana[0]["Mana"]), tapped
    if not mana and tapped:
        return mana_pool([]), tapped
    return None, tapped


def sacrifice_toughness_life_instances(card, source):
    sacrifice = {"Sacrifice": {
        "choose": {"Exactly": {"kind": "Constant", "args": 1}},
        "objects": {"kind": "Zone", "args": {
            "kind": "Permanent", "scope": {"Shared": "Battlefield"}, "filter": CREATURE_TARGET["filter"],
        }},
    }}
    own_upkeep = {"kind": "PlayerState", "args": {"player": {"kind": "AbilityController"},
                                                   "state": "InTheirUpkeep"}}
    instances = []
    for position, node in enumerate(printed_abilities(card, source["oracle_text"]), 1):
        ability = operands(node, "Activated")
        if ability is None or ability["origin"] != "Ordinary":
            continue
        parts = ability["cost"]["parts"]
        if parts[-1:] != [sacrifice] or ability["announcement"] != {"modes": None, "targets": []}:
            continue
        condition = ability["limits"]["condition"]
        if condition not in (None, own_upkeep) or ability["limits"] != dict(ordinary_activation_limits(), condition=condition):
            continue
        instructions = ability["body"]["instructions"]
        effect = operands(instructions[0], "Effect") if len(instructions) == 1 else None
        if effect is None:
            continue
        sacrifice_receipt = {"kind": "CostObjects", "args": {
            "component": [len(parts) - 1], "payment": "Activation", "view": "Inputs", "phase": "Before",
        }}
        if operands(effect["operation"], "GainLife") != {
            "players": ABILITY_CONTROLLER, "amount": {"kind": "ObjectProperty", "args": {
                "object": {"kind": "Query", "args": {"index": 0, "objects": sacrifice_receipt}},
                "property": "Toughness", "information": "CurrentOrLastKnown",
            }},
        }:
            continue
        pool, tapped = fixed_activation_mana_and_tap(parts[:-1]) if len(parts) > 1 else (mana_pool([]), False)
        if pool is None:
            continue
        instances.extend(proposed_instances(source, pool, [(
            f"sacrifice-toughness-life-{position}", "sacrifice_toughness_life",
            {"position": position, "source_tapped": str(tapped).lower()},
        )], section="life"))
    return instances


def bounded_recruitment_instances(card, source):
    instances = []
    for position, node in enumerate(printed_abilities(card, source["oracle_text"]), 1):
        ability = unannounced_activation(node, "Ordinary")
        if ability is None:
            continue
        pool, tapped = fixed_activation_mana_and_tap(ability["cost"]["parts"])
        if pool is None or not tapped:
            continue
        operands_for_witness = bounded_recruitment_choice(ability["body"]["instructions"])
        if operands_for_witness is None:
            continue
        subtype, maximum = operands_for_witness
        if subtype.lower() not in {"mercenary", "rebel"}:
            continue
        # Changeling satisfies either printed recruitment subtype in the library.
        witnesses = {
            1: "Mothdust Changeling",
            2: "Woodland Changeling",
            3: "Ghostly Changeling",
            4: "Changeling Sentinel",
            5: "Changeling Hero",
        }
        if subtype.lower() == "mercenary":
            witnesses[6] = "Cateran Slaver"
        eligible = witnesses.get(maximum)
        if eligible is None:
            continue
        bindings = {"position": position, "chosen": json.dumps(eligible)}
        proposals = [
            (f"bounded-recruitment-inclusive-{position}", "bounded-recruitment.inclusive", bindings),
        ]
        if (expensive := witnesses.get(maximum + 1)) is not None:
            proposals.append((
                f"bounded-recruitment-too-expensive-{position}", "bounded-recruitment.too-expensive",
                {**bindings, "chosen": json.dumps(expensive), "other": json.dumps(eligible)},
            ))
        instances.extend(proposed_instances(source, pool, proposals))
    return instances


def instant_sorcery_discount_instances(card, source):
    """Exercise the AST's generic discount for both spell types and both players."""
    amounts = []
    for node in card["abilities"]:
        ability = operands(without_presentation(node), "Static")
        if (ability is None or ability["kind"] != "Ordinary"
                or ability["affected"] != {"Players": ABILITY_CONTROLLER}):
            continue
        for change in ability["changes"]:
            rule = operands(change, "PlayerRule")
            cost = rule.get("SpellCost") if rule else None
            if cost is None:
                continue
            types = operands(cost["spells"], "AnyOf")
            reductions = cost["modifier"].get("Reduce", {}).get("reductions", [])
            if (types is None or len(types) != 2
                    or not all({"kind": "CardType", "args": name} in types
                               for name in ("Instant", "Sorcery"))
                    or len(reductions) != 1 or reductions[0]["color"] is not None):
                continue
            amount = operands(reductions[0]["amount"], "Constant")
            if type(amount) is int and 0 < amount < 2**32 - 1:
                amounts.append(amount)
    if len(amounts) != 1:
        return []
    amount = amounts[0]
    return proposed_instances(source, None, [
        (f"instant-sorcery-cost-{name.replace('_', '-')}", f"instant_sorcery_cost_{name}",
         {"generic": amount + extra})
        for name, extra in (("instant", 0), ("sorcery", 0), ("opponent", 0), ("exact_amount", 1))
    ], section="casting")


def morph_cost_increase_instances(card, source):
    """Bind mana for the face-down cast and the three printed turn-up costs."""
    amounts = []
    for node in card["abilities"]:
        ability = operands(without_presentation(node), "Static")
        if (ability is None or ability["kind"] != "Ordinary"
                or ability["affected"] != {"Players": {"kind": "All"}}):
            continue
        for change in ability["changes"]:
            rule = operands(change, "PlayerRule") or {}
            cost = rule.get("KeywordCost")
            if cost is None:
                continue
            term = operands(cost["change"].get("Increase"), "Term")
            if (cost["keyword"] == "Morph" and cost["cards"] == {"kind": "Any"}
                    and cost["per"] is None and not cost["first_each_turn"]
                    and term is not None and term["family"] == "ManaSymbol"
                    and term["form"] == "ManaCostGeneric" and len(term["operands"]) == 1):
                amount = operands(term["operands"][0], "Integer")
                if type(amount) is int and 0 < amount <= 2**32 - 6:
                    amounts.append(amount)
    if len(amounts) != 1:
        return []
    tax = amounts[0]
    face_down = 3
    witnesses = (
        ("rejects_underpayment", face_down + tax - 1, [{"Color": "Blue"}]),
        ("megamorph", face_down + tax, [{"Color": "Blue"}]),
        ("megamorph_underpayment", face_down + tax - 1, [{"Color": "Blue"}]),
        ("excludes_disguise", face_down + 3, [{"Color": "Red"}, {"Color": "Red"}]),
    )
    proposals = [
        (f"morph-cost-increase-{case.replace('_', '-')}", f"morph_cost_increase_{case}",
         {"pool": mana_pool([{"Generic": generic}, *colored])})
        for case, generic, colored in witnesses
    ]
    proposals.append(("morph-cost-increase-face-down-cast", "morph_cost_increase_face_down_cast", {}))
    return proposed_instances(source, None, proposals)


def target_base_stats_instances(card, source):
    """Bind a fixed activated setter that targets another creature."""
    limits = {
        "activators": None, "condition": None, "keyword": None, "modifiers": [],
        "once": False, "once_each_turn": False, "sorcery": False,
    }
    exclusion = {"kind": "Not", "args": {"kind": "SameObject", "args": SOURCE}}
    instances = []
    for position, node in enumerate(printed_abilities(card, source["oracle_text"]), 1):
        ability = operands(node, "Activated")
        if ability is None or ability["origin"] != "Ordinary" or ability["limits"] != limits:
            continue
        announcement = ability["announcement"]
        target = one_fixed_target(announcement["targets"])
        if target is None or announcement["modes"] is not None or target["kind"] != TARGET_PERMANENT:
            continue
        filters = operands(target["filter"], "AllOf")
        if (filters is None or len(filters) != 2
                or CREATURE_TARGET["filter"] not in filters or exclusion not in filters):
            continue
        pool, _ = fixed_activation_mana_and_tap(ability["cost"]["parts"])
        instructions = ability["body"]["instructions"]
        effect = operands(instructions[0], "Effect") if len(instructions) == 1 else None
        change = operands(effect["operation"], "CreateContinuousEffect") if effect else None
        if (pool is None or change is None or change["source"] != SOURCE
                or change["affected"] != {"Objects": ONE_TARGET} or change["duration"] != "EndOfTurn"
                or change["evaluation"] != "Snapshot" or len(change["changes"]) != 1):
            continue
        stats = operands(change["changes"][0], "SetBasePowerToughness")
        if stats is None:
            continue
        power, toughness = literal(stats["power"]), literal(stats["toughness"])
        if power is None or toughness is None or toughness < 1:
            continue
        instances.extend(proposed_instances(source, pool, [
            (f"set-base-stats-{position}", "set_base_power_toughness_until_end_of_turn",
             {"position": position, "power": power, "toughness": toughness}),
            (f"set-base-stats-excludes-source-{position}", "set_base_power_toughness_rejects_source",
             {"position": position}),
        ]))
    return instances


def provoke_instances(card, source):
    if "Creature" not in card["characteristics"]["card_types"]:
        return []
    abilities = [without_presentation(node) for node in card["abilities"]]
    if any(node["kind"] not in ("Keyword", "Static", "Mechanic") for node in abilities):
        return []
    mechanics = [node["args"] for node in abilities if node["kind"] == "Mechanic"]
    provoke = {"mechanic": "Provoke", "cost": None, "amount": None, "filter": None}
    if mechanics.count(provoke) != 1 or any(
        node != provoke and node["mechanic"] != "Amplify" for node in mechanics
    ):
        return []
    return proposed_instances(source, None, [
        ("provoke-untaps-target", "provoke_untaps_target", {}),
    ], section="combat")


def source_combat_rules(card):
    for node in card["abilities"]:
        ability = operands(without_presentation(node), "Static")
        if (ability is not None and ability["kind"] == "Ordinary"
                and ability["affected"] == {"Objects": ONE_SOURCE}
                and len(ability["changes"]) == 1):
            rule = operands(ability["changes"][0], "Rule")
            if rule is not None:
                yield rule


def block_capacity_instances(card, source):
    if "Creature" not in card["characteristics"]["card_types"]:
        return []
    capacities = [rule["BlockCapacity"] for rule in source_combat_rules(card)
                  if "BlockCapacity" in rule]
    if capacities == [{"Additional": {"kind": "Constant", "args": 1}}]:
        proposals = [
            ("additional-block-capacity-admits-declaration", "additional_block_capacity_admits_declaration", {}),
            ("additional-block-capacity-rejects-three-attackers", "additional_block_capacity_rejects_three_attackers", {}),
        ]
    elif capacities == ["Unlimited"]:
        proposals = [("unlimited-block-capacity-admits-three", "unlimited_block_capacity_admits_three", {})]
    else:
        return []
    return proposed_instances(source, None, proposals, section="combat")


def assign_as_unblocked_instances(card, source):
    characteristics = card["characteristics"]
    stats = characteristics["power_toughness"]
    # This witness checks normal damage with a surviving 1/8 blocker.
    if ("Creature" not in characteristics["card_types"] or len(card["abilities"]) != 1
            or stats is None or any(type(stat) is not int for stat in stats)):
        return []
    power, toughness = stats
    if not 0 < power < 8 or toughness <= 1:
        return []
    if list(source_combat_rules(card)) != [{"CombatDamage": {"AsUnblocked": {"optional": True}}}]:
        return []
    return proposed_instances(source, None, [
        (f"assign-as-unblocked-{choice}", choice, {"damage": power})
        for choice in ("accepted", "declined")
    ], section="assign-as-unblocked")


def afterlife_instances(card, source):
    if "Creature" not in card["characteristics"]["card_types"]:
        return []
    abilities = [without_presentation(node) for node in card["abilities"]]
    # The witness expects the death to produce only the Afterlife batch.
    if any(operands(node, "Triggered") is not None for node in abilities):
        return []
    afterlife = [mechanic for node in abilities
                 if (mechanic := operands(node, "Mechanic")) is not None
                 and mechanic["mechanic"] == "Afterlife"]
    if len(afterlife) != 1 or afterlife[0]["cost"] is not None or afterlife[0]["filter"] is not None:
        return []
    amount = literal(afterlife[0]["amount"])
    if f"foundation.afterlife.quantity-{amount}" not in AFTERLIFE_TEMPLATES:
        return []
    return proposed_instances(source, None, [
        (f"afterlife-quantity-{amount}", f"quantity-{amount}", {"restore": "none"}),
    ], section="afterlife")


def reinforce_instances(card, source):
    instances = []
    for position, ability in enumerate(printed_abilities(card, source["oracle_text"]), 1):
        mechanic = operands(ability, "Mechanic")
        if mechanic is None or mechanic["mechanic"] != "Reinforce" or mechanic["filter"] is not None:
            continue
        amount = literal(mechanic["amount"])
        cost = mechanic["cost"]
        if amount is None or amount <= 0 or cost is None or len(cost["parts"]) != 1:
            continue
        pool = mana_pool(cost["parts"][0].get("Mana"))
        if pool is None:
            continue
        instances.extend(proposed_instances(source, pool, [
            (f"reinforce-counters-{position}", "two_counters", {"position": position, "amount": amount}),
            (f"reinforce-graveyard-{position}", "reject_graveyard", {"position": position}),
            (f"reinforce-noncreature-{position}", "reject_noncreature", {"position": position}),
        ], section="reinforce"))
    return instances


def fabricate_instances(card, source):
    characteristics = card["characteristics"]
    if "Creature" not in characteristics["card_types"]:
        return []
    abilities = [without_presentation(node) for node in card["abilities"]]
    if any(operands(ability, "Triggered") is not None for ability in abilities):
        return []
    fabricate = [mechanic for ability in abilities
                 if (mechanic := operands(ability, "Mechanic")) is not None
                 and mechanic["mechanic"] == "Fabricate"]
    if fabricate != [{"mechanic": "Fabricate", "amount": {"kind": "Constant", "args": 2},
                      "cost": None, "filter": None}]:
        return []
    pool = mana_pool(characteristics["mana_cost"])
    if pool is None:
        return []
    return proposed_instances(source, pool, [
        ("fabricate-departed-source", "departed-source", {}),
    ], section="fabricate")


def bestow_instances(card, source):
    if set(card["characteristics"]["card_types"]) != {"Enchantment", "Creature"}:
        return []
    abilities = [without_presentation(node) for node in card["abilities"]]
    operative = [node for node in abilities if node["kind"] != "Keyword"]
    if len(operative) != 2:
        return []
    mechanic = operands(operative[0], "Mechanic")
    attached = operands(operative[1], "Static")
    if (mechanic is None or mechanic["mechanic"] != "Bestow" or mechanic["amount"] is not None
            or mechanic["filter"] is not None or mechanic["cost"] is None
            or len(mechanic["cost"]["parts"]) != 1):
        return []
    if (attached is None or attached["kind"] != "Ordinary" or attached["affected"] != {
            "Objects": {"kind": "One", "args": {"kind": "AttachedTo", "args": SOURCE}},
        }):
        return []
    changes = attached["changes"]
    if not 1 <= len(changes) <= 2 or (len(changes) == 2 and changes[1]["kind"] != "GrantKeyword"):
        return []
    pump = operands(changes[0], "Pump")
    if pump is None:
        return []
    power, toughness = literal(pump["power"]), literal(pump["toughness"])
    pool = mana_pool(mechanic["cost"]["parts"][0].get("Mana"), choose_hybrid_color=True)
    if power is None or toughness is None or toughness <= -2 or pool is None:
        return []
    return proposed_instances(source, pool, [
        ("bestow-attaches", "attaches", {"power": power, "toughness": toughness}),
        ("bestow-rejects-noncreature", "noncreature_target", {}),
    ], section="bestow")


def dredge_instances(card, source):
    mechanics = [value for node in card["abilities"]
                 if (value := operands(without_presentation(node), "Mechanic")) is not None
                 and value["mechanic"] == "Dredge"]
    if len(mechanics) != 1 or mechanics[0]["cost"] is not None or mechanics[0]["filter"] is not None:
        return []
    amount = literal(mechanics[0]["amount"])
    if f"foundation.dredge.number_{amount}" not in DREDGE_TEMPLATES:
        return []
    return proposed_instances(source, None, [(f"dredge-{amount}", f"number_{amount}", {})], section="dredge")


def enlist_instances(card, source):
    stats = card["characteristics"]["power_toughness"]
    if ("Creature" not in card["characteristics"]["card_types"] or stats is None
            or any(type(stat) is not int for stat in stats) or stats[1] <= 0):
        return []
    abilities = [without_presentation(node) for node in card["abilities"]]
    operative = [node for node in abilities if node["kind"] != "Keyword"]
    if len(operative) != 1 or operands(operative[0], "Mechanic") != {
        "mechanic": "Enlist", "cost": None, "amount": None, "filter": None,
    }:
        return []
    return proposed_instances(source, None, [
        ("enlist-adds-power", "power", {"power": stats[0], "toughness": stats[1], "restore": "none"}),
        ("enlist-rejects-tapped-helper", "tapped_rejected", {"restore": "none"}),
    ], section="enlist")


def valiant_counter_instances(card, source):
    characteristics = card["characteristics"]
    stats = characteristics["power_toughness"]
    if ("Creature" not in characteristics["card_types"] or stats is None
            or any(type(stat) is not int for stat in stats) or stats[1] <= 0):
        return []
    abilities = [node for raw in card["abilities"]
                 if (node := without_presentation(raw))["kind"] != "Keyword"]
    if len(abilities) != 1 or (trigger := operands(abilities[0], "Triggered")) is None:
        return []
    controller = {"kind": "One", "args": {"kind": "AbilityController"}}
    event = {"FirstEachTurn": {"BecomesTarget": {
        "objects": {"kind": "SameObject", "args": SOURCE},
        "kind": "SpellOrAbility",
        "by": {"kind": "Term", "args": {
            "family": "SpellsAndAbilities", "form": "ControlledByAPlayer",
            "operands": [{"kind": "Players", "args": controller}],
        }},
    }}}
    if (trigger["event"] != event or trigger["intervening_if"] is not None
            or trigger["limits"] != {"per_turn": None, "total": None}
            or trigger["announcement"] != NO_ANNOUNCEMENT):
        return []
    instructions = trigger["body"]["instructions"]
    if len(instructions) != 1 or (effect := operands(instructions[0], "Effect")) is None:
        return []
    operation = operands(effect["operation"], "PutCounters")
    if operation is None or len(operation["placements"]) != 1:
        return []
    placement = operation["placements"][0]
    count = literal(placement["amount"])
    if (count is None or count <= 0 or placement["kind"] != {"PowerToughness": [1, 1]}
            or placement["selection"] is not None or placement["recipients"] not in (
                {"kind": "Objects", "args": {"kind": "One", "args": SOURCE}},
                {"kind": "Objects", "args": {"kind": "One", "args": {"kind": "EventSubject"}}},
            )):
        return []
    bindings = {"count": count, "power": stats[0]}
    return proposed_instances(source, None, [
        ("valiant-counter", "counter_variant", bindings),
        ("valiant-first-friendly-target", "spell_first_only", {**bindings, "restore": "none"}),
    ], section="valiant")


def death_keyword_instances(card, source):
    characteristics = card["characteristics"]
    stats = characteristics["power_toughness"]
    if ("Creature" not in characteristics["card_types"] or stats is None
            or type(stats[1]) is not int or stats[1] <= 0):
        return []
    abilities = []
    for raw in card["abilities"]:
        node = without_presentation(raw)
        if node["kind"] == "Keyword":
            continue
        scoped = operands(node, "Scoped")
        if (scoped is not None and scoped["zones"] == ["Hand"]
                and without_presentation(scoped["ability"])["kind"] == "Activated"):
            continue
        abilities.append(node)
    if len(abilities) != 1 or (trigger := operands(abilities[0], "Triggered")) is None:
        return []
    event = {"ZoneChange": {
        "from": "Battlefield", "to": "Graveyard",
        "objects": {"kind": "SameObject", "args": SOURCE},
    }}
    if (trigger["event"] != event or trigger["intervening_if"] is not None
            or trigger["limits"] != {"per_turn": None, "total": None}
            or trigger["announcement"] != NO_ANNOUNCEMENT):
        return []
    instructions = trigger["body"]["instructions"]
    if len(instructions) != 1 or (effect := operands(instructions[0], "Effect")) is None:
        return []
    keyword = operands(effect["operation"], "Keyword")
    if keyword is None or keyword["actor"] != {"kind": "One", "args": {"kind": "AbilityController"}}:
        return []
    action = keyword["action"]
    if not isinstance(action, dict) or len(action) != 1:
        return []
    name, value = next(iter(action.items()))
    if name not in {"Bolster", "Incubate"} or set(value) != {"amount"}:
        return []
    count = literal(value["amount"])
    if count is None or count <= 0:
        return []
    if name == "Bolster":
        return proposed_instances(source, None, [
            ("bolster-dies-uses-controller", "bolster_dies_controller", {"count": count}),
        ])
    return proposed_instances(source, None, [
        ("incubates-on-death", "incubate_death", {"count": count}),
        ("exile-does-not-incubate", "incubate_death_near_miss", {}),
    ])


def cast_payment_instances(card, source):
    abilities = [node for raw in card["abilities"]
                 if (node := without_presentation(raw))["kind"] != "Keyword"]
    if len(abilities) != 1 or (trigger := operands(abilities[0], "Triggered")) is None:
        return []
    event = trigger["event"].get("Spell")
    if (event is None or event["event"] != "Cast" or event["players"] != {"kind": "All"}
            or trigger["announcement"] != NO_ANNOUNCEMENT or trigger["intervening_if"] is not None
            or trigger["limits"] != {"per_turn": None, "total": None}):
        return []
    instructions = trigger["body"]["instructions"]
    if len(instructions) != 2:
        return []
    payment = operands(instructions[0], "Effect")
    branch = operands(instructions[1], "If")
    if (payment is None or branch is None or branch["otherwise"]["instructions"]
            or operands(branch["condition"], "PaymentChosen") != payment["result"]):
        return []
    cost = operands(payment["operation"], "PayCost")
    controller = {"kind": "AbilityController"}
    if cost is None or cost["player"] != controller or cost["optional"] is not True:
        return []
    parts = cost["cost"]["parts"]
    if len(parts) != 1:
        return []
    pool = mana_pool(parts[0].get("Mana"))
    if pool is None or not template.parse_binding(pool).entries:
        return []
    then = branch["then"]["instructions"]
    if len(then) != 1 or (effect := operands(then[0], "Effect")) is None:
        return []
    gain = operands(effect["operation"], "GainLife")
    if gain is None or gain["players"] != {"kind": "One", "args": controller}:
        return []
    amount = literal(gain["amount"])
    if amount is None or amount <= 0:
        return []
    filter_ = event["spells"]
    if operands(filter_, "CardType") == "Artifact":
        return proposed_instances(source, pool, [
            ("artifact-spell-paid-life", "spell_cast_card_type_payment_gains_life", {"gain": amount}),
        ])
    color = operands(filter_, "Color")
    if color is None or color.lower() not in MANA_KINDS[:-1]:
        return []
    color = color.lower()
    wrong = "blue" if color == "red" else "red"
    matching = {"cast_color": color, "casting_pool": f"{{ {color}: 1 }}"}
    wrong_color = {"cast_color": wrong, "casting_pool": f"{{ {wrong}: 1 }}"}
    return proposed_instances(source, pool, [
        ("matching-color-paid-life", "spell_cast_payment_by_opponent_gains_life", {**matching, "gain": amount}),
        ("matching-color-declined", "spell_cast_declined_payment_gains_no_life", matching),
        ("other-color-no-trigger", "spell_cast_wrong_color_does_not_trigger", wrong_color),
    ])


def graveyard_counter_instances(card, source):
    """Bind a sorcery-speed source exile and a fixed +1/+1 counter placement."""
    exile = {"Move": {
        "destination": {"Exile": {"arrival": {"counters": [], "states": []}, "visibility": "FaceUp"}},
        "selections": [{"choose": None, "objects": ONE_SOURCE}],
    }}
    instances = []
    for position, node in enumerate(printed_abilities(card, source["oracle_text"]), 1):
        scope = operands(node, "Scoped")
        if scope is None or scope["zones"] != ["Graveyard"] or scope["condition"] is not None:
            continue
        ability = operands(without_presentation(scope["ability"]), "Activated")
        if (ability is None or ability["origin"] != "Ordinary"
                or ability["limits"] != dict(ordinary_activation_limits(), sorcery=True)):
            continue
        announcement = ability["announcement"]
        if announcement["modes"] is not None or one_fixed_target(announcement["targets"]) != CREATURE_TARGET:
            continue
        parts = ability["cost"]["parts"]
        if (len(parts) != 2 or parts[1] != exile or not isinstance(parts[0], dict)
                or (pool := mana_pool(parts[0].get("Mana"))) is None):
            continue
        instructions = ability["body"]["instructions"]
        effect = operands(instructions[0], "Effect") if len(instructions) == 1 else None
        counters = operands(effect["operation"], "PutCounters") if effect is not None else None
        if counters is None or len(counters["placements"]) != 1:
            continue
        placement = counters["placements"][0]
        count = literal(placement["amount"])
        if (placement["recipients"] != {"kind": "Objects", "args": ONE_TARGET}
                or placement["kind"] != {"PowerToughness": [1, 1]} or placement["selection"] is not None
                or count is None or not 1 <= count <= 255):
            continue
        instances.extend(proposed_instances(source, pool, [
            (f"graveyard-counter-placement-{position}", "two_counters", {"position": position, "count": count}),
            (f"graveyard-counter-battlefield-refusal-{position}", "rejects_battlefield", {"position": position}),
        ], section="renew"))
    return instances


def forecast_instances(card, source):
    """Bind the source reveal, its timing, and one complete targeted effect."""
    reveal = {"Reveal": {
        "count": {"Exactly": {"kind": "Constant", "args": 1}},
        "filter": {"kind": "SameObject", "args": SOURCE}, "random": False,
    }}
    limits = dict(ordinary_activation_limits(True), keyword="Forecast")
    own_upkeep = {"kind": "PlayerState", "args": {
        "player": {"kind": "AbilityController"}, "state": "InTheirUpkeep",
    }}
    instances = []
    for position, node in enumerate(printed_abilities(card, source["oracle_text"]), 1):
        scope = operands(node, "Scoped")
        if scope is None or scope["zones"] != ["Hand"] or scope["condition"] is not None:
            continue
        ability = operands(without_presentation(scope["ability"]), "Activated")
        if (ability is None or ability["origin"] != "Ordinary"
                or ability["limits"] not in (limits, dict(limits, condition=own_upkeep))):
            continue
        announcement = ability["announcement"]
        if announcement["modes"] is not None or one_fixed_target(announcement["targets"]) != CREATURE_TARGET:
            continue
        parts = ability["cost"]["parts"]
        if (len(parts) != 2 or parts[1] != reveal or not isinstance(parts[0], dict)
                or (pool := mana_pool(parts[0].get("Mana"))) is None):
            continue
        instructions = ability["body"]["instructions"]
        effect = operands(instructions[0], "Effect") if len(instructions) == 1 else None
        if effect is None:
            continue
        operation = effect["operation"]
        bindings = {"position": position}
        if operands(operation, "SetTapped") == {"objects": ONE_TARGET, "tapped": True}:
            positive = ("card_reveal", bindings)
        else:
            continuous = operands(operation, "CreateContinuousEffect")
            if continuous is None:
                continue
            changes = continuous["changes"]
            pump = operands(changes[0], "Pump") if len(changes) == 1 else None
            if (pump is None or continuous != {
                "source": SOURCE, "affected": {"Objects": ONE_TARGET}, "changes": changes,
                "duration": "EndOfTurn", "evaluation": "Snapshot",
            }):
                continue
            power, toughness = literal(pump["power"]), literal(pump["toughness"])
            if power is None or toughness is None or toughness < 0:
                continue
            positive = ("creature_reveal", {**bindings, "power": power, "toughness": toughness})
        instances.extend(proposed_instances(source, pool, [
            (f"forecast-own-upkeep-{position}", *positive),
            (f"forecast-main-phase-refusal-{position}", "wrong_step", bindings),
            (f"forecast-opponents-upkeep-refusal-{position}", "opponents_upkeep", bindings),
        ], section="forecast"))
    return instances


def end_step_absence_instances(card, source):
    """Find an every-player end step with an intervening creature absence check."""
    creatures = {"kind": "Zone", "args": {
        "kind": "Permanent", "scope": {"Shared": "Battlefield"},
        "filter": CREATURE_TARGET["filter"],
    }}
    no_creatures = {"kind": "Compare", "args": {
        "left": {"kind": "CountObjects", "args": creatures},
        "test": {"kind": "Compare", "args": {
            "comparison": "Equal", "value": {"kind": "Constant", "args": 0},
        }},
    }}
    for position, node in enumerate(printed_abilities(card, source["oracle_text"]), 1):
        trigger = operands(node, "Triggered")
        if (trigger is None or trigger["announcement"] != NO_ANNOUNCEMENT
                or trigger["limits"] != {"per_turn": None, "total": None}
                or trigger["event"] != {"Turn": {"players": {"kind": "All"}, "point": "EndStepBegins"}}
                or trigger["intervening_if"] != no_creatures):
            continue
        instructions = trigger["body"]["instructions"]
        effect = operands(instructions[0], "Effect") if len(instructions) == 1 else None
        if effect is None or operands(effect["operation"], "Sacrifice") != {
            "players": ABILITY_CONTROLLER, "objects": ONE_SOURCE, "choose": None,
        }:
            continue
        return proposed_instances(source, None, [
            (f"end-step-sacrifices-source-{position}", "end_step_no_creatures_sacrifices_source", {}),
            (f"end-step-token-preserves-source-{position}", "end_step_creature_token_preserves_source", {}),
        ], section="turn")
    return []


def bounded_spell_instances(card, source):
    creature = CREATURE_TARGET["filter"]
    graveyard = {"kind": "InZone", "args": {"Players": {
        "players": ABILITY_CONTROLLER, "zone": "Graveyard",
    }}}
    for raw in card["abilities"]:
        ability = operands(without_presentation(raw), "Spell")
        if ability is None:
            continue
        announcement = ability["announcement"]
        instructions = ability["body"]["instructions"]
        if announcement["modes"] is not None or len(announcement["targets"]) != 1 or len(instructions) != 1:
            continue
        target = announcement["targets"][0]
        if target != {
            "chooser": None, "constraints": [], "count": {"UpTo": {"kind": "Constant", "args": 2}},
            "distribute": None, "filter": target["filter"], "kind": target["kind"], "players": None, "slot": 0,
        }:
            continue
        effect = operands(instructions[0], "Effect")
        if effect is None:
            continue
        operation = effect["operation"]
        if (target["kind"] != {"Object": {"kind": "Card", "zones": ["Graveyard"]}}
                or operands(target["filter"], "AllOf") not in ([creature, graveyard], [graveyard, creature])
                or operands(operation, "Move") != {
                    "objects": {"kind": "Targets", "args": 0}, "qualifiers": [],
                    "destination": {"OwnersHand": {"counters": [], "states": []}},
                }):
            continue
        pool = mana_pool(card["characteristics"]["mana_cost"])
        if pool is None:
            return []
        return proposed_instances(source, pool, [
            (filename, case_id.rsplit(".", maxsplit=1)[1], {})
            for case_id, filename in BOUNDED_SPELL_TEMPLATES.items()
        ])
    return []


def permanent_return_instances(card, source):
    decoded = spell(card)
    if decoded is None:
        return []
    target, operation = decoded
    if target["kind"] != {"Object": {"kind": "Card", "zones": ["Graveyard"]}}:
        return []
    filters = operands(target["filter"], "AllOf")
    graveyard = {"kind": "InZone", "args": {"Players": {
        "players": ABILITY_CONTROLLER, "zone": "Graveyard",
    }}}
    if filters is None or len(filters) != 2 or filters.count(graveyard) != 1:
        return []
    types = operands(next(filter_ for filter_ in filters if filter_ != graveyard), "AnyOf")
    if types is None or len(types) != 6 or {operands(type_, "CardType") for type_ in types} != {
        "Artifact", "Battle", "Creature", "Enchantment", "Land", "Planeswalker",
    }:
        return []
    if operands(operation, "Move") != {
        "objects": ONE_TARGET, "qualifiers": [],
        "destination": {"OwnersHand": {"counters": [], "states": []}},
    }:
        return []
    pool = mana_pool(card["characteristics"]["mana_cost"])
    if pool is None:
        return []
    return proposed_instances(source, pool, [
        (filename, case_id.rsplit(".", maxsplit=1)[1], {})
        for case_id, filename in PERMANENT_RETURN_TEMPLATES.items()
    ])


def activation_cap_instances(card, source):
    characteristics = card["characteristics"]
    stats = characteristics["power_toughness"]
    if ("Creature" not in characteristics["card_types"] or stats is None
            or any(type(stat) is not int for stat in stats) or stats[1] <= 0):
        return []
    limits = {
        **ordinary_activation_limits(),
        "modifiers": [{"kind": "ActivationRule", "args": {
            "MaxPerTurn": {"kind": "Constant", "args": 2},
        }}],
    }
    expected = {
        "source": SOURCE, "affected": {"Objects": {"kind": "One", "args": SOURCE}},
        "duration": "EndOfTurn", "evaluation": "Snapshot",
        "changes": [{"kind": "Pump", "args": {
            "power": {"kind": "Constant", "args": 1}, "toughness": {"kind": "Constant", "args": 0},
        }}],
    }
    instances = []
    for position, node in enumerate(printed_abilities(card, source["oracle_text"]), 1):
        ability = operands(node, "Activated")
        if (ability is None or ability["origin"] != "Ordinary" or ability["limits"] != limits
                or ability["announcement"] != NO_ANNOUNCEMENT):
            continue
        parts, instructions = ability["cost"]["parts"], ability["body"]["instructions"]
        if len(parts) != 1 or not isinstance(parts[0], dict) or len(instructions) != 1:
            continue
        effect = operands(instructions[0], "Effect")
        if effect is None or operands(effect["operation"], "CreateContinuousEffect") != expected:
            continue
        symbols = parts[0].get("Mana")
        pool = mana_pool(symbols, copies=3)
        if pool is None or pool == "{}":
            continue
        instances.extend(proposed_instances(source, pool, [
            (f"pump-rejects-third-activation-{position}", "self_pump_twice_each_turn_rejects_third_activation",
             {"position": position}),
        ]))
        if symbols == [{"Color": "Black"}]:
            power, toughness = stats
            instances.extend(proposed_instances(source, None, [
                (f"pump-stacks-and-resets-{position}", "self_pump_twice_each_turn_stacks_and_resets",
                 {"position": position, "power": power, "toughness": toughness}),
            ]))
    return instances


def source_control_instances(card, source):
    if "Creature" not in card["characteristics"]["card_types"]:
        return []
    instances = []
    for position, node in enumerate(printed_abilities(card, source["oracle_text"]), 1):
        ability = operands(node, "Activated")
        if ability is None or ability["origin"] != "Ordinary" or ability["limits"] != ordinary_activation_limits():
            continue
        announcement = ability["announcement"]
        if announcement["modes"] is not None or len(announcement["targets"]) != 1:
            continue
        target = announcement["targets"][0]
        if target != {
            "chooser": None, "constraints": [], "count": {"Exactly": {"kind": "Constant", "args": 1}},
            "distribute": None, "filter": target["filter"], "kind": TARGET_PERMANENT, "players": None, "slot": 0,
        }:
            continue
        filter_ = target["filter"]
        subtype = operands(filter_, "Subtype")
        if filter_ == {"kind": "CardType", "args": "Artifact"}:
            witness = {
                "target_types": "[artifact]", "target_subtypes": "[]",
                "target_power": "none", "target_toughness": "none",
            }
        elif filter_ == CREATURE_TARGET["filter"] or isinstance(subtype, str):
            witness = {
                "target_types": "[creature]", "target_subtypes": json.dumps([subtype] if subtype else []),
                "target_power": 2, "target_toughness": 2,
            }
        else:
            continue
        parts, instructions = ability["cost"]["parts"], ability["body"]["instructions"]
        if parts == ["TapSymbol"]:
            symbols = []
        elif (len(parts) == 2 and isinstance(parts[0], dict) and parts[1] == "TapSymbol"
              and isinstance(parts[0].get("Mana"), list)):
            symbols = parts[0]["Mana"]
        else:
            continue
        pool = mana_pool([*symbols, {"Generic": 1}])
        effect = operands(instructions[0], "Effect") if len(instructions) == 1 else None
        if pool is None or effect is None or operands(effect["operation"], "CreateContinuousEffect") != {
            "source": SOURCE, "affected": {"Objects": ONE_TARGET}, "evaluation": "Snapshot",
            "changes": [{"kind": "SetController", "args": {"kind": "AbilityController"}}],
            "duration": {"WhileControlled": {"object": SOURCE, "player": {"kind": "AbilityController"}}},
        }:
            continue
        instances.extend(proposed_instances(source, pool, [
            (f"control-while-source-controlled-{position}", "control_while_source_controlled",
             {"position": position, **witness}),
        ]))
    return instances


def attached_damage_control_instances(card, source):
    characteristics = card["characteristics"]
    if characteristics["card_types"] != ["Enchantment"] or characteristics["subtypes"] != ["Aura"]:
        return []
    abilities = [without_presentation(ability) for ability in card["abilities"]]
    if len(abilities) != 2 or operands(abilities[0], "Enchant") != {
        "hosts": {"Permanents": CREATURE_TARGET["filter"]},
    }:
        return []
    trigger = operands(abilities[1], "Triggered")
    if trigger is None or trigger["announcement"] != NO_ANNOUNCEMENT or trigger["intervening_if"] is not None:
        return []
    if trigger["limits"] != {"per_turn": None, "total": None} or trigger["event"] != {"Damage": {
        "grouping": "SourceRecipient", "kind": "Any", "subject": "Source", "source_kind": "Permanent",
        "recipients": {"Objects": CREATURE_TARGET["filter"]},
        "sources": {"kind": "SameObject", "args": {"kind": "AttachedTo", "args": SOURCE}},
    }}:
        return []
    instructions = trigger["body"]["instructions"]
    effect = operands(instructions[0], "Effect") if len(instructions) == 1 else None
    if effect is None or operands(effect["operation"], "CreateContinuousEffect") != {
        "source": SOURCE, "evaluation": "Snapshot", "duration": {"WhileOnBattlefield": SOURCE},
        "affected": {"Objects": {"kind": "One", "args": {"kind": "Damage", "args": "Recipient"}}},
        "changes": [{"kind": "SetController", "args": {"kind": "AbilityController"}}],
    }:
        return []
    pool = mana_pool(characteristics["mana_cost"])
    if pool is None:
        return []
    return proposed_instances(source, pool, [
        ("attached-damage-control-ends-with-source", "attached_damage_control_ends_with_source", {}),
    ])


def relative_blocker_instances(card, source):
    characteristics = card["characteristics"]
    stats = characteristics["power_toughness"]
    if ("Creature" not in characteristics["card_types"] or stats is None
            or any(type(stat) is not int for stat in stats) or stats[1] <= 0):
        return []
    power, _ = stats
    relative = {"kind": "Property", "args": {
        "property": "Power",
        "test": {"kind": "Compare", "args": {
            "comparison": "Less", "value": {"kind": "ObjectProperty", "args": {
                "object": SOURCE, "property": "Power", "information": "CurrentOrLastKnown",
            }},
        }},
    }}
    restriction = [{"kind": "Rule", "args": {
        "Prohibit": {"Block": {"kind": "SameObject", "args": SOURCE}},
    }}]
    for raw in card["abilities"]:
        ability = operands(without_presentation(raw), "Static")
        if ability is None or ability["kind"] != "Ordinary" or ability["changes"] != restriction:
            continue
        blockers = operands(ability["affected"].get("Objects"), "Zone")
        if blockers is None or blockers["kind"] != "Permanent" or blockers["scope"] != {"Shared": "Battlefield"}:
            continue
        filters = operands(blockers["filter"], "AllOf")
        if filters not in ([CREATURE_TARGET["filter"], relative], [relative, CREATURE_TARGET["filter"]]):
            continue
        return proposed_instances(source, None, [
            ("relative-blocker-below", "relative_power_below", {"blocker_power": power - 1}),
            ("relative-blocker-equal", "relative_power_equal", {"blocker_power": power}),
        ], section="combat")
    return []


def delayed_combat_destroy_instances(card, source):
    characteristics = card["characteristics"]
    stats = characteristics["power_toughness"]
    if (characteristics["card_types"] != ["Creature"] or stats is None
            or any(type(stat) is not int for stat in stats)):
        return []
    power, toughness = stats
    if not (0 < power < 5 and toughness > 1):
        return []

    block_events = set()
    nonwall = {"kind": "Not", "args": {"kind": "Subtype", "args": "Wall"}}
    creature = CREATURE_TARGET["filter"]
    for node in card["abilities"]:
        ability = without_presentation(node)
        if ability == {"kind": "Keyword", "args": {"kind": "Flying"}}:
            continue
        trigger = operands(ability, "Triggered")
        if (trigger is None or block_events or trigger["announcement"] != NO_ANNOUNCEMENT
                or trigger["intervening_if"] is not None
                or trigger["limits"] != {"per_turn": None, "total": None}):
            return []
        for event in trigger["event"].get("AnyOf", []):
            pair = event.get("Pair")
            if (pair is None or pair["objects"] != {"kind": "SameObject", "args": SOURCE}
                    or operands(pair["others"], "AllOf") not in ([creature, nonwall], [nonwall, creature])
                    or pair["event"] in block_events):
                return []
            block_events.add(pair["event"])
        instructions = trigger["body"]["instructions"]
        effect = operands(instructions[0], "Effect") if len(instructions) == 1 else None
        delayed = operands(effect["operation"], "CreateDelayedTrigger") if effect is not None else None
        if delayed is None or delayed != {
            "event": {"Turn": {"players": {"kind": "All"}, "point": "CombatEnds"}},
            "start": "Immediately", "expires": None, "intervening_if": None, "body": delayed["body"],
        }:
            return []
        instructions = delayed["body"]["instructions"]
        effect = operands(instructions[0], "Effect") if len(instructions) == 1 else None
        if effect is None or operands(effect["operation"], "Destroy") != {
            "objects": {"kind": "One", "args": {"kind": "BlockPair", "args": "Other"}},
            "regeneration": True,
        }:
            return []
    if block_events != {"Blocks", "BecomesBlockedBy"}:
        return []
    return proposed_instances(source, None, [
        ("delayed-combat-destruction", "delayed_combat_destruction_selects_nonwall", {"power": power}),
    ], section="combat")


def bounded_recruitment_choice(instructions):
    if len(instructions) != 3:
        return None
    search_step, move_step, shuffle_step = (operands(node, "Effect") for node in instructions)
    if search_step is None or move_step is None or shuffle_step is None:
        return None
    search = operands(search_step["operation"], "Search")
    if search is None or len(search["choices"]) != 1 or search != {
        "searcher": ABILITY_CONTROLLER["args"], "library_owner": ABILITY_CONTROLLER["args"],
        "top": None, "choices": search["choices"], "also": [], "either": False, "outside": False,
    }:
        return None
    if operands(move_step["operation"], "Move") != {
        "objects": {"kind": "Selected", "args": search_step["result"]}, "qualifiers": [],
        "destination": {"Battlefield": {"controller": {"Player": ABILITY_CONTROLLER["args"]},
                                         "arrival": {"controller": None, "tapped": False, "states": [], "counters": []}}},
    } or operands(shuffle_step["operation"], "Shuffle") != {"players": ABILITY_CONTROLLER, "excluding": None}:
        return None
    choice = search["choices"][0]
    if choice["constraints"] or choice["count"] != {"UpTo": {"kind": "Constant", "args": 1}}:
        return None
    filters = operands(choice["filter"], "AllOf")
    if filters is None or len(filters) != 3:
        return None
    subtypes = [value for part in filters if (value := operands(part, "Subtype")) is not None]
    unions = [value for part in filters if (value := operands(part, "AnyOf")) is not None]
    tests = [value for part in filters if (value := operands(part, "Property")) is not None]
    if len(subtypes) != 1 or len(unions) != 1 or len(tests) != 1 or len(unions[0]) != 6:
        return None
    if {operands(part, "CardType") for part in unions[0]} != {
        "Artifact", "Battle", "Creature", "Enchantment", "Land", "Planeswalker",
    }:
        return None
    if tests[0]["property"] != "ManaValue" or (comparison := operands(tests[0]["test"], "Compare")) is None:
        return None
    maximum = literal(comparison["value"])
    if comparison["comparison"] != "LessOrEqual" or maximum is None or not 0 <= maximum < 65535:
        return None
    return subtypes[0], maximum


def activated_tap_type_union_instances(card, source):
    """Bind tap or untap of a single artifact, creature, or land target."""
    target_cards = {"Artifact": "Urza's Bauble", "Creature": "Grizzly Bears", "Land": "Island"}
    instances = []
    for position, node in enumerate(printed_abilities(card, source["oracle_text"]), 1):
        ability = operands(node, "Activated")
        if ability is None or ability["origin"] != "Ordinary" or ability["limits"] != ordinary_activation_limits():
            continue
        announcement = ability["announcement"]
        target = one_fixed_target(announcement["targets"])
        if announcement["modes"] is not None or target is None or target["kind"] != TARGET_PERMANENT:
            continue
        types = operands(target["filter"], "AnyOf")
        if types is None or len(types) not in (2, 3):
            continue
        kinds = {operands(kind, "CardType") for kind in types}
        if len(kinds) != len(types) or kinds not in ({"Artifact", "Creature"}, {"Artifact", "Creature", "Land"}):
            continue
        instructions = ability["body"]["instructions"]
        effect = operands(instructions[0], "Effect") if len(instructions) == 1 else None
        change = operands(effect["operation"], "SetTapped") if effect is not None else None
        if change is None or change["objects"] != ONE_TARGET or type(change["tapped"]) is not bool:
            continue
        pool, source_tap = fixed_activation_mana_and_tap(ability["cost"]["parts"])
        if pool is None:
            continue
        before = str(not change["tapped"]).lower()
        after = str(change["tapped"]).lower()
        proposals = [
            (f"activated-tap-type-union-{position}-{kind.lower()}", "activated_tap_type_union", {
                "position": position, "target_card": template.binding(target_cards[kind]),
                "before": before, "after": after,
                "source_tap": str(source_tap).lower(),
            })
            for kind in sorted(kinds)
        ]
        proposals.append((
            f"activated-tap-type-union-rejects-enchantment-{position}", "activated_tap_type_union_rejects_enchantment",
            {"position": position, "before": before},
        ))
        instances.extend(proposed_instances(source, pool, proposals))
    return instances


def called_coin_outcomes(body):
    instructions = body["instructions"]
    if len(instructions) != 2:
        return None
    flip = operands(instructions[0], "Effect")
    branch = operands(instructions[1], "If")
    if flip is None or branch is None or operands(flip["operation"], "FlipCoin") != {
        "player": {"kind": "AbilityController"}, "protocol": "Called",
    }:
        return None
    condition = operands(branch["condition"], "CoinFlip")
    if condition is None or condition["result"] != flip["result"]:
        return None
    if condition["outcome"] == "Won":
        return branch["then"], branch["otherwise"]
    if condition["outcome"] == "Lost":
        return branch["otherwise"], branch["then"]
    return None


def coin_pump_stats(body):
    instructions = body["instructions"]
    effect = operands(instructions[0], "Effect") if len(instructions) == 1 else None
    change = operands(effect["operation"], "CreateContinuousEffect") if effect is not None else None
    if change is None or change != {
        "affected": {"Objects": ONE_TARGET}, "source": SOURCE, "changes": change["changes"],
        "duration": "EndOfTurn", "evaluation": "Snapshot",
    } or len(change["changes"]) != 1:
        return None
    pump = operands(change["changes"][0], "Pump")
    if pump is None:
        return None
    values = literal(pump["power"]), literal(pump["toughness"])
    return values if None not in values else None


def activated_coin_flip_pump_instances(card, source):
    """Bind both stat changes to the same announced creature and coin result."""
    instances = []
    creature = {"kind": "CardType", "args": "Creature"}
    for position, node in enumerate(printed_abilities(card, source["oracle_text"]), 1):
        ability = operands(node, "Activated")
        if ability is None or ability["origin"] != "Ordinary" or ability["limits"] != ordinary_activation_limits():
            continue
        announcement = ability["announcement"]
        target = one_fixed_target(announcement["targets"])
        if announcement["modes"] is not None or target is None or target["kind"] != TARGET_PERMANENT:
            continue
        filters = operands(target["filter"], "AllOf")
        if filters is None or len(filters) != 2 or filters.count(creature) != 1:
            continue
        subtype = operands(next(part for part in filters if part != creature), "Subtype")
        if not isinstance(subtype, str) or not subtype.isascii() or not subtype.isalpha():
            continue
        parts = ability["cost"]["parts"]
        if len(parts) != 1 or not isinstance(parts[0], dict) or set(parts[0]) != {"Mana"}:
            continue
        pool = mana_pool(parts[0]["Mana"], copies=2)
        outcomes = called_coin_outcomes(ability["body"])
        if pool is None or outcomes is None:
            continue
        win, loss = map(coin_pump_stats, outcomes)
        if win is None or loss is None or win == loss:
            continue
        instances.extend(proposed_instances(source, pool, [
            (f"activated-coin-flip-target-pump-{position}", "activated_coin_flip_target_pump", {
                "position": position, "subtype": subtype.lower(),
                "base_toughness": max(5, 1 - min(win[1], loss[1])),
                "win_power": win[0], "win_toughness": win[1],
                "loss_power": loss[0], "loss_toughness": loss[1],
            }),
        ]))
    return instances


def source_pump_damage_instances(card, source):
    """Bind a source pump followed by damage from that source to its activator."""
    characteristics = card["characteristics"]
    base = characteristics["power_toughness"]
    if ("Creature" not in characteristics["card_types"] or not isinstance(base, list)
            or len(base) != 2 or any(type(stat) is not int for stat in base) or base[1] <= 0):
        return []
    instances = []
    for position, node in enumerate(printed_abilities(card, source["oracle_text"]), 1):
        ability = operands(node, "Activated")
        if (ability is None or ability["origin"] != "Ordinary"
                or ability["limits"] != ordinary_activation_limits()
                or ability["announcement"] != {"modes": None, "targets": []}):
            continue
        parts = ability["cost"]["parts"]
        instructions = ability["body"]["instructions"]
        if (len(parts) != 1 or not isinstance(parts[0], dict) or set(parts[0]) != {"Mana"}
                or len(instructions) != 2):
            continue
        pump_effect, damage_effect = (operands(node, "Effect") for node in instructions)
        if pump_effect is None or damage_effect is None:
            continue
        effect = operands(pump_effect["operation"], "CreateContinuousEffect")
        if effect is None or effect != {
            "source": SOURCE, "affected": {"Objects": ONE_SOURCE}, "changes": effect["changes"],
            "duration": "EndOfTurn", "evaluation": "Snapshot",
        } or len(effect["changes"]) != 1:
            continue
        pump = operands(effect["changes"][0], "Pump")
        damage = operands(damage_effect["operation"], "DealDamage")
        if pump is None or damage is None or damage != {
            "source": SOURCE, "recipients": {"kind": "Players", "args": ABILITY_CONTROLLER},
            "preventable": True, "amount": damage["amount"],
        }:
            continue
        power, toughness = literal(pump["power"]), literal(pump["toughness"])
        amount = literal(damage["amount"])
        pool = mana_pool(parts[0]["Mana"])
        if (pool is None or power is None or toughness is None or base[1] + toughness <= 0
                or amount is None or not 0 < amount < 20):
            continue
        instances.extend(proposed_instances(source, pool, [
            (f"source-pump-damages-activator-{position}", "source_pump_damages_activator", {
                "position": position, "base_power": base[0], "base_toughness": base[1],
                "power_delta": power, "toughness_delta": toughness, "damage": amount,
                "witness_card": template.binding(source["name"]),
            }),
        ]))
    return instances


def attached_fixed_land_type_instances(card, source):
    """Bind a single basic land type and its intrinsic mana color."""
    abilities = [without_presentation(node) for node in card["abilities"]]
    if not any(operands(node, "Enchant") == {
        "hosts": {"Permanents": {"kind": "CardType", "args": "Land"}},
    } for node in abilities):
        return []
    attached = {"Objects": {"kind": "One", "args": {"kind": "AttachedTo", "args": SOURCE}}}
    assignments = []
    for node in abilities:
        static = operands(node, "Static")
        if static is not None:
            if static["kind"] != "Ordinary" or static["affected"] != attached or len(static["changes"]) != 1:
                return []
            operand = operands(static["changes"][0], "SetLandType")
            assignment = operands(operand, "Vocabulary")
            if assignment is None or assignment["family"] != "LandType":
                return []
            assignments.append(assignment["form"])
        elif (trigger := operands(node, "Triggered")) is not None:
            if (trigger["event"] != SOURCE_ENTRY_EVENT or trigger["announcement"] != NO_ANNOUNCEMENT
                    or trigger["intervening_if"] is not None):
                return []
            instructions = trigger["body"]["instructions"]
            effect = operands(instructions[0], "Effect") if len(instructions) == 1 else None
            if effect is None or operands(effect["operation"], "Draw") != {
                "players": ABILITY_CONTROLLER, "amount": {"kind": "Constant", "args": 1},
            }:
                return []
        elif node["kind"] != "Enchant":
            return []
    colors = {"Plains": "white", "Island": "blue", "Swamp": "black", "Mountain": "red", "Forest": "green"}
    if len(assignments) != 1 or assignments[0] not in colors:
        return []
    replacement = assignments[0]
    original = "Plains" if replacement == "Forest" else "Forest"
    pool = mana_pool(card["characteristics"]["mana_cost"])
    if pool is None:
        return []
    return proposed_instances(source, pool, [
        ("attached-basic-land-type-mana-restores", "attached_basic_land_type_mana_restores", {
            "replacement_color": colors[replacement],
            "original_type": original.lower(), "original_color": colors[original],
            "restored_types": json.dumps([original]),
        }),
    ])


def entry_tap_stun_instances(card, source):
    """Bind the stun quantity and each supported opponent target type."""
    characteristics = card["characteristics"]
    if "Creature" not in characteristics["card_types"]:
        return []
    pool = mana_pool(characteristics["mana_cost"])
    if pool is None:
        return []
    abilities = [without_presentation(node) for node in card["abilities"]]
    has_alternate_mode = any(
        (mechanic := operands(ability, "Mechanic")) is not None
        and mechanic["mechanic"] in ("Warp", "Blitz") and mechanic["cost"] is not None
        for ability in abilities
    )
    opponent = {"kind": "ControlledBy", "args": {
        "kind": "OpponentsOf", "args": ABILITY_CONTROLLER["args"],
    }}
    proposals = []
    for position, ability in enumerate(abilities, 1):
        trigger = operands(ability, "Triggered")
        if (trigger is None or trigger["event"] != SOURCE_ENTRY_EVENT
                or trigger["intervening_if"] is not None
                or trigger["limits"] != {"per_turn": None, "total": None}):
            continue
        announcement = trigger["announcement"]
        target = one_fixed_target(announcement["targets"])
        if announcement["modes"] is not None or target is None or target["kind"] != TARGET_PERMANENT:
            continue
        filters = operands(target["filter"], "AllOf")
        if filters is None or len(filters) != 2 or filters.count(opponent) != 1:
            continue
        subject = next(part for part in filters if part != opponent)
        alternatives = operands(subject, "AnyOf")
        kinds = [operands(part, "CardType") for part in alternatives] if alternatives else [
            operands(subject, "CardType"),
        ]
        if set(kinds) not in ({"Creature"}, {"Artifact", "Creature"}) or len(kinds) != len(set(kinds)):
            continue
        instructions = trigger["body"]["instructions"]
        if len(instructions) != 2:
            continue
        tap, place = (operands(instruction, "Effect") for instruction in instructions)
        if tap is None or operands(tap["operation"], "SetTapped") != {"objects": ONE_TARGET, "tapped": True}:
            continue
        counters = operands(place["operation"], "PutCounters") if place is not None else None
        if counters is None or len(counters["placements"]) != 1:
            continue
        placement = counters["placements"][0]
        count = literal(placement["amount"])
        if (placement["recipients"] != {"kind": "Objects", "args": ONE_TARGET}
                or placement["kind"] != {"Named": "StunCounter"} or placement["selection"] is not None
                or count is None or not 0 < count < 2**32):
            continue
        for kind in sorted(kinds):
            for state, tapped in (("untapped", "false"), ("tapped", "true")):
                proposals.append((
                    f"entry-tap-stun-{position}-{kind.lower()}-{state}",
                    "entry_tap_stun_selected_permanent",
                    {"target_type": kind.lower(), "witness": {"Creature": "Grizzly Bears", "Artifact": "Sol Ring"}[kind],
                     "count": count, "tapped": tapped,
                     "normal_mode": 1 if has_alternate_mode else "none"},
                ))
    return proposed_instances(source, pool, proposals)


def subtype_entry_counter_instances(card, source):
    """Bind the matching subtype, pool and counter amount from a source-entry union."""
    characteristics = card["characteristics"]
    if "Creature" not in characteristics["card_types"]:
        return []
    pool = mana_pool(characteristics["mana_cost"])
    if pool is None:
        return []
    controlled = {"kind": "ControlledBy", "args": ABILITY_CONTROLLER}
    other = {"kind": "Not", "args": {"kind": "SameObject", "args": SOURCE}}
    proposals = []
    for position, node in enumerate(card["abilities"], 1):
        trigger = operands(without_presentation(node), "Triggered")
        if (trigger is None or trigger["announcement"] != NO_ANNOUNCEMENT
                or trigger["intervening_if"] is not None
                or trigger["limits"] != {"per_turn": None, "total": None}):
            continue
        events = trigger["event"].get("AnyOf")
        if events is None or len(events) != 2 or events.count(SOURCE_ENTRY_EVENT) != 1:
            continue
        entry = next(event for event in events if event != SOURCE_ENTRY_EVENT).get("Player")
        if entry is None or entry["event"] != "EntersUnderControl" or entry["players"] != {"kind": "All"}:
            continue
        filters = operands(entry["objects"], "AllOf")
        if filters is None or len(filters) != 3 or controlled not in filters or other not in filters:
            continue
        subtype = operands(next(part for part in filters if part not in (controlled, other)), "Subtype")
        if not isinstance(subtype, str) or not subtype.isalpha():
            continue
        instructions = trigger["body"]["instructions"]
        optional = operands(instructions[0], "Optional") if len(instructions) == 1 else None
        if optional is None or optional["decider"] != ABILITY_CONTROLLER["args"]:
            continue
        nested = optional["body"]["instructions"]
        effect = operands(nested[0], "Effect") if len(nested) == 1 else None
        counters = operands(effect["operation"], "PutCounters") if effect is not None else None
        if counters is None or len(counters["placements"]) != 1:
            continue
        placement = counters["placements"][0]
        count = literal(placement["amount"])
        if (placement["recipients"] != {"kind": "Objects", "args": ONE_SOURCE}
                or placement["kind"] != {"PowerToughness": [1, 1]}
                or placement["selection"] is not None or count is None or not 0 < count < 2**31):
            continue
        proposals.append((
            f"subtype-entry-optional-source-counter-{position}", "subtype_entry_optional_source_counter",
            {"subtype": subtype.lower(), "count": count},
        ))
    return proposed_instances(source, pool, proposals)


def counter_observer_instances(card, source):
    """Bind counters placed by damage, an unblocked attack or creature-death history."""
    abilities = [without_presentation(node) for node in card["abilities"]]
    triggers = [operands(node, "Triggered") for node in abilities if node["kind"] == "Triggered"]
    if (len(triggers) != 1 or any(node["kind"] not in ("Keyword", "Triggered", "Activated")
                                  for node in abilities)):
        return []
    trigger = triggers[0]
    if (trigger["announcement"] != NO_ANNOUNCEMENT
            or trigger["limits"] != {"per_turn": None, "total": None}):
        return []
    instructions = trigger["body"]["instructions"]
    effect = operands(instructions[0], "Effect") if len(instructions) == 1 else None
    counters = operands(effect["operation"], "PutCounters") if effect is not None else None
    if counters is None or len(counters["placements"]) != 1:
        return []
    placement = counters["placements"][0]
    if placement["selection"] is not None:
        return []

    if placement["kind"] == {"Named": "PoisonCounter"} and trigger["intervening_if"] is None:
        poison = literal(placement["amount"])
        if poison is None or not 0 < poison < 4:
            return []
        return poison_observer_instances(card, source, trigger["event"], placement["recipients"], poison)
    return death_counter_instances(source, trigger, placement)


def poison_observer_instances(card, source, event, recipients, poison):
    def player(reference):
        return {"kind": "Players", "args": {"kind": "One", "args": reference}}

    if event == {"Object": {
        "event": "AttacksAndIsNotBlocked", "objects": {"kind": "SameObject", "args": SOURCE},
    }} and recipients == player({"kind": "DefendingPlayerOf", "args": SOURCE}):
        return proposed_instances(source, None, [
            ("unblocked-poison", "unblocked_poison_without_damage", {"defender_poison": 3 + poison}),
        ], section="combat")
    if event != {"Damage": {
        "source_kind": "Permanent", "sources": {"kind": "SameObject", "args": SOURCE},
        "recipients": {"Players": {"kind": "All"}}, "grouping": "SourceRecipient",
        "subject": "Source", "kind": "Any",
    }} or recipients != player({"kind": "EventSubject"}):
        return []
    stats = card["characteristics"]["power_toughness"]
    if not isinstance(stats, list) or len(stats) != 2 or type(stats[0]) is not int or not 0 < stats[0] < 20:
        return []
    return proposed_instances(source, None, [
        ("damage-player-poison", "source_damage_player_poison", {"damage": stats[0], "poison": poison}),
    ], section="combat")


def death_counter_instances(source, trigger, placement):
    if trigger["event"] != {"Turn": {"point": "EndStepBegins", "players": {"kind": "All"}}}:
        return []
    if placement["recipients"] != {"kind": "Objects", "args": {"kind": "One", "args": SOURCE}}:
        return []
    history = {"kind": "EventHistory", "args": {
        "event": {"ZoneChange": {"from": "Battlefield", "to": "Graveyard",
                                "objects": {"kind": "CardType", "args": "Creature"}}},
        "measure": "Occurrences", "window": "ThisTurn",
    }}
    condition = {"kind": "Compare", "args": {
        "left": history, "test": {"kind": "Compare", "args": {
            "comparison": "GreaterOrEqual", "value": {"kind": "Constant", "args": 1},
        }},
    }}
    if trigger["intervening_if"] is None and placement["amount"] == history:
        count = 2
    elif trigger["intervening_if"] == condition and literal(placement["amount"]) == 1:
        count = 1
    else:
        return []
    kind = placement["kind"]
    if kind == {"PowerToughness": [1, 1]}:
        counter = "+1/+1"
    elif kind in ({"Named": "CarrionCounter"}, {"Named": "CorpseCounter"}):
        counter = kind["Named"].removesuffix("Counter").lower()
    else:
        return []
    return proposed_instances(source, None, [
        ("creature-death-history-counters", "creature_death_history_counters",
         {"count": count, "counter": json.dumps(counter)}),
    ], section="turn")


def damage_observer_instances(card, source):
    """Bind fixed damage to the entering land or the attached host's controller."""
    abilities = [without_presentation(node) for node in card["abilities"]]
    if len(abilities) not in (1, 2):
        return []
    trigger = operands(abilities[-1], "Triggered")
    if (trigger is None or trigger["announcement"] != NO_ANNOUNCEMENT
            or trigger["intervening_if"] is not None
            or trigger["limits"] != {"per_turn": None, "total": None}):
        return []
    instructions = trigger["body"]["instructions"]
    effect = operands(instructions[0], "Effect") if len(instructions) == 1 else None
    damage = operands(effect["operation"], "DealDamage") if effect is not None else None
    if damage is None or not damage["preventable"] or damage["source"] != SOURCE:
        return []
    amount = literal(damage["amount"])
    if amount is None or not 0 < amount < 20:
        return []

    event = trigger["event"]
    recipient = operands(damage["recipients"], "Players")
    event_subject = {"kind": "EventSubject"}
    attached = {"kind": "AttachedTo", "args": SOURCE}
    if len(abilities) == 1 and event == {"ZoneChange": {
        "from": None, "to": "Battlefield", "objects": {"kind": "CardType", "args": "Land"},
    }} and recipient == {"kind": "One", "args": {"kind": "ControllerOf", "args": event_subject}}:
        return proposed_instances(source, None, [
            ("land-entry-damages-controller", "land_entry_damage_subject_controller", {"damage": amount}),
        ])
    if len(abilities) != 2 or event != {"Turn": {
        "point": "UpkeepBegins",
        "players": {"kind": "One", "args": {"kind": "ControllerOf", "args": attached}},
    }} or recipient != {"kind": "One", "args": event_subject}:
        return []
    enchant = operands(abilities[0], "Enchant")
    if enchant is None:
        return []
    host_cards = {
        "Artifact": "Urza's Bauble",
        "Creature": "Aegis Turtle",
        "Enchantment": "Seal of Cleansing",
        "Land": "Island",
    }
    host_type = next((kind for kind in host_cards if enchant["hosts"] == {
        "Permanents": {"kind": "CardType", "args": kind},
    }), None)
    if host_type is None:
        return []
    pool = mana_pool(card["characteristics"]["mana_cost"])
    return [] if pool is None else proposed_instances(source, pool, [
        ("attached-controller-upkeep-damage", "attached_controller_upkeep_damage", {
            "damage": amount, "host_card": template.binding(host_cards[host_type]),
        }),
    ])


def damage_recipient_bounce_instances(card, source):
    abilities = [without_presentation(node) for node in card["abilities"]]
    if len(abilities) != 2:
        return []
    creature = {"kind": "CardType", "args": "Creature"}
    if operands(abilities[0], "Enchant") != {"hosts": {"Permanents": creature}}:
        return []
    trigger = operands(abilities[1], "Triggered")
    if trigger is None or trigger["intervening_if"] is not None or trigger["limits"] != {
        "per_turn": None, "total": None,
    }:
        return []
    if trigger["event"] != {"Damage": {
        "source_kind": "Permanent", "kind": "Any", "grouping": "SourceRecipient",
        "subject": "Source", "recipients": {"Players": {"kind": "All"}},
        "sources": {"kind": "SameObject", "args": {"kind": "AttachedTo", "args": SOURCE}},
    }}:
        return []
    announcement = trigger["announcement"]
    target = one_fixed_target(announcement["targets"])
    if announcement["modes"] is not None or target is None or target["kind"] != TARGET_PERMANENT:
        return []
    controller = {"kind": "ControlledBy", "args": {"kind": "One", "args": {"kind": "EventSubject"}}}
    if operands(target["filter"], "AllOf") not in ([creature, controller], [controller, creature]):
        return []
    instructions = trigger["body"]["instructions"]
    effect = operands(instructions[0], "Effect") if len(instructions) == 1 else None
    if effect is None or operands(effect["operation"], "Move") != {
        "objects": ONE_TARGET, "qualifiers": [],
        "destination": {"OwnersHand": {"counters": [], "states": []}},
    }:
        return []
    pool = mana_pool(card["characteristics"]["mana_cost"])
    return [] if pool is None else proposed_instances(source, pool, [
        ("damage-recipient-creature-returns-to-owner", "damage_recipient_creature_returns_to_owner", {}),
    ])


def land_entry_life_instances(card, source):
    """Bind the gain amount and optional choice for a controlled land entering."""
    controlled = {"kind": "ControlledBy", "args": ABILITY_CONTROLLER}
    land = {"kind": "CardType", "args": "Land"}
    proposals = []
    for position, node in enumerate(card["abilities"], 1):
        trigger = operands(without_presentation(node), "Triggered")
        if (trigger is None or trigger["announcement"] != NO_ANNOUNCEMENT
                or trigger["intervening_if"] is not None
                or trigger["limits"] != {"per_turn": None, "total": None}):
            continue
        event = trigger["event"].get("Player")
        if event is None or event["event"] != "EntersUnderControl" or event["players"] != {"kind": "All"}:
            continue
        filters = operands(event["objects"], "AllOf")
        if filters not in ([controlled, land], [land, controlled]):
            continue
        instructions = trigger["body"]["instructions"]
        if len(instructions) != 1:
            continue
        choice = "none"
        if (optional := operands(instructions[0], "Optional")) is not None:
            if optional["decider"] != ABILITY_CONTROLLER["args"]:
                continue
            instructions = optional["body"]["instructions"]
            if len(instructions) != 1:
                continue
            choice = 0
        effect = operands(instructions[0], "Effect")
        gain = operands(effect["operation"], "GainLife") if effect is not None else None
        if gain is None or gain["players"] != ABILITY_CONTROLLER:
            continue
        amount = literal(gain["amount"])
        if amount is None or not 0 < amount < 2**31:
            continue
        proposals.append((
            f"controlled-land-entry-life-{position}", "controlled_land_entry_life",
            {"amount": amount, "choice": choice},
        ))
    return proposed_instances(source, None, proposals)


def library_top_land_instances(card, source):
    """Find a visible current-top land play permission."""
    any_card = {"kind": "Any"}
    land = {"kind": "CardType", "args": "Land"}
    top = {"kind": "Take", "args": {
        "count": {"kind": "Constant", "args": 1}, "from": "Top",
        "objects": {"kind": "Zone", "args": {
            "filter": any_card, "kind": "Card", "scope": {
                "Players": {"players": {"kind": "One", "args": {"kind": "Affected"}}, "zone": "Library"},
            },
        }},
    }}
    visible = False
    can_play = False
    for node in card["abilities"]:
        static = operands(without_presentation(node), "Static")
        if (static is None or static["kind"] != "Ordinary"
                or static["affected"] != {"Players": ABILITY_CONTROLLER}):
            continue
        for change in static["changes"]:
            rule = operands(change, "PlayerRule")
            if not isinstance(rule, dict):
                continue
            visibility = rule.get("Visibility")
            if (visibility is not None and visibility["objects"] == top
                    and visibility["audience"] in ("Everyone", "AffectedPlayer")):
                visible = True
            permission = rule.get("PlayPermission")
            if (permission is not None and permission["action"] == "PlayLand"
                    and permission["origins"] == ["Library"] and permission["cards"] == top
                    and permission["filter"] in (any_card, land)):
                can_play = True
    if not (visible and can_play):
        return []
    return proposed_instances(source, None, [
        (filename, case_id.rsplit(".", maxsplit=1)[1], {})
        for case_id, filename in LIBRARY_TOP_LAND_TEMPLATES.items()
    ])


def library_reorder_instances(card, source):
    """Bind private target inspection, reorder, and the optional shuffle."""
    if card["characteristics"]["card_types"] not in (["Instant"], ["Sorcery"]):
        return []
    abilities = card["abilities"]
    if len(abilities) != 1 or (spell := operands(without_presentation(abilities[0]), "Spell")) is None:
        return []
    announcement = spell["announcement"]
    if announcement["modes"] is not None or announcement["targets"] != [{
        "kind": "Player", "filter": {"kind": "Any"}, "players": {"kind": "All"},
        "slot": 0, "count": {"Exactly": {"kind": "Constant", "args": 1}},
        "chooser": None, "distribute": None, "constraints": [],
    }]:
        return []
    instructions = spell["body"]["instructions"]
    if len(instructions) not in (3, 4):
        return []
    look, order = (operands(instruction, "Effect") for instruction in instructions[:2])
    optional = operands(instructions[2], "Optional")
    if look is None or order is None or optional is None or optional["decider"] != ABILITY_CONTROLLER["args"]:
        return []
    target_player = ONE_TARGET["args"]
    top = {"kind": "Take", "args": {
        "count": {"kind": "Constant", "args": 3}, "from": "Top",
        "objects": {"kind": "Zone", "args": {
            "filter": {"kind": "Any"}, "kind": "Card",
            "scope": {"Players": {"players": ONE_TARGET, "zone": "Library"}},
        }},
    }}
    if operands(look["operation"], "LookAt") != {"player": ABILITY_CONTROLLER["args"], "objects": top}:
        return []
    observed = {"kind": "InZone", "args": {
        "objects": {"kind": "Observed", "args": look["result"]}, "zone": "Library",
    }}
    if operands(order["operation"], "ReorderLibrary") != {
        "chooser": ABILITY_CONTROLLER["args"], "end": "Top", "library_owner": target_player,
        "objects": observed, "order": "Chosen",
    }:
        return []
    nested = optional["body"]["instructions"]
    shuffle = operands(nested[0], "Effect") if len(nested) == 1 else None
    if shuffle is None or operands(shuffle["operation"], "Shuffle") != {"excluding": None, "players": ONE_TARGET}:
        return []
    if len(instructions) == 4:
        effect = operands(instructions[3], "Effect")
        delayed = operands(effect["operation"], "CreateDelayedTrigger") if effect is not None else None
        if (delayed is None or delayed["start"] != "NextTurn" or delayed["expires"] is not None
                or delayed["intervening_if"] is not None
                or delayed["event"] != {"Turn": {"point": "UpkeepBegins", "players": {"kind": "All"}}}):
            return []
        delayed_body = delayed["body"]["instructions"]
        draw = operands(delayed_body[0], "Effect") if len(delayed_body) == 1 else None
        if draw is None or operands(draw["operation"], "Draw") != {
            "players": ABILITY_CONTROLLER, "amount": {"kind": "Constant", "args": 1},
        }:
            return []
    pool = mana_pool(card["characteristics"]["mana_cost"])
    if pool is None:
        return []
    return proposed_instances(source, pool, [
        (f"library-reorder-{first}", "library_reorder_decline_shuffle",
         {"first_choice": first, "second_choice": second, "unpicked": unpicked})
        for first, second, unpicked in (("second", "first", "third"), ("third", "second", "first"))
    ])


def entry_tapped_instances(card, source):
    abilities = [without_presentation(ability) for ability in card["abilities"]]
    replacements = [ability["args"] for ability in abilities if ability["kind"] == "Replacement"]
    if len(replacements) != 1:
        return []
    replacement = replacements[0]
    event = replacement["event"].get("Enter")
    if replacement["active"] != "Battlefield" or event is None or not sets_entry_tapped(replacement["body"]):
        return []
    selector = event["objects"]
    opposing = {"kind": "ControlledBy", "args": {"kind": "OpponentsOf", "args": ABILITY_CONTROLLER["args"]}}
    opponents_only = False
    if (parts := operands(selector, "AllOf")) is not None:
        if len(parts) != 2 or parts.count(opposing) != 1:
            return []
        opponents_only = True
        selector = next(part for part in parts if part != opposing)
    witness_types = ("Artifact", "Creature", "Enchantment", "Land")
    supported_types = {*witness_types, "Planeswalker"}
    if selector == {"kind": "Any"} and not opponents_only:
        affected_types = supported_types
    else:
        filters = operands(selector, "AnyOf")
        if filters is None:
            filters = [selector]
        affected_types = {operands(part, "CardType") for part in filters}
        if len(affected_types) < (1 if opponents_only else 2) or not affected_types <= supported_types:
            return []

    # These abilities cannot affect another player's entry in this script.
    # Extort can require a decision when the source controller casts.
    caster_has_extort = False
    for ability in abilities:
        if ability["kind"] == "Replacement" or ability == {"kind": "Keyword", "args": {"kind": "Flying"}}:
            continue
        if operands(ability, "Mechanic") == {"mechanic": "Extort", "amount": None, "cost": None, "filter": None}:
            caster_has_extort = True
        elif not grants_controller_creatures_haste(ability):
            return []

    proposals = []
    prefix = f"set.{source['set'].upper()}.{slugify(source['name'])}"
    for case_id, (suffix, casts_for_opponent) in ENTRY_TAPPED_TEMPLATES.items():
        if not casts_for_opponent and caster_has_extort:
            continue
        bindings = {
            f"{kind.lower()}_tapped": "true" if kind in affected_types and (casts_for_opponent or not opponents_only) else "false"
            for kind in witness_types
        }
        proposals.append({"id": f"{prefix}.{suffix}", "card": source["name"], "template": case_id, "bindings": bindings})
    return proposals


def sets_entry_tapped(program):
    instructions = program["instructions"]
    if len(instructions) != 1 or (effect := operands(instructions[0], "Effect")) is None:
        return False
    return operands(effect["operation"], "ModifyEvent") == {"change": {"SetTapped": True}}


def life_entry_tapped_instances(card, source):
    if card["characteristics"]["card_types"] != ["Land"] or len(card["abilities"]) != 2:
        return []
    entry, mana = map(without_presentation, card["abilities"])
    replacement = operands(entry, "Replacement")
    activation = operands(mana, "Activated")
    if replacement is None or activation is None:
        return []
    mana_body = activation["body"]["instructions"]
    if len(mana_body) != 1 or (effect := operands(mana_body[0], "Effect")) is None:
        return []
    if operands(effect["operation"], "AddMana") is None:
        return []
    if (replacement["active"] != "SourceEntering"
            or replacement["event"] != {"Enter": {"objects": {"kind": "SameObject", "args": SOURCE}}}):
        return []
    instructions = replacement["body"]["instructions"]
    if len(instructions) != 1 or (branch := operands(instructions[0], "If")) is None:
        return []
    if branch["otherwise"]["instructions"] or not sets_entry_tapped(branch["then"]):
        return []
    negated = operands(branch["condition"], "Not")
    player_scope = operands(negated, "ExistsPlayer")
    if player_scope is None or player_scope["players"] != {"kind": "All"}:
        return []
    comparison = operands(player_scope["condition"], "Compare")
    life_number = {"number": "Life", "player": {"kind": "Bound", "args": player_scope["binding"]}}
    if comparison is None or operands(comparison["left"], "PlayerNumber") != life_number:
        return []
    test = operands(comparison["test"], "Compare")
    if test is None or test["comparison"] != "LessOrEqual" or (threshold := literal(test["value"])) is None:
        return []
    if threshold <= 1:
        return []
    return proposed_instances(source, None, [
        (filename, case_id.rsplit(".", maxsplit=1)[1], {"threshold": threshold})
        for case_id, filename in LIFE_ENTRY_TAPPED_TEMPLATES.items()
    ])


def grants_controller_creatures_haste(ability):
    static = operands(ability, "Static")
    if static is None or static["kind"] != "Ordinary" or static["changes"] != [
            {"kind": "GrantKeyword", "args": {"kind": "Haste"}}]:
        return False
    zone = operands(static["affected"].get("Objects"), "Zone")
    if zone is None or zone["scope"] != {"Shared": "Battlefield"} or zone["kind"] != "Permanent":
        return False
    creature = {"kind": "CardType", "args": "Creature"}
    controlled = {"kind": "ControlledBy", "args": ABILITY_CONTROLLER}
    return operands(zone["filter"], "AllOf") in ([creature, controlled], [controlled, creature])


def entry_casting_colors_instances(card, source):
    """Vary the actual casting receipt while keeping the same printed spell cost."""
    counters = []
    for presented in card["abilities"]:
        ability = without_presentation(presented)
        if ability["kind"] in ("Keyword", "Activated"):
            continue
        replacement = operands(ability, "Replacement")
        if (replacement is None or replacement["active"] != "SourceEntering"
                or replacement["event"] != {"Enter": {"objects": {"kind": "SameObject", "args": SOURCE}}}):
            return []
        instructions = replacement["body"]["instructions"]
        effect = operands(instructions[0], "Effect") if len(instructions) == 1 else None
        mutation = operands(effect["operation"], "ModifyEvent") if effect is not None else None
        change = mutation["change"] if mutation is not None else None
        placement = change.get("AddCounters") if isinstance(change, dict) else None
        if placement is None or operands(placement["amount"], "ManaSpent") != {
            "object": SOURCE, "filter": {"colors": None, "snow": False}, "aggregation": "DistinctColors",
        }:
            return []
        counters.append(placement["kind"])
    match counters:
        case [{"PowerToughness": [1, 1]}]:
            counter = "+1/+1"
        case [{"Named": "CrystalCounter"}]:
            counter = "crystal"
        case _:
            return []

    cost = card["characteristics"]["mana_cost"]
    if not isinstance(cost, list):
        return []
    variables = cost.count("X")
    fixed_pool = mana_pool([symbol for symbol in cost if symbol != "X"])
    if fixed_pool is None:
        return []
    base = Counter(dict(template.parse_binding(fixed_pool).entries))
    mandatory_colorless = cost.count({"Color": "Colorless"})
    flexible = base["colorless"] - mandatory_colorless + 2 * variables
    if flexible <= 0:
        return []
    base["colorless"] = mandatory_colorless
    colors = MANA_KINDS[:-1]
    narrow = base.copy()
    narrow[next((color for color in colors if base[color]), "green")] += 1
    narrow["colorless"] += flexible - 1
    unused = [color for color in colors if not base[color]][:flexible]
    broad = base.copy()
    broad.update(unused)
    broad["colorless"] += flexible - len(unused)
    instances = []
    for label, pool in (("repeated-or-colorless", narrow), ("distinct-colors", broad)):
        count = sum(pool[color] > 0 for color in colors)
        instances.extend(proposed_instances(source, template.render(template.Counts(tuple(
            (color, pool[color]) for color in MANA_KINDS if pool[color]
        ))), [(f"entry-casting-{label}", "entry_casting_colors", {
            "counter": json.dumps(counter), "count": count, "x": 2 if variables else "none",
        })], section="converge"))
    return instances if instances[0]["bindings"]["count"] != instances[1]["bindings"]["count"] else []


def conditional_entry_counter_instances(card, source):
    characteristics = card["characteristics"]
    base = characteristics["power_toughness"]
    if ("Creature" not in characteristics["card_types"] or not isinstance(base, list) or len(base) != 2
            or any(type(value) is not int for value in base) or base[1] <= 0):
        return []
    replacement = None
    for presented in card["abilities"]:
        ability = without_presentation(presented)
        if (ability["kind"] == "Keyword" or (operands(ability, "Mechanic") or {}).get("mechanic") == "Plot"
                or restricts_source_blockers(ability)):
            continue
        if replacement is not None or (replacement := operands(ability, "Replacement")) is None:
            return []
    if (replacement is None or replacement["active"] != "SourceEntering"
            or replacement["event"] != {"Enter": {"objects": {"kind": "SameObject", "args": SOURCE}}}):
        return []
    instructions = replacement["body"]["instructions"]
    if len(instructions) != 1 or (branch := operands(instructions[0], "If")) is None:
        return []
    effects = branch["then"]["instructions"]
    if branch["otherwise"]["instructions"] or len(effects) != 1 or (effect := operands(effects[0], "Effect")) is None:
        return []
    modify = operands(effect["operation"], "ModifyEvent")
    change = None if modify is None else modify["change"]
    counters = change.get("AddCounters") if isinstance(change, dict) else None
    if counters is None or counters["kind"] != {"PowerToughness": [1, 1]}:
        return []
    count = literal(counters["amount"])
    if count is None or count <= 0:
        return []
    guard = operands(branch["condition"], "Compare")
    threshold = None if guard is None else operands(guard["test"], "Compare")
    if threshold is None or threshold["comparison"] != "GreaterOrEqual":
        return []
    minimum = literal(threshold["value"])
    cost = characteristics["mana_cost"]
    bindings = {"base_power": base[0], "base_toughness": base[1]}
    if (mana := operands(guard["left"], "ManaSpent")) is not None:
        pool = mana_pool(cost)
        return [] if pool is None else adamant_entry_instances(mana, minimum, cost, pool, source, bindings, count)
    history = operands(guard["left"], "EventHistory")
    if history is None or minimum != 1 or history["window"] != "ThisTurn" or history["measure"] != "Occurrences":
        return []
    pool = mana_pool(cost, choose_hybrid_color=True)
    if pool is None:
        return []
    death = {"ZoneChange": {"from": "Battlefield", "to": "Graveyard",
                            "objects": {"kind": "CardType", "args": "Creature"}}}
    incoming_controller = {"kind": "One", "args": {"kind": "ControllerOf", "args": {"kind": "EventSubject"}}}
    departure = {"Object": {"event": "LeavesBattlefield",
                            "objects": {"kind": "ControlledBy", "args": incoming_controller}}}
    if history["event"] == death:
        section, positive, negative = "morbid", "morbid-entry-counters", "morbid-entry-counters-no-death"
        negative_case = "entry_counters_no_death"
    elif history["event"] == departure:
        section, positive, negative = "revolt", "revolt-entry-counters", "revolt-counters-no-departure"
        negative_case = "counters_no_departure"
    else:
        return []
    return proposed_instances(source, pool, [
        (positive, "entry_counters", {**bindings, "count": count}),
        (negative, negative_case, bindings),
    ], section=section)


def restricts_source_blockers(ability):
    static = operands(ability, "Static")
    if (static is None or static["kind"] != "Ordinary" or static["affected"] != {"Objects": ONE_SOURCE}
            or len(static["changes"]) != 1):
        return False
    rule = operands(static["changes"][0], "Rule")
    return isinstance(rule, dict) and set(rule) == {"Prohibit"} and "BeBlocked" in rule["Prohibit"]


def adamant_entry_instances(mana, minimum, cost, pool, source, bindings, count):
    if mana["object"] != SOURCE or mana["filter"]["snow"] or minimum is None or minimum <= 0:
        return []
    colors = mana["filter"]["colors"]
    required = dict(template.parse_binding(pool).entries)
    if mana["aggregation"] == "Count" and colors is not None and len(colors) == 1:
        color = colors[0].lower()
        if color not in MANA_KINDS or color == "colorless":
            return []
    elif mana["aggregation"] == "MaximumPerColor" and colors is None:
        color = max(MANA_KINDS[:-1], key=lambda name: required.get(name, 0))
    else:
        return []
    generic = sum(symbol.get("Generic", 0) for symbol in cost)
    necessary = max(0, minimum - required.get(color, 0))
    if necessary > generic:
        return []

    def paying(extra):
        paid = Counter(required)
        paid["colorless"] -= extra
        paid[color] += extra
        return template.render(template.Counts(tuple((name, paid[name]) for name in MANA_KINDS if paid[name])))

    positive = {**bindings, "pool": paying(necessary)}
    proposals = [
        ("adamant-entry-paid", "entry_blue", {**positive, "count": count}),
        ("adamant-entry-uncast-return", "entry_uncast_return", positive),
    ]
    if necessary > 0:
        proposals.append(("adamant-entry-below-threshold", "entry_two_blue", {**bindings, "pool": paying(necessary - 1)}))
    return proposed_instances(source, None, proposals, section="adamant")


def chosen_entry_mana_instances(card, source):
    if "Land" not in card["characteristics"]["card_types"]:
        return []
    abilities = [without_presentation(ability) for ability in card["abilities"]]
    prefix = int(abilities[:1] == [{"kind": "Keyword", "args": {"kind": "Hexproof"}}])
    entry_operations = []
    mana_index = prefix
    for ability in abilities[prefix:]:
        entry = operands(ability, "Replacement")
        if entry is None:
            break
        if (entry["active"] != "SourceEntering"
                or entry["event"] != {"Enter": {"objects": {"kind": "SameObject", "args": SOURCE}}}):
            return []
        for ins in entry["body"]["instructions"]:
            effect = operands(ins, "Effect")
            if effect is None:
                return []
            entry_operations.append(effect["operation"])
        mana_index += 1
    if (len(entry_operations) != 2
            or operands(entry_operations[0], "ModifyEvent") != {"change": {"SetTapped": True}}):
        return []
    choice = operands(entry_operations[1], "ChooseValue")
    incoming = {"kind": "One", "args": {"kind": "ControllerOf", "args": {"kind": "EventSubject"}}}
    if choice is None or choice["choosers"] not in (ABILITY_CONTROLLER, incoming) or choice["kind"] != "Color":
        return []
    terms = choice["terms"]
    if (terms["count"] != {"Exactly": {"kind": "Constant", "args": 1}} or terms["except"]
            or any(terms[field] for field in ("ordered", "random", "secret", "unchosen"))
            or len(terms["options"]) != 1):
        return []
    domain = operands(terms["options"][0], "Term")
    if domain is None or domain["family"] != "ChoosableColor":
        return []
    excluded = None
    if domain["form"] == "Other" and len(domain["operands"]) == 1:
        value = operands(domain["operands"][0], "Vocabulary")
        if value is None or value["family"] != "Color" or value["form"].lower() not in MANA_KINDS[:-1]:
            return []
        excluded = value["form"].lower()
    elif domain["form"] != "AnyColor" or domain["operands"]:
        return []
    remaining = abilities[mana_index:]
    if not remaining or (len(remaining) > 1 and (len(remaining) != 2 or cycling_bindings(remaining[1]) is None)):
        return []
    activated = operands(remaining[0], "Activated")
    if (activated is None or activated["origin"] != "Ordinary" or activated["announcement"] != NO_ANNOUNCEMENT
            or activated["cost"] != {"parts": ["TapSymbol"]}
            or activated["limits"] != {"activators": None, "condition": None, "keyword": None,
                                       "modifiers": [], "once": False, "once_each_turn": False, "sorcery": False}):
        return []
    instructions = activated["body"]["instructions"]
    if len(instructions) != 1 or (effect := operands(instructions[0], "Effect")) is None:
        return []
    add = operands(effect["operation"], "AddMana")
    if add is None or add["players"] != ABILITY_CONTROLLER or add["restriction"] is not None:
        return []
    recorded = {"Amount": {"color": "Chosen", "amount": {"kind": "Constant", "args": 1}}}
    fixed = None
    if add["mana"] != recorded:
        alternatives = add["mana"].get("ChooseOne")
        if alternatives is None or len(alternatives) != 2 or alternatives.count(recorded) != 1:
            return []
        other = next(alternative for alternative in alternatives if alternative != recorded).get("Amount")
        if other is None or literal(other["amount"]) != 1 or other["color"].lower() not in MANA_KINDS:
            return []
        fixed = other["color"].lower()
    color = next(color for color in MANA_KINDS[:-1] if color not in (excluded, fixed))
    bindings = {"color": color, "choice": MANA_KINDS.index(color) + 1, "position": prefix + 3}
    if fixed is None:
        proposal = ("recorded-color", "recorded_color", bindings)
    else:
        proposal = ("fixed-and-chosen", "fixed_and_chosen", {**bindings, "fixed": fixed})
    proposals = [proposal]
    if excluded is not None:
        proposals.append(("excluded-color", "excluded_color", {"excluded": MANA_KINDS.index(excluded) + 1}))
    return proposed_instances(source, None, proposals, section="chosen_entry_mana")


def chosen_aura_protection_instances(card, source):
    characteristics = card["characteristics"]
    if characteristics["card_types"] != ["Enchantment"] or "Aura" not in characteristics["subtypes"]:
        return []
    protection = {"kind": "Term", "args": {"family": "Protectable", "form": "FromColor", "operands": [
        {"kind": "Term", "args": {"family": "ProtectableColor", "form": "TheChosenColor", "operands": []}},
    ]}}
    expected_static = {
        "kind": "Ordinary", "affected": {"Objects": {"kind": "One", "args": {"kind": "AttachedTo", "args": SOURCE}}},
        "changes": [{"kind": "GrantAbility", "args": {"kind": "ProtectionExcept", "args": {"from": protection, "keeps": ONE_SOURCE}}}],
    }
    required = set()
    for presented in card["abilities"]:
        ability = without_presentation(presented)
        kind = ability["kind"]
        if kind == "Activated" or ability == {"kind": "Keyword", "args": {"kind": "Flash"}}:
            continue
        if kind in required:
            return []
        required.add(kind)
        body = ability["args"]
        if kind == "Enchant":
            if body != {"hosts": {"Permanents": {"kind": "CardType", "args": "Creature"}}}:
                return []
        elif kind == "Static":
            if body != expected_static:
                return []
        elif kind == "Replacement":
            if (body["active"] != "SourceEntering"
                    or body["event"] != {"Enter": {"objects": {"kind": "SameObject", "args": SOURCE}}}):
                return []
            instructions = body["body"]["instructions"]
            if len(instructions) != 1 or (effect := operands(instructions[0], "Effect")) is None:
                return []
            if operands(effect["operation"], "ChooseValue") != {
                "kind": "Color", "choosers": ABILITY_CONTROLLER,
                "terms": {"count": {"Exactly": {"kind": "Constant", "args": 1}}, "except": [],
                          "ordered": False, "random": False, "secret": False, "unchosen": False,
                          "options": [{"kind": "Term", "args": {"family": "ChoosableColor", "form": "AnyColor", "operands": []}}]},
            }:
                return []
        elif kind == "Triggered":
            if (body["event"] != SOURCE_ENTRY_EVENT or body["intervening_if"] is not None
                    or body["announcement"] != NO_ANNOUNCEMENT):
                return []
            instructions = body["body"]["instructions"]
            if len(instructions) != 1 or (effect := operands(instructions[0], "Effect")) is None:
                return []
            if operands(effect["operation"], "Draw") != {"amount": {"kind": "Constant", "args": 1}, "players": ABILITY_CONTROLLER}:
                return []
        else:
            return []
    if not {"Enchant", "Replacement", "Static"} <= required:
        return []
    pool = mana_pool(characteristics["mana_cost"])
    if pool is None:
        return []
    colors = characteristics["color_indicator"] or dict(template.parse_binding(pool).entries)
    color = next((color.lower() for color in colors if color.lower() in MANA_KINDS[:-1]), None)
    if color is None:
        return []
    binding = {"choice": MANA_KINDS.index(color) + 1, "color": color}
    other_color = next(value for value in MANA_KINDS[:-1] if value != color)
    return proposed_instances(source, pool, [
        ("keeps-source-only", "keeps_source_only", {**binding, "other_color": other_color}),
        ("rejects-target", "rejects_target", binding),
    ], section="chosen_aura_protection")


def stored_number_range(body):
    instructions = body["instructions"]
    if len(instructions) != 1 or (effect := operands(instructions[0], "Effect")) is None:
        return None
    choice = operands(effect["operation"], "ChooseValue")
    if choice is None or choice["choosers"] != ABILITY_CONTROLLER or choice["kind"] != "Number":
        return None
    terms = choice["terms"]
    if (terms["count"] != {"Exactly": {"kind": "Constant", "args": 1}}
            or any(terms[key] for key in ("except", "ordered", "random", "secret", "unchosen"))):
        return None
    values = [operands(option, "Integer") for option in terms["options"]]
    if not values or any(type(value) is not int for value in values):
        return None
    if any(next_value != value + 1 for value, next_value in zip(values, values[1:])):
        return None
    return values[0], values[-1]


def stored_number_instances(card, source):
    abilities = [without_presentation(ability) for ability in card["abilities"]]
    if len(abilities) != 3 or {ability["kind"] for ability in abilities} != {"Replacement", "Triggered", "Static"}:
        return []
    by_kind = {ability["kind"]: ability["args"] for ability in abilities}
    characteristics = card["characteristics"]
    if "Creature" not in characteristics["card_types"]:
        return []
    entry, trigger, static = (by_kind[kind] for kind in ("Replacement", "Triggered", "Static"))
    if (entry["active"] != "SourceEntering"
            or entry["event"] != {"Enter": {"objects": {"kind": "SameObject", "args": SOURCE}}}
            or trigger["event"] != {"Turn": {"point": "UpkeepBegins", "players": ABILITY_CONTROLLER}}
            or trigger["announcement"] != NO_ANNOUNCEMENT or trigger["intervening_if"] is not None
            or trigger["limits"] != {"per_turn": None, "total": None}):
        return []
    if (initial_range := stored_number_range(entry["body"])) is None:
        return []
    instructions = trigger["body"]["instructions"]
    if len(instructions) != 1 or (optional := operands(instructions[0], "Optional")) is None:
        return []
    if optional["decider"] != ABILITY_CONTROLLER["args"] or (upkeep_range := stored_number_range(optional["body"])) is None:
        return []
    if (static["kind"] != {"CharacteristicDefining": {"contributes_to_color_identity": True, "keyword": None}}
            or static["affected"] != {"Objects": ONE_SOURCE} or len(static["changes"]) != 1
            or (definition := operands(static["changes"][0], "SetBasePowerToughness")) is None):
        return []
    chosen = {"kind": "ChosenNumber"}
    difference = operands(definition["toughness"], "Subtract")
    if definition["power"] != chosen or difference is None or len(difference) != 2 or difference[1] != chosen:
        return []
    total = operands(difference[0], "Constant")
    pool = mana_pool(characteristics["mana_cost"])
    if type(total) is not int or pool is None:
        return []
    initial = max(0, initial_range[0])
    updated = min(upkeep_range[1], total - 1)
    if initial > initial_range[1] or initial >= total or updated < max(0, upkeep_range[0]) or initial == updated:
        return []
    return proposed_instances(source, pool, [
        ("upkeep-updates-number", "upkeep_choice",
         {"entry_choice": initial, "answer": updated, "power": updated, "toughness": total - updated}),
        ("upkeep-declines-number", "upkeep_decline",
         {"entry_choice": initial, "power": initial, "toughness": total - initial}),
    ], section="stored_number")


def controller_creature_count_instances(card, source, context):
    if "Creature" not in card["characteristics"]["card_types"]:
        return []
    printed = context.get("printed_power_toughness", {})
    if printed.get("kind") != "Variable":
        return []
    statics = [ability["args"] for presented in card["abilities"]
               if (ability := without_presentation(presented))["kind"] == "Static"]
    if len(statics) != 1:
        return []
    static = statics[0]
    if (static["kind"] != {"CharacteristicDefining": {"contributes_to_color_identity": True, "keyword": None}}
            or static["affected"] != {"Objects": ONE_SOURCE} or len(static["changes"]) != 1):
        return []
    change = static["changes"][0]
    if change["kind"] == "SetBasePowerToughness":
        expressions = change["args"]
    elif change["kind"] == "SetPower":
        expressions = {"power": change["args"]}
    elif change["kind"] == "SetToughness":
        expressions = {"toughness": change["args"]}
    else:
        return []

    expected_filters = [{"kind": "CardType", "args": "Creature"},
                        {"kind": "ControlledBy", "args": ABILITY_CONTROLLER}]
    results = {}
    for axis in ("power", "toughness"):
        if axis not in expressions:
            fixed = printed[axis].get("Fixed")
            if type(fixed) is not int:
                return []
            results[axis] = fixed
            continue
        objects = operands(expressions[axis], "CountObjects")
        zone = operands(objects, "Zone")
        if zone is None or zone["scope"] != {"Shared": "Battlefield"} or zone["kind"] != "Permanent":
            return []
        filters = operands(zone["filter"], "AllOf")
        if filters is None or len(filters) != 2 or not all(part in filters for part in expected_filters):
            return []
        results[axis] = 2
    if results["toughness"] <= 0:
        return []
    return proposed_instances(source, None, [
        ("controller-creature-count", "controller_creatures", results),
    ], section="characteristic_count")


def mana_untap_instances(card, source):
    if card["characteristics"]["card_types"] != ["Land"]:
        return []
    abilities = [operands(without_presentation(ability), "Activated") for ability in card["abilities"]]
    if len(abilities) != 2 or any(ability is None for ability in abilities):
        return []
    operations = []
    for ability in abilities:
        if (ability["origin"] != "Ordinary" or ability["announcement"] != NO_ANNOUNCEMENT
                or ability["cost"] != {"parts": ["TapSymbol"]}
                or ability["limits"] != {"activators": None, "condition": None, "keyword": None,
                                        "modifiers": [], "once": False, "once_each_turn": False, "sorcery": False}):
            return []
        effects = [operands(instruction, "Effect") for instruction in ability["body"]["instructions"]]
        if any(effect is None for effect in effects):
            return []
        operations.append([effect["operation"] for effect in effects])
    if [len(body) for body in operations] != [1, 2]:
        return []
    (fixed,), (chosen, restriction) = operations
    fixed = operands(fixed, "AddMana")
    chosen = operands(chosen, "AddMana")
    if fixed is None or chosen is None:
        return []
    if any(mana["players"] != ABILITY_CONTROLLER or mana["restriction"] is not None for mana in (fixed, chosen)):
        return []
    if fixed["mana"] != {"Amount": {"color": "Colorless", "amount": {"kind": "Constant", "args": 1}}}:
        return []
    alternatives = chosen["mana"].get("ChooseOne")
    if alternatives is None or len(alternatives) != 2:
        return []
    colors = []
    for option in alternatives:
        amount = option.get("Amount")
        if amount is None or literal(amount["amount"]) != 1 or amount["color"].lower() not in MANA_KINDS[:-1]:
            return []
        colors.append(amount["color"].lower())
    if len(set(colors)) != 2 or operands(restriction, "CreateContinuousEffect") != {
        "source": SOURCE, "affected": {"Objects": ONE_SOURCE}, "evaluation": "LiveObjects",
        "duration": {"DuringNextUntapStep": ABILITY_CONTROLLER["args"]},
        "changes": [{"kind": "Rule", "args": {"UntapStep": {"players": ABILITY_CONTROLLER, "behavior": "Skip"}}}],
    }:
        return []
    return proposed_instances(source, None, [
        (f"mana-untap-{color}", "colored_output", {"color": color}) for color in colors
    ], section="mana_untap")


def pump_scry_instances(card, source):
    decoded = spell_operations(card)
    if decoded is None:
        return []
    targets, operations = decoded
    if one_fixed_target(targets) != CREATURE_TARGET or len(operations) != 2:
        return []
    continuous = operands(operations[0], "CreateContinuousEffect")
    scry = operands(operations[1], "Scry")
    if (continuous is None or scry is None
            or scry["players"] != ABILITY_CONTROLLER or literal(scry["amount"]) != 1
            or continuous["source"] != SOURCE or continuous["affected"] != {"Objects": ONE_TARGET}
            or continuous["evaluation"] != "Snapshot" or continuous["duration"] != "EndOfTurn"
            or len(continuous["changes"]) != 2):
        return []
    pump = operands(continuous["changes"][0], "Pump")
    grant = operands(continuous["changes"][1], "GrantKeyword")
    if pump is None or grant is None or set(grant) != {"kind"}:
        return []
    keyword = {"FirstStrike": "first_strike", "Flying": "flying", "Haste": "haste",
               "Menace": "menace", "Trample": "trample", "Vigilance": "vigilance"}.get(grant["kind"])
    power, toughness = literal(pump["power"]), literal(pump["toughness"])
    pool = mana_pool(card["characteristics"]["mana_cost"], choose_hybrid_color=True)
    if keyword is None or power is None or toughness is None or toughness < -18 or pool is None:
        return []
    return proposed_instances(source, pool, [
        ("target-pump-keyword-scry", "target_pump_keyword_scry",
         {"power_change": power, "toughness_change": toughness, "keyword": keyword}),
    ])


def delayed_upkeep_draw_instances(card, source):
    decoded = spell_operations(card)
    if decoded is None or card["characteristics"]["card_types"] != ["Instant"]:
        return []
    targets, operations = decoded
    if one_fixed_target(targets) != CREATURE_TARGET or len(operations) != 2:
        return []
    continuous = operands(operations[0], "CreateContinuousEffect")
    schedule = operands(operations[1], "CreateDelayedTrigger")
    if (continuous is None or schedule is None
            or continuous["source"] != SOURCE or continuous["affected"] != {"Objects": ONE_TARGET}
            or continuous["evaluation"] != "Snapshot" or continuous["duration"] != "EndOfTurn"
            or len(continuous["changes"]) != 1
            or schedule["event"] != {"Turn": {"point": "UpkeepBegins", "players": {"kind": "All"}}}
            or schedule["start"] != "NextTurn" or schedule["expires"] is not None
            or schedule["intervening_if"] is not None):
        return []
    grant = operands(continuous["changes"][0], "GrantKeyword")
    instructions = schedule["body"]["instructions"]
    if grant is None or set(grant) != {"kind"} or len(instructions) != 1:
        return []
    draw = operands((operands(instructions[0], "Effect") or {}).get("operation"), "Draw")
    if draw is None or draw["players"] != ABILITY_CONTROLLER or literal(draw["amount"]) != 1:
        return []
    keyword = {"FirstStrike": "first_strike", "Flying": "flying"}.get(grant["kind"])
    pool = mana_pool(card["characteristics"]["mana_cost"])
    if keyword is None or pool is None:
        return []
    return proposed_instances(source, pool, [
        ("target-keyword-next-upkeep-draw", "target_keyword_next_upkeep_draw", {"keyword": keyword}),
    ], section="turn")


def source_sacrifice_reanimation_instances(card, source):
    if "Creature" not in card["characteristics"]["card_types"]:
        return []
    creature_in_graveyard = {
        "kind": {"Object": {"kind": "Card", "zones": ["Graveyard"]}},
        "filter": {"kind": "AllOf", "args": [
            CREATURE_TARGET["filter"],
            {"kind": "InZone", "args": {"Players": {
                "players": ABILITY_CONTROLLER, "zone": "Graveyard",
            }}},
        ]},
    }
    destination = {"Battlefield": {
        "controller": {"Player": ABILITY_CONTROLLER["args"]},
        "arrival": {"controller": None, "counters": [], "states": [], "tapped": False},
    }}
    proposals = []
    for position, node in enumerate(printed_abilities(card, source["oracle_text"]), 1):
        ability = operands(node, "Activated")
        if (ability is None or ability["origin"] != "Ordinary"
                or ability["announcement"]["modes"] is not None
                or one_fixed_target(ability["announcement"]["targets"]) != creature_in_graveyard):
            continue
        limits = ability["limits"]
        if type(limits["sorcery"]) is not bool or limits != {
            **ordinary_activation_limits(), "sorcery": limits["sorcery"],
        }:
            continue
        instructions = ability["body"]["instructions"]
        effect = operands(instructions[0], "Effect") if len(instructions) == 1 else None
        if effect is None or operands(effect["operation"], "Move") != {
            "objects": ONE_TARGET, "destination": destination, "qualifiers": [],
        }:
            continue
        parts = ability["cost"]["parts"]
        if not parts or parts[-1] != {"Sacrifice": {"choose": None, "objects": ONE_SOURCE}}:
            continue
        prefix = parts[:-1]
        symbols = []
        life = 0
        if prefix and isinstance(prefix[0], dict) and "Mana" in prefix[0]:
            symbols = prefix[0]["Mana"]
            prefix = prefix[1:]
        if prefix and prefix[0] == "TapSymbol":
            prefix = prefix[1:]
        if len(prefix) == 1 and isinstance(prefix[0], dict) and "Life" in prefix[0]:
            life = literal(prefix[0]["Life"])
            prefix = []
        pool = mana_pool(symbols)
        if prefix or pool is None or life is None or not 0 <= life < 20:
            continue
        proposals.extend(proposed_instances(source, pool, [
            (f"source-sacrifice-reanimation-{position}", "source_sacrifice_reanimation",
             {"activation": position, "life_after": 20 - life}),
        ]))
    return proposals


def entry_support_instances(card, source):
    if card["characteristics"]["card_types"] != ["Creature"]:
        return []
    pool = mana_pool(card["characteristics"]["mana_cost"])
    if pool is None:
        return []
    other_creature = {"kind": "Not", "args": {"kind": "SameObject", "args": SOURCE}}
    proposals = []
    for slot, node in enumerate(card["abilities"]):
        ability = operands(without_presentation(node), "Triggered")
        if (ability is None or ability["event"] != SOURCE_ENTRY_EVENT
                or ability["intervening_if"] is not None
                or ability["limits"] != {"per_turn": None, "total": None}
                or ability["announcement"]["modes"] is not None):
            continue
        targets = ability["announcement"]["targets"]
        if len(targets) != 1:
            continue
        maximum = literal(targets[0]["count"].get("UpTo")) if isinstance(targets[0]["count"], dict) else None
        if maximum is None or maximum < 2:
            continue
        target = one_target_slot(targets, {"UpTo": {"kind": "Constant", "args": maximum}})
        if target is None or target["kind"] != TARGET_PERMANENT:
            continue
        parts = operands(target["filter"], "AllOf")
        if (parts is None or len(parts) != 2
                or CREATURE_TARGET["filter"] not in parts or other_creature not in parts):
            continue
        instructions = ability["body"]["instructions"]
        effect = operands(instructions[0], "Effect") if len(instructions) == 1 else None
        if effect is None or operands(effect["operation"], "PutCounters") != {
            "placements": [{
                "amount": {"kind": "Constant", "args": 1}, "kind": {"PowerToughness": [1, 1]},
                "recipients": {"kind": "Objects", "args": {"kind": "Targets", "args": 0}},
                "selection": None,
            }],
        }:
            continue
        proposals.append((f"entry-support-{slot + 1}", "entry_selected_creatures", {}))
    return proposed_instances(source, pool, proposals, section="support")


def counter_base_mana_instances(card, source):
    """Bind one fixed unit plus one unit of the same kind for each paid charge counter."""
    proposals = []
    for position, node in enumerate(printed_abilities(card, source["oracle_text"]), 1):
        ability = unannounced_activation(node, "Ordinary")
        if ability is None or ability["limits"]["once_each_turn"]:
            continue
        if ability["cost"]["parts"] != [
            "TapSymbol",
            {"RemoveCounters": {"removals": [{
                "amount": {"Count": "AnyNumber"}, "kind": {"Named": "ChargeCounter"},
                "player": ABILITY_CONTROLLER["args"],
                "recipients": {"kind": "Objects", "args": ONE_SOURCE}, "selection": None,
            }]}},
        ]:
            continue
        instructions = ability["body"]["instructions"]
        if len(instructions) != 2:
            continue
        mana = []
        for instruction in instructions:
            effect = operands(instruction, "Effect")
            action = operands(effect["operation"], "AddMana") if effect is not None else None
            if (action is None or action["players"] != ABILITY_CONTROLLER
                    or action["restriction"] is not None):
                break
            mana.append(action["mana"])
        if len(mana) != 2:
            continue
        base = mana[0].get("Amount")
        if base is None or literal(base["amount"]) != 1 or base["color"].lower() not in MANA_KINDS[:-1]:
            continue
        if mana[1] != {"Repeat": {
            "amount": {"kind": "PaidCountersRemoved", "args": {"component": [1], "payment": "Activation"}},
            "choice": "Once", "production": mana[0],
        }}:
            continue
        for count in (0, 2):
            proposals.append((
                f"counter-base-mana-{position}-{count}", "counter_base_output",
                {"color": base["color"].lower(), "activation": position,
                 "spent": count, "output": count + 1, "remaining": 3 - count},
            ))
    return proposed_instances(source, None, proposals, section="mana")


def sacrifice_mana_combination_instances(card, source):
    forest = {"kind": "Zone", "args": {
        "scope": {"Shared": "Battlefield"}, "kind": "Permanent",
        "filter": {"kind": "Subtype", "args": "Forest"},
    }}
    payment = ["TapSymbol", {"Sacrifice": {
        "choose": {"Exactly": {"kind": "Constant", "args": 1}}, "objects": forest,
    }}]
    proposals = []
    for position, node in enumerate(printed_abilities(card, source["oracle_text"]), 1):
        decoded = activation_effect(node, "Ordinary")
        if decoded is None:
            continue
        parts, once, operation = decoded
        mana = operands(operation, "AddMana")
        if (parts != payment or once or mana is None
                or mana["players"] != ABILITY_CONTROLLER or mana["restriction"] is not None):
            continue
        repeat = mana["mana"].get("Repeat")
        if repeat is None or repeat["choice"] != "EachUnit":
            continue
        amount = literal(repeat["amount"])
        choices = repeat["production"].get("ChooseOne")
        if amount != 3 or choices is None or len(choices) != 2:
            continue
        units = [choice.get("Amount") for choice in choices]
        if any(unit is None or literal(unit["amount"]) != 1
               or unit["color"].lower() not in MANA_KINDS[:-1] for unit in units):
            continue
        first, second = [unit["color"].lower() for unit in units]
        if first == second:
            continue
        for mode in (2, amount):
            proposals.append((
                f"sacrifice-mana-combination-{position}-{mode}", "sacrifice_mana_combination",
                {"activation": position, "mode": mode,
                 "first": first, "first_count": amount + 1 - mode,
                 "second": second, "second_count": mode - 1,
                 "payment_one": json.dumps(MANA_CONSUMERS[first][0]),
                 "payment_two": json.dumps(MANA_CONSUMERS[first if amount + 1 - mode > 1 else second][0]),
                 "payment_three": json.dumps(MANA_CONSUMERS[second][0])},
            ))
    return proposed_instances(source, None, proposals, section="mana")


def behold_permanent_instances(card, source):
    characteristics = card["characteristics"]
    if characteristics["card_types"] != ["Creature"] or len(card["abilities"]) != 2:
        return []
    cast, later = map(without_presentation, card["abilities"])
    if later["kind"] == "Triggered":
        trigger = later["args"]
        instructions = trigger["body"]["instructions"]
        effect = operands(instructions[0], "Effect") if len(instructions) == 1 else None
        if (trigger["announcement"] != {"targets": [], "modes": None}
                or effect is None or effect["operation"]["kind"] not in
                ("CreateContinuousEffect", "CreateTokens")):
            return []
    elif later["kind"] != "Activated":
        return []
    additional = (operands(cast, "Casting") or {}).get("AdditionalCost")
    if additional is None or additional["optional"] or additional["repetition"] != "Once":
        return []
    parts = additional["cost"]["parts"]
    alternatives = parts[0].get("Choice") if len(parts) == 1 and isinstance(parts[0], dict) else None
    if alternatives is None or len(alternatives) != 2:
        return []
    witness, payment = [alternative["parts"] for alternative in alternatives]
    cost = witness[0].get("Behold") if len(witness) == 1 and isinstance(witness[0], dict) else None
    if cost is None or literal(cost["count"]) != 1:
        return []
    term = operands(cost["what"], "Term")
    if (term is None or term["family"] != "CardsInHand" or term["form"] != "IsCreatureType"
            or len(term["operands"]) != 1):
        return []
    subtype = operands(term["operands"][0], "Vocabulary")
    if subtype is None or subtype["family"] != "CreatureType":
        return []
    mana = payment[0].get("Mana") if len(payment) == 1 and isinstance(payment[0], dict) else None
    if mana is None or len(mana) != 1 or not isinstance(mana[0], dict) or set(mana[0]) != {"Generic"}:
        return []
    amount = mana[0]["Generic"]
    symbols = characteristics["mana_cost"]
    if type(amount) is not int or not 0 <= amount <= 65535 or not isinstance(symbols, list):
        return []
    pool = mana_pool(symbols)
    if pool is None:
        return []
    return proposed_instances(source, pool, [
        ("behold-payment-routes", "payment_routes", {"subtype": json.dumps(subtype["form"])}),
    ], section="behold")


def vanishing_entry_instances(card, source):
    characteristics = card["characteristics"]
    if characteristics["card_types"] != ["Creature"]:
        return []
    nodes = [without_presentation(node) for node in card["abilities"]]
    mechanics = [node for node in nodes if node["kind"] != "Keyword"]
    if len(mechanics) != 1:
        return []
    entry = operands(mechanics[0], "Mechanic")
    if entry is None or entry["mechanic"] != "VanishingEnters" or entry["cost"] is not None or entry["filter"] is not None:
        return []
    amount = literal(entry["amount"])
    symbols = characteristics["mana_cost"]
    if type(amount) is not int or not 1 <= amount <= 65535 or not isinstance(symbols, list):
        return []
    pool = mana_pool(symbols)
    if pool is None:
        return []
    return proposed_instances(source, pool, [
        ("vanishing-printed-entry", "printed_entry", {"amount": amount}),
    ], section="vanishing")


def soulbond_pump_instances(card, source):
    characteristics = card["characteristics"]
    if characteristics["card_types"] != ["Creature"] or len(card["abilities"]) != 2:
        return []
    bond, rule = map(without_presentation, card["abilities"])
    if operands(bond, "Mechanic") != {"mechanic": "Soulbond", "cost": None, "amount": None, "filter": None}:
        return []
    pair = operands(rule, "Conditional")
    self_ref = {"kind": "Source"}
    condition = {"kind": "ObjectMatches", "args": {
        "object": self_ref, "filter": {"kind": "State", "args": "Paired"},
    }}
    if pair is None or pair["condition"] != condition or pair["otherwise"] or len(pair["then"]) != 1:
        return []
    rule = operands(without_presentation(pair["then"][0]), "Static")
    if rule is None or rule["kind"] != "Ordinary" or len(rule["changes"]) != 1:
        return []
    objects = operands(rule["affected"].get("Objects"), "Zone")
    if objects is None or objects["kind"] != "Permanent" or objects["scope"] != {"Shared": "Battlefield"}:
        return []
    members = operands(objects["filter"], "AnyOf")
    source_member = {"kind": "SameObject", "args": self_ref}
    partner_member = {"kind": "SameObject", "args": {"kind": "PairedWith", "args": self_ref}}
    if members not in ([source_member, partner_member], [partner_member, source_member]):
        return []
    pump = operands(rule["changes"][0], "Pump")
    stats = characteristics["power_toughness"]
    if pump is None or not isinstance(stats, list) or len(stats) != 2 or any(type(value) is not int for value in stats):
        return []
    power, toughness = literal(pump["power"]), literal(pump["toughness"])
    pool = mana_pool(characteristics["mana_cost"])
    if (pool is None or power is None or toughness is None
            or min(stats[1], stats[1] + toughness, 3 + toughness) <= 0):
        return []
    return proposed_instances(source, pool, [
        ("soulbond-printed-pump", "soulbond_printed_pump",
         {"subject_power": stats[0] + power, "subject_toughness": stats[1] + toughness,
          "partner_power": 2 + power, "partner_toughness": 3 + toughness}),
    ])


def transmute_value_instances(card, source):
    printed_cost = card["characteristics"]["mana_cost"]
    if printed_cost is None:
        printed_cost = []
    if mana_pool(printed_cost) is None:
        return []
    value = sum(symbol.get("Generic", 1) for symbol in printed_cost)
    if not 0 <= value < 65535:
        return []
    instances = []
    for position, node in enumerate(printed_abilities(card, source["oracle_text"]), 1):
        ability = operands(node, "Mechanic")
        if (ability is None or ability["mechanic"] != "Transmute"
                or ability["amount"] is not None or ability["filter"] is not None
                or ability["cost"] is None):
            continue
        parts = ability["cost"]["parts"]
        mana = parts[0].get("Mana") if len(parts) == 1 and isinstance(parts[0], dict) else None
        pool = mana_pool(mana)
        if pool is not None:
            instances.extend(proposed_instances(source, pool, [
                (f"transmute-printed-value-{position}", "transmute_printed_value",
                 {"value": value, "decoy_value": value + 1, "printed": position}),
            ]))
    return instances


def mana_replacement_subtype_instances(card, source):
    """Bind two basic land subtypes whose replacement mana colors differ."""
    event = {"ProduceMana": {"by": None, "sources": {"kind": "Any"}}}
    proposals = []
    for position, node in enumerate(printed_abilities(card, source["oracle_text"]), 1):
        replacement = operands(node, "Replacement")
        if replacement is None or replacement["active"] != "Battlefield" or replacement["event"] != event:
            continue
        instructions = replacement["body"]["instructions"]
        if len(instructions) != 1 or (effect := operands(instructions[0], "Effect")) is None:
            continue
        mutation = operands(effect["operation"], "ModifyEvent")
        match mutation:
            case {"change": {"ReplaceManaChoices": [_, _, *_] as choices}}:
                pass
            case _:
                continue
        mapped = {}
        for choice in choices:
            subtype = operands(choice["sources"], "Subtype")
            color = choice["color"].lower()
            if (subtype not in ("Plains", "Island", "Swamp", "Mountain", "Forest")
                    or subtype in mapped or color not in MANA_KINDS[:-1]):
                break
            mapped[subtype] = color
        if len(mapped) != len(choices):
            continue
        first_type, first = next(iter(mapped.items()))
        second = next(((subtype, color) for subtype, color in mapped.items() if color != first), None)
        if second is not None:
            second_type, second_color = second
            proposals.append((
                f"mana-replacement-matching-subtypes-{position}", "mana_replacement_matching_subtypes",
                {"first_type": first_type.lower(), "second_type": second_type.lower(),
                 "first": first, "second": second_color},
            ))
    return proposed_instances(source, None, proposals, section="mana")


def artifact_creature_profile_bindings(changes):
    stats, subtypes, keywords, types = None, [], [], []
    for node in changes:
        parts = operands(node, "Copiable")
        if parts is None:
            return None
        for part in parts:
            match part:
                case {"kind": "SetBasePowerToughness", "args": args} if stats is None:
                    stats = literal(args["power"]), literal(args["toughness"])
                case {"kind": "AddCardType", "args": kind}:
                    types.append(kind)
                case {"kind": "GrantKeyword", "args": keyword}:
                    kind = keyword_leaf(keyword)["kind"]
                    if kind not in ("Flying", "Defender") or kind in keywords:
                        return None
                    keywords.append(kind)
                case {"kind": "CreatureTypes", "args": {"mode": "Add", "types": {"Listed": [subtype]}}} if not subtypes:
                    subtypes.append(subtype)
                case _:
                    return None
    if stats is None or None in stats or sorted(types) != ["Artifact", "Creature"]:
        return None
    return stats, subtypes


def entry_characteristic_profile_instances(card, source):
    """Bind each copiable option of an artifact creature's own entry replacement."""
    characteristics = card["characteristics"]
    if (sorted(characteristics["card_types"]) != ["Artifact", "Creature"]
            or len(card["abilities"]) != 1):
        return []
    pool = mana_pool(characteristics["mana_cost"])
    if pool is None:
        return []
    replacement = operands(without_presentation(card["abilities"][0]), "Replacement")
    if (replacement is None or replacement["active"] != "SourceEntering"
            or replacement["event"] != {"Enter": {"objects": {"kind": "SameObject", "args": SOURCE}}}):
        return []
    instructions = replacement["body"]["instructions"]
    if len(instructions) != 1 or (effect := operands(instructions[0], "Effect")) is None:
        return []
    match operands(effect["operation"], "ModifyEvent"):
        case {"change": {"Entry": {"ChooseChanges": options}}} if 2 <= len(options) <= 16:
            pass
        case _:
            return []
    proposals = []
    for choice, changes in enumerate(options, 1):
        profile = artifact_creature_profile_bindings(changes)
        if profile is None:
            return []
        (power, toughness), added = profile
        subtypes = sorted(set(characteristics["subtypes"]) | set(added))
        proposals.append((
            f"entry-characteristic-profile-{choice}", "entry_characteristic_selected_profile",
            {"choice": choice, "power": power, "toughness": toughness,
             "subtypes": template.render(template.Items(tuple(subtypes)))},
        ))
    return proposed_instances(source, pool, proposals)


def draw_cancellation(node):
    effect = operands(node, "Effect")
    return effect is not None and operands(effect["operation"], "ModifyEvent") == {"change": "Cancel"}


def draw_replacement_branch(program):
    instructions = program["instructions"]
    if instructions and draw_cancellation(instructions[0]):
        instructions = instructions[1:]
    return operands(instructions[0], "Effect") if len(instructions) == 1 else None


def revealed_draw_payment_instances(card, source):
    """Bind the exact life cost and both outcomes of a public draw payment."""
    subject = {"kind": "EventSubject"}
    drawer = {"kind": "One", "args": subject}
    one = {"kind": "Constant", "args": 1}
    top = {"kind": "Take", "args": {"count": one, "from": "Top", "objects": {
        "kind": "Zone", "args": {"kind": "Card", "filter": {"kind": "Any"},
                                 "scope": {"Players": {"players": drawer, "zone": "Library"}}},
    }}}
    payer = {"kind": "FirstWilling", "args": {"kind": "OthersThan", "args": subject}}
    event = {"Player": {"event": "Draw", "players": {"kind": "All"}}}
    proposals = []
    for position, node in enumerate(printed_abilities(card, source["oracle_text"]), 1):
        replacement = operands(node, "Replacement")
        if replacement is None or replacement["active"] != "Battlefield" or replacement["event"] != event:
            continue
        instructions = replacement["body"]["instructions"]
        if len(instructions) != 4 or not draw_cancellation(instructions[0]):
            continue
        reveal = operands(instructions[1], "Effect")
        payment = operands(instructions[2], "Effect")
        branches = operands(instructions[3], "If")
        if (reveal is None or operands(reveal["operation"], "Reveal") != {"objects": top}
                or payment is None or branches is None
                or operands(branches["condition"], "PaymentChosen") != payment["result"]):
            continue
        cost = operands(payment["operation"], "PayCost")
        if cost is None or cost["player"] != payer or not cost["optional"]:
            continue
        match cost["cost"]["parts"]:
            case [{"Life": amount}] if (life := literal(amount)) is not None and 0 < life <= 2**32 - 1:
                pass
            case _:
                continue
        paid = draw_replacement_branch(branches["then"])
        declined = draw_replacement_branch(branches["otherwise"])
        if paid is None or declined is None:
            continue
        move = operands(paid["operation"], "Move")
        if (move is None or move["objects"] not in (top, {"kind": "Observed", "args": reveal["result"]})
                or move["destination"] != {"OwnersGraveyard": {"counters": [], "states": []}}
                or move["qualifiers"]
                or operands(declined["operation"], "Draw") != {"amount": one, "players": drawer}):
            continue
        starting = max(20, life + 1)
        for outcome, accept, destination, remaining in (
            ("paid", "true", "graveyard", starting - life),
            ("declined", "false", "hand", starting),
        ):
            proposals.append((
                f"revealed-draw-payment-{position}-{outcome}", "revealed_draw_payment_outcome",
                {"starting_life": starting, "last_life": remaining, "accept": accept,
                 "destination": destination},
            ))
    return proposed_instances(source, None, proposals, section="turn")


def citations():
    found = defaultdict(list)
    for collection in sorted(SUPPORT.glob("*/collection.json")):
        for card in card_support.load_records(root=collection.parent / "cards"):
            if card["verification_status"] != "verified":
                continue
            for instance in card.get("instances", []):
                if instance["template"] in TEMPLATES:
                    found[card["oracle_id"]].append((collection.parent.name, instance))
    return found


def compare(export, include_destruction=False, include_owner_hand=False,
            include_token_creation=False, include_aura=False, include_ordered_spells=False,
            include_flashback=False, include_anthem=False, include_landwalk=False,
            include_search_and_payment=False, include_mana_damage=False, include_suspend=False,
            include_attack_pump=False, include_entry_counter=False, include_typecycling=False,
            include_surveil=False, include_explore=False, include_prevention=False,
            include_modal=False, include_sacrifice_damage=False, include_divided_damage=False,
            include_threshold_pump=False, include_upkeep_sacrifice=False, include_temporary_exile=False,
            include_entry_spell_return=False, include_attachment_return=False, include_entry_tapped=False,
            include_conditional_entry_counters=False, include_chosen_entry_mana=False,
            include_chosen_aura_protection=False, include_stored_number=False,
            include_controller_creature_count=False, include_mana_untap=False,
            include_pump_scry=False, include_delayed_upkeep_draw=False,
            include_source_sacrifice_reanimation=False, include_entry_support=False,
            include_counter_base_mana=False, include_sacrifice_mana_combination=False,
            include_graveyard_keyword_copy=False, include_flying_protection=False,
            include_ingest=False, include_damage_death_rider=False,
            include_sacrifice_land_destruction=False, include_activated_mill=False,
            include_activated_tap_type_union=False, include_activated_coin_flip_pump=False,
            include_attached_fixed_land_type=False, include_entry_tap_stun=False,
            include_subtype_entry_counter=False, include_land_entry_life=False,
            include_library_top_land=False, include_library_reorder=False,
            include_exile_type_union=False, include_combat_damage_draw=False,
            include_sacrifice_toughness_life=False, include_bounded_recruitment=False,
            include_instant_sorcery_discount=False, include_morph_cost_increase=False,
            include_target_base_stats=False, include_combat_rules=False, include_afterlife=False,
            include_reinforce_fabricate=False, include_bestow=False, include_dredge_enlist=False,
            include_ordinal_triggers=False, include_death_keywords=False, include_cast_payments=False,
            include_graveyard_counters=False, include_forecast=False, include_end_step_absence=False,
            include_relative_blockers=False, include_bounded_spells=False,
            include_permanent_returns=False, include_activation_caps=False, include_source_control=False,
            include_attached_damage_control=False, include_delayed_combat_destroy=False,
            include_delayed_sacrifice_token=False, include_per_object_activation=False,
            include_delayed_opponent_control=False, include_declined_upkeep_sacrifice=False,
            include_mandatory_creature_sacrifice=False, include_upkeep_transform=False,
            include_saga_transform=False, include_leveler_prototype=False, include_meld=False,
            include_mutate=False, include_overload=False, include_licid=False,
            include_chosen_source_type=False, include_damage_observers=False,
            include_counter_observers=False, include_source_pump_damage=False,
            include_upkeep_damage_tap=False, include_entry_casting_colors=False,
            include_mana_replacement_subtypes=False, include_entry_characteristic_profiles=False,
            include_revealed_draw_payment=False, include_behold=False, include_vanishing_entry=False,
            include_soulbond_pump=False, include_transmute_value=False,
            include_depletion_land=False, include_other_creature_entry_life=False,
            include_global_land_mana=False, include_target_count_division=False, include_firebending=False,
            include_parley=False, include_magecraft_counter=False, include_clash_entry=False,
            include_controller_turn_discard=False, include_separate_pumps=False,
            include_destruction_value=False, include_least_power_destruction=False,
            include_reciprocal_power_damage=False, include_opponent_land_mana=False,
            include_library_manifest=False, include_restricted_x_mana=False, include_aura_entry_tap=False,
            include_aura_ability_loss=False):
    instances = citations()
    include_candidates = any((include_destruction, include_owner_hand, include_token_creation,
                              include_aura, include_ordered_spells, include_flashback,
                              include_anthem, include_landwalk, include_search_and_payment,
                              include_mana_damage, include_suspend, include_attack_pump,
                              include_entry_counter, include_typecycling, include_surveil,
                              include_explore, include_prevention, include_modal,
                              include_sacrifice_damage, include_divided_damage, include_threshold_pump,
                              include_upkeep_sacrifice, include_temporary_exile, include_entry_spell_return,
                              include_attachment_return, include_entry_tapped, include_conditional_entry_counters,
                              include_chosen_entry_mana, include_chosen_aura_protection,
                              include_stored_number, include_controller_creature_count,
                              include_mana_untap, include_pump_scry, include_delayed_upkeep_draw,
                              include_source_sacrifice_reanimation, include_entry_support,
                              include_counter_base_mana, include_sacrifice_mana_combination,
                              include_graveyard_keyword_copy, include_flying_protection, include_ingest,
                              include_damage_death_rider, include_sacrifice_land_destruction,
                              include_activated_mill, include_activated_tap_type_union,
                              include_activated_coin_flip_pump, include_attached_fixed_land_type,
                              include_entry_tap_stun, include_subtype_entry_counter,
                              include_land_entry_life, include_library_top_land, include_library_reorder,
                              include_exile_type_union, include_combat_damage_draw,
                              include_sacrifice_toughness_life, include_bounded_recruitment,
                              include_instant_sorcery_discount, include_morph_cost_increase,
                              include_target_base_stats, include_combat_rules, include_afterlife,
                              include_reinforce_fabricate, include_bestow, include_dredge_enlist,
                              include_ordinal_triggers, include_death_keywords, include_cast_payments,
                              include_graveyard_counters, include_forecast, include_end_step_absence,
                              include_relative_blockers, include_bounded_spells,
                              include_permanent_returns, include_activation_caps, include_source_control,
                              include_attached_damage_control, include_delayed_combat_destroy,
                              include_delayed_sacrifice_token, include_per_object_activation,
                              include_delayed_opponent_control, include_declined_upkeep_sacrifice,
                              include_mandatory_creature_sacrifice, include_licid,
                              include_chosen_source_type, include_damage_observers,
                              include_counter_observers, include_source_pump_damage, include_upkeep_damage_tap,
                              include_entry_casting_colors, include_mana_replacement_subtypes,
                              include_entry_characteristic_profiles, include_revealed_draw_payment,
                              include_behold, include_vanishing_entry, include_soulbond_pump,
                              include_transmute_value, include_depletion_land, include_other_creature_entry_life,
                              include_global_land_mana, include_target_count_division, include_firebending,
                              include_parley, include_magecraft_counter, include_clash_entry,
                              include_controller_turn_discard, include_separate_pumps,
                              include_destruction_value, include_least_power_destruction,
                              include_reciprocal_power_damage, include_opponent_land_mana,
                              include_library_manifest, include_restricted_x_mana, include_aura_entry_tap,
                              include_aura_ability_loss))
    sources = {row["oracle_id"]: row for row in json_lines(SOURCES)
               if include_candidates or include_upkeep_transform or include_saga_transform
               or (include_leveler_prototype and row["layout"] in {"leveler", "prototype"})
               or (include_meld and row["layout"] == "meld")
               or (include_mutate and row["layout"] == "mutate")
               or (include_overload and "Overload" in row["keywords"])
               or row["oracle_id"] in instances}
    pending = set(instances)
    matched = defaultdict(list)
    destruction = defaultdict(list)
    owner_hand = defaultdict(list)
    token_creation = defaultdict(list)
    auras = defaultdict(list)
    ordered_spells = defaultdict(list)
    flashback = defaultdict(list)
    anthems = defaultdict(list)
    landwalk = defaultdict(list)
    activated_landwalk_damage = defaultdict(list)
    searches = defaultdict(list)
    payments = defaultdict(list)
    mana_damage = defaultdict(list)
    suspend = defaultdict(list)
    graveyard_keyword_copy = defaultdict(list)
    flying_protection = defaultdict(list)
    ingest = defaultdict(list)
    damage_death_rider = defaultdict(list)
    damage_observers = defaultdict(list)
    poison_observers = defaultdict(list)
    counter_histories = defaultdict(list)
    sacrifice_land_destruction = defaultdict(list)
    activated_mill = defaultdict(list)
    activated_tap_type_union = defaultdict(list)
    activated_coin_flip_pump = defaultdict(list)
    source_pump_damage = defaultdict(list)
    upkeep_damage_tap = defaultdict(list)
    entry_casting_colors = defaultdict(list)
    attached_fixed_land_type = defaultdict(list)
    entry_tap_stun = defaultdict(list)
    subtype_entry_counter = defaultdict(list)
    land_entry_life = defaultdict(list)
    library_top_land = defaultdict(list)
    library_reorder = defaultdict(list)
    exile_type_union = defaultdict(list)
    combat_damage_draw = defaultdict(list)
    defending_player_draw = defaultdict(list)
    depletion_lands = defaultdict(list)
    other_creature_entry_life = defaultdict(list)
    global_land_mana = defaultdict(list)
    target_count_division = defaultdict(list)
    firebending = defaultdict(list)
    parley = defaultdict(list)
    clash_entries = defaultdict(list)
    controller_turn_discards = defaultdict(list)
    separate_pumps = defaultdict(list)
    destruction_values = defaultdict(list)
    least_power_destructions = defaultdict(list)
    reciprocal_power_damage = defaultdict(list)
    opponent_land_mana = defaultdict(list)
    library_manifests = defaultdict(list)
    restricted_x_mana = defaultdict(list)
    aura_entry_taps = defaultdict(list)
    aura_ability_losses = defaultdict(list)
    magecraft_counters = defaultdict(list)
    sacrifice_toughness_life = defaultdict(list)
    bounded_recruitment = defaultdict(list)
    instant_sorcery_discount = defaultdict(list)
    morph_cost_increase = defaultdict(list)
    target_base_stats = defaultdict(list)
    block_capacity = defaultdict(list)
    provokes = defaultdict(list)
    assign_as_unblocked = defaultdict(list)
    afterlife = defaultdict(list)
    reinforce = defaultdict(list)
    fabricate = defaultdict(list)
    bestow = defaultdict(list)
    dredge = defaultdict(list)
    enlist = defaultdict(list)
    valiant_counters = defaultdict(list)
    death_keywords = defaultdict(list)
    cast_payments = defaultdict(list)
    graveyard_counters = defaultdict(list)
    forecast = defaultdict(list)
    end_step_absence = defaultdict(list)
    relative_blockers = defaultdict(list)
    bounded_spells = defaultdict(list)
    permanent_returns = defaultdict(list)
    activation_caps = defaultdict(list)
    source_control = defaultdict(list)
    attached_damage_control = defaultdict(list)
    delayed_combat_destroy = defaultdict(list)
    delayed_sacrifice_token = defaultdict(list)
    per_object_activation = defaultdict(list)
    delayed_opponent_control = defaultdict(list)
    declined_upkeep_sacrifice = defaultdict(list)
    mandatory_creature_sacrifice = defaultdict(list)
    transform_readings = defaultdict(list)
    levelers = defaultdict(list)
    prototypes = defaultdict(list)
    meld_cards = {}
    mutates = defaultdict(list)
    overloads = defaultdict(list)
    licids = defaultdict(list)
    chosen_source_types = defaultdict(list)
    attack_pump = defaultdict(list)
    entry_counters = defaultdict(list)
    typecycling = defaultdict(list)
    surveil = defaultdict(list)
    explore = defaultdict(list)
    prevention = defaultdict(list)
    modal = defaultdict(list)
    sacrifice_damage = defaultdict(list)
    divided_damage = defaultdict(list)
    threshold_pump = defaultdict(list)
    upkeep_sacrifice = defaultdict(list)
    temporary_exile = defaultdict(list)
    entry_spell_return = defaultdict(list)
    attachment_return = defaultdict(list)
    entry_tapped = defaultdict(list)
    history_entry_counters = defaultdict(list)
    adamant_entry_counters = defaultdict(list)
    chosen_entry_mana = defaultdict(list)
    chosen_aura_protection = defaultdict(list)
    stored_number = defaultdict(list)
    controller_creature_count = defaultdict(list)
    mana_untap = defaultdict(list)
    pump_scry = defaultdict(list)
    delayed_upkeep_draw = defaultdict(list)
    source_sacrifice_reanimation = defaultdict(list)
    entry_support = defaultdict(list)
    counter_base_mana = defaultdict(list)
    sacrifice_mana_combination = defaultdict(list)
    mana_replacement_subtypes = defaultdict(list)
    entry_characteristic_profiles = defaultdict(list)
    revealed_draw_payment = defaultdict(list)
    behold = defaultdict(list)
    vanishing_entry = defaultdict(list)
    soulbond_pump = defaultdict(list)
    transmute_value = defaultdict(list)
    skipped = []
    for row in json_lines(export):
        identity = row["identity"]
        oracle_id = identity["provider_id"]
        source = sources.get(oracle_id)
        if source is None:
            continue
        if (include_upkeep_transform or include_saga_transform) and source["layout"] == "transform":
            if row["schema_version"] not in SUPPORTED_SCHEMAS:
                raise ValueError(f"unsupported schema on {oracle_id}: {row['schema_version']}")
            face = transform_face(row, source)
            transform_readings[oracle_id].append((identity["face_index"], identity["record_index"], face))
        if ((include_leveler_prototype and source["layout"] in {"leveler", "prototype"})
                or (include_meld and source["layout"] == "meld")
                or (include_mutate and source["layout"] == "mutate")) and (card := single_layout_face(row, source)) is not None:
            if row["schema_version"] not in SUPPORTED_SCHEMAS:
                raise ValueError(f"unsupported schema on {oracle_id}: {row['schema_version']}")
            set_code = source["set"].upper()
            if source["layout"] == "leveler":
                levelers[set_code].extend(leveler_band_instances(card, source))
            elif source["layout"] == "prototype":
                prototypes[set_code].extend(prototype_stack_instances(card, source))
            elif source["layout"] == "mutate":
                mutates[set_code].extend(mutate_instances(card, source))
            else:
                meld_cards[source["name"]] = (source, card)
        if (include_overload and "Overload" in source["keywords"]
                and (card := single_layout_face(row, source)) is not None):
            if row["schema_version"] not in SUPPORTED_SCHEMAS:
                raise ValueError(f"unsupported schema on {oracle_id}: {row['schema_version']}")
            overloads[source["set"].upper()].extend(overload_instances(card, source))
        if identity["face_index"] != 0 or (not include_candidates and oracle_id not in pending):
            continue
        if row["schema_version"] not in SUPPORTED_SCHEMAS:
            raise ValueError(f"unsupported schema on {oracle_id}: {row['schema_version']}")
        if oracle_id in pending:
            pending.remove(oracle_id)
        if source["card_faces"] or row["source"]["oracle_text"] != source["oracle_text"]:
            skipped.extend(refusal(instances.get(oracle_id, []), "source differs or has multiple faces"))
        elif row["status"] != "unique":
            skipped.extend(refusal(instances.get(oracle_id, []), row["status"]))
        else:
            card = row["readings"][0]["card"]
            if include_candidates and identity["layout"] == "normal":
                set_code = source["set"].upper()
                if include_clash_entry:
                    clash_entries[set_code].extend(clash_entry_instances(card, source))
                if include_controller_turn_discard:
                    controller_turn_discards[set_code].extend(controller_turn_discard_instances(card, source))
                if include_least_power_destruction:
                    least_power_destructions[set_code].extend(least_power_destruction_instances(card, source))
                if include_reciprocal_power_damage:
                    reciprocal_power_damage[set_code].extend(reciprocal_power_damage_instances(card, source))
                if include_opponent_land_mana:
                    opponent_land_mana[set_code].extend(opponent_land_mana_instances(card, source))
                if include_library_manifest:
                    library_manifests[set_code].extend(library_manifest_instances(card, source))
                if include_restricted_x_mana:
                    restricted_x_mana[set_code].extend(restricted_x_mana_instances(card, source))
                if include_aura_entry_tap:
                    aura_entry_taps[set_code].extend(aura_entry_tap_instances(card, source))
                if include_aura_ability_loss:
                    aura_ability_losses[set_code].extend(aura_ability_loss_instances(card, source))
                if include_destruction_value:
                    destruction_values[set_code].extend(destruction_value_instances(card, source))
                if include_separate_pumps:
                    separate_pumps[set_code].extend(separate_pump_instances(card, source))
                if include_licid and (single := single_layout_face(row, source)) is not None:
                    licids[set_code].extend(licid_instances(single, source))
                if include_chosen_source_type:
                    chosen_source_types[set_code].extend(chosen_source_type_instances(card, source))
                if include_destruction:
                    destruction[set_code].extend(destruction_instances(card, source))
                if include_owner_hand:
                    owner_hand[set_code].extend(owner_hand_instances(card, source))
                if include_token_creation:
                    token_creation[set_code].extend(token_creation_instances(card, source))
                    token_creation[set_code].extend(entry_map_instances(card, source))
                if include_aura:
                    auras[set_code].extend(aura_instances(card, source))
                if include_ordered_spells:
                    ordered_spells[set_code].extend(ordered_spell_instances(card, source))
                if include_flashback:
                    flashback[set_code].extend(flashback_instances(card, source))
                if include_anthem:
                    anthems[set_code].extend(anthem_instances(card, source))
                    anthems[set_code].extend(counted_static_pump_instances(card, source))
                if include_landwalk:
                    landwalk[set_code].extend(landwalk_instances(card, source))
                    activated_landwalk_damage[set_code].extend(activated_landwalk_damage_instances(card, source))
                if include_search_and_payment:
                    searches[set_code].extend(basic_land_search_instances(card, source))
                    searches[set_code].extend(entry_basic_land_search_instances(card, source))
                    payments[set_code].extend(counter_payment_instances(card, source))
                    payments[set_code].extend(unblocked_sacrifice_discard_instances(card, source))
                if include_mana_damage:
                    mana_damage[set_code].extend(mana_damage_instances(card, source))
                if include_graveyard_keyword_copy:
                    graveyard_keyword_copy[set_code].extend(graveyard_keyword_copy_instances(card, source))
                if include_flying_protection:
                    flying_protection[set_code].extend(flying_protection_instances(card, source))
                if include_ingest:
                    ingest[set_code].extend(ingest_instances(card, source))
                if include_damage_death_rider:
                    damage_death_rider[set_code].extend(damage_death_rider_instances(card, source))
                if include_damage_observers:
                    damage_observers[set_code].extend(damage_observer_instances(card, source))
                    damage_observers[set_code].extend(damage_recipient_bounce_instances(card, source))
                if include_counter_observers:
                    for instance in counter_observer_instances(card, source):
                        group = poison_observers if instance["template"] in POISON_OBSERVER_TEMPLATES else counter_histories
                        group[set_code].append(instance)
                if include_sacrifice_land_destruction:
                    sacrifice_land_destruction[set_code].extend(sacrifice_land_destruction_instances(card, source))
                if include_activated_mill:
                    activated_mill[set_code].extend(activated_mill_instances(card, source))
                if include_activated_tap_type_union:
                    activated_tap_type_union[set_code].extend(activated_tap_type_union_instances(card, source))
                if include_activated_coin_flip_pump:
                    activated_coin_flip_pump[set_code].extend(activated_coin_flip_pump_instances(card, source))
                if include_source_pump_damage:
                    source_pump_damage[set_code].extend(source_pump_damage_instances(card, source))
                if include_upkeep_damage_tap:
                    upkeep_damage_tap[set_code].extend(upkeep_damage_tap_instances(card, source))
                if include_entry_casting_colors:
                    entry_casting_colors[set_code].extend(entry_casting_colors_instances(card, source))
                if include_attached_fixed_land_type:
                    attached_fixed_land_type[set_code].extend(attached_fixed_land_type_instances(card, source))
                if include_entry_tap_stun:
                    entry_tap_stun[set_code].extend(entry_tap_stun_instances(card, source))
                if include_subtype_entry_counter:
                    subtype_entry_counter[set_code].extend(subtype_entry_counter_instances(card, source))
                if include_land_entry_life:
                    land_entry_life[set_code].extend(land_entry_life_instances(card, source))
                if include_library_top_land:
                    library_top_land[set_code].extend(library_top_land_instances(card, source))
                if include_library_reorder:
                    library_reorder[set_code].extend(library_reorder_instances(card, source))
                if include_exile_type_union:
                    exile_type_union[set_code].extend(exile_type_union_instances(card, source))
                if include_combat_damage_draw:
                    combat_damage_draw[set_code].extend(combat_damage_draw_instances(card, source))
                    defending_player_draw[set_code].extend(defending_player_draw_instances(card, source))
                if include_parley:
                    parley[set_code].extend(parley_instances(card, source))
                if include_magecraft_counter:
                    magecraft_counters[set_code].extend(magecraft_counter_instances(card, source))
                if include_firebending:
                    firebending[set_code].extend(firebending_instances(card, source))
                if include_target_count_division:
                    target_count_division[set_code].extend(target_count_division_instances(card, source))
                if include_global_land_mana:
                    global_land_mana[set_code].extend(global_land_mana_instances(card, source))
                if include_other_creature_entry_life:
                    other_creature_entry_life[set_code].extend(other_creature_entry_life_instances(card, source))
                if include_depletion_land:
                    depletion_lands[set_code].extend(depletion_land_instances(card, source))
                if include_sacrifice_toughness_life:
                    sacrifice_toughness_life[set_code].extend(sacrifice_toughness_life_instances(card, source))
                if include_bounded_recruitment:
                    bounded_recruitment[set_code].extend(bounded_recruitment_instances(card, source))
                if include_instant_sorcery_discount:
                    instant_sorcery_discount[set_code].extend(instant_sorcery_discount_instances(card, source))
                if include_morph_cost_increase:
                    morph_cost_increase[set_code].extend(morph_cost_increase_instances(card, source))
                if include_target_base_stats:
                    target_base_stats[set_code].extend(target_base_stats_instances(card, source))
                if include_combat_rules:
                    block_capacity[set_code].extend(block_capacity_instances(card, source))
                    assign_as_unblocked[set_code].extend(assign_as_unblocked_instances(card, source))
                    provokes[set_code].extend(provoke_instances(card, source))
                if include_afterlife:
                    afterlife[set_code].extend(afterlife_instances(card, source))
                if include_reinforce_fabricate:
                    reinforce[set_code].extend(reinforce_instances(card, source))
                    fabricate[set_code].extend(fabricate_instances(card, source))
                if include_bestow:
                    bestow[set_code].extend(bestow_instances(card, source))
                if include_dredge_enlist:
                    dredge[set_code].extend(dredge_instances(card, source))
                    enlist[set_code].extend(enlist_instances(card, source))
                if include_ordinal_triggers:
                    valiant_counters[set_code].extend(valiant_counter_instances(card, source))
                if include_death_keywords:
                    death_keywords[set_code].extend(death_keyword_instances(card, source))
                if include_cast_payments:
                    cast_payments[set_code].extend(cast_payment_instances(card, source))
                if include_graveyard_counters:
                    graveyard_counters[set_code].extend(graveyard_counter_instances(card, source))
                if include_forecast:
                    forecast[set_code].extend(forecast_instances(card, source))
                if include_end_step_absence:
                    end_step_absence[set_code].extend(end_step_absence_instances(card, source))
                if include_relative_blockers:
                    relative_blockers[set_code].extend(relative_blocker_instances(card, source))
                if include_bounded_spells:
                    bounded_spells[set_code].extend(bounded_spell_instances(card, source))
                if include_permanent_returns:
                    permanent_returns[set_code].extend(permanent_return_instances(card, source))
                if include_activation_caps:
                    activation_caps[set_code].extend(activation_cap_instances(card, source))
                if include_source_control:
                    source_control[set_code].extend(source_control_instances(card, source))
                if include_attached_damage_control:
                    attached_damage_control[set_code].extend(attached_damage_control_instances(card, source))
                if include_delayed_combat_destroy:
                    delayed_combat_destroy[set_code].extend(delayed_combat_destroy_instances(card, source))
                if include_delayed_sacrifice_token:
                    delayed_sacrifice_token[set_code].extend(delayed_sacrifice_token_instances(card, source))
                if include_mandatory_creature_sacrifice:
                    mandatory_creature_sacrifice[set_code].extend(mandatory_creature_sacrifice_instances(card, source))
                if include_declined_upkeep_sacrifice:
                    declined_upkeep_sacrifice[set_code].extend(declined_upkeep_sacrifice_instances(card, source))
                if include_delayed_opponent_control:
                    delayed_opponent_control[set_code].extend(delayed_opponent_control_instances(card, source))
                if include_per_object_activation:
                    per_object_activation[set_code].extend(per_object_activation_instances(card, source))
                if include_suspend:
                    suspend[set_code].extend(suspend_instances(card, source))
                if include_attack_pump:
                    attack_pump[set_code].extend(attack_pump_instances(card, source))
                    attack_pump[set_code].extend(attack_subtype_pump_instances(card, source))
                if include_entry_counter:
                    entry_counters[set_code].extend(entry_counter_instances(card, source))
                if include_typecycling:
                    typecycling[set_code].extend(basic_landcycling_instances(card, source))
                if include_surveil:
                    surveil[set_code].extend(activated_surveil_instances(card, source))
                    surveil[set_code].extend(destruction_surveil_instances(card, source))
                if include_explore:
                    explore[set_code].extend(explore_instances(card, source))
                if include_prevention:
                    prevention[set_code].extend(prevention_instances(card, source))
                    prevention[set_code].extend(chosen_source_next_damage_instances(card, source))
                    prevention[set_code].extend(artifact_creature_shield_instances(card, source))
                    prevention[set_code].extend(half_prevention_instances(card, source))
                if include_modal:
                    modal[set_code].extend(modal_instances(card, source))
                if include_sacrifice_damage:
                    sacrifice_damage[set_code].extend(sacrifice_damage_instances(card, source))
                    sacrifice_damage[set_code].extend(activated_sacrifice_damage_instances(card, source))
                if include_divided_damage:
                    divided_damage[set_code].extend(divided_damage_instances(card, source))
                if include_threshold_pump:
                    threshold_pump[set_code].extend(threshold_pump_instances(card, source))
                if include_upkeep_sacrifice:
                    upkeep_sacrifice[set_code].extend(upkeep_sacrifice_instances(card, source))
                if include_temporary_exile:
                    temporary_exile[set_code].extend(temporary_exile_instances(card, source))
                if include_entry_spell_return:
                    entry_spell_return[set_code].extend(entry_spell_return_instances(card, source))
                if include_attachment_return:
                    attachment_return[set_code].extend(attachment_return_instances(card, source))
                if include_entry_tapped:
                    entry_tapped[set_code].extend(entry_tapped_instances(card, source))
                    entry_tapped[set_code].extend(life_entry_tapped_instances(card, source))
                if include_conditional_entry_counters:
                    for instance in conditional_entry_counter_instances(card, source):
                        group = adamant_entry_counters if instance["template"] in ADAMANT_ENTRY_COUNTER_TEMPLATES else history_entry_counters
                        group[set_code].append(instance)
                if include_chosen_entry_mana:
                    chosen_entry_mana[set_code].extend(chosen_entry_mana_instances(card, source))
                if include_chosen_aura_protection:
                    chosen_aura_protection[set_code].extend(chosen_aura_protection_instances(card, source))
                if include_stored_number:
                    stored_number[set_code].extend(stored_number_instances(card, source))
                if include_controller_creature_count:
                    controller_creature_count[set_code].extend(
                        controller_creature_count_instances(card, source, row["context"]))
                if include_mana_untap:
                    mana_untap[set_code].extend(mana_untap_instances(card, source))
                if include_pump_scry:
                    pump_scry[set_code].extend(pump_scry_instances(card, source))
                if include_delayed_upkeep_draw:
                    delayed_upkeep_draw[set_code].extend(delayed_upkeep_draw_instances(card, source))
                if include_source_sacrifice_reanimation:
                    source_sacrifice_reanimation[set_code].extend(
                        source_sacrifice_reanimation_instances(card, source))
                if include_entry_support:
                    entry_support[set_code].extend(entry_support_instances(card, source))
                if include_counter_base_mana:
                    counter_base_mana[set_code].extend(counter_base_mana_instances(card, source))
                if include_sacrifice_mana_combination:
                    sacrifice_mana_combination[set_code].extend(
                        sacrifice_mana_combination_instances(card, source))
                if include_mana_replacement_subtypes:
                    mana_replacement_subtypes[set_code].extend(
                        mana_replacement_subtype_instances(card, source))
                if include_entry_characteristic_profiles:
                    entry_characteristic_profiles[set_code].extend(
                        entry_characteristic_profile_instances(card, source))
                if include_revealed_draw_payment:
                    revealed_draw_payment[set_code].extend(revealed_draw_payment_instances(card, source))
                if include_behold:
                    behold[set_code].extend(behold_permanent_instances(card, source))
                if include_vanishing_entry:
                    vanishing_entry[set_code].extend(vanishing_entry_instances(card, source))
                if include_soulbond_pump:
                    soulbond_pump[set_code].extend(soulbond_pump_instances(card, source))
                if include_transmute_value:
                    transmute_value[set_code].extend(transmute_value_instances(card, source))
            for set_code, instance in instances.get(oracle_id, []):
                bindings = retained_bindings(card, instance["template"], source["oracle_text"])
                if bindings is None:
                    skipped.extend(refusal([(set_code, instance)], "outside the pilot operand shapes"))
                    continue
                if comparable(bindings) != comparable(instance["bindings"]):
                    raise ValueError(f"{instance['case_id']}: AST {bindings!r} differs from retained bindings")
                matched[set_code].append({
                    "id": instance["case_id"], "card": source["name"],
                    "template": instance["template"], "bindings": bindings,
                })
        if not pending and not include_candidates:
            break
    for oracle_id in sorted(pending):
        skipped.extend(refusal(instances[oracle_id], "face absent from export"))

    expand_instances(TEMPLATES, matched)
    report = {"instances": sorted_instances(matched), "skipped": sorted(skipped, key=lambda row: row["case_id"])}
    if include_destruction:
        expand_instances(DESTRUCTION_TEMPLATES, destruction)
        report["destruction_candidates"] = sorted_instances(destruction)
    if include_owner_hand:
        expand_instances(OWNER_HAND_TEMPLATES, owner_hand)
        report["owner_hand_candidates"] = sorted_instances(owner_hand)
    if include_token_creation:
        expand_instances(TOKEN_CREATION_TEMPLATES, token_creation)
        report["token_creation_candidates"] = sorted_instances(token_creation)
    if include_aura:
        expand_instances(AURA_TEMPLATES, auras)
        report["aura_candidates"] = sorted_instances(auras)
    if include_ordered_spells:
        expand_instances(ORDERED_SPELL_TEMPLATES, ordered_spells)
        report["ordered_spell_candidates"] = sorted_instances(ordered_spells)
    if include_flashback:
        expand_instances(FLASHBACK_TEMPLATES, flashback, FOUNDATION.parent / "02-casting")
        report["flashback_candidates"] = sorted_instances(flashback)
    if include_anthem:
        expand_instances(ANTHEM_TEMPLATES, anthems)
        report["anthem_candidates"] = sorted_instances(anthems)
    if include_landwalk:
        expand_instances(LANDWALK_TEMPLATES, landwalk, FOUNDATION.parent / "03-combat")
        report["landwalk_candidates"] = sorted_instances(landwalk)
        expand_instances(ACTIVATED_LANDWALK_DAMAGE_TEMPLATES, activated_landwalk_damage, FOUNDATION.parent / "03-combat")
        report["activated_landwalk_damage_candidates"] = sorted_instances(activated_landwalk_damage)
    if include_search_and_payment:
        expand_instances(SEARCH_TEMPLATES, searches)
        stack_payments = {
            code: [row for row in rows if row["template"] in PAYMENT_TEMPLATES]
            for code, rows in payments.items()
        }
        sacrifice_payments = {
            code: [row for row in rows if row["template"] in SACRIFICE_DISCARD_TEMPLATES]
            for code, rows in payments.items()
        }
        expand_instances(PAYMENT_TEMPLATES, stack_payments, FOUNDATION.parent / "06-stack")
        expand_instances(SACRIFICE_DISCARD_TEMPLATES, sacrifice_payments)
        report["search_candidates"] = sorted_instances(searches)
        report["payment_candidates"] = sorted_instances(payments)
    if include_mana_damage:
        expand_instances(MANA_TEMPLATES, mana_damage, FOUNDATION.parent / "04-mana")
        report["mana_damage_candidates"] = sorted_instances(mana_damage)
    if include_suspend:
        expand_instances(SUSPEND_TEMPLATES, suspend, FOUNDATION.parent / "02-casting")
        report["suspend_candidates"] = sorted_instances(suspend)
    if include_attack_pump:
        expand_instances(ATTACK_PUMP_TEMPLATES, attack_pump)
        report["attack_pump_candidates"] = sorted_instances(attack_pump)
    if include_entry_counter:
        expand_instances(ENTRY_COUNTER_TEMPLATES, entry_counters)
        report["entry_counter_candidates"] = sorted_instances(entry_counters)
    if include_typecycling:
        expand_instances(TYPECYCLING_TEMPLATES, typecycling)
        report["typecycling_candidates"] = sorted_instances(typecycling)
    if include_surveil:
        expand_instances(SURVEIL_TEMPLATES, surveil)
        report["surveil_candidates"] = sorted_instances(surveil)
    if include_explore:
        expand_instances(EXPLORE_TEMPLATES, explore)
        report["explore_candidates"] = sorted_instances(explore)
    if include_prevention:
        expand_instances(PREVENTION_TEMPLATES, prevention)
        report["prevention_candidates"] = sorted_instances(prevention)
    if include_modal:
        expand_instances(MODAL_TEMPLATES, modal)
        report["modal_candidates"] = sorted_instances(modal)
    if include_sacrifice_damage:
        expand_instances(SACRIFICE_DAMAGE_TEMPLATES, sacrifice_damage)
        report["sacrifice_damage_candidates"] = sorted_instances(sacrifice_damage)
    if include_divided_damage:
        expand_instances(DIVIDED_DAMAGE_TEMPLATES, divided_damage)
        report["divided_damage_candidates"] = sorted_instances(divided_damage)
    if include_threshold_pump:
        expand_instances(THRESHOLD_PUMP_TEMPLATES, threshold_pump)
        report["threshold_pump_candidates"] = sorted_instances(threshold_pump)
    if include_upkeep_sacrifice:
        expand_instances(UPKEEP_SACRIFICE_TEMPLATES, upkeep_sacrifice, FOUNDATION.parent / "07-turn")
        report["upkeep_sacrifice_candidates"] = sorted_instances(upkeep_sacrifice)
    if include_temporary_exile:
        expand_instances(TEMPORARY_EXILE_TEMPLATES, temporary_exile, FOUNDATION.parent / "temporary-exile")
        report["temporary_exile_candidates"] = sorted_instances(temporary_exile)
    if include_entry_spell_return:
        expand_instances(ENTRY_SPELL_RETURN_TEMPLATES, entry_spell_return, FOUNDATION.parent / "entry-spell-return")
        report["entry_spell_return_candidates"] = sorted_instances(entry_spell_return)
    if include_attachment_return:
        expand_instances(ATTACHMENT_RETURN_TEMPLATES, attachment_return)
        report["attachment_return_candidates"] = sorted_instances(attachment_return)
    if include_entry_tapped:
        tapped_templates = {case_id: filename for case_id, (filename, _) in ENTRY_TAPPED_TEMPLATES.items()}
        expand_instances(tapped_templates | LIFE_ENTRY_TAPPED_TEMPLATES, entry_tapped)
        report["entry_tapped_candidates"] = sorted_instances(entry_tapped)
    if include_conditional_entry_counters:
        expand_instances(HISTORY_ENTRY_COUNTER_TEMPLATES, history_entry_counters)
        expand_instances(ADAMANT_ENTRY_COUNTER_TEMPLATES, adamant_entry_counters, FOUNDATION.parent / "adamant")
        report["history_entry_counter_candidates"] = sorted_instances(history_entry_counters)
        report["adamant_entry_counter_candidates"] = sorted_instances(adamant_entry_counters)
    if include_chosen_entry_mana:
        expand_instances(CHOSEN_ENTRY_MANA_TEMPLATES, chosen_entry_mana, FOUNDATION.parent / "chosen-entry-mana")
        report["chosen_entry_mana_candidates"] = sorted_instances(chosen_entry_mana)
    if include_chosen_aura_protection:
        expand_instances(CHOSEN_AURA_PROTECTION_TEMPLATES, chosen_aura_protection, FOUNDATION.parent / "chosen-aura-protection")
        report["chosen_aura_protection_candidates"] = sorted_instances(chosen_aura_protection)
    if include_stored_number:
        expand_instances(STORED_NUMBER_TEMPLATES, stored_number, FOUNDATION.parent / "stored-number")
        report["stored_number_candidates"] = sorted_instances(stored_number)
    if include_controller_creature_count:
        expand_instances(CONTROLLER_CREATURE_COUNT_TEMPLATES, controller_creature_count,
                         FOUNDATION.parent / "characteristic-count")
        report["controller_creature_count_candidates"] = sorted_instances(controller_creature_count)
    if include_mana_untap:
        expand_instances(MANA_UNTAP_TEMPLATES, mana_untap, FOUNDATION.parent / "mana-untap")
        report["mana_untap_candidates"] = sorted_instances(mana_untap)
    if include_pump_scry:
        expand_instances(PUMP_SCRY_TEMPLATES, pump_scry)
        report["pump_scry_candidates"] = sorted_instances(pump_scry)
    if include_delayed_upkeep_draw:
        expand_instances(DELAYED_UPKEEP_DRAW_TEMPLATES, delayed_upkeep_draw, FOUNDATION.parent / "07-turn")
        report["delayed_upkeep_draw_candidates"] = sorted_instances(delayed_upkeep_draw)
    if include_source_sacrifice_reanimation:
        expand_instances(SOURCE_SACRIFICE_REANIMATION_TEMPLATES, source_sacrifice_reanimation)
        report["source_sacrifice_reanimation_candidates"] = sorted_instances(source_sacrifice_reanimation)
    if include_entry_support:
        expand_instances(ENTRY_SUPPORT_TEMPLATES, entry_support, FOUNDATION.parent / "support")
        report["entry_support_candidates"] = sorted_instances(entry_support)
    if include_counter_base_mana:
        expand_instances(COUNTER_BASE_MANA_TEMPLATES, counter_base_mana, FOUNDATION.parent / "04-mana")
        report["counter_base_mana_candidates"] = sorted_instances(counter_base_mana)
    if include_sacrifice_mana_combination:
        expand_instances(SACRIFICE_MANA_COMBINATION_TEMPLATES, sacrifice_mana_combination,
                         FOUNDATION.parent / "04-mana")
        report["sacrifice_mana_combination_candidates"] = sorted_instances(sacrifice_mana_combination)
    if include_mana_replacement_subtypes:
        expand_instances(MANA_REPLACEMENT_SUBTYPE_TEMPLATES, mana_replacement_subtypes,
                         FOUNDATION.parent / "04-mana")
        report["mana_replacement_subtype_candidates"] = sorted_instances(mana_replacement_subtypes)
    if include_entry_characteristic_profiles:
        expand_instances(ENTRY_CHARACTERISTIC_PROFILE_TEMPLATES, entry_characteristic_profiles)
        report["entry_characteristic_profile_candidates"] = sorted_instances(entry_characteristic_profiles)
    if include_revealed_draw_payment:
        expand_instances(REVEALED_DRAW_PAYMENT_TEMPLATES, revealed_draw_payment, FOUNDATION.parent / "07-turn")
        report["revealed_draw_payment_candidates"] = sorted_instances(revealed_draw_payment)
    if include_behold:
        expand_instances(BEHOLD_TEMPLATES, behold, FOUNDATION.parent / "behold")
        report["behold_candidates"] = sorted_instances(behold)
    if include_vanishing_entry:
        expand_instances(VANISHING_ENTRY_TEMPLATES, vanishing_entry, FOUNDATION.parent / "vanishing")
        report["vanishing_entry_candidates"] = sorted_instances(vanishing_entry)
    if include_soulbond_pump:
        expand_instances(SOULBOND_PUMP_TEMPLATES, soulbond_pump)
        report["soulbond_pump_candidates"] = sorted_instances(soulbond_pump)
    if include_transmute_value:
        expand_instances(TRANSMUTE_VALUE_TEMPLATES, transmute_value)
        report["transmute_value_candidates"] = sorted_instances(transmute_value)
    if include_graveyard_keyword_copy:
        expand_instances(GRAVEYARD_KEYWORD_COPY_TEMPLATES, graveyard_keyword_copy)
        report["graveyard_keyword_copy_candidates"] = sorted_instances(graveyard_keyword_copy)
    if include_flying_protection:
        expand_instances(FLYING_PROTECTION_TEMPLATES, flying_protection, FOUNDATION.parent / "03-combat")
        report["flying_protection_candidates"] = sorted_instances(flying_protection)
    if include_ingest:
        expand_instances(INGEST_TEMPLATES, ingest, FOUNDATION.parent / "ingest")
        report["ingest_candidates"] = sorted_instances(ingest)
    if include_damage_death_rider:
        expand_instances(DAMAGE_DEATH_RIDER_TEMPLATES, damage_death_rider)
        report["damage_death_rider_candidates"] = sorted_instances(damage_death_rider)
    if include_damage_observers:
        expand_instances(DAMAGE_OBSERVER_TEMPLATES, damage_observers)
        report["damage_observer_candidates"] = sorted_instances(damage_observers)
    if include_counter_observers:
        expand_instances(POISON_OBSERVER_TEMPLATES, poison_observers, FOUNDATION.parent / "03-combat")
        expand_instances(COUNTER_HISTORY_TEMPLATES, counter_histories, FOUNDATION.parent / "07-turn")
        report["poison_observer_candidates"] = sorted_instances(poison_observers)
        report["counter_history_candidates"] = sorted_instances(counter_histories)
    if include_sacrifice_land_destruction:
        expand_instances(SACRIFICE_LAND_DESTRUCTION_TEMPLATES, sacrifice_land_destruction)
        report["sacrifice_land_destruction_candidates"] = sorted_instances(sacrifice_land_destruction)
    if include_activated_mill:
        expand_instances(ACTIVATED_MILL_TEMPLATES, activated_mill)
        report["activated_mill_candidates"] = sorted_instances(activated_mill)
    if include_activated_tap_type_union:
        expand_instances(ACTIVATED_TAP_TYPE_UNION_TEMPLATES, activated_tap_type_union)
        report["activated_tap_type_union_candidates"] = sorted_instances(activated_tap_type_union)
    if include_activated_coin_flip_pump:
        expand_instances(ACTIVATED_COIN_FLIP_PUMP_TEMPLATES, activated_coin_flip_pump)
        report["activated_coin_flip_pump_candidates"] = sorted_instances(activated_coin_flip_pump)
    if include_source_pump_damage:
        expand_instances(SOURCE_PUMP_DAMAGE_TEMPLATES, source_pump_damage)
        report["source_pump_damage_candidates"] = sorted_instances(source_pump_damage)
    if include_upkeep_damage_tap:
        expand_instances(UPKEEP_DAMAGE_TAP_TEMPLATES, upkeep_damage_tap)
        report["upkeep_damage_tap_candidates"] = sorted_instances(upkeep_damage_tap)
    if include_entry_casting_colors:
        expand_instances(ENTRY_CASTING_COLORS_TEMPLATES, entry_casting_colors, FOUNDATION.parent / "converge")
        report["entry_casting_colors_candidates"] = sorted_instances(entry_casting_colors)
    if include_attached_fixed_land_type:
        expand_instances(ATTACHED_FIXED_LAND_TYPE_TEMPLATES, attached_fixed_land_type)
        report["attached_fixed_land_type_candidates"] = sorted_instances(attached_fixed_land_type)
    if include_entry_tap_stun:
        expand_instances(ENTRY_TAP_STUN_TEMPLATES, entry_tap_stun)
        report["entry_tap_stun_candidates"] = sorted_instances(entry_tap_stun)
    if include_subtype_entry_counter:
        expand_instances(SUBTYPE_ENTRY_COUNTER_TEMPLATES, subtype_entry_counter)
        report["subtype_entry_counter_candidates"] = sorted_instances(subtype_entry_counter)
    if include_land_entry_life:
        expand_instances(LAND_ENTRY_LIFE_TEMPLATES, land_entry_life)
        report["land_entry_life_candidates"] = sorted_instances(land_entry_life)
    if include_library_top_land:
        expand_instances(LIBRARY_TOP_LAND_TEMPLATES, library_top_land)
        report["library_top_land_candidates"] = sorted_instances(library_top_land)
    if include_library_reorder:
        expand_instances(LIBRARY_REORDER_TEMPLATES, library_reorder)
        report["library_reorder_candidates"] = sorted_instances(library_reorder)
    if include_exile_type_union:
        expand_instances(EXILE_TYPE_UNION_TEMPLATES, exile_type_union)
        report["exile_type_union_candidates"] = sorted_instances(exile_type_union)
    if include_combat_damage_draw:
        expand_instances(COMBAT_DAMAGE_DRAW_TEMPLATES, combat_damage_draw, FOUNDATION.parent / "03-combat")
        report["combat_damage_draw_candidates"] = sorted_instances(combat_damage_draw)
        expand_instances(DEFENDING_PLAYER_DRAW_TEMPLATES, defending_player_draw)
        report["defending_player_draw_candidates"] = sorted_instances(defending_player_draw)
    if include_parley:
        expand_instances(PARLEY_TEMPLATES, parley, FOUNDATION.parent / "parley")
        report["parley_candidates"] = sorted_instances(parley)
    if include_magecraft_counter:
        expand_instances(MAGECRAFT_COUNTER_TEMPLATES, magecraft_counters, FOUNDATION.parent / "06-stack")
        report["magecraft_counter_candidates"] = sorted_instances(magecraft_counters)
    if include_firebending:
        expand_instances(FIREBENDING_TEMPLATES, firebending, FOUNDATION.parent)
        report["firebending_candidates"] = sorted_instances(firebending)
    if include_target_count_division:
        expand_instances(TARGET_COUNT_DIVISION_TEMPLATES, target_count_division, FOUNDATION.parent / "04-mana")
        report["target_count_division_candidates"] = sorted_instances(target_count_division)
    if include_global_land_mana:
        expand_instances(GLOBAL_LAND_MANA_TEMPLATES, global_land_mana, FOUNDATION.parent / "04-mana")
        report["global_land_mana_candidates"] = sorted_instances(global_land_mana)
    if include_other_creature_entry_life:
        expand_instances(OTHER_CREATURE_ENTRY_LIFE_TEMPLATES, other_creature_entry_life)
        report["other_creature_entry_life_candidates"] = sorted_instances(other_creature_entry_life)
    if include_depletion_land:
        expand_instances(DEPLETION_LAND_TEMPLATES, depletion_lands)
        report["depletion_land_candidates"] = sorted_instances(depletion_lands)
    if include_sacrifice_toughness_life:
        expand_instances(SACRIFICE_TOUGHNESS_LIFE_TEMPLATES, sacrifice_toughness_life, FOUNDATION.parent / "01-life")
        report["sacrifice_toughness_life_candidates"] = sorted_instances(sacrifice_toughness_life)
    if include_bounded_recruitment:
        expand_instances(BOUNDED_RECRUITMENT_TEMPLATES, bounded_recruitment)
        report["bounded_recruitment_candidates"] = sorted_instances(bounded_recruitment)
    if include_instant_sorcery_discount:
        expand_instances(INSTANT_SORCERY_DISCOUNT_TEMPLATES, instant_sorcery_discount,
                         FOUNDATION.parent / "02-casting")
        report["instant_sorcery_discount_candidates"] = sorted_instances(instant_sorcery_discount)
    if include_morph_cost_increase:
        expand_instances(MORPH_COST_INCREASE_TEMPLATES, morph_cost_increase)
        report["morph_cost_increase_candidates"] = sorted_instances(morph_cost_increase)
    if include_target_base_stats:
        expand_instances(TARGET_BASE_STATS_TEMPLATES, target_base_stats)
        report["target_base_stats_candidates"] = sorted_instances(target_base_stats)
    if include_combat_rules:
        expand_instances(BLOCK_CAPACITY_TEMPLATES, block_capacity, FOUNDATION.parent / "03-combat")
        expand_instances(ASSIGN_AS_UNBLOCKED_TEMPLATES, assign_as_unblocked,
                         FOUNDATION.parent / "assign-as-unblocked")
        expand_instances(PROVOKE_TEMPLATES, provokes, FOUNDATION.parent / "03-combat")
        report["block_capacity_candidates"] = sorted_instances(block_capacity)
        report["assign_as_unblocked_candidates"] = sorted_instances(assign_as_unblocked)
        report["provoke_candidates"] = sorted_instances(provokes)
    if include_afterlife:
        expand_instances(AFTERLIFE_TEMPLATES, afterlife, FOUNDATION.parent / "afterlife")
        report["afterlife_candidates"] = sorted_instances(afterlife)
    if include_reinforce_fabricate:
        expand_instances(REINFORCE_TEMPLATES, reinforce, FOUNDATION.parent / "reinforce")
        expand_instances(FABRICATE_TEMPLATES, fabricate, FOUNDATION.parent / "fabricate")
        report["reinforce_candidates"] = sorted_instances(reinforce)
        report["fabricate_candidates"] = sorted_instances(fabricate)
    if include_bestow:
        expand_instances(BESTOW_TEMPLATES, bestow, FOUNDATION.parent / "02-casting")
        report["bestow_candidates"] = sorted_instances(bestow)
    if include_dredge_enlist:
        expand_instances(DREDGE_TEMPLATES, dredge, FOUNDATION.parent / "dredge")
        expand_instances(ENLIST_TEMPLATES, enlist, FOUNDATION.parent / "enlist")
        report["dredge_candidates"] = sorted_instances(dredge)
        report["enlist_candidates"] = sorted_instances(enlist)
    if include_ordinal_triggers:
        expand_instances(VALIANT_COUNTER_TEMPLATES, valiant_counters, FOUNDATION.parent / "valiant")
        report["valiant_counter_candidates"] = sorted_instances(valiant_counters)
    if include_death_keywords:
        expand_instances(DEATH_KEYWORD_TEMPLATES, death_keywords)
        report["death_keyword_candidates"] = sorted_instances(death_keywords)
    if include_cast_payments:
        expand_instances(CAST_PAYMENT_TEMPLATES, cast_payments)
        report["cast_payment_candidates"] = sorted_instances(cast_payments)
    if include_graveyard_counters:
        expand_instances(GRAVEYARD_COUNTER_TEMPLATES, graveyard_counters, FOUNDATION.parent / "renew")
        report["graveyard_counter_candidates"] = sorted_instances(graveyard_counters)
    if include_forecast:
        expand_instances(FORECAST_TEMPLATES, forecast, FOUNDATION.parent / "forecast")
        report["forecast_candidates"] = sorted_instances(forecast)
    if include_end_step_absence:
        expand_instances(END_STEP_ABSENCE_TEMPLATES, end_step_absence, FOUNDATION.parent / "07-turn")
        report["end_step_absence_candidates"] = sorted_instances(end_step_absence)
    if include_relative_blockers:
        expand_instances(RELATIVE_BLOCKER_TEMPLATES, relative_blockers, FOUNDATION.parent / "relative-blocker-power")
        report["relative_blocker_candidates"] = sorted_instances(relative_blockers)
    if include_bounded_spells:
        expand_instances(BOUNDED_SPELL_TEMPLATES, bounded_spells)
        report["bounded_spell_candidates"] = sorted_instances(bounded_spells)
    if include_permanent_returns:
        expand_instances(PERMANENT_RETURN_TEMPLATES, permanent_returns)
        report["permanent_return_candidates"] = sorted_instances(permanent_returns)
    if include_activation_caps:
        expand_instances(ACTIVATION_CAP_TEMPLATES, activation_caps)
        report["activation_cap_candidates"] = sorted_instances(activation_caps)
    if include_source_control:
        expand_instances(SOURCE_CONTROL_TEMPLATES, source_control)
        report["source_control_candidates"] = sorted_instances(source_control)
    if include_attached_damage_control:
        expand_instances(ATTACHED_DAMAGE_CONTROL_TEMPLATES, attached_damage_control)
        report["attached_damage_control_candidates"] = sorted_instances(attached_damage_control)
    if include_delayed_combat_destroy:
        expand_instances(DELAYED_COMBAT_DESTROY_TEMPLATES, delayed_combat_destroy, FOUNDATION.parent / "03-combat")
        report["delayed_combat_destroy_candidates"] = sorted_instances(delayed_combat_destroy)
    if include_delayed_sacrifice_token:
        expand_instances(DELAYED_SACRIFICE_TOKEN_TEMPLATES, delayed_sacrifice_token)
        report["delayed_sacrifice_token_candidates"] = sorted_instances(delayed_sacrifice_token)
    if include_per_object_activation:
        expand_instances(PER_OBJECT_ACTIVATION_TEMPLATES, per_object_activation)
        report["per_object_activation_candidates"] = sorted_instances(per_object_activation)
    if include_delayed_opponent_control:
        expand_instances(DELAYED_OPPONENT_CONTROL_TEMPLATES, delayed_opponent_control)
        report["delayed_opponent_control_candidates"] = sorted_instances(delayed_opponent_control)
    if include_declined_upkeep_sacrifice:
        expand_instances(DECLINED_UPKEEP_SACRIFICE_TEMPLATES, declined_upkeep_sacrifice)
        report["declined_upkeep_sacrifice_candidates"] = sorted_instances(declined_upkeep_sacrifice)
    if include_mandatory_creature_sacrifice:
        expand_instances(MANDATORY_CREATURE_SACRIFICE_TEMPLATES, mandatory_creature_sacrifice)
        report["mandatory_creature_sacrifice_candidates"] = sorted_instances(mandatory_creature_sacrifice)
    if include_upkeep_transform:
        transforms = defaultdict(list)
        for oracle_id, readings in transform_readings.items():
            source = sources[oracle_id]
            transforms[source["set"].upper()].extend(upkeep_transform_instances(source, readings))
        expand_instances(UPKEEP_TRANSFORM_TEMPLATES, transforms, FOUNDATION.parent / "07-turn")
        report["upkeep_transform_candidates"] = sorted_instances(transforms)
    if include_saga_transform:
        sagas = defaultdict(list)
        for oracle_id, readings in transform_readings.items():
            source = sources[oracle_id]
            sagas[source["set"].upper()].extend(saga_transform_instances(source, readings))
        expand_instances(SAGA_TRANSFORM_TEMPLATES, sagas)
        report["saga_transform_candidates"] = sorted_instances(sagas)
    if include_leveler_prototype:
        expand_instances(LEVELER_TEMPLATES, levelers)
        expand_instances(PROTOTYPE_TEMPLATES, prototypes, FOUNDATION.parent / "02-casting")
        report["leveler_band_candidates"] = sorted_instances(levelers)
        report["prototype_stack_candidates"] = sorted_instances(prototypes)
    if include_meld:
        melds = defaultdict(list)
        for source, _ in meld_cards.values():
            melds[source["set"].upper()].extend(owned_meld_instances(source, meld_cards))
        expand_instances(MELD_TEMPLATES, melds, FOUNDATION.parent / "meld")
        report["owned_meld_candidates"] = sorted_instances(melds)
    if include_mutate:
        expand_instances(MUTATE_TEMPLATES, mutates, FOUNDATION.parent / "02-casting")
        report["mutate_candidates"] = sorted_instances(mutates)
    if include_overload:
        expand_instances(OVERLOAD_TEMPLATES, overloads, FOUNDATION.parent / "02-casting")
        report["overload_candidates"] = sorted_instances(overloads)
    if include_licid:
        expand_instances(LICID_TEMPLATES, licids)
        report["licid_candidates"] = sorted_instances(licids)
    if include_chosen_source_type:
        expand_instances(CHOSEN_SOURCE_TYPE_TEMPLATES, chosen_source_types)
        report["chosen_source_type_candidates"] = sorted_instances(chosen_source_types)
    if include_clash_entry:
        expand_instances(CLASH_ENTRY_TEMPLATES, clash_entries)
        report["clash_entry_candidates"] = sorted_instances(clash_entries)
    if include_controller_turn_discard:
        expand_instances(CONTROLLER_TURN_DISCARD_TEMPLATES, controller_turn_discards)
        report["controller_turn_discard_candidates"] = sorted_instances(controller_turn_discards)
    if include_least_power_destruction:
        expand_instances(LEAST_POWER_DESTRUCTION_TEMPLATES, least_power_destructions)
        report["least_power_destruction_candidates"] = sorted_instances(least_power_destructions)
    if include_reciprocal_power_damage:
        expand_instances(RECIPROCAL_POWER_DAMAGE_TEMPLATES, reciprocal_power_damage)
        report["reciprocal_power_damage_candidates"] = sorted_instances(reciprocal_power_damage)
    if include_opponent_land_mana:
        expand_instances(OPPONENT_LAND_MANA_TEMPLATES, opponent_land_mana, FOUNDATION.parent / "04-mana")
        report["opponent_land_mana_candidates"] = sorted_instances(opponent_land_mana)
    if include_library_manifest:
        expand_instances(LIBRARY_MANIFEST_TEMPLATES, library_manifests)
        report["library_manifest_candidates"] = sorted_instances(library_manifests)
    if include_restricted_x_mana:
        expand_instances(RESTRICTED_X_MANA_TEMPLATES, restricted_x_mana, FOUNDATION.parent / "04-mana")
        report["restricted_x_mana_candidates"] = sorted_instances(restricted_x_mana)
    if include_aura_entry_tap:
        expand_instances(AURA_ENTRY_TAP_TEMPLATES, aura_entry_taps)
        report["aura_entry_tap_candidates"] = sorted_instances(aura_entry_taps)
    if include_aura_ability_loss:
        expand_instances(AURA_ABILITY_LOSS_TEMPLATES, aura_ability_losses)
        report["aura_ability_loss_candidates"] = sorted_instances(aura_ability_losses)
    if include_destruction_value:
        expand_instances(DESTRUCTION_VALUE_TEMPLATES, destruction_values)
        report["destruction_value_candidates"] = sorted_instances(destruction_values)
    if include_separate_pumps:
        expand_instances(SEPARATE_PUMP_TEMPLATES, separate_pumps)
        report["separate_pump_candidates"] = sorted_instances(separate_pumps)
    return report


def expand_instances(templates, instances, directory=FOUNDATION):
    root = ROOT / "compliance"
    limits = corpus.Limits()
    cases = {}
    for case_id, filename in templates.items():
        source, check = directory / f"{filename}.mtg", directory / f"{filename}.check"
        cases[case_id] = corpus._parse_case(root, source, check, source.read_bytes(), check.read_bytes(), limits)
    corpus._load_instances(root, limits, cases, instances)
    return cases


def sorted_instances(instances):
    return {code: sorted(rows, key=lambda row: row["id"]) for code, rows in sorted(instances.items()) if rows}


def comparable(bindings):
    values = bindings.copy()
    values["pool"] = dict(template.parse_binding(bindings["pool"]).entries)
    return values


def refusal(instances, reason):
    return [{"case_id": row["case_id"], "reason": reason} for _, row in instances]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    schemas = ", ".join(str(schema) for schema in sorted(SUPPORTED_SCHEMAS))
    parser.add_argument("export", type=Path, help=f"native face JSONL for schemas {schemas}, optionally gzipped")
    parser.add_argument("output", type=Path, help="write the comparison JSON to this path")
    parser.add_argument("--behold", action="store_true",
                        help="expand permanent spells with Behold and an alternate generic payment")
    parser.add_argument("--vanishing-entry", action="store_true",
                        help="expand creatures that enter with their printed Vanishing counters")
    parser.add_argument("--soulbond-pump", action="store_true",
                        help="expand Soulbond stat changes across both paired creatures")
    parser.add_argument("--transmute-value", action="store_true",
                        help="expand Transmute searches for a printed mana value")
    parser.add_argument("--source-pump-damage", action="store_true",
                        help="expand source pumps followed by damage to the activator")
    parser.add_argument("--upkeep-damage-tap", action="store_true",
                        help="expand unpaid upkeep damage cases with and without prevention")
    parser.add_argument("--entry-casting-colors", action="store_true",
                        help="expand entry counters with two payments of the same casting cost")
    parser.add_argument("--destruction", action="store_true", help="expand proposed destruction cases for review")
    parser.add_argument("--owner-hand", action="store_true", help="expand proposed owner-hand cases for review")
    parser.add_argument("--token-creation", action="store_true", help="expand proposed fixed creature token cases")
    parser.add_argument("--aura", action="store_true", help="expand proposed creature Aura cases")
    parser.add_argument("--ordered-spells", action="store_true", help="expand proposed ordered spell cases")
    parser.add_argument("--flashback", action="store_true", help="expand proposed flashback draw cases")
    parser.add_argument("--anthem", action="store_true", help="expand proposed static creature pump cases")
    parser.add_argument("--landwalk", action="store_true", help="expand static and activated basic landwalk cases")
    parser.add_argument("--search-and-payment", action="store_true", help="expand proposed search and counter payment cases")
    parser.add_argument("--mana-damage", action="store_true", help="expand proposed two-color tap mana damage cases")
    parser.add_argument("--suspend", action="store_true", help="expand proposed suspend payment and counter cases")
    parser.add_argument("--attack-pump", action="store_true", help="expand proposed source attack pumps")
    parser.add_argument("--entry-counter", action="store_true", help="expand targeted entry counter placements")
    parser.add_argument("--typecycling", action="store_true", help="expand basic landcycling searches")
    parser.add_argument("--surveil", action="store_true", help="expand tap activations that surveil one")
    parser.add_argument("--explore", action="store_true", help="expand source-entry explore outcomes")
    parser.add_argument("--prevention", action="store_true", help="expand combat and targeted shield cases")
    parser.add_argument("--modal", action="store_true", help="expand modal damage and destruction cases")
    parser.add_argument("--sacrifice-damage", action="store_true", help="expand sacrifice costs for spells and activations that deal damage")
    parser.add_argument("--divided-damage", action="store_true", help="expand announced damage division cases")
    parser.add_argument("--threshold-pump", action="store_true", help="expand controller graveyard count modifiers")
    parser.add_argument("--upkeep-sacrifice", action="store_true", help="expand paid and declined upkeep sacrifice cases")
    parser.add_argument("--temporary-exile", action="store_true", help="expand source-bound exile and return cases")
    parser.add_argument("--entry-spell-return", action="store_true", help="expand triggered instant and sorcery recovery cases")
    parser.add_argument("--attachment-return", action="store_true", help="expand tests for Auras that return an attachment group")
    parser.add_argument("--entry-tapped", action="store_true", help="expand permanent-type and life-based tapped-entry tests")
    parser.add_argument("--conditional-entry-counters", action="store_true", help="expand entry-counter tests based on turn history and mana paid")
    parser.add_argument("--chosen-entry-mana", action="store_true", help="expand mana tests for lands that record a color on entry")
    parser.add_argument("--chosen-aura-protection", action="store_true", help="expand chosen-color Aura protection and source exemption tests")
    parser.add_argument("--stored-number", action="store_true", help="expand stored number choices that define power and toughness")
    parser.add_argument("--controller-creature-count", action="store_true", help="expand power and toughness tests for the source controller's creatures")
    parser.add_argument("--mana-untap", action="store_true", help="expand colored mana choices with a source untap restriction")
    parser.add_argument("--pump-scry", action="store_true", help="expand temporary target pump and keyword followed by scry cases")
    parser.add_argument("--delayed-upkeep-draw", action="store_true", help="expand target keyword grants that schedule a next-upkeep draw")
    parser.add_argument("--source-sacrifice-reanimation", action="store_true", help="expand reanimation costs that sacrifice the activating creature")
    parser.add_argument("--entry-support", action="store_true", help="expand source-entry Support counter placement")
    parser.add_argument("--counter-base-mana", action="store_true", help="expand fixed and charge-counter-funded mana in one activation")
    parser.add_argument("--sacrifice-mana-combination", action="store_true", help="expand two-color mana splits funded by sacrificing a Forest")
    parser.add_argument("--mana-replacement-subtypes", action="store_true",
                        help="expand distinct replacement mana outputs for two matching land subtypes")
    parser.add_argument("--entry-characteristic-profiles", action="store_true",
                        help="expand each copiable choice in an artifact creature's entry replacement")
    parser.add_argument("--revealed-draw-payment", action="store_true",
                        help="expand paid and declined public draw replacements")
    parser.add_argument("--graveyard-keyword-copy", action="store_true", help="expand fixed-cost Embalm and Eternalize copies")
    parser.add_argument("--flying-protection", action="store_true", help="expand color protection against a flying blocker")
    parser.add_argument("--ingest", action="store_true", help="expand combat damage triggers that exile a library top card")
    parser.add_argument("--damage-death-rider", action="store_true", help="expand damage with a target-bound exile replacement")
    parser.add_argument("--damage-observers", action="store_true",
                        help="expand land entry and attached controller upkeep damage")
    parser.add_argument("--counter-observers", action="store_true",
                        help="expand poison and creature-death counter cases")
    parser.add_argument("--sacrifice-land-destruction", action="store_true",
                        help="expand land destruction funded by tapping and sacrificing a land")
    parser.add_argument("--activated-mill", action="store_true",
                        help="expand fixed activations that mill one player")
    parser.add_argument("--activated-tap-type-union", action="store_true",
                        help="expand tap and untap with a choice of target permanent types")
    parser.add_argument("--activated-coin-flip-pump", action="store_true",
                        help="expand coin flips with separate targeted stat changes")
    parser.add_argument("--attached-fixed-land-type", action="store_true",
                        help="expand Auras that replace one land's basic land type")
    parser.add_argument("--entry-tap-stun", action="store_true",
                        help="expand source-entry tap and stun for each allowed opponent target type")
    parser.add_argument("--subtype-entry-counter", action="store_true",
                        help="expand optional self counters on source or another matching permanent entry")
    parser.add_argument("--land-entry-life", action="store_true",
                        help="expand fixed mandatory and optional life gain on controlled land entry")
    parser.add_argument("--library-top-land", action="store_true",
                        help="expand legal and illegal plays of the visible library top")
    parser.add_argument("--library-reorder", action="store_true",
                        help="expand chosen top-three reorder without optional shuffle")
    parser.add_argument("--exile-type-union", action="store_true",
                        help="expand target type acceptance and rejection for face-up exile")
    parser.add_argument("--combat-damage-draw", action="store_true",
                        help="expand blocked and unblocked player-combat-damage draws")
    parser.add_argument("--parley", action="store_true",
                        help="expand reveal-receipt token creation and all-land near misses")
    parser.add_argument("--clash-entry", action="store_true",
                        help="expand source-entry counter cases for wins and ties in Clash")
    parser.add_argument("--controller-turn-discard", action="store_true",
                        help="expand chosen discard and opponent-turn refusal cases")
    parser.add_argument("--least-power-destruction", action="store_true",
                        help="expand least-power destruction cases with indestructible creatures")
    parser.add_argument("--reciprocal-power-damage", action="store_true",
                        help="expand cases for a paid activation with two reciprocal power damage instructions")
    parser.add_argument("--destruction-value", action="store_true",
                        help="expand destruction and subsequent mana-value riders")
    parser.add_argument("--separate-pumps", action="store_true",
                        help="expand independent target pump cases")
    parser.add_argument("--magecraft-counter", action="store_true",
                        help="expand matching cast or copy and near misses for source counters")
    parser.add_argument("--firebending", action="store_true",
                        help="expand fixed attack mana and no-attack cases")
    parser.add_argument("--target-count-division", action="store_true",
                        help="expand per-target costs for evenly divided X damage")
    parser.add_argument("--global-land-mana", action="store_true",
                        help="expand payment and nonland cases for produced-type mana triggers")
    parser.add_argument("--opponent-land-mana", action="store_true",
                        help="expand legal colors and forbidden options for opponent-land mana")
    parser.add_argument("--library-manifest", action="store_true",
                        help="expand exact-count face-down library entries")
    parser.add_argument("--restricted-x-mana", action="store_true",
                        help="expand actual-mana restrictions on X with spend-as permission")
    parser.add_argument("--aura-entry-tap", action="store_true",
                        help="expand Aura entry taps with an eligible host and untouched control object")
    parser.add_argument("--aura-ability-loss", action="store_true",
                        help="expand cases where an Aura removes its host's death trigger")
    parser.add_argument("--other-creature-entry-life", action="store_true",
                        help="expand life gains from another creature entering under either player's control")
    parser.add_argument("--depletion-land", action="store_true",
                        help="expand both mana colors and the depletion counter's untap and upkeep behavior")
    parser.add_argument("--sacrifice-toughness-life", action="store_true",
                        help="expand life gains from the toughness of a creature sacrificed to activate")
    parser.add_argument("--bounded-recruitment", action="store_true",
                        help="expand inclusive and above-limit subtype recruitment")
    parser.add_argument("--instant-sorcery-discount", action="store_true",
                        help="expand controller, opponent and exact-discount spell costs")
    parser.add_argument("--morph-cost-increase", action="store_true",
                        help="expand Morph, Megamorph and Disguise cost-increase cases")
    parser.add_argument("--target-base-stats", action="store_true",
                        help="expand activated base power and toughness changes that exclude the source")
    parser.add_argument("--combat-rules", action="store_true",
                        help="expand block capacity, optional assignment and Provoke cases")
    parser.add_argument("--afterlife", action="store_true",
                        help="expand fixed Afterlife token counts with a flying witness")
    parser.add_argument("--reinforce-fabricate", action="store_true",
                        help="expand Reinforce hand and target cases and Fabricate departed-source cases")
    parser.add_argument("--bestow", action="store_true",
                        help="expand fixed attached pumps and noncreature target refusals for Bestow")
    parser.add_argument("--dredge-enlist", action="store_true",
                        help="expand Dredge draw replacements and Enlist helper choices")
    parser.add_argument("--ordinal-triggers", action="store_true",
                        help="expand first-friendly-target counter cases")
    parser.add_argument("--death-keywords", action="store_true",
                        help="expand death-triggered Bolster and Incubate cases")
    parser.add_argument("--cast-payments", action="store_true",
                        help="expand paid, declined and wrong-color cast observers")
    parser.add_argument("--graveyard-counters", action="store_true",
                        help="expand paid graveyard counter placements and battlefield refusals")
    parser.add_argument("--forecast", action="store_true",
                        help="expand own-upkeep Forecast and timing refusals")
    parser.add_argument("--end-step-absence", action="store_true",
                        help="expand end-step sacrifice and creature token witnesses")
    parser.add_argument("--bounded-spells", action="store_true",
                        help="expand spells that return up to two creature cards from your graveyard")
    parser.add_argument("--permanent-returns", action="store_true",
                        help="expand graveyard return spells targeting any permanent card type")
    parser.add_argument("--activation-caps", action="store_true",
                        help="expand fixed twice-per-turn self-pump activations")
    parser.add_argument("--source-control", action="store_true",
                        help="expand control effects that end when their source changes controller")
    parser.add_argument("--attached-damage-control", action="store_true",
                        help="expand creature damage recipient control until an Aura leaves")
    parser.add_argument("--delayed-combat-destroy", action="store_true",
                        help="expand end-of-combat destruction of non-Walls in both block roles")
    parser.add_argument("--delayed-sacrifice-token", action="store_true",
                        help="expand source sacrifices that create a creature token at the next end step")
    parser.add_argument("--mandatory-creature-sacrifice", action="store_true",
                        help="expand paid and unavailable upkeep creature sacrifices")
    parser.add_argument("--upkeep-transform", action="store_true",
                        help="expand both-face upkeep transforms keyed to previous-turn spell counts")
    parser.add_argument("--saga-transform", action="store_true",
                        help="expand linked final-chapter exile and transformed return cases")
    parser.add_argument("--leveler-prototype", action="store_true",
                        help="expand inclusive Level Up stages and Prototype stack characteristics")
    parser.add_argument("--meld", action="store_true",
                        help="expand owned-partner checks for complete step-triggered Meld pairs")
    parser.add_argument("--mutate", action="store_true",
                        help="expand mutate merge and wrong-owner target cases")
    parser.add_argument("--overload", action="store_true",
                        help="expand ordinary and overloaded controlled-creature pump cases")
    parser.add_argument("--licid", action="store_true",
                        help="expand reversible Aura activations and their paid endings")
    parser.add_argument("--chosen-source-type", action="store_true",
                        help="expand activations that replace the source's chosen creature type")
    parser.add_argument("--declined-upkeep-sacrifice", action="store_true",
                        help="expand unpaid upkeep source tap and opponent land offer cases")
    parser.add_argument("--delayed-opponent-control", action="store_true",
                        help="expand next-end-step opponent control selection, concession and source reentry")
    parser.add_argument("--per-object-activation", action="store_true",
                        help="expand once-only source counter abilities across a turn boundary")
    parser.add_argument("--relative-blockers", action="store_true",
                        help="expand blocking at and below the attacker's power")
    args = parser.parse_args()
    report = compare(args.export, args.destruction, args.owner_hand, args.token_creation,
                     args.aura, args.ordered_spells, args.flashback, args.anthem, args.landwalk,
                     args.search_and_payment, args.mana_damage, args.suspend, args.attack_pump,
                     args.entry_counter, args.typecycling, args.surveil, args.explore, args.prevention,
                     args.modal, args.sacrifice_damage, args.divided_damage, args.threshold_pump,
                     args.upkeep_sacrifice, args.temporary_exile, args.entry_spell_return, args.attachment_return,
                     args.entry_tapped, args.conditional_entry_counters, args.chosen_entry_mana,
                     args.chosen_aura_protection, args.stored_number, args.controller_creature_count,
                     args.mana_untap, args.pump_scry, args.delayed_upkeep_draw,
                     args.source_sacrifice_reanimation, args.entry_support, args.counter_base_mana,
                     args.sacrifice_mana_combination, args.graveyard_keyword_copy, args.flying_protection,
                     args.ingest, args.damage_death_rider, args.sacrifice_land_destruction, args.activated_mill,
                     args.activated_tap_type_union, args.activated_coin_flip_pump, args.attached_fixed_land_type,
                     args.entry_tap_stun, args.subtype_entry_counter, args.land_entry_life,
                     args.library_top_land, args.library_reorder, args.exile_type_union, args.combat_damage_draw,
                     args.sacrifice_toughness_life, args.bounded_recruitment,
                     args.instant_sorcery_discount, args.morph_cost_increase, args.target_base_stats,
                     args.combat_rules, args.afterlife, args.reinforce_fabricate, args.bestow,
                     args.dredge_enlist, args.ordinal_triggers, args.death_keywords, args.cast_payments,
                     args.graveyard_counters, args.forecast, args.end_step_absence, args.relative_blockers,
                     args.bounded_spells, args.permanent_returns, args.activation_caps, args.source_control,
                     args.attached_damage_control, args.delayed_combat_destroy, args.delayed_sacrifice_token,
                     args.per_object_activation, args.delayed_opponent_control, args.declined_upkeep_sacrifice,
                     args.mandatory_creature_sacrifice, include_upkeep_transform=args.upkeep_transform,
                     include_saga_transform=args.saga_transform,
                     include_leveler_prototype=args.leveler_prototype, include_meld=args.meld,
                     include_mutate=args.mutate, include_overload=args.overload, include_licid=args.licid,
                     include_chosen_source_type=args.chosen_source_type,
                     include_damage_observers=args.damage_observers,
                     include_counter_observers=args.counter_observers,
                     include_source_pump_damage=args.source_pump_damage,
                     include_upkeep_damage_tap=args.upkeep_damage_tap,
                     include_entry_casting_colors=args.entry_casting_colors,
                     include_mana_replacement_subtypes=args.mana_replacement_subtypes,
                     include_entry_characteristic_profiles=args.entry_characteristic_profiles,
                     include_revealed_draw_payment=args.revealed_draw_payment,
                     include_behold=args.behold, include_vanishing_entry=args.vanishing_entry,
                     include_soulbond_pump=args.soulbond_pump,
                     include_transmute_value=args.transmute_value,
                     include_depletion_land=args.depletion_land,
                     include_other_creature_entry_life=args.other_creature_entry_life,
                     include_global_land_mana=args.global_land_mana,
                     include_target_count_division=args.target_count_division,
                     include_firebending=args.firebending, include_parley=args.parley,
                     include_magecraft_counter=args.magecraft_counter,
                     include_clash_entry=args.clash_entry,
                     include_controller_turn_discard=args.controller_turn_discard,
                     include_separate_pumps=args.separate_pumps,
                     include_destruction_value=args.destruction_value,
                     include_least_power_destruction=args.least_power_destruction,
                     include_reciprocal_power_damage=args.reciprocal_power_damage,
                     include_opponent_land_mana=args.opponent_land_mana,
                     include_library_manifest=args.library_manifest,
                     include_restricted_x_mana=args.restricted_x_mana,
                     include_aura_entry_tap=args.aura_entry_tap, include_aura_ability_loss=args.aura_ability_loss)
    args.output.write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
    matched = sum(len(rows) for rows in report["instances"].values())
    print(f"{matched} retained instances matched and expanded, {len(report['skipped'])} outside the pilot")
    if args.clash_entry:
        candidates = sum(len(rows) for rows in report["clash_entry_candidates"].values())
        print(f"{candidates} proposed Clash entry instances expanded")
    if args.controller_turn_discard:
        candidates = sum(len(rows) for rows in report["controller_turn_discard_candidates"].values())
        print(f"{candidates} proposed controller-turn discard instances expanded")
    if args.least_power_destruction:
        candidates = sum(len(rows) for rows in report["least_power_destruction_candidates"].values())
        print(f"{candidates} proposed least-power destruction instances expanded")
    if args.reciprocal_power_damage:
        candidates = sum(len(rows) for rows in report["reciprocal_power_damage_candidates"].values())
        print(f"{candidates} proposed reciprocal power damage instances expanded")
    if args.opponent_land_mana:
        candidates = sum(len(rows) for rows in report["opponent_land_mana_candidates"].values())
        print(f"{candidates} proposed opponent-land mana instances expanded")
    if args.library_manifest:
        candidates = sum(len(rows) for rows in report["library_manifest_candidates"].values())
        print(f"{candidates} proposed library Manifest instances expanded")
    if args.restricted_x_mana:
        candidates = sum(len(rows) for rows in report["restricted_x_mana_candidates"].values())
        print(f"{candidates} proposed restricted-X mana instances expanded")
    if args.aura_entry_tap:
        candidates = sum(len(rows) for rows in report["aura_entry_tap_candidates"].values())
        print(f"{candidates} proposed Aura entry tap instances expanded")
    if args.aura_ability_loss:
        candidates = sum(len(rows) for rows in report["aura_ability_loss_candidates"].values())
        print(f"{candidates} proposed Aura ability loss instances expanded")
    if args.destruction_value:
        candidates = sum(len(rows) for rows in report["destruction_value_candidates"].values())
        print(f"{candidates} proposed destruction value instances expanded")
    if args.separate_pumps:
        candidates = sum(len(rows) for rows in report["separate_pump_candidates"].values())
        print(f"{candidates} proposed independent target pump instances expanded")
    if args.damage_observers:
        candidates = sum(len(rows) for rows in report["damage_observer_candidates"].values())
        print(f"{candidates} proposed controller damage instances expanded")
    if args.counter_observers:
        candidates = sum(len(rows) for group in ("poison_observer_candidates", "counter_history_candidates")
                         for rows in report[group].values())
        print(f"{candidates} proposed counter observer instances expanded")
    if args.parley:
        candidates = sum(len(rows) for rows in report["parley_candidates"].values())
        print(f"{candidates} proposed Parley instances expanded")
    if args.firebending:
        candidates = sum(len(rows) for rows in report["firebending_candidates"].values())
        print(f"{candidates} proposed Firebending instances expanded")
    if args.target_count_division:
        candidates = sum(len(rows) for rows in report["target_count_division_candidates"].values())
        print(f"{candidates} proposed divided damage cost instances expanded")
    if args.global_land_mana:
        candidates = sum(len(rows) for rows in report["global_land_mana_candidates"].values())
        print(f"{candidates} proposed global land mana trigger instances expanded")
    if args.other_creature_entry_life:
        candidates = sum(len(rows) for rows in report["other_creature_entry_life_candidates"].values())
        print(f"{candidates} proposed other-creature entry life instances expanded")
    if args.depletion_land:
        candidates = sum(len(rows) for rows in report["depletion_land_candidates"].values())
        print(f"{candidates} proposed depletion land instances expanded")
    if args.destruction:
        candidates = sum(len(rows) for rows in report["destruction_candidates"].values())
        print(f"{candidates} proposed destruction instances expanded")
    if args.owner_hand:
        candidates = sum(len(rows) for rows in report["owner_hand_candidates"].values())
        print(f"{candidates} proposed owner-hand instances expanded")
    if args.token_creation:
        candidates = sum(len(rows) for rows in report["token_creation_candidates"].values())
        print(f"{candidates} proposed fixed creature token instances expanded")
    if args.aura:
        candidates = sum(len(rows) for rows in report["aura_candidates"].values())
        print(f"{candidates} proposed creature Aura instances expanded")
    if args.ordered_spells:
        candidates = sum(len(rows) for rows in report["ordered_spell_candidates"].values())
        print(f"{candidates} proposed ordered spell instances expanded")
    if args.flashback:
        candidates = sum(len(rows) for rows in report["flashback_candidates"].values())
        print(f"{candidates} proposed flashback instances expanded")
    if args.anthem:
        candidates = sum(len(rows) for rows in report["anthem_candidates"].values())
        print(f"{candidates} proposed static creature pump instances expanded")
    if args.landwalk:
        candidates = sum(len(rows) for rows in report["landwalk_candidates"].values())
        activated = sum(len(rows) for rows in report["activated_landwalk_damage_candidates"].values())
        print(f"{candidates} static and {activated} activated basic landwalk instances expanded")
    if args.search_and_payment:
        searches = sum(len(rows) for rows in report["search_candidates"].values())
        payments = sum(len(rows) for rows in report["payment_candidates"].values())
        print(f"{searches} proposed search and {payments} proposed payment instances expanded")
    if args.mana_damage:
        candidates = sum(len(rows) for rows in report["mana_damage_candidates"].values())
        print(f"{candidates} proposed mana damage instances expanded")
    if args.suspend:
        candidates = sum(len(rows) for rows in report["suspend_candidates"].values())
        print(f"{candidates} proposed suspend instances expanded")
    if args.attack_pump:
        candidates = sum(len(rows) for rows in report["attack_pump_candidates"].values())
        print(f"{candidates} proposed attack pump instances expanded")
    if args.entry_counter:
        candidates = sum(len(rows) for rows in report["entry_counter_candidates"].values())
        print(f"{candidates} proposed entry-counter instances expanded")
    if args.typecycling:
        candidates = sum(len(rows) for rows in report["typecycling_candidates"].values())
        print(f"{candidates} proposed basic landcycling instances expanded")
    if args.surveil:
        candidates = sum(len(rows) for rows in report["surveil_candidates"].values())
        print(f"{candidates} proposed surveil instances expanded")
    if args.explore:
        candidates = sum(len(rows) for rows in report["explore_candidates"].values())
        print(f"{candidates} proposed explore instances expanded")
    if args.prevention:
        candidates = sum(len(rows) for rows in report["prevention_candidates"].values())
        print(f"{candidates} proposed prevention instances expanded")
    if args.modal:
        candidates = sum(len(rows) for rows in report["modal_candidates"].values())
        print(f"{candidates} proposed modal instances expanded")
    if args.sacrifice_damage:
        candidates = sum(len(rows) for rows in report["sacrifice_damage_candidates"].values())
        print(f"{candidates} proposed sacrifice damage instances expanded")
    if args.divided_damage:
        candidates = sum(len(rows) for rows in report["divided_damage_candidates"].values())
        print(f"{candidates} proposed divided damage instances expanded")
    if args.threshold_pump:
        candidates = sum(len(rows) for rows in report["threshold_pump_candidates"].values())
        print(f"{candidates} proposed Threshold pump instances expanded")
    if args.upkeep_sacrifice:
        candidates = sum(len(rows) for rows in report["upkeep_sacrifice_candidates"].values())
        print(f"{candidates} proposed upkeep sacrifice instances expanded")
    if args.temporary_exile:
        candidates = sum(len(rows) for rows in report["temporary_exile_candidates"].values())
        print(f"{candidates} proposed temporary exile instances expanded")
    if args.entry_spell_return:
        candidates = sum(len(rows) for rows in report["entry_spell_return_candidates"].values())
        print(f"{candidates} proposed entry spell return instances expanded")
    if args.attachment_return:
        candidates = sum(len(rows) for rows in report["attachment_return_candidates"].values())
        print(f"{candidates} proposed attachment return instances expanded")
    if args.entry_tapped:
        candidates = sum(len(rows) for rows in report["entry_tapped_candidates"].values())
        print(f"{candidates} proposed tapped-entry instances expanded")
    if args.conditional_entry_counters:
        history = sum(len(rows) for rows in report["history_entry_counter_candidates"].values())
        adamant = sum(len(rows) for rows in report["adamant_entry_counter_candidates"].values())
        print(f"{history} proposed turn-history and {adamant} proposed Adamant entry-counter instances expanded")
    if args.chosen_entry_mana:
        candidates = sum(len(rows) for rows in report["chosen_entry_mana_candidates"].values())
        print(f"{candidates} proposed chosen-color mana instances expanded")
    if args.chosen_aura_protection:
        candidates = sum(len(rows) for rows in report["chosen_aura_protection_candidates"].values())
        print(f"{candidates} proposed chosen-color Aura instances expanded")
    if args.stored_number:
        candidates = sum(len(rows) for rows in report["stored_number_candidates"].values())
        print(f"{candidates} proposed stored-number instances expanded")
    if args.controller_creature_count:
        candidates = sum(len(rows) for rows in report["controller_creature_count_candidates"].values())
        print(f"{candidates} proposed controller creature count instances expanded")
    if args.mana_untap:
        candidates = sum(len(rows) for rows in report["mana_untap_candidates"].values())
        print(f"{candidates} proposed mana untap instances expanded")
    if args.pump_scry:
        candidates = sum(len(rows) for rows in report["pump_scry_candidates"].values())
        print(f"{candidates} proposed target pump and scry instances expanded")
    if args.delayed_upkeep_draw:
        candidates = sum(len(rows) for rows in report["delayed_upkeep_draw_candidates"].values())
        print(f"{candidates} proposed target keyword and next-upkeep draw instances expanded")
    if args.source_sacrifice_reanimation:
        candidates = sum(len(rows) for rows in report["source_sacrifice_reanimation_candidates"].values())
        print(f"{candidates} proposed source-sacrifice reanimation instances expanded")
    if args.entry_support:
        candidates = sum(len(rows) for rows in report["entry_support_candidates"].values())
        print(f"{candidates} proposed source-entry Support instances expanded")
    if args.counter_base_mana:
        candidates = sum(len(rows) for rows in report["counter_base_mana_candidates"].values())
        print(f"{candidates} proposed fixed and charge-counter mana instances expanded")
    if args.sacrifice_mana_combination:
        candidates = sum(len(rows) for rows in report["sacrifice_mana_combination_candidates"].values())
        print(f"{candidates} proposed mixed-color sacrifice mana instances expanded")
    if args.mana_replacement_subtypes:
        candidates = sum(len(rows) for rows in report["mana_replacement_subtype_candidates"].values())
        print(f"{candidates} proposed matching-subtype mana replacement instances expanded")
    if args.entry_characteristic_profiles:
        candidates = sum(len(rows) for rows in report["entry_characteristic_profile_candidates"].values())
        print(f"{candidates} proposed entry characteristic profile instances expanded")
    if args.revealed_draw_payment:
        candidates = sum(len(rows) for rows in report["revealed_draw_payment_candidates"].values())
        print(f"{candidates} proposed revealed draw payment instances expanded")
    if args.graveyard_keyword_copy:
        candidates = sum(len(rows) for rows in report["graveyard_keyword_copy_candidates"].values())
        print(f"{candidates} proposed graveyard keyword copy instances expanded")
    if args.flying_protection:
        candidates = sum(len(rows) for rows in report["flying_protection_candidates"].values())
        print(f"{candidates} proposed flying protection instances expanded")
    if args.ingest:
        candidates = sum(len(rows) for rows in report["ingest_candidates"].values())
        print(f"{candidates} proposed ingest instances expanded")
    if args.damage_death_rider:
        candidates = sum(len(rows) for rows in report["damage_death_rider_candidates"].values())
        print(f"{candidates} proposed damage death-rider instances expanded")
    if args.sacrifice_land_destruction:
        candidates = sum(len(rows) for rows in report["sacrifice_land_destruction_candidates"].values())
        print(f"{candidates} proposed land sacrifice and destruction instances expanded")
    if args.activated_mill:
        candidates = sum(len(rows) for rows in report["activated_mill_candidates"].values())
        print(f"{candidates} proposed activated milling instances expanded")
    if args.activated_tap_type_union:
        candidates = sum(len(rows) for rows in report["activated_tap_type_union_candidates"].values())
        print(f"{candidates} proposed activated tap and untap instances expanded")
    if args.activated_coin_flip_pump:
        candidates = sum(len(rows) for rows in report["activated_coin_flip_pump_candidates"].values())
        print(f"{candidates} proposed coin-flip pump instances expanded")
    if args.source_pump_damage:
        candidates = sum(len(rows) for rows in report["source_pump_damage_candidates"].values())
        print(f"{candidates} proposed source-pump and activator damage instances expanded")
    if args.upkeep_damage_tap:
        candidates = sum(len(rows) for rows in report["upkeep_damage_tap_candidates"].values())
        print(f"{candidates} proposed upkeep damage and prevention instances expanded")
    if args.entry_casting_colors:
        candidates = sum(len(rows) for rows in report["entry_casting_colors_candidates"].values())
        print(f"{candidates} proposed entry casting-color instances expanded")
    if args.attached_fixed_land_type:
        candidates = sum(len(rows) for rows in report["attached_fixed_land_type_candidates"].values())
        print(f"{candidates} proposed attached land-type instances expanded")
    if args.entry_tap_stun:
        candidates = sum(len(rows) for rows in report["entry_tap_stun_candidates"].values())
        print(f"{candidates} proposed entry tap and stun instances expanded")
    if args.subtype_entry_counter:
        candidates = sum(len(rows) for rows in report["subtype_entry_counter_candidates"].values())
        print(f"{candidates} proposed subtype-entry counter instances expanded")
    if args.land_entry_life:
        candidates = sum(len(rows) for rows in report["land_entry_life_candidates"].values())
        print(f"{candidates} proposed land-entry gain instances expanded")
    if args.library_top_land:
        candidates = sum(len(rows) for rows in report["library_top_land_candidates"].values())
        print(f"{candidates} proposed library-top land instances expanded")
    if args.library_reorder:
        candidates = sum(len(rows) for rows in report["library_reorder_candidates"].values())
        print(f"{candidates} proposed library reorder instances expanded")
    if args.exile_type_union:
        candidates = sum(len(rows) for rows in report["exile_type_union_candidates"].values())
        print(f"{candidates} proposed exile type-union instances expanded")
    if args.combat_damage_draw:
        candidates = sum(len(rows) for rows in report["combat_damage_draw_candidates"].values())
        print(f"{candidates} proposed combat damage draw instances expanded")
    if args.sacrifice_toughness_life:
        candidates = sum(len(rows) for rows in report["sacrifice_toughness_life_candidates"].values())
        print(f"{candidates} proposed sacrifice toughness life instances expanded")
    if args.bounded_recruitment:
        candidates = sum(len(rows) for rows in report["bounded_recruitment_candidates"].values())
        print(f"{candidates} proposed bounded recruitment instances expanded")
    if args.instant_sorcery_discount:
        candidates = sum(len(rows) for rows in report["instant_sorcery_discount_candidates"].values())
        print(f"{candidates} proposed instant and sorcery discount instances expanded")
    if args.morph_cost_increase:
        candidates = sum(len(rows) for rows in report["morph_cost_increase_candidates"].values())
        print(f"{candidates} proposed Morph cost-increase instances expanded")
    if args.target_base_stats:
        candidates = sum(len(rows) for rows in report["target_base_stats_candidates"].values())
        print(f"{candidates} proposed targeted base-stat instances expanded")
    if args.combat_rules:
        capacity = sum(len(rows) for rows in report["block_capacity_candidates"].values())
        assignment = sum(len(rows) for rows in report["assign_as_unblocked_candidates"].values())
        provoke = sum(len(rows) for rows in report["provoke_candidates"].values())
        print(f"{capacity} proposed block capacity, {assignment} optional assignment and {provoke} Provoke instances expanded")
    if args.afterlife:
        candidates = sum(len(rows) for rows in report["afterlife_candidates"].values())
        print(f"{candidates} proposed Afterlife instances expanded")
    if args.reinforce_fabricate:
        reinforce = sum(len(rows) for rows in report["reinforce_candidates"].values())
        fabricate = sum(len(rows) for rows in report["fabricate_candidates"].values())
        print(f"{reinforce} proposed Reinforce and {fabricate} Fabricate instances expanded")
    if args.bestow:
        candidates = sum(len(rows) for rows in report["bestow_candidates"].values())
        print(f"{candidates} proposed Bestow instances expanded")
    if args.dredge_enlist:
        dredge = sum(len(rows) for rows in report["dredge_candidates"].values())
        enlist = sum(len(rows) for rows in report["enlist_candidates"].values())
        print(f"{dredge} proposed Dredge and {enlist} Enlist instances expanded")
    if args.ordinal_triggers:
        candidates = sum(len(rows) for rows in report["valiant_counter_candidates"].values())
        print(f"{candidates} proposed Valiant counter instances expanded")
    if args.death_keywords:
        candidates = sum(len(rows) for rows in report["death_keyword_candidates"].values())
        print(f"{candidates} proposed death-triggered Bolster and Incubate instances expanded")
    if args.cast_payments:
        candidates = sum(len(rows) for rows in report["cast_payment_candidates"].values())
        print(f"{candidates} proposed cast payment instances expanded")
    if args.graveyard_counters:
        candidates = sum(len(rows) for rows in report["graveyard_counter_candidates"].values())
        print(f"{candidates} proposed graveyard counter instances expanded")
    if args.forecast:
        candidates = sum(len(rows) for rows in report["forecast_candidates"].values())
        print(f"{candidates} proposed Forecast instances expanded")
    if args.end_step_absence:
        candidates = sum(len(rows) for rows in report["end_step_absence_candidates"].values())
        print(f"{candidates} proposed end-step absence instances expanded")
    if args.relative_blockers:
        candidates = sum(len(rows) for rows in report["relative_blocker_candidates"].values())
        print(f"{candidates} proposed relative blocker instances expanded")
    if args.bounded_spells:
        candidates = sum(len(rows) for rows in report["bounded_spell_candidates"].values())
        print(f"{candidates} proposed bounded spell instances expanded")
    if args.permanent_returns:
        candidates = sum(len(rows) for rows in report["permanent_return_candidates"].values())
        print(f"{candidates} proposed permanent return instances expanded")
    if args.activation_caps:
        candidates = sum(len(rows) for rows in report["activation_cap_candidates"].values())
        print(f"{candidates} proposed activation cap instances expanded")
    if args.source_control:
        candidates = sum(len(rows) for rows in report["source_control_candidates"].values())
        print(f"{candidates} proposed source control instances expanded")
    if args.attached_damage_control:
        candidates = sum(len(rows) for rows in report["attached_damage_control_candidates"].values())
        print(f"{candidates} proposed attached damage control instances expanded")
    if args.delayed_combat_destroy:
        candidates = sum(len(rows) for rows in report["delayed_combat_destroy_candidates"].values())
        print(f"{candidates} proposed delayed combat destruction instances expanded")
    if args.delayed_sacrifice_token:
        candidates = sum(len(rows) for rows in report["delayed_sacrifice_token_candidates"].values())
        print(f"{candidates} proposed delayed sacrifice token instances expanded")
    if args.per_object_activation:
        candidates = sum(len(rows) for rows in report["per_object_activation_candidates"].values())
        print(f"{candidates} proposed per-object activation instances expanded")
    if args.mandatory_creature_sacrifice:
        candidates = sum(len(rows) for rows in report["mandatory_creature_sacrifice_candidates"].values())
        print(f"{candidates} proposed mandatory creature sacrifice instances expanded")
    if args.upkeep_transform:
        candidates = sum(len(rows) for rows in report["upkeep_transform_candidates"].values())
        print(f"{candidates} proposed upkeep transform instances expanded")
    if args.saga_transform:
        candidates = sum(len(rows) for rows in report["saga_transform_candidates"].values())
        print(f"{candidates} proposed Saga transform instances expanded")
    if args.leveler_prototype:
        levelers = sum(len(rows) for rows in report["leveler_band_candidates"].values())
        prototypes = sum(len(rows) for rows in report["prototype_stack_candidates"].values())
        print(f"{levelers} proposed Level Up and {prototypes} proposed Prototype instances expanded")
    if args.meld:
        candidates = sum(len(rows) for rows in report["owned_meld_candidates"].values())
        print(f"{candidates} proposed owned-partner Meld instances expanded")
    if args.mutate:
        candidates = sum(len(rows) for rows in report["mutate_candidates"].values())
        print(f"{candidates} proposed Mutate instances expanded")
    if args.overload:
        candidates = sum(len(rows) for rows in report["overload_candidates"].values())
        print(f"{candidates} proposed Overload instances expanded")
    if args.licid:
        candidates = sum(len(rows) for rows in report["licid_candidates"].values())
        print(f"{candidates} proposed reversible Aura instances expanded")
    if args.chosen_source_type:
        candidates = sum(len(rows) for rows in report["chosen_source_type_candidates"].values())
        print(f"{candidates} proposed source creature-type replacements expanded")
    if args.declined_upkeep_sacrifice:
        candidates = sum(len(rows) for rows in report["declined_upkeep_sacrifice_candidates"].values())
        print(f"{candidates} proposed declined upkeep sacrifice instances expanded")
    if args.delayed_opponent_control:
        candidates = sum(len(rows) for rows in report["delayed_opponent_control_candidates"].values())
        print(f"{candidates} proposed delayed opponent control instances expanded")


if __name__ == "__main__":
    main()
