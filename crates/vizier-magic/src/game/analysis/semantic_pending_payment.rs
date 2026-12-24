#![forbid(clippy::wildcard_enum_match_arm)]
//! Recipient-bound history for a suspended mana payment.

use std::collections::BTreeMap;

use super::{
    Closure, SemanticCounterOffer, SemanticEffectManaOffer, SemanticPendingPayment,
    SemanticSelectedManaSource, effect_handles, pending_announcement, pending_mana_ability,
};
use crate::game::analysis::simulation_actions::Context;
use crate::game::in_flight::InFlightStage;
use crate::{CommandOrigin, MagicEngine, SimulationError};

use super::combat_declaration as combat;

pub(super) fn export(
    engine: &MagicEngine,
    context: &Context,
    closure: &mut Closure<'_>,
) -> Result<Option<SemanticPendingPayment>, SimulationError> {
    let Some(cursor) = engine.in_flight.as_ref() else {
        return Ok(None);
    };
    let InFlightStage::Payment(choices) = &cursor.stage else {
        return Ok(None);
    };
    let mode_position =
        crate::game::resolution_evaluation::modal_counter_payment::position(engine, cursor);
    let instruction_payment =
        crate::game::resolution_evaluation::mana_payment::current(engine).is_some();
    // The unannounced card and selected targets are the chooser's information.
    // Other recipients get only the pending marker until an opaque continuation
    // can reconstruct their root without revealing either.
    if engine.decision_authority(cursor.decision_player) != Some(context.view.viewer)
        || engine.boundary_work.is_some()
        || cursor.meta.origin != CommandOrigin::Player
        || (cursor.evaluation.is_some()
            && !crate::game::resolution_evaluation::public_discover_cast(engine, cursor)
            && crate::game::resolution_evaluation::draw_cast::instruction(engine).is_none()
            && !instruction_payment
            && mode_position.is_none())
        || cursor.boundary_damage.is_some()
        || (!cursor.object_group_selections.is_empty()
            && crate::game::draw_choose_cards_pay_life::payment_queue(engine, cursor).is_none())
        || !cursor.discard_placement_selections.is_empty()
        || !cursor.rule_replacement_selections.is_empty()
    {
        return Ok(None);
    }
    let combat_declaration = combat::export(engine, context)?;
    let mut subject = if combat_declaration.is_some() {
        crate::SemanticPendingSubject::CombatDeclaration
    } else if let crate::game::in_flight::InFlightSubject::SpecialAction(effect) = cursor.subject {
        if crate::game::effect_action::payment_permission(engine, effect)
            .is_none_or(|permission| permission.controller != cursor.decision_player)
        {
            return Ok(None);
        }
        crate::SemanticPendingSubject::SpecialAction(
            *effect_handles(engine)?
                .get(&effect)
                .ok_or(SimulationError::IncompleteKnowledge)?,
        )
    } else {
        let Some(subject) =
            super::pending_cast::pending_subject_with_retained(cursor, context, closure)?
        else {
            return Ok(None);
        };
        subject
    };
    if (instruction_payment || mode_position.is_some())
        && let crate::SemanticPendingSubject::ResolutionAbility(handle) = subject
        && matches!(
            engine
                .rules_query()
                .resolution_object(cursor.subject.object())
                .map(|row| &row.role),
            Some(crate::state::ObjectRole::Spell(_))
        )
    {
        subject = crate::SemanticPendingSubject::ResolutionSpell(handle);
    }
    let announcement = pending_announcement(choices, closure)?;
    let pending = engine
        .pending_payment()
        .ok_or(SimulationError::InvalidObservation)?;
    let remaining = engine
        .pending_payment_requirements()
        .ok_or(SimulationError::InvalidObservation)?
        .1;
    let handles = if cursor.activated_special_mana.is_empty() && pending.special_sources.is_empty()
    {
        BTreeMap::new()
    } else {
        effect_handles(engine)?
    };
    let special = cursor
        .activated_special_mana
        .iter()
        .map(|effect| {
            handles
                .get(effect)
                .copied()
                .ok_or(SimulationError::IncompleteKnowledge)
        })
        .collect::<Result<Vec<_>, _>>()?;
    let bind_window = |sources| export_mana_sources(context, sources);
    Ok(Some(SemanticPendingPayment {
        assist_mana_windows: cursor
            .assist
            .as_ref()
            .and_then(|assist| assist.mana_windows.as_ref())
            .map(|windows| {
                Ok::<_, SimulationError>(crate::SemanticAssistManaWindows {
                    assistant: windows.assistant.as_deref().map(bind_window).transpose()?,
                    caster: windows.caster.as_deref().map(bind_window).transpose()?,
                })
            })
            .transpose()?,
        assist: cursor
            .assist
            .as_ref()
            .map(|progress| {
                let contribution = progress
                    .contribution
                    .as_ref()
                    .map(|c| {
                        Ok(crate::SimulationPaymentSelection {
                            assist_player: None,
                            assist_amount: Some(c.amount),
                            phyrexian_life: c.payment.phyrexian_life,
                            triggered_mana:
                                crate::game::analysis::simulation_triggered_mana::project_payment(
                                    &c.payment.triggered_mana,
                                    |object| context.bound_object(object),
                                )?,
                            sources: c
                                .payment
                                .sources
                                .iter()
                                .map(|s| {
                                    Ok(crate::SimulationManaActivation {
                                        source: context.bound_object(s.source)?,
                                        ordinal: s.ability_ordinal,
                                        mana: s.mana_kind,
                                        sacrifice: s
                                            .sacrifice
                                            .map(|object| context.bound_object(object))
                                            .transpose()?,
                                        counters_removed: s.counters_removed,
                                    })
                                })
                                .collect::<Result<_, SimulationError>>()?,
                            special_sources: c
                                .payment
                                .special_sources
                                .iter()
                                .map(|id| {
                                    handles
                                        .get(id)
                                        .copied()
                                        .ok_or(SimulationError::IncompleteKnowledge)
                                })
                                .collect::<Result<_, _>>()?,
                            floating: c.payment.floating.clone(),
                            floating_assignments: c.payment.floating_assignments.clone(),
                            counters: c
                                .payment
                                .counters
                                .iter()
                                .map(|pick| {
                                    Ok(SemanticCounterOffer {
                                        object: context.bound_object(pick.object)?,
                                        kind: pick.kind,
                                    })
                                })
                                .collect::<Result<_, SimulationError>>()?,
                            sacrifices: c
                                .payment
                                .sacrifices
                                .iter()
                                .map(|id| context.bound_object(*id))
                                .collect::<Result<_, _>>()?,
                        })
                    })
                    .transpose()?;
                Ok::<_, SimulationError>((progress.caster, progress.assistant, contribution))
            })
            .transpose()?,
        instruction_payment,
        mode_position,
        subject,
        combat_declaration,
        command_player: cursor.meta.player,
        decision_player: cursor.decision_player,
        announcement,
        selected_sources: export_mana_sources(context, &cursor.activated_mana_abilities)?,
        selected_mana_rewards: crate::game::analysis::simulation_triggered_mana::project_payment(
            &cursor.source_mana_rewards,
            |object| context.bound_object(object),
        )?,
        selected_special_sources: special,
        selected_floating: cursor.spent_floating.clone(),
        offered_sources: export_mana_sources(context, &pending.sources)?,
        offered_special_sources: pending
            .special_sources
            .iter()
            .map(|effect| {
                Ok(SemanticEffectManaOffer {
                    effect: *handles
                        .get(effect)
                        .ok_or(SimulationError::IncompleteKnowledge)?,
                    mana_kind: crate::game::life_paid_mana::permission(engine, *effect)
                        .ok_or(SimulationError::InvalidObservation)?
                        .mana_kind,
                })
            })
            .collect::<Result<_, SimulationError>>()?,
        offered_sacrifices: pending
            .sacrifices
            .iter()
            .map(|object| context.bound_object(*object))
            .collect::<Result<_, _>>()?,
        offered_counters: pending
            .counters
            .iter()
            .map(|pick| {
                Ok(SemanticCounterOffer {
                    object: context.bound_object(pick.object)?,
                    kind: pick.kind,
                })
            })
            .collect::<Result<_, SimulationError>>()?,
        choosable_floating: engine.choosable_floating(),
        cancelable: pending.cancelable,
        remaining,
        mana_ability: pending_mana_ability(cursor, context)?,
        drawn_card_life_queue: crate::game::draw_choose_cards_pay_life::payment_queue(
            engine, cursor,
        )
        .unwrap_or_default()
        .iter()
        .map(|card| context.bound_object(*card))
        .collect::<Result<_, _>>()?,
    }))
}

fn export_mana_sources(
    context: &Context,
    sources: &[crate::ManaAbilityActivation],
) -> Result<Vec<SemanticSelectedManaSource>, SimulationError> {
    sources
        .iter()
        .map(|source| {
            Ok(SemanticSelectedManaSource {
                source: context.bound_object(source.source)?,
                ability_ordinal: source.ability_ordinal,
                mana_kind: source.mana_kind,
                sacrifice: source
                    .sacrifice
                    .map(|object| context.bound_object(object))
                    .transpose()?,
                counters_removed: source.counters_removed,
            })
        })
        .collect()
}
