//! Payment answers from the production recipient request: a whole payment, or
//! cancel. No cost planner or resource mutation lives here.
use super::SimulationError;
use super::semantic_choices::{SemanticDecisionKind, SemanticPaymentAnswer};
use super::simulation_actions::Context;
use crate::{BoundedDecisionChoices, MagicCommand, ManaAbilityActivation, ManaPaymentChoice};

pub(super) fn answers(
    context: &Context,
    limit: usize,
) -> Result<BoundedDecisionChoices<SemanticDecisionKind>, SimulationError> {
    let request = context
        .view
        .payment
        .as_ref()
        .ok_or(SimulationError::InvalidAction)?;
    if request.authority != context.view.viewer {
        return Err(SimulationError::InvalidAction);
    }
    // Bound inspection before allocation, sorting or deduplication. Output and
    // candidate limits use the existing native decision bound, including limit 0.
    if limit > crate::MAX_ENUMERATED_DECISION_CHOICES
        || request
            .sources
            .len()
            .saturating_add(request.sacrifices.len())
            > crate::MAX_ENUMERATED_DECISION_CHOICES
    {
        return Err(SimulationError::WorkBudget);
    }
    let costs_satisfied = context
        .payment_costs_satisfied
        .ok_or(SimulationError::InvalidAction)?;
    // A payment is answered whole, and its answers are not enumerated: only
    // a cost already paid as it stands is offered.
    let mut choices = Vec::new();
    if costs_satisfied && request.remaining.is_empty() {
        choices.push(SemanticPaymentAnswer::Pay(
            super::SimulationPaymentSelection::default(),
        ));
    }
    for selection in &context.phyrexian_payment {
        choices.push(SemanticPaymentAnswer::Pay(selection.clone()));
    }
    if request.teamwork_available.is_available() {
        choices.push(SemanticPaymentAnswer::Teamwork);
    }
    if request.bargain_available.is_available() {
        choices.push(SemanticPaymentAnswer::Bargain);
    }
    if request.kicker_available {
        choices.push(SemanticPaymentAnswer::Kick);
    }
    if request.second_kicker_available {
        choices.push(SemanticPaymentAnswer::KickSecond);
    }
    choices.extend(
        request
            .replicate_available
            .iter()
            .copied()
            .map(SemanticPaymentAnswer::Replicate),
    );
    if request.buyback_available.is_available() {
        choices.push(SemanticPaymentAnswer::Buyback);
    }
    choices.sort();
    choices.dedup();
    // A legal escape stays in a bounded prefix even when candidates fill it.
    if request.cancelable {
        choices.insert(0, SemanticPaymentAnswer::Cancel);
    }
    let complete = choices.len() <= limit;
    choices.truncate(limit);
    Ok(BoundedDecisionChoices {
        choices: choices
            .into_iter()
            .map(SemanticDecisionKind::Payment)
            .collect(),
        complete,
    })
}

pub(super) fn command(
    context: &Context,
    answer: &SemanticPaymentAnswer,
) -> Result<MagicCommand, SimulationError> {
    let request = context
        .view
        .payment
        .as_ref()
        .ok_or(SimulationError::InvalidAction)?;
    if request.authority != context.view.viewer {
        return Err(SimulationError::InvalidAction);
    }
    let choice = match answer {
        SemanticPaymentAnswer::Pay(selection) => ManaPaymentChoice::Pay(crate::PaymentSelection {
            triggered_mana: super::simulation_triggered_mana::bind_payment(
                &selection.triggered_mana,
                |handle| context.object(handle),
            )?,
            phyrexian_life: selection.phyrexian_life,
            sources: selection
                .sources
                .iter()
                .map(|source| {
                    Ok(ManaAbilityActivation {
                        source: context.object(source.source)?,
                        ability_ordinal: source.ordinal,
                        mana_kind: source.mana,
                        sacrifice: source
                            .sacrifice
                            .map(|object| context.object(object))
                            .transpose()?,
                        counters_removed: source.counters_removed,
                    })
                })
                .collect::<Result<_, SimulationError>>()?,
            special_sources: selection
                .special_sources
                .iter()
                .map(|handle| context.effect(*handle))
                .collect::<Result<_, _>>()?,
            floating: selection.floating.clone(),
            floating_assignments: selection.floating_assignments.clone(),
            sacrifices: selection
                .sacrifices
                .iter()
                .map(|handle| context.object(*handle))
                .collect::<Result<_, _>>()?,
            counters: selection
                .counters
                .iter()
                .map(|offer| {
                    Ok(crate::state::CounterPick {
                        object: context.object(offer.object)?,
                        kind: offer.kind,
                    })
                })
                .collect::<Result<_, SimulationError>>()?,
        }),
        SemanticPaymentAnswer::Teamwork => {
            if !request.teamwork_available.is_available() {
                return Err(SimulationError::InvalidAction);
            }
            ManaPaymentChoice::Teamwork
        }
        SemanticPaymentAnswer::Bargain => {
            if !request.bargain_available.is_available() {
                return Err(SimulationError::InvalidAction);
            }
            ManaPaymentChoice::Bargain
        }
        SemanticPaymentAnswer::KickSecond => {
            if !request.second_kicker_available {
                return Err(SimulationError::InvalidAction);
            }
            ManaPaymentChoice::KickSecond
        }
        SemanticPaymentAnswer::Kick => {
            if !request.kicker_available {
                return Err(SimulationError::InvalidAction);
            }
            ManaPaymentChoice::Kick
        }
        SemanticPaymentAnswer::Replicate(ability) => {
            if !request.replicate_available.contains(ability) {
                return Err(SimulationError::InvalidAction);
            }
            ManaPaymentChoice::Replicate { ability: *ability }
        }
        SemanticPaymentAnswer::Buyback => {
            if !request.buyback_available.is_available() {
                return Err(SimulationError::InvalidAction);
            }
            ManaPaymentChoice::Buyback
        }
        SemanticPaymentAnswer::Cancel => {
            if !request.cancelable {
                return Err(SimulationError::InvalidAction);
            }
            ManaPaymentChoice::Cancel
        }
    };
    Ok(MagicCommand::ChoosePayment {
        decision_id: request.id,
        decision_revision: request.revision,
        choice,
    })
}
