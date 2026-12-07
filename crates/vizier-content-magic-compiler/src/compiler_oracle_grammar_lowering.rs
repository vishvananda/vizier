//! Operand checks for Oracle Grammar forms with a verified Vizier equivalent.

use oracle_ir_grammar::model::{ir, mtg_types::CardType};

use crate::ability_spec::{one, spell_effects};
use crate::{
    AbilityAst, EffectDuration, EffectSpec, ManaColor, NumberExpr, NumberVariable, PermanentType,
    TargetSpecPredicate,
};

use super::{aura, casting};
#[path = "compiler_oracle_grammar_optional_equipment.rs"]
mod optional_equipment;

pub(super) type Lowered = (AbilityAst, &'static str, &'static str);

#[path = "compiler_oracle_grammar_ability_dispatch.rs"]
mod ability_dispatch;
#[path = "compiler_oracle_grammar_actions.rs"]
mod actions;
#[path = "compiler_oracle_grammar_ordered_objects.rs"]
mod ordered_objects;
pub(super) use actions::{lower_ascend_tail, spell_ascend_tail, split_venture};
#[path = "compiler_oracle_grammar_activated_keywords.rs"]
pub(super) mod activated_keywords;
#[path = "compiler_oracle_grammar_activation.rs"]
mod activation;
#[path = "compiler_oracle_grammar_activation_costs.rs"]
mod activation_costs;
#[path = "compiler_oracle_grammar_activation_count.rs"]
mod activation_count;
#[path = "compiler_oracle_grammar_emblem.rs"]
mod emblem;
use activation_costs::{base_activation_limits, unrestricted_activation};
#[path = "compiler_oracle_grammar_activation_life.rs"]
mod activation_life;
#[path = "compiler_oracle_grammar_activation_pump.rs"]
mod activation_pump;
#[path = "compiler_oracle_grammar_activation_targets.rs"]
mod activation_targets;
#[path = "compiler_oracle_grammar_activation_variable.rs"]
mod activation_variable;
#[path = "compiler_oracle_grammar_animations.rs"]
mod animations;
#[path = "compiler_oracle_grammar_ante_activations.rs"]
mod ante_activations;
#[path = "compiler_oracle_grammar_ante_cleanup.rs"]
mod ante_cleanup;
#[path = "compiler_oracle_grammar_block_reactions.rs"]
pub(super) mod block_reactions;
#[path = "compiler_oracle_grammar_cost_effects.rs"]
mod cost_effects;
pub(super) use animations::{added_creature_type_name, creature_type_name};
#[path = "compiler_oracle_grammar_attached_activations.rs"]
mod attached_activations;
#[path = "compiler_oracle_grammar_attached_effects.rs"]
mod attached_effects;
#[path = "compiler_oracle_grammar_attached_grants.rs"]
pub(super) mod attached_grants;
#[path = "compiler_oracle_grammar_attachment_damage.rs"]
mod attachment_damage;
#[path = "compiler_oracle_grammar_attachments.rs"]
mod attachments;
#[path = "compiler_oracle_grammar_aura_reanimation.rs"]
mod aura_reanimation;
#[path = "compiler_oracle_grammar_bargain.rs"]
mod bargain;
#[path = "compiler_oracle_grammar_bounded_draws.rs"]
mod bounded_draws;
#[path = "compiler_oracle_grammar_captured_damage.rs"]
mod captured_damage;
#[path = "compiler_oracle_grammar_cast_observers.rs"]
mod cast_observers;
#[path = "compiler_oracle_grammar_characteristics.rs"]
mod characteristics;
#[path = "compiler_oracle_grammar_chosen_characteristics.rs"]
mod chosen_characteristics;
#[path = "compiler_oracle_grammar_chosen_color.rs"]
pub(super) mod chosen_color;
#[path = "compiler_oracle_grammar_chosen_landwalk.rs"]
mod chosen_landwalk;
#[path = "compiler_oracle_grammar_coin_flip.rs"]
mod coin_flip;
#[path = "compiler_oracle_grammar_coin_loop.rs"]
mod coin_loop;
#[path = "compiler_oracle_grammar_combat_count_pump.rs"]
mod combat_count_pump;
#[path = "compiler_oracle_grammar_combat_owner.rs"]
mod combat_owner;
#[path = "compiler_oracle_grammar_combat_rules.rs"]
mod combat_rules;
#[path = "compiler_oracle_grammar_combat_trigger_rules.rs"]
mod combat_trigger_rules;
#[path = "compiler_oracle_grammar_conditional_static.rs"]
pub(super) mod conditional_static;
#[path = "compiler_oracle_grammar_conditions.rs"]
pub(super) mod conditions;
#[path = "compiler_oracle_grammar_control.rs"]
mod control;
#[path = "compiler_oracle_grammar_copy_exceptions.rs"]
mod copy_exceptions;
#[path = "compiler_oracle_grammar_cost_increase.rs"]
mod cost_increase;
#[path = "compiler_oracle_grammar_cost_reduction.rs"]
mod cost_reduction;
#[path = "compiler_oracle_grammar_counter_doubling.rs"]
mod counter_doubling;
#[path = "compiler_oracle_grammar_counter_movement.rs"]
mod counter_movement;
#[path = "compiler_oracle_grammar_counter_observers.rs"]
mod counter_observers;
#[path = "compiler_oracle_grammar_counters.rs"]
mod counters;
#[path = "compiler_oracle_grammar_craft.rs"]
pub(super) mod craft;
#[path = "compiler_oracle_grammar_damage.rs"]
mod damage;
#[path = "compiler_oracle_grammar_damage_from_each.rs"]
mod damage_from_each;
#[path = "compiler_oracle_grammar_damage_history_rules.rs"]
mod damage_history_rules;
#[path = "compiler_oracle_grammar_damage_observers.rs"]
mod damage_observers;
#[path = "compiler_oracle_grammar_damage_parts.rs"]
mod damage_parts;
#[path = "compiler_oracle_grammar_delayed_activations.rs"]
mod delayed_activations;
#[path = "compiler_oracle_grammar_delayed_events.rs"]
mod delayed_events;
#[path = "compiler_oracle_grammar_detain.rs"]
mod detain;
#[path = "compiler_oracle_grammar_directed_loss.rs"]
mod directed_loss;
#[path = "compiler_oracle_grammar_discard.rs"]
mod discard;
#[path = "compiler_oracle_grammar_divided_damage.rs"]
mod divided_damage;
#[path = "compiler_oracle_grammar_draw_replacement.rs"]
mod draw_replacement;
#[path = "compiler_oracle_grammar_draw_triggers.rs"]
mod draw_triggers;
#[path = "compiler_oracle_grammar_entry_cast_history.rs"]
mod entry_cast_history;
#[path = "compiler_oracle_grammar_entry_copy.rs"]
pub(super) mod entry_copy;
#[path = "compiler_oracle_grammar_entry_counters.rs"]
mod entry_counters;
#[path = "compiler_oracle_grammar_entry_exile.rs"]
mod entry_exile;
#[path = "compiler_oracle_grammar_entry_life.rs"]
pub(in crate::compiler) mod entry_life;
#[path = "compiler_oracle_grammar_entry_matching.rs"]
mod entry_matching;
#[path = "compiler_oracle_grammar_entry_target.rs"]
mod entry_target;
#[path = "compiler_oracle_grammar_entry_values.rs"]
pub(super) mod entry_values;
#[path = "compiler_oracle_grammar_face_down_cast.rs"]
mod face_down_cast;
#[path = "compiler_oracle_grammar_fight.rs"]
mod fight;
#[path = "compiler_oracle_grammar_graveyard_spell_permission.rs"]
mod graveyard_spell_permission;
#[path = "compiler_oracle_grammar_graveyard_triggers.rs"]
pub(super) mod graveyard_triggers;
#[path = "compiler_oracle_grammar_land_types.rs"]
mod land_types;
#[path = "compiler_oracle_grammar_library_inspection.rs"]
mod library_inspection;
#[path = "compiler_oracle_grammar_library_piles.rs"]
mod library_piles;
#[path = "compiler_oracle_grammar_licid.rs"]
pub(super) mod licid;
#[path = "compiler_oracle_grammar_life_exchange.rs"]
mod life_exchange;
#[path = "compiler_oracle_grammar_life_triggers.rs"]
mod life_triggers;
#[path = "compiler_oracle_grammar_linked_exile.rs"]
pub(super) mod linked_exile;
#[path = "compiler_oracle_grammar_linked_exile_mana.rs"]
mod linked_exile_mana;
#[path = "compiler_oracle_grammar_mana.rs"]
mod mana;
#[path = "compiler_oracle_grammar_mana_triggers.rs"]
mod mana_triggers;
#[path = "compiler_oracle_grammar_mass_damage.rs"]
mod mass_damage;
#[path = "compiler_oracle_grammar_mechanics.rs"]
mod mechanics;
#[path = "compiler_oracle_grammar_meld.rs"]
pub(super) mod meld;
#[path = "compiler_oracle_grammar_milled_selection.rs"]
mod milled_selection;
#[path = "compiler_oracle_grammar_modal.rs"]
mod modal;
#[path = "compiler_oracle_grammar_movement_results.rs"]
mod movement_results;
#[path = "compiler_oracle_grammar_noted_mana.rs"]
mod noted_mana;
#[path = "compiler_oracle_grammar_object_count.rs"]
mod object_count;
#[path = "compiler_oracle_grammar_observed_pump.rs"]
mod observed_pump;
#[path = "compiler_oracle_grammar_parley.rs"]
mod parley;
#[path = "compiler_oracle_grammar_permanent_entry_loop.rs"]
mod permanent_entry_loop;
#[path = "compiler_oracle_grammar_physical_actions.rs"]
mod physical_actions;
#[path = "compiler_oracle_grammar_player_access.rs"]
pub(super) mod player_access;
#[path = "compiler_oracle_grammar_player_events.rs"]
mod player_events;
#[path = "compiler_oracle_grammar_player_rules.rs"]
pub(super) mod player_rules;
#[path = "compiler_oracle_grammar_prowl.rs"]
mod prowl;
#[path = "compiler_oracle_grammar_qualified_aura_host.rs"]
pub(super) mod qualified_aura_host;
#[path = "compiler_oracle_grammar_random_hand.rs"]
mod random_hand;
#[path = "compiler_oracle_grammar_resource_triggers.rs"]
mod resource_triggers;
#[path = "compiler_oracle_grammar_room_unlock.rs"]
mod room_unlock;
#[path = "compiler_oracle_grammar_saga.rs"]
pub(super) mod saga;
#[path = "compiler_oracle_grammar_scoped_activations.rs"]
mod scoped_activations;
#[path = "compiler_oracle_grammar_simultaneous_sacrifice.rs"]
mod simultaneous_sacrifice;
#[path = "compiler_oracle_grammar_source_combat_triggers.rs"]
mod source_combat_triggers;
#[path = "compiler_oracle_grammar_stack_copy.rs"]
mod stack_copy;
#[path = "compiler_oracle_grammar_static_counts.rs"]
mod static_counts;
#[path = "compiler_oracle_grammar_turn_damage.rs"]
mod turn_damage;
#[path = "compiler_oracle_grammar_voting.rs"]
mod voting;
#[path = "compiler_oracle_grammar_zirda.rs"]
mod zirda;
pub(super) use counter_observers::attachment_counters::compound as attached_counter_programs;
pub(super) use mechanics::{compound as single_clause_programs, compound_keyword_text};
#[path = "compiler_oracle_grammar_characteristic_activation.rs"]
mod characteristic_activation;
#[path = "compiler_oracle_grammar_event_actions.rs"]
mod event_actions;
#[path = "compiler_oracle_grammar_expansion.rs"]
mod expansion;
#[path = "compiler_oracle_grammar_fixed_actions.rs"]
mod fixed_actions;
#[path = "compiler_oracle_grammar_gift.rs"]
pub(super) mod gift;
#[path = "compiler_oracle_grammar_gift_phase.rs"]
mod gift_phase;
#[path = "compiler_oracle_grammar_imprint.rs"]
pub(super) mod imprint;
#[path = "compiler_oracle_grammar_mana_colors.rs"]
mod mana_colors;
#[path = "compiler_oracle_grammar_optional_triggers.rs"]
mod optional_triggers;
#[path = "compiler_oracle_grammar_ordinal_triggers.rs"]
mod ordinal_triggers;
#[path = "compiler_oracle_grammar_payment.rs"]
mod payment;
#[path = "compiler_oracle_grammar_payment_combat.rs"]
mod payment_combat;
#[path = "compiler_oracle_grammar_payment_triggers.rs"]
mod payment_triggers;
#[path = "compiler_oracle_grammar_payment_upkeep.rs"]
mod payment_upkeep;
#[path = "compiler_oracle_grammar_permanents.rs"]
mod permanents;
pub(super) use permanents::counter;
#[path = "compiler_oracle_grammar_hand_shuffle_receipt.rs"]
pub(super) mod hand_shuffle_receipt;
#[path = "compiler_oracle_grammar_next_spell_copy.rs"]
mod next_spell_copy;
#[path = "compiler_oracle_grammar_prevention.rs"]
mod prevention;
#[path = "compiler_oracle_grammar_pump_triggers.rs"]
mod pump_triggers;
#[path = "compiler_oracle_grammar_reflexive_payments.rs"]
mod reflexive_payments;
#[path = "compiler_oracle_grammar_role_tokens.rs"]
mod role_tokens;
#[path = "compiler_oracle_grammar_search.rs"]
mod search;

pub(super) fn selected_library_spell(
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    search::selected_spell(announcement, body)
}

#[path = "compiler_oracle_grammar_soulbond.rs"]
mod soulbond;
#[path = "compiler_oracle_grammar_speed.rs"]
mod speed;
#[path = "compiler_oracle_grammar_spell_cost.rs"]
pub(super) mod spell_cost;
#[path = "compiler_oracle_grammar_spell_program.rs"]
mod spell_program;
pub(super) use spell_program::destroy_then_pump_creatures;
#[path = "compiler_oracle_grammar_fixed_target_exile.rs"]
pub(super) mod fixed_target_exile;
#[path = "compiler_oracle_grammar_regeneration_rider.rs"]
mod regeneration_rider;
#[path = "compiler_oracle_grammar_splice_cost.rs"]
pub(super) mod splice_cost;
#[path = "compiler_oracle_grammar_staged.rs"]
pub(super) mod staged;
#[path = "compiler_oracle_grammar_static_rules.rs"]
pub(super) mod static_rules;
#[path = "compiler_oracle_grammar_stored_number.rs"]
pub(super) mod stored_number;
#[path = "compiler_oracle_grammar_target_move.rs"]
mod target_move;
pub(super) use target_move::battlefield_owner_hand;
#[path = "compiler_oracle_grammar_public_selection.rs"]
mod public_selection;
#[path = "compiler_oracle_grammar_step_player_events.rs"]
mod step_player_events;
#[path = "compiler_oracle_grammar_teamwork.rs"]
pub(super) mod teamwork;
#[path = "compiler_oracle_grammar_token_events.rs"]
pub(super) mod token_events;
#[path = "compiler_oracle_grammar_tokens.rs"]
mod tokens;
pub(super) use tokens::madness_equal_token_life_branch;
#[path = "compiler_oracle_grammar_transform.rs"]
mod transform;
#[path = "compiler_oracle_grammar_trigger_alternatives.rs"]
pub(super) mod trigger_alternatives;
#[path = "compiler_oracle_grammar_trigger_dispatch.rs"]
mod trigger_dispatch;
#[path = "compiler_oracle_grammar_untap.rs"]
mod untap;
#[path = "compiler_oracle_grammar_zone_triggers.rs"]
mod zone_triggers;

pub(super) fn without_presentation(mut ability: &ir::Ability) -> &ir::Ability {
    while let ir::Ability::WithPresentation { ability: inner, .. } = ability {
        ability = inner;
    }
    ability
}

#[derive(Clone, Copy)]
pub(super) struct Source<'a> {
    pub(super) text: &'a str,
    pub(super) name: &'a str,
    pub(super) clause: Option<&'a str>,
    pub(super) label: Option<&'a str>,
    pub(super) entry_choices: &'a [crate::EntryValueKind],
    pub(super) has_unique_entry_number: bool,
}

impl<'a> Source<'a> {
    fn body_for(self, label: &str) -> Option<&'a str> {
        let clause = self.clause?;
        if self.label == Some(label) {
            labelled_body(clause, label)
        } else {
            Some(clause)
        }
    }
}

fn labelled_body<'a>(clause: &'a str, label: &str) -> Option<&'a str> {
    let (name, body) = clause.split_once(" — ")?;
    (name == label).then_some(body)
}

#[path = "compiler_oracle_grammar_decayed.rs"]
mod decayed;

pub(super) fn ability(
    ability: &ir::Ability,
    equipment: bool,
    aura_host: Option<aura::Host>,
    damage_source: Option<PermanentType>,
    source: Source<'_>,
) -> Option<Vec<Lowered>> {
    let source = Source {
        label: super::keyword_presentation::presentation_label(ability),
        ..source
    };
    if let Some(lowered) = decayed::lower(ability) {
        return Some(lowered.into());
    }
    if let Some(lowered) = entry_values::lower(ability) {
        return Some(lowered);
    }
    if let Some(lowered) = modal::non_spell(ability, source)
        .or_else(|| aura_host.and_then(|host| aura::pay_to_ignore(ability, host)))
        .or_else(|| combat_rules::source_entry_attack_requirement(ability))
        .or_else(|| attached_effects::entry(ability, aura_host, source.clause))
        .or_else(|| entry_counters::conditional(ability))
        .or_else(|| mana_colors::lower(ability, source.clause))
        .or_else(|| static_rules::standalone(ability))
        .or_else(|| static_rules::scoped_players(ability, aura_host))
        .or_else(|| draw_replacement::lower(ability))
        .or_else(|| mass_damage::controller_end_step_damage(ability))
        .or_else(|| room_unlock::lower(ability, source))
        .or_else(|| entry_matching::lower(ability, source))
        .or_else(|| lower_ability(ability, equipment, aura_host, damage_source, false, source))
        .or_else(|| counters::controlled_entry(ability, source))
        .or_else(|| counters::departure(ability, source))
    {
        return Some(vec![search::preserve_choice_presentation(
            lowered,
            source.clause,
        )]);
    }
    permanents::coalesced_static(ability, damage_source, aura_host)
}
fn lower_ability(
    ability: &ir::Ability,
    equipment: bool,
    aura_host: Option<aura::Host>,
    damage_source: Option<PermanentType>,
    reminder: bool,
    source: Source<'_>,
) -> Option<Lowered> {
    use ir::Ability;
    if matches!(aura_host, Some(aura::Host::GraveyardCreature))
        && let Some(tapped) = aura_reanimation::entry(ability)
    {
        return Some(crate::compiler_ordered_zones::aura_reanimation::entry(
            tapped,
        ));
    }
    if let Some(lowered) =
        regeneration_rider::lower(ability).or_else(|| directed_loss::lower(ability))
    {
        return Some(lowered);
    }
    match ability {
        Ability::WithPresentation {
            ability: inner,
            label,
            reminder: printed,
        } => {
            if label.as_deref() == Some("Radiance")
                && let Ability::Spell { announcement, body } = inner.as_ref()
                && let Some(lowered) = spell_program::shared_color(announcement, body, true)
            {
                return Some(lowered);
            }
            lower_ability(
                inner,
                equipment,
                aura_host,
                damage_source,
                reminder || *printed,
                source,
            )
        }
        Ability::Scoped {
            ability,
            zones,
            condition: None,
        } if zones.as_slice() == [ir::EventZone::Stack]
            && let Some(lowered) = graveyard_triggers::spell_cast_return(ability) =>
        {
            Some(lowered)
        }
        Ability::Enchant { .. } => Some(aura_host?.attachment()),
        Ability::Keyword(keyword) => mechanics::keyword(keyword),
        Ability::Companion(condition) => mechanics::companion(condition),
        Ability::Casting(rule) => spell_cost::cleanup_flash(rule)
            .or_else(|| spell_cost::standalone(ability, source.clause))
            .or_else(|| cost_reduction::lower(rule)),
        Ability::Mechanic {
            mechanic:
                mechanic @ (ir::Mechanic::LivingWeapon
                | ir::Mechanic::JobSelect
                | ir::Mechanic::ForMirrodin),
            cost: None,
            amount: None,
            filter: None,
        } if equipment => mechanics::equipment_keyword(*mechanic),
        Ability::Mechanic {
            mechanic,
            cost,
            amount,
            filter,
        } => mechanics::mechanic(
            *mechanic,
            cost.as_ref(),
            amount.as_ref(),
            filter.as_ref(),
            reminder,
        ),
        Ability::Scoped {
            ability,
            zones,
            condition: None,
        } if zones == &[ir::EventZone::Hand] => activation::cycling(ability)
            .or_else(|| scoped_activations::hand(ability, reminder, source)),
        Ability::Scoped {
            ability,
            zones,
            condition: None,
        } if zones == &[ir::EventZone::Graveyard] => activation::graveyard_return(ability)
            .or_else(|| activation::ordered_graveyard_upkeep(ability))
            .or_else(|| speed::graveyard(ability))
            .or_else(|| fixed_actions::graveyard(ability, source))
            .or_else(|| scoped_activations::graveyard(ability, reminder, source)),
        Ability::Scoped {
            ability,
            zones,
            condition: None,
        } if zones == &[ir::EventZone::Stack] => mechanics::scoped_stack(ability),
        Ability::Scoped {
            ability,
            zones,
            condition: Some(condition),
        } if zones == &[ir::EventZone::Stack] => mechanics::conditional_stack(ability, condition),
        Ability::Scoped {
            ability,
            zones,
            condition: None,
        } if zones.contains(&ir::EventZone::Exile) => mechanics::plotted_damage(ability),
        Ability::Spell { announcement, body } => {
            if let Some(modes) = &announcement.modes {
                modal::spell(announcement, modes, body, reminder, source)
            } else {
                chosen_color::set_target_colors(announcement, body)
                    .or_else(|| control::spell(announcement, body))
                    .or_else(|| permanent_entry_loop::lower(announcement, body))
                    .or_else(|| attachments::reattachment_spell(announcement, body))
                    .or_else(|| optional_equipment::lower(announcement, body))
                    .or_else(|| next_spell_copy::lower(announcement, body))
                    .or_else(|| spell_program::destroy_then_gain_life(announcement, body))
                    .or_else(|| life_exchange::spell(announcement, body))
                    .or_else(|| spell_program::lower(announcement, body, reminder, source))
                    .or_else(|| movement_results::spell(announcement, body, source))
            }
        }
        Ability::Conditional {
            condition,
            then,
            otherwise,
        } if otherwise.is_empty() => {
            if let Some(lowered) = soulbond::paired(condition, then, source) {
                return Some(lowered);
            }
            if let Some(inner) = speed::granted(condition, then) {
                let inner = lower_ability(
                    inner,
                    equipment,
                    aura_host,
                    damage_source,
                    reminder,
                    Source {
                        clause: source
                            .clause
                            .and_then(|clause| labelled_body(clause, "Max speed")),
                        label: None,
                        ..source
                    },
                )?;
                return crate::compiler_max_speed::grant(inner);
            }
            let [program] = <[_; 1]>::try_from(conditional_static::lower(
                condition,
                then,
                damage_source,
                aura_host,
                source,
            )?)
            .ok()?;
            Some(program)
        }
        Ability::Static { .. } => ability_dispatch::lower_static(
            ability,
            equipment,
            aura_host,
            damage_source,
            source,
            reminder,
        ),
        Ability::CantEnter {
            cards: ir::ObjectFilter::CardType(CardType::Land),
            from: None,
        } => Some((
            crate::ability_spec::static_effect_ast(EffectSpec::ForbidLandBattlefieldEntry),
            "static.lands_cant_enter_battlefield",
            "restriction.land_entry_prohibition",
        )),
        Ability::Replacement { .. } => {
            ability_dispatch::lower_replacement(ability, equipment, aura_host, source)
        }
        Ability::Triggered {
            event,
            intervening_if: None,
            limits:
                ir::TriggerLimits {
                    per_turn: Some(1),
                    total: None,
                },
            announcement,
            body,
        } => trigger_dispatch::lower(
            event,
            announcement,
            body,
            trigger_dispatch::Face {
                equipment,
                damage_source,
                aura_host,
            },
            reminder,
            source,
        )
        .or_else(|| {
            if !unannounced(announcement)
                || !matches!(
                    event,
                    ir::EventSpec::ZoneChange {
                        from: Some(ir::EventZone::Battlefield),
                        to: ir::EventZone::Graveyard,
                        ..
                    }
                )
            {
                return None;
            }
            let operation = single_operation(body)?;
            counters::draw_on_death(event, operation)
                .or_else(|| counters::place_on_departure(event, operation, source))
        })
        .and_then(once_each_turn),
        Ability::Triggered {
            event,
            intervening_if: Some(condition),
            limits:
                ir::TriggerLimits {
                    per_turn: None,
                    total: None,
                },
            announcement,
            body,
        } => ability_dispatch::lower_intervening_trigger(
            event,
            condition,
            announcement,
            body,
            trigger_dispatch::Face {
                equipment,
                damage_source,
                aura_host,
            },
            reminder,
            source,
        ),
        Ability::Triggered {
            event,
            intervening_if: None,
            limits:
                ir::TriggerLimits {
                    per_turn: None,
                    total: None,
                },
            announcement,
            body,
        } => copy_exceptions::combat_trigger(event, announcement, body)
            .or_else(|| expansion::state_trigger(event, announcement, body))
            .or_else(|| block_reactions::labeled_defender_partition(event, announcement, body))
            .or_else(|| block_reactions::attack_declaration_destroy(event, announcement, body))
            .or_else(|| {
                trigger_dispatch::lower(
                    event,
                    announcement,
                    body,
                    trigger_dispatch::Face {
                        equipment,
                        damage_source,
                        aura_host,
                    },
                    reminder,
                    source,
                )
            }),
        Ability::Activated {
            origin: ir::ActivationOrigin::Crew,
            cost,
            limits,
            announcement,
            body,
        } => activation::crew(cost, limits, announcement, body),
        Ability::Activated {
            origin: ir::ActivationOrigin::Ordinary,
            cost,
            limits,
            announcement,
            body,
        } => activation_count::with_condition(limits, |limits| {
            life_exchange::activated(cost, limits, announcement, body).or_else(|| {
                ability_dispatch::lower_ordinary_activation(
                    cost,
                    limits,
                    announcement,
                    body,
                    trigger_dispatch::Face {
                        equipment,
                        damage_source,
                        aura_host,
                    },
                    reminder,
                    source,
                )
            })
        })
        .filter(|(ability, _, _)| {
            !matches!(
                ability,
                crate::AbilityAst::ActivatedEffects { activation, additional_costs, .. }
                    if activation.untaps_source
                        && (!additional_costs.is_empty()
                            && !matches!(
                                additional_costs.as_slice(),
                                [crate::AdditionalCostSpec::Extension(
                                    crate::AdditionalCostExtension::UntapPermanentCount { .. }
                                )],
                            )
                            || activation.mana_ability && !mana::is_fixed_untap_mana(body))
            )
        }),
        _ if equipment => attachments::lower(ability),
        _ => None,
    }
}

fn once_each_turn((mut ast, syntax, mechanic): Lowered) -> Option<Lowered> {
    let crate::AbilityAst::TriggeredEffects {
        trigger,
        active_zones,
        ..
    } = &mut ast
    else {
        return None;
    };
    if !trigger
        .event
        .supports_once_each_turn(trigger.from_zone, trigger.to_zone)
        || (trigger
            .event
            .observes_battlefield_death(trigger.from_zone, trigger.to_zone)
            && (!matches!(
                trigger.subject,
                crate::TriggerSubject::Any | crate::TriggerSubject::Source
            ) || trigger.observation_condition.is_some()))
        || !trigger.additional_events.is_empty()
        || trigger.intervening_condition.is_some()
        || active_zones.as_slice() != [crate::AbilityZone::Battlefield]
    {
        return None;
    }
    trigger.observation_condition = Some(crate::TriggerObservationCondition::OnceEachTurn(
        trigger.observation_condition.take().map(Box::new),
    ));
    Some((ast, syntax, mechanic))
}

pub(super) fn single_operation(program: &ir::Program) -> Option<&ir::Operation> {
    let [ir::Instruction::Effect { operation, .. }] = program.instructions.as_slice() else {
        return None;
    };
    Some(operation)
}

pub(super) fn unannounced(announcement: &ir::Announcement) -> bool {
    announcement.modes.is_none() && announcement.targets.is_empty()
}

pub(super) fn single_target(announcement: &ir::Announcement) -> Option<&ir::TargetSpec> {
    single_announced_target(announcement).filter(|target| target.players.is_none())
}

pub(super) fn single_announced_target(announcement: &ir::Announcement) -> Option<&ir::TargetSpec> {
    let target = lone_target_slot(announcement)?;
    matches!(target.count, ir::Count::Exactly(ir::Expr::Constant(1))).then_some(target)
}

pub(super) fn targeted_graveyard_return(
    announcement: &ir::Announcement,
    operation: &ir::Operation,
) -> Option<Lowered> {
    let target = single_target(announcement)?;
    if !target_domain(target, &ir::ObjectKind::Card, ir::EventZone::Graveyard)
        || !matches!(
            operation,
            ir::Operation::Move {
                destination: ir::MovementDestination::OwnersHand(_),
                ..
            }
        )
    {
        return None;
    }
    target_move::spell(target, operation)
}

pub(super) fn lone_target_slot(announcement: &ir::Announcement) -> Option<&ir::TargetSpec> {
    let [target] = announcement.targets.as_slice() else {
        return None;
    };
    (announcement.modes.is_none()
        && target.slot.0 == 0
        && target.distribute.is_none()
        && target.constraints.is_empty()
        && target.chooser.is_none())
    .then_some(target)
}

fn spell(
    announcement: &ir::Announcement,
    operation: &ir::Operation,
    reminder: bool,
    source: Source<'_>,
) -> Option<Lowered> {
    if let Some(lowered) = damage_from_each::spell(announcement, operation) {
        return Some(lowered);
    }
    if let Some(lowered) = fight::spell(announcement, operation) {
        return Some(lowered);
    }
    if let Some(lowered) = detain::spell(announcement, operation) {
        return Some(lowered);
    }
    if let Some(lowered) = actions::creature_designation_spell(announcement, operation)
        .or_else(|| actions::force_face_up(announcement, operation))
        .or_else(|| actions::goad_spell(announcement, operation))
    {
        return Some(lowered);
    }
    if let Some(maximum) = counters::support_amount(announcement, operation, false) {
        return Some(crate::compiler_support::support_spell(maximum));
    }
    if let Some(lowered) = damage_parts::spell(announcement, operation) {
        return Some(lowered);
    }
    if let Some(lowered) = prevention::spell(announcement, operation) {
        return Some(lowered);
    }
    if unannounced(announcement) {
        return controller_spell(operation)
            .or_else(|| payment_combat::spell(operation))
            .or_else(|| mass_damage::spell(operation, source))
            .or_else(|| mana::spell(operation, source.clause))
            .or_else(|| tokens::spell(operation, reminder, source.clause))
            .or_else(|| actions::spell(operation, source))
            .or_else(|| spell_program::unannounced_spell(operation));
    }
    let Some(target) = single_announced_target(announcement) else {
        return target_move::order_target_graveyard_cards(announcement, operation)
            .or_else(|| target_move::exile_artifact_group(announcement, operation))
            .or_else(|| target_move::return_two_creatures(announcement, operation))
            .or_else(|| target_move::return_up_to_two_graveyard_creatures(announcement, operation))
            .or_else(|| ordered_objects::tap_spell(announcement, operation));
    };
    if let ir::Operation::DealDamage { .. } = operation {
        return damage::spell(target, operation);
    }
    if target.players.is_some() {
        return spell_program::player_spell(target, operation)
            .or_else(|| target_move::move_owned_permanents_to_hand(target, operation));
    }
    if let Some(effect) = target_cant_block_this_turn(operation) {
        return Some((
            spell_effects(
                vec![one(spell_program::creature_filter(target)?)],
                vec![effect],
                None,
            ),
            "spell.target_cant_block_this_turn",
            "combat.cant_block_until_end_of_turn",
        ));
    }
    match operation {
        ir::Operation::CreateContinuousEffect {
            source: ir::ObjectRef::Source,
            affected: ir::EffectSubjects::Objects(affected),
            changes,
            duration: ir::Duration::UntilNextTurn(ir::PlayerRef::AbilityController),
            evaluation,
        } if first_target(affected) => {
            let target = spell_program::creature_filter(target)?;
            let duration = EffectDuration::UntilNextTurn {
                player: vizier_rules::DurationPlayer::EffectController,
            };
            match (evaluation, changes.as_slice()) {
                (ir::EffectEvaluation::Snapshot, [ir::Change::Pump { power, toughness }]) => {
                    Some(crate::compiler_temporary_pump::target_pump(
                        target,
                        pump_number(power)?,
                        pump_number(toughness)?,
                        None,
                        duration,
                    ))
                }
                (
                    ir::EffectEvaluation::LiveObjects,
                    [
                        ir::Change::Rule(ir::RuleChange::Prohibit(ir::ObjectAction::Attack(
                            ir::AttackDefenders::Any,
                        ))),
                    ],
                ) => Some(crate::compiler_target_rule::target_attack_restriction(
                    target, duration,
                )),
                _ => None,
            }
        }
        ir::Operation::CreateContinuousEffect {
            source: ir::ObjectRef::Source,
            affected: ir::EffectSubjects::Objects(affected),
            changes,
            duration: ir::Duration::EndOfTurn,
            evaluation: ir::EffectEvaluation::Snapshot,
        } if first_target(affected) => {
            target_modifiers(spell_program::creature_filter(target)?, changes)
        }
        ir::Operation::CreateContinuousEffect {
            source: ir::ObjectRef::Source,
            affected: ir::EffectSubjects::Objects(affected),
            changes,
            duration: ir::Duration::EndOfTurn,
            evaluation: ir::EffectEvaluation::LiveObjects,
        } if first_target(affected)
            && matches!(
                changes.as_slice(),
                [ir::Change::Rule(ir::RuleChange::Prohibit(
                    ir::ObjectAction::Regenerate
                ))]
            ) =>
        {
            Some((
                spell_effects(
                    vec![one(spell_program::creature_filter(target)?)],
                    vec![EffectSpec::CantBeRegeneratedUntilEndOfTurn],
                    Some(EffectDuration::UntilEndOfTurn),
                ),
                "spell.target_cant_be_regenerated_eot",
                "destruction.cant_be_regenerated_until_end_of_turn",
            ))
        }
        ir::Operation::CreateContinuousEffect {
            source: ir::ObjectRef::Source,
            affected: ir::EffectSubjects::Objects(affected),
            changes,
            duration: ir::Duration::EndOfTurn,
            evaluation: ir::EffectEvaluation::LiveObjects,
        } if first_target(affected)
            && matches!(
                target.filter,
                ir::ObjectFilter::CardType(CardType::Creature)
            )
            && matches!(
                changes.as_slice(),
                [ir::Change::Rule(ir::RuleChange::Prohibit(
                    ir::ObjectAction::BeBlocked(ir::ObjectFilter::Any)
                ))]
            ) =>
        {
            Some((
                spell_effects(
                    vec![one(spell_program::creature_filter(target)?)],
                    vec![EffectSpec::CantBeBlockedUntilEndOfTurn {
                        recipient: crate::EffectRecipient::Target,
                    }],
                    Some(EffectDuration::UntilEndOfTurn),
                ),
                "spell.target_cant_be_blocked_eot",
                "combat.cant_be_blocked_until_end_of_turn",
            ))
        }
        ir::Operation::Counter {
            objects,
            destination: ir::MovementDestination::OwnersGraveyard(arrival),
            destination_when: None,
        } if first_target(objects) && arrival.counters.is_empty() && arrival.states.is_empty() => {
            if target_domain(target, &ir::ObjectKind::Spell, ir::EventZone::Stack)
                && let ir::ObjectFilter::AllOf(filters) = &target.filter
                && activation_targets::instant_or_aura_targeting_own_permanent(filters)
            {
                return Some(
                    crate::compiler_counter::counter_instant_or_aura_targeting_own_permanent(),
                );
            }
            let (predicate, syntax) = spell_program::counter_target(target)?;
            Some((
                spell_effects(
                    vec![one(predicate)],
                    vec![EffectSpec::CounterTarget(crate::EffectRecipient::Target)],
                    None,
                ),
                syntax,
                "stack.counter",
            ))
        }
        ir::Operation::PutCounters { .. } => counters::targeted_spell(target, operation),
        _ => target_move::spell(target, operation)
            .or_else(|| spell_program::object_spell(target, operation)),
    }
}

fn target_cant_block_this_turn(operation: &ir::Operation) -> Option<EffectSpec> {
    let ir::Operation::CreateContinuousEffect {
        source: ir::ObjectRef::Source,
        affected: ir::EffectSubjects::Objects(affected),
        changes,
        duration: ir::Duration::EndOfTurn,
        evaluation: ir::EffectEvaluation::LiveObjects,
    } = operation
    else {
        return None;
    };
    if !first_target(affected)
        || !matches!(
            changes.as_slice(),
            [ir::Change::Rule(ir::RuleChange::Prohibit(
                ir::ObjectAction::Block(ir::ObjectFilter::Any)
            ))]
        )
    {
        return None;
    }
    Some(EffectSpec::CreateRuleEffect {
        rule: vizier_rules::CapturedRuleKind::CantBlock,
        recipient: crate::EffectRecipient::Target,
        duration: EffectDuration::UntilEndOfTurn,
    })
}

fn target_modifiers(target: TargetSpecPredicate, changes: &[ir::Change]) -> Option<Lowered> {
    use ir::Change::{GrantKeyword, Pump};

    let (power, toughness, keyword) = match changes {
        [GrantKeyword(first), GrantKeyword(second)] => {
            let first = super::keywords::granted_flag(first)?;
            let second = super::keywords::granted_flag(second)?;
            if first == second {
                return None;
            }
            return Some((
                crate::ability_spec::spell_effects(
                    vec![crate::ability_spec::one(target)],
                    vec![
                        EffectSpec::GrantKeyword {
                            keyword: first,
                            recipient: crate::EffectRecipient::Target,
                        },
                        EffectSpec::GrantKeyword {
                            keyword: second,
                            recipient: crate::EffectRecipient::Target,
                        },
                    ],
                    Some(EffectDuration::UntilEndOfTurn),
                ),
                "spell.target_grant_keyword_pair",
                "continuous.target_keyword_pair_until_end_of_turn",
            ));
        }
        [GrantKeyword(keyword)] => {
            return Some(crate::compiler::target_keyword_grant(
                target,
                super::keywords::granted_flag(keyword)?,
            ));
        }
        [ir::Change::GrantAbility(ability)]
            if matches!(
                ability.as_ref(),
                ir::Ability::Mechanic {
                    mechanic: ir::Mechanic::Banding,
                    cost: None,
                    amount: None,
                    filter: None
                }
            ) =>
        {
            return Some(crate::compiler::target_keyword_grant(
                target,
                crate::GrantedKeyword::Banding,
            ));
        }
        [Pump { power, toughness }] => (power, toughness, None),
        [Pump { power, toughness }, GrantKeyword(keyword)] => (
            power,
            toughness,
            Some(super::keywords::granted_flag(keyword)?),
        ),
        _ => return None,
    };
    if keyword.is_none()
        && let Some(effect) = object_count::pump(power, toughness, crate::EffectRecipient::Target)
    {
        return Some((
            spell_effects(
                vec![one(target)],
                vec![effect],
                Some(EffectDuration::UntilEndOfTurn),
            ),
            "spell.counted_pump",
            "continuous.counted_pump",
        ));
    }
    let is_domain = |value| {
        matches!(
            attached_effects::basic_land_type_controller(value),
            Some(ir::PlayerRef::AbilityController)
        )
    };
    if let Some(keyword) = keyword
        && is_domain(power)
        && is_domain(toughness)
    {
        return Some(crate::compiler_domain_pump::spell(target, keyword));
    }
    Some(crate::compiler_temporary_pump::target_pump(
        target,
        pump_number(power)?,
        pump_number(toughness)?,
        keyword,
        EffectDuration::UntilEndOfTurn,
    ))
}

fn integer_comparison(comparison: &ir::Comparison) -> Option<vizier_rules::IntegerComparison> {
    use ir::Comparison;
    use vizier_rules::IntegerComparison;
    Some(match comparison {
        Comparison::Equal => IntegerComparison::Equal,
        Comparison::NotEqual => IntegerComparison::NotEqual,
        Comparison::Less => IntegerComparison::LessThan,
        Comparison::LessOrEqual => IntegerComparison::LessThanOrEqual,
        Comparison::Greater => IntegerComparison::GreaterThan,
        Comparison::GreaterOrEqual => IntegerComparison::GreaterThanOrEqual,
        Comparison::SameParity | Comparison::DifferentParity => return None,
    })
}

fn pump_number(value: &ir::Expr) -> Option<NumberExpr> {
    match value {
        ir::Expr::Constant(value) => Some(NumberExpr::Constant(*value)),
        ir::Expr::AnnouncedX => Some(NumberExpr::Variable(NumberVariable::ChosenX)),
        _ => None,
    }
}

fn controller_spell(operation: &ir::Operation) -> Option<Lowered> {
    match operation {
        ir::Operation::GainLife {
            players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
            amount: ir::Expr::Constant(amount),
        } if *amount >= 0 => Some(crate::compiler::controller_life_gain_spell(
            NumberExpr::Constant(*amount),
        )),
        ir::Operation::GainLife {
            players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
            amount: ir::Expr::AnnouncedX,
        } => Some(crate::compiler::controller_life_gain_spell(
            NumberExpr::Variable(NumberVariable::ChosenX),
        )),
        ir::Operation::GainLife { players, amount } => Some((
            crate::ability_spec::spell_effects(
                Vec::new(),
                vec![object_count::life_gain(players, amount, false)?],
                None,
            ),
            "spell.controller_life_gain",
            "life.gain_controller",
        )),
        ir::Operation::Draw {
            players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
            amount: ir::Expr::Constant(amount),
        } if *amount > 0 => Some(crate::compiler_draw::controller_draw_spell(
            u16::try_from(*amount).ok()?,
        )),
        ir::Operation::Draw {
            players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
            amount: ir::Expr::AnnouncedX,
        } => Some(crate::compiler_draw::controller_draw_with_count(
            NumberExpr::Variable(NumberVariable::ChosenX),
        )),
        ir::Operation::Draw { .. } => Some((
            crate::ability_spec::spell_effects(
                Vec::new(),
                vec![object_count::draw(operation)?],
                None,
            ),
            "spell.controller_draw",
            "draw.controller_numeric",
        )),
        ir::Operation::CreateContinuousEffect {
            source: ir::ObjectRef::Source,
            affected:
                ir::EffectSubjects::Players(ir::PlayerSet::One(ir::PlayerRef::AbilityController)),
            changes,
            duration: ir::Duration::EndOfTurn,
            evaluation: ir::EffectEvaluation::LiveObjects,
        } => player_rules::life_paid_mana(changes),
        _ => None,
    }
}

pub(super) use target_move::first_target;

pub(super) fn target_domain(
    target: &ir::TargetSpec,
    kind: &ir::ObjectKind,
    zone: ir::EventZone,
) -> bool {
    matches!(&target.kind, ir::TargetKind::Object(domain) if &domain.kind == kind && domain.zones == [zone])
}

fn face_down_creature_target(target: &ir::TargetSpec) -> bool {
    use ir::{ObjectFilter as Filter, ObjectState};
    target.players.is_none()
        && target_domain(
            target,
            &ir::ObjectKind::Permanent,
            ir::EventZone::Battlefield,
        )
        && matches!(&target.filter, Filter::AllOf(filters)
        if matches!(filters.as_slice(),
            [Filter::CardType(CardType::Creature), Filter::State(ObjectState::FaceDown)]
                | [Filter::State(ObjectState::FaceDown), Filter::CardType(CardType::Creature)]
        ))
}

fn creature_permanent(target: &ir::TargetSpec) -> bool {
    target_domain(
        target,
        &ir::ObjectKind::Permanent,
        ir::EventZone::Battlefield,
    ) && matches!(
        target.filter,
        ir::ObjectFilter::CardType(CardType::Creature)
    )
}

fn creature_target() -> TargetSpecPredicate {
    TargetSpecPredicate::PermanentTypes(vec![PermanentType::Creature])
}

pub(super) fn is_source_entry(event: &ir::EventSpec) -> bool {
    matches!(
        event,
        ir::EventSpec::ZoneChange {
            objects: ir::ObjectFilter::SameObject(ir::ObjectRef::Source),
            from: None,
            to: ir::EventZone::Battlefield,
        }
    )
}

pub(super) fn is_source_attack(event: &ir::EventSpec) -> bool {
    matches!(
        event,
        ir::EventSpec::Object {
            event: ir::ObjectEvent::Attacks,
            objects: ir::ObjectFilter::SameObject(ir::ObjectRef::Source),
        }
    )
}

pub(super) fn is_source_entry_or_attack(event: &ir::EventSpec) -> bool {
    let ir::EventSpec::AnyOf(events) = event else {
        return false;
    };
    matches!(events.as_slice(), [first, second]
        if (is_source_entry(first) && is_source_attack(second))
            || (is_source_attack(first) && is_source_entry(second)))
}

fn generic_cost(cost: &ir::Cost) -> Option<u32> {
    let [ir::CostPart::Mana(symbols)] = cost.parts.as_slice() else {
        return None;
    };
    let [ir::ManaSymbol::Generic(amount)] = symbols.as_slice() else {
        return None;
    };
    Some(*amount)
}

pub(super) fn color(color: &ir::ManaColor) -> Option<ManaColor> {
    Some(match color {
        ir::ManaColor::White => ManaColor::White,
        ir::ManaColor::Blue => ManaColor::Blue,
        ir::ManaColor::Black => ManaColor::Black,
        ir::ManaColor::Red => ManaColor::Red,
        ir::ManaColor::Green => ManaColor::Green,
        ir::ManaColor::Colorless => ManaColor::Colorless,
        ir::ManaColor::Chosen => return None,
    })
}

fn object_name_filter(
    filter: &ir::ObjectFilter,
) -> Option<vizier_content_magic::bound_library_search::NameFilter> {
    let (exclude, filter) = match filter {
        ir::ObjectFilter::Not(inner) => (true, inner.as_ref()),
        filter => (false, filter),
    };
    let names = match filter {
        ir::ObjectFilter::Name(name) => vec![name.clone()],
        ir::ObjectFilter::AnyOf(filters)
            if (2..=vizier_rules::MAXIMUM_NAME_ALTERNATIVES).contains(&filters.len()) =>
        {
            filters
                .iter()
                .map(|filter| match filter {
                    ir::ObjectFilter::Name(name) => Some(name.clone()),
                    _ => None,
                })
                .collect::<Option<Vec<_>>>()?
        }
        _ => return None,
    };
    Some(vizier_content_magic::bound_library_search::NameFilter { exclude, names })
}
