#[cfg(test)]
use crate::{
    AbilityAst, AbilityZone, PermanentType, ResolutionPaymentCostSpec, SourceTapCondition,
    TargetSpecPredicate, TriggerConditionSpec, TriggerControllerScope, TriggerSpec, TriggerStep,
    TriggerSubject,
};
use crate::{BasicLandType, EffectSpec, TriggerEffect, TriggerPlayer};
#[cfg(test)]
#[path = "compiler_triggers/attached_aura_trigger_contracts.rs"]
mod attached_aura_trigger_contracts;
#[cfg(test)]
pub(crate) use attached_aura_trigger_contracts::assert_attached_aura_trigger_contracts;

pub(crate) mod afflict;
pub(crate) mod alliance;
pub(crate) mod attached_attack_damage;
#[path = "compiler_triggers/attached_aura_sacrifice.rs"]
pub(crate) mod attached_aura_sacrifice;
pub(crate) mod attached_combat_draw;
pub(crate) mod attached_combat_graveyard_return;
pub(crate) mod attached_combat_life;
pub(crate) mod attached_combat_life_loss;
pub(super) mod attached_combat_mana;
pub(crate) mod attached_combat_other_keyword;
pub(crate) mod attached_combat_sacrifice;
pub(crate) mod attached_combat_sacrifice_destroy;
#[path = "compiler_triggers/attached_controller_draw_step.rs"]
pub(crate) mod attached_controller_draw_step;
pub(crate) mod attached_controller_return;
#[path = "compiler_triggers/attached_copy_upkeep.rs"]
pub(crate) mod attached_copy_upkeep;
#[path = "compiler_triggers/attached_counter_draw.rs"]
pub(crate) mod attached_counter_draw;
#[path = "compiler_triggers/attached_creature_death_return.rs"]
pub(crate) mod attached_creature_death_return;
pub(crate) mod attached_creature_type_return;
pub(crate) mod attached_damage_actions;
pub(crate) mod attached_damage_bounce;
pub(super) mod attached_damage_control;
pub(crate) mod attached_damage_destroy;
#[path = "compiler_triggers_attached_damage_history.rs"]
pub(crate) mod attached_damage_history;
pub(crate) mod attached_damage_received_life;
pub(crate) mod attached_damage_reflection;
pub(crate) mod attached_damage_sacrifice;
#[path = "compiler_triggers/attached_damage_tokens.rs"]
pub(crate) mod attached_damage_tokens;
#[path = "compiler_triggers/attached_death_discard.rs"]
pub(crate) mod attached_death_discard;
#[path = "compiler_triggers/attached_death_token.rs"]
pub(crate) mod attached_death_token;
#[path = "compiler_triggers/attached_draw.rs"]
pub(crate) mod attached_draw;
pub(crate) mod attached_end_step_damage;
pub(crate) mod attached_entry_sacrifice;
pub(crate) mod attached_event_destroy;
#[path = "compiler_triggers/attached_fixed_damage.rs"]
pub(crate) mod attached_fixed_damage;
#[path = "compiler_triggers/attached_horror_return.rs"]
pub(crate) mod attached_horror_return;
#[cfg(test)]
#[path = "compiler_triggers/attached_land_death_return.rs"]
pub(crate) mod attached_land_death_return;
pub(crate) mod attached_object_return;
pub(crate) mod attached_permanent_death_return;
#[path = "compiler_triggers/attached_permanent_entry_untap.rs"]
mod attached_permanent_entry_untap;
pub(crate) mod attached_player_combat;
#[path = "compiler_triggers/attached_return_token.rs"]
pub(crate) mod attached_return_token;
pub(super) mod attached_tap_damage;
pub(crate) mod attached_tap_damage_reattach;
pub(crate) mod attached_token;
#[cfg(test)]
#[path = "compiler_triggers/attached_token_tests.rs"]
pub(crate) mod attached_token_tests;
pub(crate) mod attached_upkeep;
pub(crate) mod attached_upkeep_copy_win;
pub(crate) mod attached_upkeep_counter_power_destroy;
pub(crate) mod attached_upkeep_damage_owner;
#[path = "compiler_triggers/attached_upkeep_random_discard_untap.rs"]
pub(crate) mod attached_upkeep_random_discard_untap;
#[path = "compiler_triggers/attached_upkeep_return_objects.rs"]
pub(crate) mod attached_upkeep_return_objects;
pub(crate) mod attached_upkeep_sacrifice_token;
pub(crate) mod attached_zone_change_return;
pub(crate) mod attached_zone_change_token;
#[path = "compiler_triggers/attached_zone_draw.rs"]
pub(crate) mod attached_zone_draw;
pub(crate) mod attacked_controller;
pub(crate) mod aura_card_capabilities;
pub(crate) mod aura_entry_tap_token;
pub(crate) mod battalion;
pub(crate) mod battle_cry;
pub(crate) mod blocked_pump;
pub(crate) mod bushido;
pub(super) mod combat_control;
mod combat_delayed;
pub(crate) mod combat_relation;
mod combat_relation_nonblack;
#[cfg(test)]
pub(crate) mod constellation;
pub(crate) mod counter_events;
#[cfg(test)]
mod damage_recipient;
pub(crate) mod entry_aura_equipment_return;
pub(crate) mod upkeep_create_token;
mod upkeep_sacrifice_any_creature;
#[cfg(test)]
pub(crate) use damage_recipient::tests::enrage_effects_compile_render_and_roundtrip_without_card_identity;
pub(crate) use upkeep_create_token::lower as lower_each_upkeep_token;
pub(crate) mod early_expansion;
#[cfg(test)]
pub(crate) mod eerie;
pub(crate) mod enchanted_player_draw;
pub(super) mod end_step;
#[path = "compiler_triggers_enter_draw.rs"]
pub(crate) mod enter_draw;
#[cfg(test)]
mod enters_attach_equipment;
#[path = "compiler_triggers/entry_attached_counter.rs"]
pub(crate) mod entry_attached_counter;
#[path = "compiler_triggers/source_combat_damage_token.rs"]
pub(crate) mod source_combat_damage_token;
pub(crate) use attached_upkeep_counter_power_destroy::lower as lower_attached_upkeep_counter_power_destroy;
#[cfg(test)]
pub(crate) use enters_attach_equipment::tests::assert_equipment_entry_attachment_compiles_and_renders;
pub(crate) use enters_pump_set::lower as lower_entry_pump_set;
pub(crate) use source_entry_return::pump_set as enters_pump_set;
pub(crate) mod attached_blocked_power_damage;
#[path = "compiler_triggers/attached_land_graveyard.rs"]
#[cfg(test)]
pub(crate) mod attached_land_graveyard;
pub(crate) mod dethrone;
pub(super) mod enters_pump_target;
pub(crate) mod entry_attached_power_damage;
pub(crate) mod entry_damage;
#[cfg(test)]
#[path = "compiler_triggers/entry_damage_land_tests.rs"]
pub(crate) mod entry_damage_land_tests;
pub(crate) mod entry_destroy;
#[cfg(test)]
pub(crate) mod entry_discard_draw;
pub(crate) mod entry_energy;
pub(crate) mod entry_energy_payment;
mod entry_investigate;
mod entry_mill;
#[cfg(test)]
mod entry_mill_aura;
pub(crate) mod entry_optional_hand_discard;
pub(crate) mod entry_other_damage;
pub(crate) mod entry_search;
pub(crate) mod entry_spell_return;
pub(crate) mod entry_tap_remove_all_counters;
pub(crate) mod entry_tapped;
pub(crate) mod entry_target_counter;
pub(crate) mod entry_unattach_equipment;
mod event_ast;
pub(crate) mod evolve;
pub(crate) mod exalted;
#[cfg(test)]
mod flurry;
pub(crate) mod graveyard_damage;
pub(crate) mod heroic;
pub(crate) mod increment;
pub(crate) mod ingest;
pub(crate) mod inspired;
#[cfg(test)]
pub(crate) mod landfall;
pub(crate) mod last_counter_removed;
#[cfg(test)]
mod life_gain_counter;
mod linked_target_exile;
#[cfg(test)]
pub(crate) use linked_target_exile::assert_support as assert_linked_target_exile_support;
pub(crate) mod magecraft;
#[path = "compiler_triggers/mana_chosen_color.rs"]
pub(crate) mod mana_chosen_color;
pub(crate) mod melee;
pub(crate) mod mentor;
pub(crate) mod multikicker;
#[path = "compiler_triggers_object_set.rs"]
mod object_set;
pub(crate) mod pack_tactics;
mod permanent_payment;
pub(crate) mod persist;
pub(crate) mod provoke;
pub(crate) mod prowess;
#[cfg(test)]
pub(crate) mod valiant;
pub use prowess::prowess_keyword;
#[cfg(test)]
pub(crate) mod rally;
pub(crate) mod repartee;
#[path = "compiler_triggers/snow_lowering.rs"]
pub(super) mod snow_lowering;
pub(crate) mod snow_mana;
pub(crate) mod soulshift;
pub(crate) mod source_attack_double_counter;
pub(crate) mod source_attack_draw;
pub(crate) mod source_attack_hand_size;
#[cfg(test)]
pub(crate) mod source_combat_counter;
pub(crate) mod source_combat_draw;
pub(super) mod source_combat_pump;
mod source_entry;
pub(crate) mod source_entry_return;
mod source_exile;
#[cfg(test)]
pub(crate) mod source_graveyard_return;
#[cfg(test)]
pub(super) use source_entry::source_entry_trigger_ast;
#[cfg(test)]
pub(crate) use source_exile::tests::source_bound_exile_compiles_renders_and_roundtrips;
pub(crate) mod source_dies_damage;
#[cfg(test)]
mod source_dies_draw;
#[cfg(test)]
pub(crate) mod source_dies_token;
#[cfg(test)]
pub(crate) use source_dies_draw::tests::assert_source_death_draw_contract;
#[path = "compiler_triggers_source_life.rs"]
pub(crate) mod source_life;
pub(crate) mod spell_cast_counter;
pub(super) mod spell_cast_pump;
#[cfg(test)]
mod spell_cast_token;
#[cfg(test)]
pub(crate) mod survival;
pub(crate) mod training;
#[path = "compiler_triggers/trigger_change_lowering.rs"]
pub(super) mod trigger_change_lowering;
pub(super) mod unblocked_poison;
#[path = "compiler_triggers/unblocked_pump_turn.rs"]
pub(crate) mod unblocked_pump_turn;
#[cfg(test)]
pub(crate) use unblocked_poison::assert_unblocked_poison_contract;
#[cfg(test)]
pub(crate) use unblocked_pump_turn::tests as unblocked_pump_turn_test_assertions;
pub(crate) mod unblocked_sacrifice;
pub(crate) mod upkeep_destroy_damage;
#[cfg(test)]
pub(crate) mod upkeep_discard;
pub(crate) mod upkeep_life_loss;
pub(crate) mod upkeep_transform;
pub(super) use combat_delayed::is_source_sacrifice_damage_pair as source_sacrifice_damage_pair;
pub(super) use combat_delayed::source_attacks_schedule_sacrifice;
pub(super) use combat_relation::color_predicate;
pub(super) use combat_relation::rampage_ability;
pub use combat_relation::rampage_keyword;
pub(super) use combat_relation_nonblack::creature_excluding_black;
pub(super) use end_step::lower_object_set_destroy as lower_end_step_object_set_destroy;
pub(crate) use event_ast::damage_trigger_ast;
pub(crate) use event_ast::source_death_trigger_ast;
pub(super) use object_set::lower_attackers_declared_object_set_destroy;

pub(crate) use event_ast::source_zone_change_effect_ast;

pub(super) fn lower_unblocked_sacrifice(
    spec: &crate::AbilitySpec,
) -> Option<vizier_rules::Program> {
    unblocked_sacrifice::lower_effects(spec)
}

#[path = "compiler_trigger_lowering.rs"]
pub(super) mod lowering;
pub(super) use attached_upkeep::lower_attached_controller_sacrifice_damage;
pub(super) use lowering::{
    lower_attached_keyword_entry, lower_combat_object_regeneration_prohibition, lower_effect,
    lower_targeted_keyword_removal, lower_unblocked_combat_damage_optional,
};
pub(super) use permanent_payment::{counter_observed_spell, lower_counter_observed_spell};

#[cfg(test)]
#[path = "compiler_triggers_tests.rs"]
mod tests;

#[cfg(test)]
pub(crate) fn assert_packet_contracts() {
    attached_combat_other_keyword::tests::attached_combat_opponent_keyword_compiles_and_renders();
    mana_chosen_color::tests::source_chosen_color_mana_trigger_queries_the_aura_source();
    attached_damage_received_life::tests::binding_agony_uses_received_damage_and_the_subjects_controller();
    attached_upkeep_damage_owner::assert_packet_contracts();
    eerie::tests::assert_contract();
    attached_object_return::tests::assert_attached_object_return_triggers_compile_and_render();
}
