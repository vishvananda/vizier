mod fixed_clause;
use crate::{
    AbilityAst, AbilityZone, BasicLandType, EffectRecipient, EffectSpec, ManaCostExpr,
    PermanentType, ResolutionPaymentCostSpec, ResolutionPaymentSpec, SourceTapCondition,
    TargetSpecPredicate, TriggerConditionSpec, TriggerControllerScope, TriggerEffect,
    TriggerPlayer, TriggerSpec, TriggerStep, TriggerSubject,
};
pub(crate) use fixed_clause::upkeep_pay_or_opponent_chosen_land;
#[cfg(feature = "oracle-grammar")]
pub(crate) use source_attack_payment::attack_pay_or_damage;
use source_entry_return::attack_payment as source_attack_payment;
#[cfg(test)]
#[path = "compiler_triggers/attached_aura_trigger_contracts.rs"]
mod attached_aura_trigger_contracts;
#[cfg(test)]
pub(crate) use attached_aura_trigger_contracts::assert_attached_aura_trigger_contracts;

pub(crate) mod afflict;
pub(crate) mod alliance;
pub(crate) mod attached_attack_attachment_counters;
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
pub(crate) mod attached_damage;
pub(crate) mod attached_damage_actions;
pub(crate) mod attached_damage_bounce;
pub(super) mod attached_damage_control;
pub(crate) mod attached_damage_destroy;
pub(crate) mod attached_damage_draw;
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
pub(crate) mod attached_object;
pub(crate) mod attached_object_return;
pub(crate) mod attached_permanent_death_return;
#[path = "compiler_triggers/attached_permanent_entry_untap.rs"]
mod attached_permanent_entry_untap;
#[cfg(feature = "oracle-grammar")]
pub(crate) use attached_permanent_entry_untap::untap_attached_if_tapped;
pub(crate) mod attached_player_combat;
#[path = "compiler_triggers/attached_return_token.rs"]
pub(crate) mod attached_return_token;
pub(super) mod attached_tap_damage;
pub(crate) mod attached_tap_damage_reattach;
pub(crate) mod attached_tap_destroy;
pub(crate) mod attached_tap_life_loss;
pub(crate) mod attached_token;
#[cfg(test)]
#[path = "compiler_triggers/attached_token_tests.rs"]
pub(crate) mod attached_token_tests;
#[path = "compiler_triggers/attached_payment_upkeep.rs"]
pub(crate) mod attached_triggers;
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
mod banding;
pub(crate) mod battalion;
pub(crate) mod battle_cry;
pub(crate) mod blocked_pump;
pub(crate) mod bushido;
#[path = "compiler_triggers_cardpack.rs"]
mod cardpack;
pub(crate) use cardpack::any_player_sacrifice_or_damage;
#[cfg(feature = "oracle-grammar")]
pub(crate) use cardpack::life_loss_sacrifice_unless_discard;
pub(super) mod combat_control;
mod combat_delayed;
pub(crate) mod combat_relation;
mod combat_relation_nonblack;
pub(crate) mod combat_role;
#[cfg(test)]
pub(crate) mod constellation;
pub(crate) mod counter_events;
#[path = "compiler_triggers_damage_history.rs"]
pub(crate) mod damage_history;
#[cfg(feature = "oracle-grammar")]
pub(crate) use damage_history::damage_history_counter;
#[cfg(test)]
mod damage_recipient;
pub(crate) mod entry_aura_equipment_return;
pub(crate) mod upkeep_create_token;
mod upkeep_sacrifice_any_creature;
#[cfg(test)]
pub(crate) use damage_recipient::tests::enrage_effects_compile_render_and_roundtrip_without_card_identity;
pub(crate) use upkeep_create_token::lower as lower_each_upkeep_token;
#[cfg(feature = "oracle-grammar")]
pub(crate) use upkeep_sacrifice_any_creature::controller_sacrifices_creature;
pub(crate) mod delayed;
#[path = "compiler_triggers_draw.rs"]
pub(crate) mod draw;
pub(crate) mod early_expansion;
#[cfg(feature = "oracle-grammar")]
pub(crate) use early_expansion::upkeep_optional_sacrifice_or_tap_damage;
#[cfg(test)]
pub(crate) mod eerie;
pub(crate) mod enchanted_player_draw;
pub(super) mod end_step;
mod end_step_source_sacrifice_if_no_attack;
#[cfg(feature = "oracle-grammar")]
pub(crate) use end_step::sacrifice_if_no_permanents;
#[cfg(feature = "oracle-grammar")]
pub(crate) use end_step_source_sacrifice_if_no_attack::sacrifice_if_no_attack;
#[path = "compiler_triggers_enter_draw.rs"]
pub(crate) mod enter_draw;
#[path = "compiler_triggers_enter_sacrifice.rs"]
pub(crate) mod enter_sacrifice;
#[cfg(feature = "oracle-grammar")]
pub(crate) use enter_sacrifice::entry_unless_creatures_sacrificed;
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
pub(crate) use entry_mill::entry_mill;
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
pub(crate) mod graveyard_return;
pub(crate) mod heroic;
#[path = "compiler_triggers_ice.rs"]
pub(crate) mod ice;
pub(crate) mod increment;
pub(crate) mod ingest;
pub(crate) mod inspired;
pub(crate) mod kicker;
pub(crate) mod kinship;
pub(super) mod land_damage;
#[cfg(test)]
pub(crate) mod landfall;
pub(crate) mod last_counter_removed;
#[cfg(test)]
mod life_gain_counter;
mod linked_target_exile;
#[cfg(test)]
pub(crate) use linked_target_exile::assert_support as assert_linked_target_exile_support;
#[cfg(feature = "oracle-grammar")]
pub(crate) use linked_target_exile::return_linked_target;
pub(crate) mod magecraft;
#[path = "compiler_triggers/mana_chosen_color.rs"]
pub(crate) mod mana_chosen_color;
pub(crate) mod melee;
pub(crate) mod mentor;
#[path = "compiler_triggers_modal.rs"]
mod modal;
#[cfg(feature = "oracle-grammar")]
pub(crate) use modal::attached_tap_modal;
#[path = "compiler_triggers_modal_entry.rs"]
pub(crate) mod modal_entry;
pub(crate) mod multikicker;
mod mutate_return;
pub(crate) use mutate_return::combat_damage_return as combat_damage_mutate_return;
#[path = "compiler_triggers_object_set.rs"]
mod object_set;
pub(crate) use object_set::source_dies_destroy_tapped_payment;
pub(crate) mod opponent_damage;
pub(crate) mod pack_tactics;
mod permanent_payment;
#[cfg(feature = "oracle-grammar")]
pub(crate) use permanent_payment::upkeep_sacrifice_lands_to_untap;
#[cfg(feature = "oracle-grammar")]
pub(crate) use permanent_payment::{
    active_player_sacrifice_upkeep, source_cast_counter_unless_sacrifice,
};
pub(crate) mod persist;
pub(crate) mod provoke;
pub(crate) mod prowess;
#[path = "compiler_triggers_step_modal.rs"]
mod step_modal;
#[cfg(feature = "oracle-grammar")]
pub(crate) use step_modal::from_spell as step_modal_from_spell;
#[cfg(test)]
pub(crate) mod valiant;
pub use prowess::prowess_keyword;
#[cfg(test)]
pub(crate) mod rally;
pub(crate) mod repartee;
pub(crate) mod resolution_object;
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
#[cfg(feature = "oracle-grammar")]
pub(crate) use enter_sacrifice::source_enters_exiles_target_ast;
#[cfg(feature = "oracle-grammar")]
pub(crate) use source_exile::target_predicate as source_exile_target_predicate;
#[cfg(test)]
pub(crate) mod source_graveyard_return;
pub(super) use source_entry::{source_entry_or_attack_trigger_ast, source_entry_trigger_ast};
#[cfg(test)]
pub(crate) use source_exile::tests::source_bound_exile_compiles_renders_and_roundtrips;
#[path = "compiler_triggers_source_damage.rs"]
mod source_damage;
pub(crate) use source_damage::colored_source_damage_controller_damage;
#[cfg(feature = "oracle-grammar")]
pub(super) use source_damage::source_damage_player_counter;
pub(crate) mod source_departure;
pub(crate) mod source_dies_damage;
#[cfg(test)]
mod source_dies_draw;
#[cfg(test)]
pub(crate) mod source_dies_token;
#[cfg(test)]
pub(crate) use source_dies_draw::tests::assert_source_death_draw_contract;
#[path = "compiler_triggers_source_life.rs"]
pub(crate) mod source_life;
pub(crate) mod spell_cast;
pub(crate) use spell_cast::spell_cast_trigger_ast;
pub(crate) mod spell_cast_counter;
pub(super) mod spell_cast_pump;
#[cfg(test)]
mod spell_cast_token;
pub(crate) mod state;
#[cfg(feature = "oracle-grammar")]
pub(crate) use state::land_play_trigger_ast;
pub(crate) use state::permanent_set_sacrifice;
#[cfg(test)]
pub(crate) mod survival;
#[path = "compiler_triggers_token_lifecycle.rs"]
pub(crate) mod token_lifecycle;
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
#[path = "compiler_triggers_upkeep_payment.rs"]
pub(crate) mod upkeep_payment;
mod upkeep_sacrifice;
pub(crate) use upkeep_sacrifice::sacrifice_unless_mill;
#[path = "compiler_triggers_upkeep_search.rs"]
pub(crate) mod upkeep_search;
pub(crate) mod upkeep_transform;
pub(crate) mod zone_change_payment;
#[cfg(feature = "oracle-grammar")]
pub(crate) use attached_blocked_power_damage::attached_blocked_power_damage;
#[cfg(feature = "oracle-grammar")]
pub(crate) use banding::source_attacks_bandmates_keyword;
#[cfg(feature = "oracle-grammar")]
pub(super) use blocked_pump::{source_becomes_blocked_pump, source_blocks_pump};
pub(super) use combat_delayed::enchanted_combat_delayed_destroy;
pub(super) use combat_delayed::is_source_sacrifice_damage_pair as source_sacrifice_damage_pair;
pub(super) use combat_delayed::{
    source_attacks_or_blocks_schedule_sacrifice_damage, source_attacks_schedule_sacrifice,
    source_combat_schedule_sacrifice,
};
pub(super) use combat_relation::rampage_ability;
pub use combat_relation::rampage_keyword;
#[cfg(feature = "oracle-grammar")]
pub(crate) use combat_relation::source_combat_block_first_strike;
pub(crate) use combat_relation::{
    blocked_count_pump, filtered_block_pump, regeneration_prohibition,
};
pub(super) use combat_relation::{color_predicate, combat_relation_delayed_destroy};
pub(super) use combat_relation::{source_blocks_keyword_pump, source_combat_block_pump};
pub(super) use combat_relation_nonblack::creature_excluding_black;
pub(super) use end_step::lower_object_set_destroy as lower_end_step_object_set_destroy;
pub(crate) use event_ast::damage_trigger_ast;
pub(crate) use event_ast::source_death_trigger_ast;
use event_ast::{
    ZoneChangeTriggerParts, zone_change_effect_trigger_ast, zone_change_sacrifice_trigger_ast,
    zone_change_trigger_ast,
};
#[cfg(feature = "oracle-grammar")]
pub(crate) use fixed_clause::return_exiled_after_sacrificing_source;
pub(super) use object_set::{
    attack_declaration_destroy, lower_attackers_declared_object_set_destroy,
};

pub(crate) use event_ast::source_zone_change_effect_ast;
#[cfg(feature = "oracle-grammar")]
pub(crate) use event_ast::source_zone_change_effects_ast;

pub(super) fn lower_unblocked_sacrifice(
    spec: &crate::AbilitySpec,
) -> Option<vizier_rules::Program> {
    unblocked_sacrifice::lower_effects(spec)
}

pub(crate) fn end_step_tap_lands_and_damage(
    land_type: crate::BasicLandType,
) -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::step_trigger_ast(
            TriggerStep::End,
            TriggerControllerScope::Any,
            SourceTapCondition::Any,
            EffectSpec::TapUntappedBasicLandsAndDealDamage {
                player: TriggerPlayer::ActivePlayer,
                land_type,
            },
        ),
        "trigger.each_player_end_step_untapped_basic_land_damage",
        "trigger.end_step_untapped_basic_land_damage",
    )
}

pub(super) fn tapped_draw_step_damage(amount: i64) -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::step_trigger_ast(
            TriggerStep::Draw,
            TriggerControllerScope::SourceController,
            SourceTapCondition::Tapped,
            EffectSpec::TriggerPlayerChange {
                effect: TriggerEffect::DealDamage {
                    player: TriggerPlayer::AbilityController,
                    amount,
                },
            },
        ),
        "trigger.controller_draw_step_tapped_source_damage",
        "trigger.draw_step_ability_controller_damage",
    )
}

pub(super) fn attached_controller_upkeep_damage(
    amount: i64,
) -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::step_trigger_ast(
            TriggerStep::Upkeep,
            TriggerControllerScope::Any,
            SourceTapCondition::Any,
            EffectSpec::UpkeepAttachedControllerDamage { amount },
        ),
        "trigger.upkeep_attached_controller_damage",
        "trigger.upkeep_attached_controller_damage",
    )
}

fn step_trigger_with_payment_ast(
    controller_scope: TriggerControllerScope,
    payer: TriggerPlayer,
    mana_cost: ManaCostExpr,
    effect: EffectSpec,
) -> AbilityAst {
    step_trigger_with_resolution_ast(
        controller_scope,
        Some(ResolutionPaymentSpec {
            cost: ResolutionPaymentCostSpec::Fixed(mana_cost),
            payer,
            effect_on: crate::ResolutionPaymentOutcome::Paid,
            repetition: crate::ResolutionPaymentRepetition::Once,
            preparation_effects: Vec::new(),
            alternate_effects: Vec::new(),
        }),
        None,
        effect,
    )
}

pub(super) fn step_trigger_with_resolution_ast(
    controller_scope: TriggerControllerScope,
    resolution_payment: Option<ResolutionPaymentSpec>,
    resolution_sacrifice: Option<crate::ResolutionSacrificeSpec>,
    effect: EffectSpec,
) -> AbilityAst {
    step_trigger_with_resolution_effects_ast(
        controller_scope,
        resolution_payment,
        resolution_sacrifice,
        vec![effect],
    )
}

fn step_trigger_with_resolution_effects_ast(
    controller_scope: TriggerControllerScope,
    resolution_payment: Option<ResolutionPaymentSpec>,
    resolution_sacrifice: Option<crate::ResolutionSacrificeSpec>,
    effects: Vec<EffectSpec>,
) -> AbilityAst {
    let mut trigger = crate::ability_spec::step_trigger_spec(
        TriggerStep::Upkeep,
        controller_scope,
        SourceTapCondition::Any,
    );
    trigger.resolution_payment = resolution_payment;
    trigger.resolution_sacrifice = resolution_sacrifice;
    crate::ability_spec::trigger_ast(trigger, effects)
}

pub(crate) fn upkeep_untap_target_and_source() -> AbilityAst {
    let trigger = crate::ability_spec::step_trigger_spec(
        TriggerStep::Upkeep,
        TriggerControllerScope::SourceController,
        SourceTapCondition::Any,
    );
    crate::ability_spec::trigger_ast_with_targets(
        trigger,
        vec![crate::ability_spec::one(
            TargetSpecPredicate::TappedCreatureControlledBy(
                crate::TargetSpecControllerRelation::OpponentOfSourceController,
            ),
        )],
        vec![
            EffectSpec::SetTapped {
                tapped: false,
                recipient: crate::EffectRecipient::Target,
            },
            EffectSpec::SetTapped {
                tapped: false,
                recipient: crate::EffectRecipient::Source,
            },
        ],
    )
}

include!("compiler_triggers_attached_entry.rs");

include!("compiler_triggers_zone_tail.rs");

include!("compiler_triggers_tail.rs");

#[path = "compiler_trigger_lowering.rs"]
pub(super) mod lowering;
pub(super) use attached_upkeep::lower_attached_controller_sacrifice_damage;
pub(super) use lowering::{
    lower_attached_keyword_entry, lower_combat_object_regeneration_prohibition, lower_effect,
    lower_targeted_keyword_removal, lower_unblocked_combat_damage_optional,
};
pub(super) use permanent_payment::lower_counter_observed_spell;

#[cfg(test)]
#[path = "compiler_triggers_tests.rs"]
mod tests;

#[cfg(test)]
pub(crate) fn assert_packet_contracts() {
    attached_combat_other_keyword::tests::attached_combat_opponent_keyword_compiles_and_renders();
    mana_chosen_color::tests::source_chosen_color_mana_trigger_queries_the_aura_source();
    attached_damage_received_life::tests::binding_agony_uses_received_damage_and_the_subjects_controller();
    attached_upkeep_damage_owner::assert_packet_contracts();
    attached_combat_life_loss::tests::attached_creature_controller_loses_life_on_attack_or_block();
    eerie::tests::assert_contract();
    attached_object_return::tests::assert_attached_object_return_triggers_compile_and_render();
}

#[cfg(test)]
pub(crate) mod render_test_support;

pub(crate) fn upkeep_sacrifice_another_creature_or_damage(
    amount: i64,
) -> (AbilityAst, &'static str, &'static str) {
    (
        step_trigger_with_resolution_ast(
            TriggerControllerScope::SourceController,
            None,
            Some(crate::ResolutionSacrificeSpec {
                unless_opponent_counters: None,
                predicate: TargetSpecPredicate::PermanentTypes(vec![PermanentType::Creature]),
                controller: TriggerPlayer::AbilityController,
                chooser: crate::ResolutionSacrificeChooser::Controller,
                exclude_source: true,
                source_only: false,
                minimum: 1,
                effect_on: crate::ResolutionSacrificeOutcome::Unavailable,
            }),
            EffectSpec::TriggerPlayerChange {
                effect: TriggerEffect::DealDamage {
                    player: TriggerPlayer::AbilityController,
                    amount,
                },
            },
        ),
        "trigger.upkeep_controller_sacrifice_another_creature_or_damage",
        "trigger.resolution_sacrifice_choice",
    )
}
