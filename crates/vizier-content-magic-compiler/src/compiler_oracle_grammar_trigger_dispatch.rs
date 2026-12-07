//! Route ordinary triggers by typed event, announcement, and resolution body.

use oracle_ir_grammar::model::ir;

use crate::PermanentType;

use super::{
    Lowered, Source, actions, attached_effects, attachment_damage, aura, captured_damage,
    cast_observers, chosen_color, coin_flip, combat_owner, combat_trigger_rules, control,
    counter_doubling, counter_movement, counter_observers, counters, damage, damage_observers,
    delayed_events, detain, discard, divided_damage, draw_triggers, entry_target, entry_values,
    event_actions, fight, graveyard_triggers, life_triggers, linked_exile, mana_triggers,
    mass_damage, modal, observed_pump, optional_triggers, ordinal_triggers, payment,
    payment_combat, payment_triggers, payment_upkeep, pump_triggers, reflexive_payments,
    resource_triggers, role_tokens, search, single_operation, source_combat_triggers, speed,
    spell_program, stored_number, target_move, token_events, tokens, transform, unannounced,
    zone_triggers,
};

#[path = "compiler_oracle_grammar_trigger_actions.rs"]
mod actions_and_payments;
#[path = "compiler_oracle_grammar_attached_player_triggers.rs"]
mod attached_players;
#[path = "compiler_oracle_grammar_attached_step.rs"]
mod attached_step;
#[path = "compiler_oracle_grammar_attack_eligibility.rs"]
mod attack_eligibility;
#[path = "compiler_oracle_grammar_trigger_branches.rs"]
mod branches;
#[path = "compiler_oracle_grammar_called_coins.rs"]
mod called_coins;
#[path = "compiler_oracle_grammar_combat_grants.rs"]
mod combat_grants;
#[path = "compiler_oracle_grammar_energy_cast.rs"]
mod energy_cast;
#[path = "compiler_oracle_grammar_exploit.rs"]
mod exploit;
#[path = "compiler_oracle_grammar_trigger_extrema.rs"]
mod extrema;
#[path = "compiler_oracle_grammar_face_up_mana.rs"]
mod face_up_mana;
#[path = "compiler_oracle_grammar_land_entry_counter.rs"]
mod land_entry_counter;
#[path = "compiler_oracle_grammar_named_conjure.rs"]
mod named_conjure;
#[path = "compiler_oracle_grammar_object_coins.rs"]
mod object_coins;
#[path = "compiler_oracle_grammar_parity_triggers.rs"]
mod parity;
#[path = "compiler_oracle_grammar_random_directed_attack.rs"]
mod random_directed_attack;
#[path = "compiler_oracle_grammar_random_missing_counter.rs"]
mod random_missing_counter;
#[path = "compiler_oracle_grammar_returned_creatures.rs"]
mod returned_creatures;
#[path = "compiler_oracle_grammar_source_acquisition.rs"]
mod source_acquisition;
#[path = "compiler_oracle_grammar_suspect_triggers.rs"]
mod suspect;

#[derive(Clone, Copy)]
pub(super) struct Face {
    pub(super) equipment: bool,
    pub(super) damage_source: Option<PermanentType>,
    pub(super) aura_host: Option<aura::Host>,
}

pub(super) fn conditional(
    event: &ir::EventSpec,
    condition: &ir::Condition,
    announcement: &ir::Announcement,
    body: &ir::Program,
    source: Source<'_>,
) -> Option<Lowered> {
    super::library_inspection::conditional_exile_play(event, condition, announcement, body)
        .or_else(|| counter_movement::conditional(event, condition, announcement, body))
        .or_else(|| source_acquisition::lower(event, condition, announcement, body))
        .or_else(|| {
            combat_trigger_rules::empty_hand_source_death(event, condition, announcement, body)
        })
        .or_else(|| payment::non_sacrifice_death(event, condition, announcement, body))
        .or_else(|| {
            counters::untapped_end_step_destroy_and_damage(event, condition, announcement, body)
        })
        .or_else(|| returned_creatures::end_step_from_history(event, condition, announcement, body))
        .or_else(|| control::unique_life_leader(event, condition, announcement, body))
        .or_else(|| transform::upkeep(event, condition, announcement, body))
        .or_else(|| {
            life_triggers::void_end_step_draw_and_loss(event, condition, announcement, body, source)
        })
}
pub(super) fn lower(
    event: &ir::EventSpec,
    announcement: &ir::Announcement,
    body: &ir::Program,
    face: Face,
    reminder: bool,
    source: Source<'_>,
) -> Option<Lowered> {
    if let Some(lowered) = face_up_mana::lower(event, announcement, body) {
        return Some(lowered);
    }
    if let Some(lowered) = super::milled_selection::lower(event, announcement, body)
        .or_else(|| super::simultaneous_sacrifice::entry(event, announcement, body))
        .or_else(|| suspect::lower(event, announcement, body, reminder))
        .or_else(|| called_coins::lower(event, announcement, body))
        .or_else(|| object_coins::lower(event, announcement, body))
    {
        return Some(lowered);
    }
    let Face {
        equipment,
        damage_source,
        aura_host,
    } = face;
    if matches!(
        event,
        ir::EventSpec::Player {
            event: ir::PlayerEvent::CollectsEvidence,
            players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
            objects: None,
        }
    ) && let Some((crate::AbilityAst::SpellEffects(spell), syntax, mechanic)) =
        spell_program::lower(announcement, body, reminder, source)
    {
        return crate::compiler_collect_evidence::evidence_observer(spell, syntax, mechanic);
    }
    if let Some(lowered) =
        life_triggers::source_power_on_controlled_death(event, announcement, body)
    {
        return Some(lowered);
    }
    if let Some(lowered) = branches::lower(event, announcement, body, damage_source, source)
        .or_else(|| tokens::optional_controller(event, announcement, body, reminder, source))
        .or_else(|| tokens::source_attack(event, announcement, body, reminder, source.clause))
        .or_else(|| source_combat_triggers::target_mill(event, announcement, body))
        .or_else(|| energy_cast::lower(event, announcement, body))
        .or_else(|| super::chosen_landwalk::upkeep(event, announcement, body))
        .or_else(|| land_entry_counter::lower(event, announcement, body, source))
        .or_else(|| attack_eligibility::lower(event, announcement, body))
        .or_else(|| random_directed_attack::lower(event, announcement, body))
        .or_else(|| random_missing_counter::lower(event, announcement, body))
        .or_else(|| {
            super::library_inspection::private_inspection::source_entry(event, announcement, body)
        })
        .or_else(|| super::library_inspection::bound::source_entry(event, announcement, body))
        .or_else(|| super::library_inspection::source_entry_reorder(event, announcement, body))
        .or_else(|| {
            super::library_inspection::inspected_hand_trigger(event, announcement, body, source)
        })
        .or_else(|| super::library_inspection::source_attack_placement(event, announcement, body))
        .or_else(|| super::library_piles::entry(event, announcement, body))
        .or_else(|| super::bounded_draws::entry(event, announcement, body))
        .or_else(|| super::voting::lower(Some(event), announcement, body, source))
        .or_else(|| actions_and_payments::lower(event, announcement, body, reminder, source))
        .or_else(|| extrema::lower(event, announcement, body))
        .or_else(|| super::craft::activation_copy(event, announcement, body))
        .or_else(|| parity::upkeep_source_control(event, announcement, body))
        .or_else(|| counter_doubling::triggered(event, announcement, body))
        .or_else(|| parity::mountain_mana(event, announcement, body))
        .or_else(|| mana_triggers::conditional_snow_bonus(event, announcement, body))
        .or_else(|| attached_step::lower(event, announcement, body, aura_host, source))
        .or_else(|| attached_players::lower(event, announcement, body, aura_host))
        .or_else(|| returned_creatures::death(event, announcement, body, aura_host, source))
        .or_else(|| exploit::lower(event, announcement, body))
        .or_else(|| super::land_types::marked_land_cleanup(event, announcement, body))
        .or_else(|| super::hand_shuffle_receipt::triggered(event, announcement, body))
        .or_else(|| life_triggers::controller_draw_drain(event, announcement, body))
        .or_else(|| life_triggers::source_entry_drain(event, announcement, body))
        .or_else(|| life_triggers::source_entry_life_sequence(event, announcement, body))
        .or_else(|| life_triggers::controller_upkeep_group_loss_and_gain(event, announcement, body))
        .or_else(|| resource_triggers::lower(event, announcement, body, source))
        .or_else(|| super::ordered_objects::source_attack(event, announcement, body))
        .or_else(|| {
            counter_observers::attachment_counters::last_removed(
                event,
                announcement,
                body,
                aura_host,
            )
        })
    {
        return Some(lowered);
    }
    if let Some(lowered) = fight::entry(event, announcement, body) {
        return Some(lowered);
    }
    if let Some(lowered) = modal::triggered(event, announcement, body, reminder, aura_host, source)
    {
        return Some(lowered);
    }
    if let Some(lowered) = ordinal_triggers::lower(event, announcement, body, reminder, source) {
        return Some(lowered);
    }
    if let Some(lowered) = coin_flip::combat_trigger(event, announcement, body)
        .or_else(|| coin_flip::fixed_attack_batch(event, announcement, body))
        .or_else(|| coin_flip::upkeep_trigger(event, announcement, body))
    {
        return Some(lowered);
    }
    if let Some(lowered) = divided_damage::trigger(event, announcement, body, damage_source) {
        return Some(lowered);
    }
    if let Some(lowered) = counters::distribute_departed_counters(event, announcement, body)
        .or_else(|| counters::optional_upkeep(event, announcement, body))
        .or_else(|| counters::upkeep_remove_then_sacrifice(event, announcement, body))
    {
        return Some(lowered);
    }
    if let Some(lowered) =
        super::chosen_characteristics::optional_source_colors(event, announcement, body)
    {
        return Some(lowered);
    }
    if let Some(lowered) = optional_triggers::lower(event, announcement, body, aura_host, source) {
        return Some(lowered);
    }
    if let Some(lowered) = optional_triggers::entry_payment(event, announcement, body) {
        return Some(lowered);
    }
    if unannounced(announcement)
        && let Some(lowered) = reflexive_payments::lower(event, body, source)
            .or_else(|| optional_triggers::draw_step_payment(event, body))
            .or_else(|| event_actions::combat_counter_untap(event, body))
    {
        return Some(lowered);
    }
    if let Some(lowered) = payment::upkeep(event, announcement, body)
        .or_else(|| payment_upkeep::lower(event, announcement, body, source))
    {
        return Some(lowered);
    }
    if let Some(lowered) = payment::source_attack(event, announcement, body)
        .or_else(|| payment::death(event, announcement, body))
        .or_else(|| payment_triggers::lower(event, announcement, body, aura_host))
        .or_else(|| payment_combat::lower(event, announcement, body, aura_host))
        .or_else(|| captured_damage::lower(event, announcement, body, aura_host))
        .or_else(|| captured_damage::convert_on_spell_parity(event, announcement, body))
        .or_else(|| cast_observers::lower(event, announcement, body, reminder, source))
    {
        return Some(lowered);
    }
    if let Some(lowered) = life_triggers::upkeep(event, announcement, body)
        .or_else(|| life_triggers::sacrifice_unless_discard(event, announcement, body))
    {
        return Some(lowered);
    }
    if let Some(lowered) = linked_exile::selected_until_end_step(event, announcement, body)
        .or_else(|| linked_exile::temporary(event, announcement, body))
    {
        return Some(lowered);
    }
    if unannounced(announcement)
        && let Some(lowered) = search::source_entry(event, body)
            .or_else(|| zone_triggers::manifest_on_death(event, body))
            .or_else(|| zone_triggers::mill_and_recover_land(event, body))
            .or_else(|| search::attached_combat_search(event, body, aura_host))
            .or_else(|| super::attachments::destroy_damage_reattach(event, body, aura_host))
            .or_else(|| source_combat_triggers::lower(event, body))
            .or_else(|| {
                graveyard_triggers::return_after_attached_land_leaves(event, body, aura_host)
            })
            .or_else(|| {
                graveyard_triggers::return_after_attached_creature_dies(event, body, aura_host)
            })
            .or_else(|| {
                graveyard_triggers::return_aura_after_attached_creature_leaves(
                    event, body, aura_host,
                )
            })
            .or_else(|| tokens::emerge_entry(event, body))
            .or_else(|| attached_effects::upkeep_discard(event, body, aura_host))
            .or_else(|| speed::end_step(event, body))
            .or_else(|| discard::optional_entry(event, body))
            .or_else(|| damage::combat_player_choices(event, body))
            .or_else(|| super::turn_damage::colored_source(event, body))
            .or_else(|| life_triggers::entry_draw_and_loss(event, body))
            .or_else(|| life_triggers::fixed_draw_and_loss(event, body))
            .or_else(|| life_triggers::cast_targeting_life(event, body, source))
            .or_else(|| draw_triggers::source_entry_discard(event, announcement, body))
            .or_else(|| draw_triggers::lower(event, body, aura_host, source))
            .or_else(|| {
                source.has_unique_entry_number.then_some(())?;
                stored_number::upkeep(event, body)
            })
            .or_else(|| {
                (damage_source == Some(PermanentType::Land))
                    .then(|| zone_triggers::bounce_land(event, body))
                    .flatten()
            })
            .or_else(|| super::public_selection::triggered(event, body))
    {
        return Some(lowered);
    }
    if damage_source == Some(PermanentType::Creature)
        && let Some(lowered) = discard::source_entry(event, announcement, body)
    {
        return Some(lowered);
    }
    if let Some(lowered) = entry_target::lower(event, announcement, body, equipment)
        .or_else(|| super::ordered_objects::source_entry(event, announcement, body))
        .or_else(|| life_triggers::target_draw_and_loss(event, announcement, body))
        .or_else(|| super::untap::source_entry(event, announcement, body, source))
        .or_else(|| {
            aura_host?;
            discard::look_and_optional_nonland_on_entry(event, announcement, body)
        })
        .or_else(|| detain::trigger(event, announcement, body))
        .or_else(|| control::triggered(event, announcement, body, aura_host))
        .or_else(|| graveyard_triggers::optional_bounded_return(event, announcement, body))
        .or_else(|| graveyard_triggers::discard_draw(event, announcement, body))
    {
        return Some(lowered);
    }
    single_operation(body)
        .and_then(|operation| {
            lower_operation(
                event,
                announcement,
                operation,
                aura_host,
                damage_source,
                reminder,
                source,
            )
        })
        .or_else(|| super::step_player_events::lower(event, announcement, body, source))
}

fn lower_operation(
    event: &ir::EventSpec,
    announcement: &ir::Announcement,
    operation: &ir::Operation,
    aura_host: Option<aura::Host>,
    damage_source: Option<PermanentType>,
    reminder: bool,
    source: Source<'_>,
) -> Option<Lowered> {
    if let Some(lowered) =
        super::damage_from_each::entry(event, announcement, operation, damage_source)
    {
        return Some(lowered);
    }
    if unannounced(announcement)
        && let Some(lowered) = discard::exile_observed_card(event, operation)
    {
        return Some(lowered);
    }
    if let Some(lowered) =
        discard::triggered(event, announcement, operation, damage_source, aura_host)
            .or_else(|| {
                unannounced(announcement)
                    .then(|| life_triggers::observed_loss(event, operation, damage_source))
                    .flatten()
            })
            .or_else(|| {
                unannounced(announcement)
                    .then(|| spell_program::entry_clash(event, operation))
                    .flatten()
            })
    {
        return Some(lowered);
    }
    if let Some(lowered) = named_conjure::trigger(event, announcement, operation) {
        return Some(lowered);
    }
    if let Some(lowered) = combat_grants::lower(event, announcement, operation, source, aura_host) {
        return Some(lowered);
    }
    if unannounced(announcement)
        && let Some(lowered) =
            token_events::unannounced_trigger(event, operation, aura_host, source.clause)
                .or_else(|| token_events::ordinary(event, operation, source))
    {
        return Some(lowered);
    }
    if let Some(lowered) =
        token_events::copy_entered_this_turn_at_end_step(event, announcement, operation)
            .or_else(|| {
                token_events::copy_nontoken_entry(event, announcement, operation, source.clause)
            })
            .or_else(|| role_tokens::trigger(event, announcement, operation))
    {
        return Some(lowered);
    }
    if unannounced(announcement)
        && let Some(lowered) = observed_pump::other_effect(event, operation, reminder, source)
    {
        return Some(lowered);
    }
    if unannounced(announcement)
        && let Some(lowered) = tokens::attacks(event, operation, source.clause)
    {
        return Some(lowered);
    }
    if let Some(lowered) = counters::triggered(event, announcement, operation, source)
        .or_else(|| counter_observers::lower(event, announcement, operation, aura_host))
        .or_else(|| counter_movement::source_death(event, announcement, operation))
        .or_else(|| counters::source_entry_set(event, announcement, operation))
        .or_else(|| counters::upkeep_per_creature(event, announcement, operation))
        .or_else(|| counter_movement::source_entry_adjust(event, announcement, operation))
        .or_else(|| counters::fixed_step(event, announcement, operation))
    {
        return Some(lowered);
    }
    if let Some(lowered) = pump_triggers::lower(event, announcement, operation, source)
        .or_else(|| combat_trigger_rules::lower(event, announcement, operation))
    {
        return Some(lowered);
    }
    if let Some(lowered) = damage::trigger(event, announcement, operation, damage_source)
        .or_else(|| damage::graveyard_count_entry(event, announcement, operation, source.clause))
        .or_else(|| damage::counted_entry(event, announcement, operation))
    {
        return Some(lowered);
    }
    if let Some(host) = aura_host
        && let Some(lowered) =
            attachment_damage::lower(host, event, announcement, operation, source.clause)
    {
        return Some(lowered);
    }
    if !unannounced(announcement) {
        return zone_triggers::targeted_entry_destroy(event, announcement, operation)
            .or_else(|| zone_triggers::targeted_entry_mill(event, announcement, operation))
            .or_else(|| super::stack_copy::entry(event, announcement, operation))
            .or_else(|| actions::source_entry_phasing(event, announcement, operation))
            .or_else(|| zone_triggers::entry_target_opponent_damage(event, announcement, operation))
            .or_else(|| target_move::entry_target_return(event, announcement, operation))
            .or_else(|| target_move::library_move_trigger(event, announcement, operation))
            .or_else(|| target_move::graveyard_return_trigger(event, announcement, operation))
            .or_else(|| {
                graveyard_triggers::combat_damage_mutate_return(event, announcement, operation)
            })
            .or_else(|| graveyard_triggers::entry(event, announcement, operation, aura_host));
    }
    zone_triggers::source_entry(event, operation)
        .or_else(|| mass_damage::departure(event, operation).filter(|_| aura_host.is_some()))
        .or_else(|| mass_damage::upkeep_historical_damage(event, operation))
        .or_else(|| damage_observers::lower(event, operation, aura_host))
        .or_else(|| mana_triggers::lower(event, operation, aura_host))
        .or_else(|| event_actions::lower(event, operation, aura_host, damage_source))
        .or_else(|| transform::state_keyword_flip(event, operation))
        .or_else(|| transform::state_life_flip(event, operation))
        .or_else(|| delayed_events::lower(event, operation, aura_host))
        .or_else(|| tokens::turn_step(event, operation, source.clause, reminder))
        .or_else(|| payment::mandatory_upkeep(event, operation))
        .or_else(|| actions::triggered(event, operation, damage_source, source))
        .or_else(|| aura_host?.triggered(event, operation))
        .or_else(|| chosen_color::attached_land_mana(aura_host?, event, operation, source))
        .or_else(|| attached_effects::draw_step(aura_host?, event, operation))
        .or_else(|| life_triggers::damage(event, operation, damage_source, aura_host))
        .or_else(|| life_triggers::attached_loss(event, operation, aura_host))
        .or_else(|| life_triggers::attached_combat_double_life(event, operation, aura_host))
        .or_else(|| {
            graveyard_triggers::event_destination(event, operation, damage_source, aura_host)
        })
        .or_else(|| zone_triggers::source_death(event, operation, damage_source))
        .or_else(|| zone_triggers::sacrifice_source(event, operation, source.entry_choices))
        .or_else(|| entry_values::opponent_upkeep_damage(event, operation, source.entry_choices))
        .or_else(|| {
            entry_values::opponents_chosen_color_damage(event, operation, source.entry_choices)
        })
        .or_else(|| zone_triggers::upkeep_damage(event, operation))
        .or_else(|| zone_triggers::entry(event, operation, source.clause))
        .or_else(|| mass_damage::entry(event, operation, damage_source))
        .or_else(|| mass_damage::source_zone_change(event, operation))
        .or_else(|| mass_damage::controlled_entry(event, operation, source))
        .or_else(|| combat_owner::death(event, operation))
        .or_else(|| tokens::triggered(event, operation, reminder, damage_source, source.clause))
        .or_else(|| super::trigger_alternatives::controller_action(event, operation))
        .or_else(|| super::entry_matching::controlled_draw_entry(event, operation, source))
}
