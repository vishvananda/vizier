//! Assistance uses the canonical payment domain and source bindings.
use super::{Context, ManaPaymentChoice, SimulationActionKind, SimulationError};

pub(super) fn append(context: &Context, kinds: &mut Vec<SimulationActionKind>) {
    if let Some(payment) = &context.view.payment {
        for assistant in &payment.assist_players {
            kinds.push(SimulationActionKind::Pay(
                super::super::SimulationPaymentSelection {
                    assist_player: Some(*assistant),
                    ..Default::default()
                },
            ));
        }
    }
}

pub(super) fn choice(
    context: &Context,
    selection: &super::super::SimulationPaymentSelection,
) -> Result<ManaPaymentChoice, SimulationError> {
    let payment = context
        .view
        .payment
        .as_ref()
        .ok_or(SimulationError::InvalidAction)?;
    let bound = bind_payment_selection(context, selection)?;
    Ok(match (selection.assist_player, selection.assist_amount) {
        (Some(player), None)
            if payment.assist_players.contains(&player)
                && bound == crate::PaymentSelection::default() =>
        {
            ManaPaymentChoice::Assist { player }
        }
        (None, Some(amount))
            if payment
                .assist_maximum
                .is_some_and(|max| amount >= 0 && amount <= max) =>
        {
            ManaPaymentChoice::Contribute {
                amount,
                payment: bound,
            }
        }
        (None, None) => ManaPaymentChoice::Pay(bound),
        _ => return Err(SimulationError::InvalidAction),
    })
}

fn bind_payment_selection(
    context: &Context,
    selection: &super::super::SimulationPaymentSelection,
) -> Result<crate::PaymentSelection, SimulationError> {
    Ok(crate::PaymentSelection {
        triggered_mana: super::super::simulation_triggered_mana::bind_payment(
            &selection.triggered_mana,
            |handle| context.object(handle),
        )?,
        phyrexian_life: selection.phyrexian_life,
        sources: selection
            .sources
            .iter()
            .map(|source| {
                Ok(crate::ManaAbilityActivation {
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
    })
}
