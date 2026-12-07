#[path = "compiler_optional_equipment.rs"]
mod optional_equipment;

use crate::{AbilityKind, EffectSpec, PermanentSelector, ZoneMoveDestination, ZoneMovePlacement};
use std::collections::BTreeSet;
use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, ContributionKind, IR_VERSION, IntegerComparison,
    MAXIMUM_BOUNDED_ITEMS, Operation, Program, ProgramKind, ProposalKind, QueryKind, RegionKind,
    Register, RestrictionKind, SelectorKind, ValueType,
};

include!("compiler_effects_card_extensions.rs");
#[path = "compiler_effects_attached_destroy.rs"]
mod attached_destroy;
#[path = "compiler_effects_attached_triggers.rs"]
mod attached_triggers;
#[path = "compiler_effects_composed_draw.rs"]
mod composed_draw;
#[path = "compiler_effects_granting_source_controller_sacrifice_draw.rs"]
pub(crate) mod granting_source_controller_sacrifice_draw;
#[path = "compiler_optional_target_move.rs"]
mod optional_target_move;
#[path = "compiler_ordered_object_effects.rs"]
mod ordered_object_effects;
pub(super) use ordered_object_effects::lower_ranged_tap;
#[path = "compiler_effects_source_action.rs"]
mod source_action;
pub(super) use source_action::source_bool_action_program;
#[path = "compiler_effects_target_action.rs"]
mod target_action;
#[path = "compiler_effects_target_move.rs"]
mod target_move;
pub(super) use target_action::{target_action_program, target_bool_action_program};
pub(super) fn lower_composed_effects(spec: &crate::AbilitySpec) -> Option<Program> {
    crate::compiler_trigger_controller_binding::lower_attached_tap_draw(spec)
        .or_else(|| crate::compiler_movement_results::lower(spec))
        .or_else(|| crate::compiler_trigger_controller_binding::lower_cast_payment_draw(spec))
        .or_else(|| crate::compiler_token::lower_optional(spec))
        .or_else(|| crate::compiler_cast_copy::lower_optional(spec))
        .or_else(|| attached_triggers::lower(spec))
        .or_else(|| crate::compiler_triggers::attached_controller_return::lower(spec))
        .or_else(|| crate::compiler_triggers::entry_aura_equipment_return::lower(spec))
        .or_else(|| crate::compiler_triggers::attached_object_return::lower_trigger(spec))
        .or_else(|| crate::compiler_triggers::attached_creature_death_return::lower_trigger(spec))
        .or_else(|| crate::compiler_triggers::attached_upkeep_return_objects::lower(spec))
        .or_else(|| crate::compiler_triggers::attached_upkeep_random_discard_untap::lower(spec))
        .or_else(|| granting_source_controller_sacrifice_draw::lower(spec))
        .or_else(|| crate::compiler_attached_return_token::lower(spec))
        .or_else(|| crate::compiler_triggers::lower_attached_upkeep_counter_power_destroy(spec))
        .or_else(|| crate::compiler_activated_characteristic_bundle::lower(spec))
        .or_else(|| crate::compiler_library_search::optional_attached::lower(spec))
        .or_else(|| crate::compiler_triggers::attached_end_step_damage::lower(spec))
        .or_else(|| crate::compiler_triggers::attached_creature_type_return::lower(spec))
        .or_else(|| crate::compiler_triggers::attached_zone_change_return::lower(spec))
        .or_else(|| crate::compiler_triggers::attached_token::lower(spec))
        .or_else(|| crate::compiler_parley::lower(spec))
        .or_else(|| crate::compiler_chroma_reveal::lower(spec))
        .or_else(|| crate::compiler_triggers::ingest::lower(spec))
        .or_else(|| crate::compiler_voting::lower(spec))
        .or_else(|| crate::compiler_counter_mana_convert::lower(spec))
        .or_else(|| crate::compiler_annihilator_control::lower(spec))
        .or_else(|| crate::compiler_revealed_creature::lower(spec))
        .or_else(|| crate::compiler_public_library_piles::lower(spec))
        .or_else(|| crate::compiler_bounded_player_draws::lower(spec))
        .or_else(|| crate::compiler_library_mill_walk::lower(spec))
        .or_else(|| crate::compiler_simultaneous_sacrifice::lower(spec))
        .or_else(|| crate::compiler_airbend::lower(spec))
        .or_else(|| crate::compiler_champion::lower(spec))
        .or_else(|| crate::compiler_put_attacking::lower(spec))
        .or_else(|| crate::compiler_craft::lower(spec))
        .or_else(|| crate::compiler_fabricate::lower(spec))
        .or_else(|| crate::compiler_haunt::lower(spec))
        .or_else(|| crate::compiler_kicked_entry::lower(spec))
        .or_else(|| crate::compiler_infusion::lower(spec))
        .or_else(|| crate::compiler_radiance::lower(spec))
        .or_else(|| crate::compiler_kinship::lower(spec))
        .or_else(|| crate::compiler_trigger_counter_double_power_draw::lower(spec))
        .or_else(|| crate::compiler_trigger_effect_sequence::lower(spec))
        .or_else(|| crate::compiler_trigger_effect_sequence_many::lower(spec))
        .or_else(|| crate::compiler_triggers::entry_energy::lower_composed(spec))
        .or_else(|| crate::compiler_triggers::entry_energy_payment::lower(spec))
        .or_else(|| crate::compiler_triggers::entry_tap_remove_all_counters::lower(spec))
        .or_else(|| crate::compiler_source_counter_draw::lower(spec))
        .or_else(|| crate::compiler_land_entry_return::lower(spec))
        .or_else(|| crate::compiler_public_object_move::lower(spec))
        .or_else(|| crate::compiler_learn::lower_composed(spec))
        .or_else(|| crate::compiler_copy_token::lower(spec))
        .or_else(|| crate::compiler_counter_move::lower(spec))
        .or_else(|| crate::compiler_named_conjure::lower(spec))
        .or_else(|| crate::compiler_emblem::lower(spec))
        .or_else(|| crate::compiler_discard_trigger::lower(spec))
        .or_else(|| crate::compiler_expansion::lower_state_trigger(spec))
        .or_else(|| crate::compiler_renown::lower(spec))
        .or_else(|| crate::compiler_suspect_lower::lower(spec))
        .or_else(|| crate::compiler_triggers::lower_entry_pump_set(spec))
        .or_else(|| crate::compiler_backup::lower(spec))
        .or_else(|| crate::compiler_adapt::lower(spec))
        .or_else(|| crate::compiler_blight::lower_composed(spec))
        .or_else(|| crate::compiler_draw_reveal_cast::lower(spec))
        .or_else(|| crate::compiler_resource_payment::lower(spec))
        .or_else(|| crate::compiler_bolster::lower(spec))
        .or_else(|| crate::compiler_ascend::lower_spell(spec))
        .or_else(|| composed_draw::paid_creature_damage(spec))
        .or_else(|| composed_draw::lower(spec))
        .or_else(|| crate::compiler_granted_ability::lower_composed(spec))
        .or_else(|| crate::compiler_control_bounded::lower(spec))
        .or_else(|| crate::compiler_temporary_control::lower(spec))
        .or_else(|| crate::compiler_pump_scry::lower(spec))
        .or_else(|| crate::compiler_modifier_tap::lower(spec))
        .or_else(|| crate::compiler_plot::lower(spec))
        .or_else(|| crate::compiler_case::lower_effect(spec))
        .or_else(|| crate::compiler_class::lower_effect(spec))
        .or_else(|| crate::compiler_reflexive::lower(spec))
        .or_else(|| crate::compiler_clash::lower(spec))
        .or_else(|| crate::compiler_chosen_type_pump::lower(spec))
        .or_else(|| crate::compiler_saga::lower_effect(spec))
        .or_else(|| crate::compiler_soulbond::lower(spec))
        .or_else(|| crate::compiler_rule_effect_procedure::lower_target_group(spec))
        .or_else(|| crate::compiler_connive_plan::lower_spec(spec))
        .or_else(|| crate::compiler_fight::lower(spec))
        .or_else(|| crate::compiler_damage_from_each::lower(spec))
        .or_else(|| crate::compiler_kicker::lower_draw(spec))
        .or_else(|| crate::compiler_meld_attack::lower(spec))
        .or_else(|| crate::compiler_player_life_loss::lower_composed(spec))
        .or_else(|| crate::compiler_tap_state_draw::lower_composed_effects(spec))
        .or_else(|| crate::compiler_life_draw::lower_composed_effects(spec))
        .or_else(|| crate::compiler_prowl_riders::lower(spec))
        .or_else(|| crate::compiler_populate::lower_composed(spec))
        .or_else(|| crate::compiler_proliferate::lower_composed(spec))
        .or_else(|| crate::compiler_earthbend::lower(spec))
        .or_else(|| crate::compiler_token_damage::lower(spec))
        .or_else(|| crate::compiler_enlist::lower(spec))
        .or_else(|| crate::compiler_exploit::lower(spec))
        .or_else(|| crate::compiler_endure::lower(spec))
        .or_else(|| crate::compiler_explore::lower_effects(spec))
        .or_else(|| crate::compiler_triggers::provoke::lower(spec))
        .or_else(|| crate::compiler_venture::lower_effects(spec))
        .or_else(|| crate::compiler_amass::lower_composed(spec))
        .or_else(|| crate::compiler_food::lower_destroy_then_create(spec))
        .or_else(|| crate::compiler_investigate_set::lower(spec))
        .or_else(|| crate::compiler_investigate_rider::lower(spec))
        .or_else(|| crate::compiler_power_destroy_riders::lower(spec))
        .or_else(|| crate::compiler_zone_move::lower_pair(spec))
        .or_else(|| crate::compiler_player_counters::lower(spec))
        .or_else(|| crate::compiler_incubate::lower(spec))
        .or_else(|| crate::compiler_investigate::lower(spec))
        .or_else(|| crate::compiler_initiative::lower(spec))
        .or_else(|| crate::compiler_job_select::lower(spec))
        .or_else(|| crate::compiler_conditional_toughness_pump::lower_effects(spec))
        .or_else(|| optional_equipment::lower(spec))
        .or_else(|| crate::compiler_tap::lower_tap_target_for_mana_value(spec))
        .or_else(|| crate::compiler_activated::lower_tapped_graveyard_exile(spec))
        .or_else(|| lower_exile_target_and_gain_life(spec))
        .or_else(|| lower_conditional_counter_or_destroy(spec))
        .or_else(|| crate::compiler_counter_conditional::lower(spec))
        .or_else(|| lower_text_change_and_grant_ability(spec))
        .or_else(|| crate::compiler_value_choice::lower_chosen_landwalk_effect(spec))
        .or_else(|| crate::compiler_snow_land::lower_destroy_target_snow_rider(spec))
        .or_else(|| crate::compiler_destruction::lower_effects(spec))
        .or_else(|| crate::compiler_mana::lower_composed(spec))
        .or_else(|| crate::compiler_mana::next_untap::lower(spec))
        .or_else(|| crate::compiler_counter_placement::lower(spec))
        .or_else(|| crate::compiler_counter_set::lower(spec))
        .or_else(|| crate::compiler_target_counter_bundle::lower(spec))
        .or_else(|| crate::compiler_token::lower_alternative_counted_life(spec))
        .or_else(|| lower_ice_composed_effect(spec))
        .or_else(|| crate::compiler_mana::lower_mana_damage(spec))
        .or_else(|| crate::compiler_activated::lower_sacrifice_creature_counter_subtype_bonus(spec))
        .or_else(|| crate::compiler_activated::lower_additional_cost_effects(spec))
        .or_else(|| crate::compiler_subgame::lower(spec))
        .or_else(|| crate::compiler_destruction_replacement::lower_spec(spec))
        .or_else(|| crate::compiler_target_redirection::lower_spec(spec))
        .or_else(|| crate::compiler_activated::lower_self_keyword_next_untap_and_tap(spec))
        .or_else(|| crate::compiler_tap_next_untap::lower(spec))
        .or_else(|| crate::compiler_untap_step::lower_spec(spec))
        .or_else(|| crate::compiler_combat_protection::lower_effect(spec))
        .or_else(|| crate::compiler_land_counter_choice::lower_effect(spec))
        .or_else(|| crate::compiler_combat_partition::lower_unblocked_optional_damage(spec))
        .or_else(|| crate::compiler_animation::lower_spec(spec))
        .or_else(|| crate::compiler_control_related::lower(spec))
        .or_else(|| crate::compiler_control::lower_control_target_forgoing_combat_damage(spec))
        .or_else(|| crate::compiler_continuous_effect::controller_resolution(spec))
        .or_else(|| crate::compiler_source_counters::lower_counter_color_effects(spec))
        .or_else(|| crate::compiler_source_counters::lower_composed_effects(spec))
        .or_else(|| crate::compiler_player_events::lower(spec))
        .or_else(|| crate::compiler_speed::lower_composed(spec))
        .or_else(|| crate::compiler_prevention::lower_composed_effects(spec))
        .or_else(|| crate::compiler_triggers::source_combat_draw::lower(spec))
        .or_else(|| crate::compiler_triggers::attached_player_combat::lower(spec))
        .or_else(|| crate::compiler_triggers::source_combat_damage_token::lower(spec))
        .or_else(|| crate::compiler_triggers::attached_event_destroy::lower(spec))
        .or_else(|| crate::compiler_triggers::attached_tap_damage_reattach::lower(spec))
        .or_else(|| crate::compiler_triggers::last_counter_removed::lower(spec))
        .or_else(|| crate::compiler_triggers::lower_attached_controller_sacrifice_damage(spec))
        .or_else(|| crate::compiler_triggers::lower_targeted_keyword_removal(&spec.effects))
        .or_else(|| crate::compiler_triggers::lower_attackers_declared_object_set_destroy(spec))
        .or_else(|| crate::compiler_triggers::lower_end_step_object_set_destroy(spec))
        .or_else(|| {
            crate::compiler_triggers::attached_fixed_damage::lower_attached_object_damage(spec)
        })
        .or_else(|| crate::compiler_triggers::lower_attached_keyword_entry(&spec.effects))
        .or_else(|| crate::compiler_triggers::upkeep_destroy_damage::lower(&spec.effects))
        .or_else(|| crate::compiler_triggers::upkeep_life_loss::lower(spec))
        .or_else(|| crate::compiler_upkeep::lower_opponent_control(spec))
        .or_else(|| crate::compiler_triggers::lower_unblocked_combat_damage_optional(spec))
        .or_else(|| crate::compiler_triggers::lower_unblocked_sacrifice(spec))
        .or_else(|| {
            crate::compiler_triggers::lowering::lower_attached_controller_damage_and_tap(
                &spec.effects,
            )
        })
        .or_else(|| {
            crate::compiler_triggers::lowering::lower_source_tap_and_controller_damage(
                &spec.effects,
            )
        })
        .or_else(|| crate::compiler_triggers::lowering::lower_controller_and_creature_damage(spec))
        .or_else(|| target_move::lower_trigger(spec))
        .or_else(|| crate::compiler_waterbend::lower(spec))
        .or_else(|| crate::compiler_triggers::multikicker::lower(spec))
        .or_else(|| crate::compiler_mana::lower_effects(spec))
        .or_else(|| crate::compiler_discard_revealed::lower(spec))
        .or_else(|| crate::compiler_discard::lower_effects(spec))
        .or_else(|| {
            crate::compiler_triggers::lowering::lower_unblocked_attacker_remove(&spec.effects)
        })
        .or_else(|| {
            crate::compiler_triggers::lowering::lower_optional_target_and_source_untap(spec)
        })
        .or_else(|| crate::compiler_ordered_zones::lower_effects(spec))
        .or_else(|| crate::compiler_counter::lower_distribute_counters(spec))
        .or_else(|| crate::compiler_resolution_movement::lower_effects(spec))
        .or_else(|| crate::compiler_resolution_selection::lower_effects(spec))
        .or_else(|| crate::compiler_resolution_object::lower_effects(spec))
        .or_else(|| crate::compiler_target_player::lower_effects(&spec.effects))
        .or_else(|| crate::compiler_damage_targeted_set::lower_effects(spec))
        .or_else(|| crate::compiler_activated_damage::lower(spec))
        .or_else(|| crate::compiler_damage_attached_source::lower_effects(spec))
        .or_else(|| crate::compiler_damage::power_target::lower(spec))
        .or_else(|| crate::compiler_damage_source_power::lower(spec))
        .or_else(|| crate::compiler_damage::lower_effects(spec))
        .or_else(|| crate::compiler::lower_damage_scry(spec))
        .or_else(|| crate::compiler_optional_destruction::lower_effects(spec))
        .or_else(|| crate::compiler_schedule::lower_effects(spec))
        .or_else(|| ordered_object_effects::lower(spec))
}
fn lower_ice_composed_effect(spec: &crate::AbilitySpec) -> Option<Program> {
    if let [
        EffectSpec::BinaryBranch {
            kind: crate::BinaryBranchKind::PermanentCountParity,
            success,
            failure,
        },
    ] = spec.effects.as_slice()
    {
        return crate::compiler_continuous_effect::permanent_count_parity_resolution(
            success, failure,
        );
    }
    if let [EffectSpec::ScalarValueChoice(choice)] = spec.effects.as_slice()
        && *choice == crate::compiler_value_choice::optional_source_colors()
    {
        return Some(vizier_content_magic::chosen_colors::trigger_resolution());
    }
    None
}

fn lower_conditional_counter_or_destroy(spec: &crate::AbilitySpec) -> Option<Program> {
    let [EffectSpec::CounterOrDestroyTarget] = spec.effects.as_slice() else {
        return None;
    };
    let [target] = spec.targets.as_slice() else {
        return None;
    };
    let crate::TargetSpecPredicate::SpellOrPermanentColorConditional(color) = target.predicate
    else {
        return None;
    };
    Some(conditional_counter_or_destroy_program(&[color]))
}

pub(super) fn lower_supplemental_effect(effect: &EffectSpec, kind: AbilityKind) -> Option<Program> {
    crate::compiler_destroy_related_blockers::lower_effect(effect, kind)
        .or_else(|| crate::compiler_object_count::effect(effect, kind))
        .or_else(|| crate::compiler_vivid::lower_effect(effect))
        .or_else(|| crate::compiler_countered_creatures::lower_draw(effect))
        .or_else(|| crate::compiler_amass::lower_effect(effect, kind))
        .or_else(|| crate::compiler_linked_exile_mana::lower_effect(effect))
        .or_else(|| crate::compiler_destruction_payment_choice::lower_effect(effect, kind))
        .or_else(|| crate::compiler_land_type::lower_permanent_effect(effect))
        .or_else(|| crate::compiler_land_type::lower_until_source_leaves_effect(effect))
        .or_else(|| crate::compiler_draw_observation::lower_effect(effect))
        .or_else(|| crate::compiler_object_set_move::lower_effect(effect))
        .or_else(|| crate::compiler_source_counters::lower_effect(effect, kind))
        .or_else(|| crate::compiler_mana_replacement::lower_effect(effect))
        .or_else(|| crate::compiler_triggers::lower_effect(effect))
        .or_else(|| crate::compiler_land_type::lower_effect(effect, kind))
        .or_else(|| crate::compiler_entry_discard::lower(effect))
        .or_else(|| crate::compiler_discard::lower_effect(effect, kind))
        .or_else(|| crate::compiler_target_prevention::lower_effect(effect))
        .or_else(|| crate::compiler_prevention::lower_effect(effect))
        .or_else(|| crate::compiler_ante::lower_effect(effect))
        .or_else(|| crate::compiler_hand_reset::lower_effect(effect, kind))
        .or_else(|| crate::compiler_draw_replacement::lower_effect(effect))
        .or_else(|| crate::compiler_library_search::lower_effect(effect))
        .or_else(|| crate::compiler_turn_damage::lower_effect(effect))
        .or_else(|| crate::compiler_damage::lower_effect(effect))
        .or_else(|| crate::compiler_phasing::lower_effect(effect, kind))
        .or_else(|| crate::compiler_linked_exile::lower_effect(effect, kind))
        .or_else(|| crate::compiler_global_attack::lower_effect(effect))
        .or_else(|| crate::compiler_global_cast_flash::lower_effect(effect))
        .or_else(|| crate::compiler_rule_effect_procedure::lower_effect(effect))
        .or_else(|| crate::compiler_combat_assignment::lower_effect(effect))
        .or_else(|| crate::compiler_connive::lower_effect(effect, kind))
        .or_else(|| crate::compiler_activated::lower_effect(effect))
        .or_else(|| crate::compiler_mana::lower_effect(effect))
        .or_else(|| crate::compiler_costs::lower_effect(effect))
        .or_else(|| crate::compiler_object_set_controlled::lower(effect, kind))
        .or_else(|| crate::compiler_object_set::lower_effect(effect, kind))
}

pub(super) fn lower_direct_effect(
    effect: &EffectSpec,
    kind: AbilityKind,
    mana_ability: bool,
) -> Option<Program> {
    crate::compiler_room::lower(effect, kind)
        .or_else(|| crate::compiler_learn::lower(effect, kind))
        .or_else(|| crate::compiler_recruit::lower(effect, kind))
        .or_else(|| crate::compiler_monarch::lower(effect, kind))
        .or_else(|| crate::compiler_discard_followup::lower(effect, kind))
        .or_else(|| crate::compiler_blight::lower_effect(effect, kind))
        .or_else(|| crate::compiler_extort::lower(effect, kind))
        .or_else(|| crate::compiler_flip::lower_effect(effect, kind))
        .or_else(|| crate::compiler_exert::lower_effect(effect, kind))
        .or_else(|| crate::compiler_prepare::lower_effect(effect, kind))
        .or_else(|| crate::compiler_cascade::lower_effect(effect))
        .or_else(|| crate::compiler_discover::lower_effect(effect, kind))
        .or_else(|| crate::compiler_monstrosity::lower_effect(effect, kind))
        .or_else(|| crate::compiler_populate::lower_effect(effect, kind))
        .or_else(|| crate::compiler_saddle::lower_effect(effect, kind))
        .or_else(|| crate::compiler_proliferate::lower_effect(effect, kind))
        .or_else(|| crate::compiler_time_travel::lower_effect(effect, kind))
        .or_else(|| lower_destruction(effect))
        .or_else(|| lower_mana(effect, mana_ability))
        .or_else(|| crate::compiler_each_player::lower_effect(effect))
        .or_else(|| crate::compiler_rule_effect::lower_effect(effect, kind))
        .or_else(|| crate::compiler_counter::lower_effect(effect))
        .or_else(|| crate::compiler_detach_attached_object::lower_effect(effect, kind))
        .or_else(|| crate::compiler_triggers::entry_target_counter::lower(effect, kind))
        .or_else(|| lower_trigger_subject_zone_move(effect, kind))
        .or_else(|| crate::compiler_draw_each_player::lower(effect, kind))
        .or_else(|| lower_simple_effect(effect))
        .or_else(|| lower_supplemental_effect(effect, kind))
        .or_else(|| crate::compiler_static::lower_effect(effect))
}

/// A triggered ability returns the object its trigger observed, where the same
/// move in a spell's resolution would return a chosen target.
fn lower_trigger_subject_zone_move(effect: &EffectSpec, kind: AbilityKind) -> Option<Program> {
    (kind == AbilityKind::Triggered
        && matches!(
            effect,
            EffectSpec::Primitive(crate::EffectPrimitive::MoveTarget(crate::TargetMoveSpec {
                destination: ZoneMoveDestination::OwnerHand,
                granted: None,
                optional: false,
                exile_on_departure: false,
            }))
        ))
    .then(|| crate::compiler_triggers::lower_effect(effect))
    .flatten()
}

fn lower_simple_effect(effect: &EffectSpec) -> Option<Program> {
    if let Some(program) = crate::compiler_count_scaled::lower_mana(effect) {
        return Some(program);
    }
    if let Some(program) = crate::compiler_domain::lower_player_effect(effect) {
        return Some(program);
    }
    match effect {
        EffectSpec::CopyTargetSpell(crate::SpellCopySpec::SourceOnceWithLoyaltyX) => {
            Some(vizier_content_magic::casualty::copy_with_loyalty_x_program())
        }
        EffectSpec::CopyTargetSpell(crate::SpellCopySpec::SourceActivatedAbility) => {
            Some(crate::compiler_copy_activation::program())
        }
        EffectSpec::CopyTargetSpell(crate::SpellCopySpec::SourceOnce) => {
            Some(vizier_content_magic::casualty::copy_program())
        }
        EffectSpec::CopyTargetSpell(
            crate::SpellCopySpec::SourceForConspirePayment
            | crate::SpellCopySpec::SourceForPriorCasts
            | crate::SpellCopySpec::SourceForReplicatePayments(_),
        ) => Some(crate::compiler_cast_copy::lower()),
        EffectSpec::CopyTargetSpell(crate::SpellCopySpec::Target { replacement_colors }) => Some(
            crate::compiler_copy::lower_target_spell(replacement_colors.as_deref()),
        ),
        EffectSpec::CounterTarget(crate::EffectRecipient::TriggerEventObject) => {
            Some(counter_observed_spell_program())
        }
        EffectSpec::RedirectTarget => Some(crate::compiler_copy::lower_target_reassignment()),
        EffectSpec::BecomeCopyTargetCreature => Some(crate::compiler_copy::lower_upkeep_recopy()),
        EffectSpec::ExileTargetGainLifeEqualPower => Some(exile_target_gain_life_program()),
        EffectSpec::Primitive(crate::EffectPrimitive::MoveTarget(movement)) => {
            zone_move_program(movement)
        }
        EffectSpec::SetColor(color) => {
            Some(crate::compiler_continuous_effect::color_resolution(*color))
        }
        EffectSpec::ModifySupertype { add, .. } => Some(
            crate::compiler_continuous_effect::supertype_resolution(*add),
        ),
        EffectSpec::SetControllerToUniqueGreatestLifePlayer {
            recipient: crate::EffectRecipient::Source,
        } => Some(crate::compiler_continuous_effect::unique_life_leader_controller_resolution()),
        EffectSpec::ChangeTextWords(domain) => Some(public_target_decision_program(
            ActionKind::ChooseTextWordSubstitution,
            Some(*domain as i64),
        )),
        EffectSpec::GiveAbility {
            recipient: crate::EffectRecipient::Target,
            ..
        } => Some(crate::compiler_continuous_effect::target_resolution(
            crate::EffectDuration::Permanent,
        )),
        EffectSpec::ScalarValueChoice(choice) => crate::compiler_value_choice::lower(choice),
        EffectSpec::GrantExtraTurn => Some(player_action_program(
            ActionKind::GrantExtraTurn,
            ProgramKind::Resolution,
        )),
        _ => None,
    }
}

fn lower_text_change_and_grant_ability(spec: &crate::AbilitySpec) -> Option<Program> {
    let [
        EffectSpec::ChangeTextWords(domain),
        EffectSpec::GiveAbility {
            recipient: crate::EffectRecipient::Target,
            ..
        },
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    let target = Register::new(0, ValueType::Target);
    let ability = Register::new(1, ValueType::Ability);
    let domain_register = Register::new(2, ValueType::Int);
    let duration = Register::new(3, ValueType::Duration);
    Some(Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![target, ability],
        captures: crate::compiler_continuous_captures::target_effect_captures(),
        required_capabilities: BTreeSet::from([
            Capability::TargetValidation,
            Capability::PlayerDecision,
            Capability::CoreAction(ActionKind::ChooseTextWordSubstitution),
            Capability::CoreAction(ActionKind::CreateContinuousEffect),
        ]),
        operations: vec![
            Operation::ValidateTarget {
                target,
                target_spec: 1,
            },
            Operation::ConstInt {
                out: domain_register,
                value: *domain as i64,
            },
            Operation::ApplyAction {
                kind: ActionKind::ChooseTextWordSubstitution,
                inputs: vec![target, domain_register],
                continuation_slot: Some(0),
                item_bound: 1,
            },
            Operation::Capture {
                capture_tag: crate::compiler_continuous_effect::TARGET_CAPTURE,
                value: target,
            },
            Operation::ConstDuration {
                out: duration,
                value: vizier_rules::DurationKind::Permanent,
            },
            Operation::ApplyAction {
                kind: ActionKind::CreateContinuousEffect,
                inputs: vec![ability, duration],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    })
}

#[path = "compiler_effects_mana.rs"]
mod mana;
pub(super) use mana::lower_mana;

fn mana_choice_program(choices: &[Vec<crate::ManaColor>]) -> Option<Program> {
    if choices.len() < 2 || choices.iter().any(Vec::is_empty) {
        return None;
    }
    let discriminators = choices
        .iter()
        .map(|choice| choice[0])
        .collect::<BTreeSet<_>>();
    if discriminators.len() != choices.len() {
        return None;
    }
    let maximum = choices.iter().map(Vec::len).max()?;
    let stride = maximum.checked_mul(2)?.checked_add(2)?;
    let player = Register::new(0, ValueType::Player);
    let resource = Register::new(1, ValueType::Int);
    let mut tail = Vec::new();
    for (index, choice) in choices.iter().enumerate().rev() {
        let base = 2_u16.checked_add(u16::try_from(index.checked_mul(stride)?).ok()?)?;
        let discriminator = Register::new(base, ValueType::Int);
        let condition = Register::new(base.checked_add(1)?, ValueType::Bool);
        let mut then_operations = Vec::with_capacity(choice.len() * 3);
        for (offset, color) in choice.iter().enumerate() {
            let offset = u16::try_from(offset).ok()?.checked_mul(2)?;
            let color_register =
                Register::new(base.checked_add(2)?.checked_add(offset)?, ValueType::Int);
            let amount_register =
                Register::new(color_register.index.checked_add(1)?, ValueType::Int);
            then_operations.extend([
                Operation::ConstInt {
                    out: color_register,
                    value: *color as i64,
                },
                Operation::ConstInt {
                    out: amount_register,
                    value: 1,
                },
                Operation::ApplyAction {
                    kind: ActionKind::AddResource,
                    inputs: vec![player, color_register, amount_register],
                    continuation_slot: None,
                    item_bound: 1,
                },
            ]);
        }
        tail = vec![
            Operation::ConstInt {
                out: discriminator,
                value: choice[0] as i64,
            },
            Operation::CompareInt {
                out: condition,
                left: resource,
                right: discriminator,
                comparison: IntegerComparison::Equal,
            },
            Operation::If {
                condition,
                then_operations,
                else_operations: tail,
            },
        ];
    }
    tail.push(Operation::Return);
    Some(Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::ActivatedCost,
        parameters: vec![player, resource],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([Capability::CoreAction(ActionKind::AddResource)]),
        operations: tail,
    })
}

pub(super) fn resource_action_program(
    fixed_resource: Option<i64>,
    amount_value: i64,
    kind: ProgramKind,
) -> Program {
    resource_action_program_for(ActionKind::AddResource, fixed_resource, amount_value, kind)
}

fn resource_action_program_for(
    action: ActionKind,
    fixed_resource: Option<i64>,
    amount_value: i64,
    kind: ProgramKind,
) -> Program {
    debug_assert_eq!(
        action.contract().inputs,
        &[ValueType::Player, ValueType::Int, ValueType::Int]
    );
    let player = Register::new(0, ValueType::Player);
    let resource = Register::new(1, ValueType::Int);
    let amount = Register::new(2, ValueType::Int);
    let mut parameters = vec![player];
    let mut operations = Vec::new();
    if let Some(value) = fixed_resource {
        operations.push(Operation::ConstInt {
            out: resource,
            value,
        });
    } else {
        parameters.push(resource);
    }
    operations.extend([
        Operation::ConstInt {
            out: amount,
            value: amount_value,
        },
        Operation::ApplyAction {
            kind: action,
            inputs: vec![player, resource, amount],
            continuation_slot: None,
            item_bound: 1,
        },
        Operation::Return,
    ]);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind,
        parameters,
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([Capability::CoreAction(action)]),
        operations,
    }
}

pub(super) fn player_action_program(action: ActionKind, kind: ProgramKind) -> Program {
    debug_assert_eq!(action.contract().inputs, &[ValueType::Player]);
    let mut required_capabilities = BTreeSet::from([Capability::CoreAction(action)]);
    required_capabilities.extend(action.contract().required_capabilities.iter().copied());
    let player = Register::new(0, ValueType::Player);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind,
        parameters: vec![player],
        captures: Vec::new(),
        required_capabilities,
        operations: vec![
            Operation::ApplyAction {
                kind: action,
                inputs: vec![player],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    }
}

pub(super) fn sacrifice_objects_or_lose_program() -> Program {
    let player = Register::new(0, ValueType::Player);
    let count = Register::new(1, ValueType::Int);
    let battlefield = Register::new(2, ValueType::Region);
    let permanents = Register::new(3, ValueType::ObjectSet);
    let controlled = Register::new(4, ValueType::ObjectSet);
    let nontokens = Register::new(5, ValueType::ObjectSet);
    let selected = Register::new(6, ValueType::ObjectSet);
    let performed = Register::new(7, ValueType::Int);
    let shortfall = Register::new(8, ValueType::Bool);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![player, count],
        captures: vizier_content_magic::selected_sacrifice::CAPTURES.to_vec(),
        required_capabilities: BTreeSet::from([
            Capability::CandidateSelection,
            Capability::PlayerDecision,
            Capability::RegionQuery,
            Capability::ZoneMoveProposal,
            Capability::CoreAction(ActionKind::ObjectSelection),
            Capability::CoreAction(ActionKind::BatchSacrifice),
            Capability::CoreAction(ActionKind::LoseGame),
        ]),
        operations: vec![
            Operation::ResolveRegion {
                out: battlefield,
                kind: RegionKind::Battlefield,
                owner: None,
            },
            Operation::Select {
                out: permanents,
                selector: SelectorKind::ObjectsInRegion,
                inputs: vec![battlefield],
                maximum: MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::Select {
                out: controlled,
                selector: SelectorKind::ObjectsInSetControlledByPlayer,
                inputs: vec![permanents, player],
                maximum: MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::Select {
                out: nontokens,
                selector: SelectorKind::ObjectsInSetWithoutTokens,
                inputs: vec![controlled],
                maximum: MAXIMUM_BOUNDED_ITEMS,
            },
        ]
        .into_iter()
        .chain(vizier_content_magic::selected_sacrifice::operations(
            player, nontokens, count, selected,
        ))
        .chain([
            Operation::LoadCapture {
                out: performed,
                capture_tag: vizier_rules::PERFORMED_SACRIFICES_CAPTURE,
            },
            Operation::CompareInt {
                out: shortfall,
                left: performed,
                right: count,
                comparison: vizier_rules::IntegerComparison::LessThan,
            },
            Operation::If {
                condition: shortfall,
                then_operations: vec![Operation::ApplyAction {
                    kind: ActionKind::LoseGame,
                    inputs: vec![player],
                    continuation_slot: None,
                    item_bound: 1,
                }],
                else_operations: Vec::new(),
            },
            Operation::Return,
        ])
        .collect(),
    }
}

pub(super) fn inspect_hand_program(kind: ProgramKind, random_card: bool) -> Program {
    let player = Register::new(0, ValueType::Player);
    let viewer = Register::new(1, ValueType::Player);
    let random = Register::new(2, ValueType::Bool);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind,
        parameters: vec![player, viewer],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([Capability::CoreAction(ActionKind::InspectHand)]),
        operations: vec![
            Operation::ConstBool {
                out: random,
                value: random_card,
            },
            Operation::ApplyAction {
                kind: ActionKind::InspectHand,
                inputs: vec![viewer, player, random],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    }
}

pub(super) fn lower_destruction(effect: &EffectSpec) -> Option<Program> {
    attached_destroy::lower(effect).or_else(|| match effect {
        EffectSpec::DestroyObject {
            recipient: crate::EffectRecipient::Target,
            regeneration_allowed,
        } => Some(target_bool_action_program(
            ActionKind::DestroyObject,
            *regeneration_allowed,
            ProgramKind::Resolution,
        )),
        EffectSpec::DestroyObject {
            recipient: crate::EffectRecipient::Source,
            regeneration_allowed,
        } => Some(source_bool_action_program(
            ActionKind::DestroyObject,
            *regeneration_allowed,
            ProgramKind::TriggerResolution,
        )),
        EffectSpec::DestroyAll {
            selector,
            regeneration_allowed,
        } => Some(destroy_all_program(selector, *regeneration_allowed)),
        EffectSpec::ResolveLandDestructionPayment {
            selector,
            regeneration_allowed,
            damage,
            payment,
        } => Some(crate::compiler_destruction_payment::destroy_all_then_damage_controllers_unless_paid_program(
            selector,
            *regeneration_allowed,
            *damage,
            *payment,
        )),
        _ => None,
    })
}

pub(super) fn source_sacrifice_program(kind: ProgramKind) -> Program {
    let source = Register::new(0, ValueType::Target);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind,
        parameters: vec![source],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::TargetValidation,
            Capability::CoreAction(ActionKind::SacrificeObject),
        ]),
        operations: vec![
            Operation::ValidateTarget {
                target: source,
                target_spec: vizier_rules::CONTROLLED_SOURCE_OBJECT_TARGET_SPEC,
            },
            Operation::ApplyAction {
                kind: ActionKind::SacrificeObject,
                inputs: vec![source],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    }
}

pub(super) fn set_tapped(tapped: bool, triggered: bool) -> Program {
    target_bool_action_program(
        ActionKind::SetObjectTapped,
        tapped,
        if triggered {
            ProgramKind::TriggerResolution
        } else {
            ProgramKind::Resolution
        },
    )
}

pub(super) fn choose_tapped_state() -> Program {
    public_target_decision_program(ActionKind::ChooseTappedState, None)
}

fn public_target_decision_program(kind: ActionKind, operand: Option<i64>) -> Program {
    debug_assert!(matches!(
        (kind, operand),
        (ActionKind::ChooseTextWordSubstitution, Some(_)) | (ActionKind::ChooseTappedState, None)
    ));
    let target = Register::new(0, ValueType::Target);
    let mut inputs = vec![target];
    let mut operations = vec![Operation::ValidateTarget {
        target,
        target_spec: 1,
    }];
    if let Some(value) = operand {
        let operand = Register::new(1, ValueType::Int);
        inputs.push(operand);
        operations.push(Operation::ConstInt {
            out: operand,
            value,
        });
    }
    operations.extend([
        Operation::ApplyAction {
            kind,
            inputs,
            continuation_slot: Some(0),
            item_bound: 1,
        },
        Operation::Return,
    ]);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![target],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::TargetValidation,
            Capability::PlayerDecision,
            Capability::CoreAction(kind),
        ]),
        operations,
    }
}

pub(super) fn targeted_damage(amount_value: i64, source_controller_damage: Option<i64>) -> Program {
    let Some(controller_amount) = source_controller_damage else {
        return multi_targeted_damage(amount_value, 1);
    };
    let target = Register::new(0, ValueType::Target);
    let controller = Register::new(1, ValueType::Player);
    let target_amount = Register::new(2, ValueType::Int);
    let controller_amount_register = Register::new(3, ValueType::Int);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![target, controller],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::TargetValidation,
            Capability::DamageProposal,
        ]),
        operations: vec![
            Operation::ValidateTarget {
                target,
                target_spec: 1,
            },
            Operation::ConstInt {
                out: target_amount,
                value: amount_value,
            },
            Operation::ConstInt {
                out: controller_amount_register,
                value: controller_amount,
            },
            Operation::Simultaneous {
                maximum: 2,
                operations: vec![
                    Operation::ProposeEvent {
                        kind: ProposalKind::Damage,
                        inputs: vec![target, target_amount],
                    },
                    Operation::ProposeEvent {
                        kind: ProposalKind::Damage,
                        inputs: vec![controller, controller_amount_register],
                    },
                ],
            },
            Operation::Return,
        ],
    }
}

include!("compiler_effects_ice.rs");

pub(super) fn targeted_damage_and_life_gain(damage_amount: i64, life_amount: i64) -> Program {
    let target = Register::new(0, ValueType::Target);
    let controller = Register::new(1, ValueType::Player);
    let damage = Register::new(2, ValueType::Int);
    let life = Register::new(3, ValueType::Int);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![target, controller],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::TargetValidation,
            Capability::DamageProposal,
            Capability::LifeChangeProposal,
        ]),
        operations: vec![
            Operation::ValidateTarget {
                target,
                target_spec: 1,
            },
            Operation::ConstInt {
                out: damage,
                value: damage_amount,
            },
            Operation::ProposeEvent {
                kind: ProposalKind::Damage,
                inputs: vec![target, damage],
            },
            Operation::ConstInt {
                out: life,
                value: life_amount,
            },
            Operation::ProposeEvent {
                kind: ProposalKind::LifeChange,
                inputs: vec![controller, life],
            },
            Operation::Return,
        ],
    }
}

pub(super) fn multi_targeted_damage(amount_value: i64, target_count: u32) -> Program {
    let target_count = u16::try_from(target_count).expect("target count");
    let parameters = (0..target_count)
        .map(|index| Register::new(index, ValueType::Target))
        .collect::<Vec<_>>();
    let amount = Register::new(target_count, ValueType::Int);
    let mut operations = parameters
        .iter()
        .copied()
        .map(|target| Operation::ValidateTarget {
            target,
            target_spec: 1,
        })
        .collect::<Vec<_>>();
    operations.push(Operation::ConstInt {
        out: amount,
        value: amount_value,
    });
    operations.extend(
        parameters
            .iter()
            .copied()
            .map(|target| Operation::ProposeEvent {
                kind: ProposalKind::Damage,
                inputs: vec![target, amount],
            }),
    );
    operations.push(Operation::Return);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters,
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::TargetValidation,
            Capability::DamageProposal,
        ]),
        operations,
    }
}

pub(crate) fn permanent_selector_ir(selector: &PermanentSelector) -> (SelectorKind, i64) {
    match selector {
        PermanentSelector::CardTypes(permanent_types)
        | PermanentSelector::CardTypesAtMostManaValue(permanent_types, _) => (
            SelectorKind::ObjectsInRegionByCardType,
            i64::from(permanent_types.iter().fold(0_u8, |mask, permanent_type| {
                mask | permanent_type.runtime_bit()
            })),
        ),
        PermanentSelector::CardTypesWithoutColor(permanent_types, _) => (
            SelectorKind::ObjectsInRegionByCardTypeWithoutColor,
            i64::from(permanent_types.iter().fold(0_u8, |mask, permanent_type| {
                mask | permanent_type.runtime_bit()
            })),
        ),
        PermanentSelector::BasicLandTypes(subtypes) => (
            SelectorKind::ObjectsInRegionByBasicLandType,
            i64::from(
                subtypes
                    .iter()
                    .fold(0_u8, |mask, subtype| mask | subtype.runtime_bit()),
            ),
        ),
    }
}

include!("compiler_effects_zone_move.rs");

fn exile_target_gain_life_program() -> Program {
    let target = Register::new(0, ValueType::Target);
    let controller = Register::new(1, ValueType::Player);
    let power = Register::new(2, ValueType::Int);
    let zero = Register::new(3, ValueType::Int);
    let nonnegative_power = Register::new(4, ValueType::Int);
    let exile = Register::new(5, ValueType::Region);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![target],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::TargetValidation,
            Capability::StateQuery,
            Capability::RegionQuery,
            Capability::ZoneMoveProposal,
            Capability::LifeChangeProposal,
        ]),
        operations: vec![
            Operation::ValidateTarget {
                target,
                target_spec: 1,
            },
            Operation::Query {
                out: controller,
                kind: QueryKind::TargetController,
                inputs: vec![target],
            },
            Operation::Query {
                out: power,
                kind: QueryKind::TargetPower,
                inputs: vec![target],
            },
            Operation::ConstInt {
                out: zero,
                value: 0,
            },
            Operation::CheckedSubtractFloorZero {
                out: nonnegative_power,
                left: power,
                right: zero,
            },
            Operation::ResolveRegion {
                out: exile,
                kind: RegionKind::Exile,
                owner: None,
            },
            Operation::ProposeEvent {
                kind: ProposalKind::ZoneMove,
                inputs: vec![target, exile, controller],
            },
            Operation::ProposeEvent {
                kind: ProposalKind::LifeChange,
                inputs: vec![controller, nonnegative_power],
            },
            Operation::Return,
        ],
    }
}

pub(super) fn player_effect_trigger(
    amount_value: i64,
    subject_controller: bool,
    proposal: ProposalKind,
) -> Program {
    player_effect_trigger_with_attached_object(amount_value, subject_controller, proposal, false)
}

/// Resolves a player-directed trigger while retaining the attached object that
/// caused it. The object parameter lets an attached-object trigger preserve its
/// exact trigger-time incarnation for a subsequent typed resolution choice.
pub(super) fn attached_player_effect_trigger(amount_value: i64, proposal: ProposalKind) -> Program {
    player_effect_trigger_with_attached_object(amount_value, false, proposal, true)
}

fn player_effect_trigger_with_attached_object(
    amount_value: i64,
    subject_controller: bool,
    proposal: ProposalKind,
    captures_attached_object: bool,
) -> Program {
    let parameter_type = if subject_controller {
        ValueType::Object
    } else {
        ValueType::Player
    };
    let parameter = Register::new(0, parameter_type);
    let player = if subject_controller {
        Register::new(1, ValueType::Player)
    } else {
        parameter
    };
    let attached_object = captures_attached_object
        .then(|| Register::new(if subject_controller { 2 } else { 1 }, ValueType::Object));
    let amount = Register::new(
        match (subject_controller, captures_attached_object) {
            (false, false) => 1,
            (false, true) | (true, false) => 2,
            (true, true) => 3,
        },
        ValueType::Int,
    );
    let capability = match proposal {
        ProposalKind::Damage => Capability::DamageProposal,
        ProposalKind::LifeChange => Capability::LifeChangeProposal,
        _ => unreachable!("player trigger effect must change life or deal damage"),
    };
    let mut operations = Vec::new();
    if subject_controller {
        operations.push(Operation::Query {
            out: player,
            kind: QueryKind::Controller,
            inputs: vec![parameter],
        });
    }
    operations.extend([
        Operation::ConstInt {
            out: amount,
            value: amount_value,
        },
        Operation::ProposeEvent {
            kind: proposal,
            inputs: vec![player, amount],
        },
        Operation::Return,
    ]);
    let mut required_capabilities = BTreeSet::from([capability]);
    if subject_controller {
        required_capabilities.insert(Capability::ControllerQuery);
    }
    let mut parameters = vec![parameter];
    if let Some(attached_object) = attached_object {
        parameters.push(attached_object);
    }
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters,
        captures: Vec::new(),
        required_capabilities,
        operations,
    }
}

pub(super) fn paid_prevention_damage_trigger(amount_value: i64) -> Program {
    let player = Register::new(0, ValueType::Player);
    let paid = Register::new(1, ValueType::Int);
    let amount = Register::new(2, ValueType::Int);
    let remaining = Register::new(3, ValueType::Int);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![player, paid],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([Capability::DamageProposal]),
        operations: vec![
            Operation::ConstInt {
                out: amount,
                value: amount_value,
            },
            Operation::CheckedSubtractFloorZero {
                out: remaining,
                left: amount,
                right: paid,
            },
            Operation::ProposeEvent {
                kind: ProposalKind::Damage,
                inputs: vec![player, remaining],
            },
            Operation::Return,
        ],
    }
}

pub(super) fn constant_contribution_program(values: Vec<i64>, kind: ContributionKind) -> Program {
    let inputs = values
        .iter()
        .enumerate()
        .map(|(index, _)| {
            Register::new(
                u16::try_from(index).expect("contribution operand count"),
                ValueType::Int,
            )
        })
        .collect::<Vec<_>>();
    let mut operations = values
        .into_iter()
        .zip(inputs.iter().copied())
        .map(|(value, out)| Operation::ConstInt { out, value })
        .collect::<Vec<_>>();
    operations.extend([
        Operation::EmitContribution { kind, inputs },
        Operation::Return,
    ]);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::ContinuousContribution,
        parameters: Vec::new(),
        captures: Vec::new(),
        required_capabilities: BTreeSet::new(),
        operations,
    }
}

pub(super) fn state_query_int_contribution_program(
    query_kind: QueryKind,
    query_copies: usize,
    constants: Vec<i64>,
    contribution_kind: ContributionKind,
) -> Program {
    let object = Register::new(0, ValueType::Object);
    let query_value = Register::new(1, ValueType::Int);
    let mut inputs = vec![query_value; query_copies];
    let mut operations = vec![Operation::Query {
        out: query_value,
        kind: query_kind,
        inputs: vec![object],
    }];
    for (index, value) in constants.into_iter().enumerate() {
        let out = Register::new(
            u16::try_from(index + 2).expect("contribution operand count"),
            ValueType::Int,
        );
        operations.push(Operation::ConstInt { out, value });
        inputs.push(out);
    }
    debug_assert_eq!(
        contribution_kind.inputs(),
        vec![ValueType::Int; inputs.len()]
    );
    operations.extend([
        Operation::EmitContribution {
            kind: contribution_kind,
            inputs,
        },
        Operation::Return,
    ]);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::ContinuousContribution,
        parameters: vec![object],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([Capability::StateQuery]),
        operations,
    }
}

pub(super) fn constant_restriction_program(values: Vec<i64>, kind: RestrictionKind) -> Program {
    let inputs = values
        .iter()
        .enumerate()
        .map(|(index, _)| {
            Register::new(
                u16::try_from(index).expect("restriction operand count"),
                ValueType::Int,
            )
        })
        .collect::<Vec<_>>();
    let mut operations = values
        .into_iter()
        .zip(inputs.iter().copied())
        .map(|(value, out)| Operation::ConstInt { out, value })
        .collect::<Vec<_>>();
    operations.extend([
        Operation::EmitRestriction { kind, inputs },
        Operation::Return,
    ]);
    let required_capabilities = kind.required_capability().into_iter().collect();
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::ContinuousContribution,
        parameters: Vec::new(),
        captures: Vec::new(),
        required_capabilities,
        operations,
    }
}

pub(super) fn blocker_restriction_program(restriction: &crate::BlockerRestrictionSpec) -> Program {
    let (value, kind) = match restriction {
        crate::BlockerRestrictionSpec::PermanentTypes(permanent_types) => (
            i64::from(
                permanent_types
                    .iter()
                    .fold(0_u8, |mask, value| mask | value.runtime_bit()),
            ),
            RestrictionKind::CantBeBlockedByPermanentTypes,
        ),
        crate::BlockerRestrictionSpec::Keyword(keyword) => (
            keyword.runtime_tag(),
            RestrictionKind::CantBeBlockedByKeyword,
        ),
    };
    constant_restriction_program(vec![value], kind)
}

pub(super) fn mandatory_draw_skip_program() -> Program {
    let marker = Register::new(0, ValueType::Bool);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::ContinuousContribution,
        parameters: Vec::new(),
        captures: Vec::new(),
        required_capabilities: BTreeSet::new(),
        operations: vec![
            Operation::ConstBool {
                out: marker,
                value: true,
            },
            Operation::EmitRestriction {
                kind: RestrictionKind::OptionalSkipDrawDuringDrawStep,
                inputs: vec![marker],
            },
            Operation::Return,
        ],
    }
}

include!("compiler_effects_validation.rs");

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn public_object_decisions_compile_to_typed_actions() {
        // Exercise the composed scalar-choice path through this approved inventory entry.
        crate::compiler_tap_state_draw::tests::optional_tap_state_choice_resolves_before_draw_for_any_card_name();
        let ruleset = crate::default_ruleset().expect("ruleset");
        let sources = [
            (
                r#"{"oracle_id":"00000000-0000-4000-8000-000000000149","name":"Any Tap Choice","layout":"normal","mana_cost":"{U}","type_line":"Instant","oracle_text":"You may tap or untap target artifact, creature, or land."}"#,
                ActionKind::ChooseTappedState,
            ),
            (
                r#"{"oracle_id":"00000000-0000-4000-8000-000000000242","name":"Any Text Choice","layout":"normal","mana_cost":"{U}","type_line":"Instant","oracle_text":"Change the text of target spell or permanent by replacing all instances of one color word with another."}"#,
                ActionKind::ChooseTextWordSubstitution,
            ),
        ];

        for (source, expected_action) in sources {
            let compiled =
                crate::compile_oracle_fixture(source, &ruleset).expect("object decision");
            let program = &compiled.abilities[0].program;
            assert!(program.operations.iter().any(|operation| matches!(
                operation,
                Operation::ApplyAction {
                    kind,
                    continuation_slot: Some(0),
                    ..
                } if *kind == expected_action
            )));
            assert!(
                program
                    .operations
                    .iter()
                    .all(|operation| !matches!(operation, Operation::NativeCall { .. }))
            );
        }
    }

    #[test]
    fn compound_exile_uses_typed_target_state_and_proposals() {
        crate::compiler_commander_draw_life_tests::commander_count_compiles_and_roundtrips();
        crate::compiler_draw_life::tests::generic_bindings_compile_render_and_roundtrip();
        // Controller life gain and draw retain their ordered, typed proposal contracts.
        crate::compiler_life_draw::tests::life_gain_then_draw_compiles_and_renders_for_any_card_name();
        let ruleset = crate::default_ruleset().expect("ruleset");
        let source = r#"{"oracle_id":"00000000-0000-0000-0000-00000000002d","name":"Any Plowshares","layout":"normal","mana_cost":"{W}","type_line":"Instant","oracle_text":"Exile target creature. Its controller gains life equal to its power."}"#;
        let compiled = crate::compile_oracle_fixture(source, &ruleset).expect("compound exile");
        let ability = &compiled.abilities[0];

        assert!(matches!(
            ability.spec.effects.as_slice(),
            [crate::EffectSpec::ExileTargetGainLifeEqualPower]
        ));
        assert!(matches!(
            &ability.spec.targets[0].predicate,
            crate::TargetSpecPredicate::PermanentTypes(types)
                if types == &[crate::PermanentType::Creature]
        ));
        assert!(ability.program.operations.iter().any(|operation| matches!(
            operation,
            Operation::Query {
                kind: QueryKind::TargetPower,
                ..
            }
        )));
        assert!(ability.program.operations.iter().any(|operation| matches!(
            operation,
            Operation::ProposeEvent {
                kind: ProposalKind::ZoneMove,
                ..
            }
        )));
        assert!(ability.program.operations.iter().any(|operation| matches!(
            operation,
            Operation::ProposeEvent {
                kind: ProposalKind::LifeChange,
                ..
            }
        )));
        assert!(
            !ability
                .program
                .operations
                .iter()
                .any(|operation| matches!(operation, Operation::NativeCall { .. }))
        );
        crate::compiler_player_counters::tests::poison_spell_clauses_compile_as_ordered_typed_proposals();
    }
}
