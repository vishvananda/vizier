//! Bind triggered mana to the exact source, amount, and kind in the view.

use std::collections::{BTreeMap, BTreeSet};

use super::simulation_actions::Context;
use super::{SemanticTriggeredManaSelection, SimulationActionKind, SimulationError};
use crate::{
    ActionOffer, AnalysisHandle, MagicCommand, ManaAbilityActivation, TriggeredManaSelection,
    VisibleTriggeredManaSelection,
};

pub(super) fn enumerate(
    context: &Context,
    offer: &ActionOffer,
    limit: usize,
    actions: &mut Vec<SimulationActionKind>,
) -> Result<bool, SimulationError> {
    let source = context.handle(offer.source.ok_or(SimulationError::InvalidAction)?)?;
    let ordinal = offer
        .ability_ordinal
        .ok_or(SimulationError::InvalidAction)?;
    append_choices(context, &offer.triggered_mana_options, limit, |accepted| {
        actions.push(SimulationActionKind::ActivateMana {
            source,
            ordinal,
            mana: offer.mana_kind,
            accepted,
        });
    })
}

pub(super) fn append_choices(
    context: &Context,
    options: &[VisibleTriggeredManaSelection],
    limit: usize,
    mut append: impl FnMut(Option<Vec<SemanticTriggeredManaSelection>>),
) -> Result<bool, SimulationError> {
    append(None);
    if options.is_empty() {
        return Ok(true);
    }
    let mut offered = BTreeMap::<_, Vec<_>>::new();
    for option in options {
        let source = context.handle(option.source)?;
        offered
            .entry((source, option.ability))
            .or_default()
            .push(SemanticTriggeredManaSelection {
                source,
                ability: option.ability,
                amount: option.amount,
                produced_kind: option.produced_kind,
            });
    }
    let mut selections = vec![Vec::new()];
    let mut complete = true;
    'sources: for choices in offered.into_values() {
        let existing = selections.len();
        for index in 0..existing {
            for choice in &choices {
                if selections.len() >= limit {
                    complete = false;
                    break 'sources;
                }
                let mut chosen = selections[index].clone();
                chosen.push(*choice);
                selections.push(chosen);
            }
        }
    }
    for selected in selections {
        append(Some(selected));
    }
    Ok(complete)
}

pub(super) fn command(
    context: &Context,
    source: AnalysisHandle,
    ordinal: u32,
    mana: Option<crate::state::ManaKind>,
    accepted: Option<&[SemanticTriggeredManaSelection]>,
) -> Result<MagicCommand, SimulationError> {
    let activation = ManaAbilityActivation {
        source: context.object(source)?,
        ability_ordinal: ordinal,
        mana_kind: mana,
        sacrifice: None,
        counters_removed: None,
    };
    match accepted {
        None => Ok(MagicCommand::ActivateManaAbility { activation }),
        Some(accepted) => Ok(MagicCommand::ActivateManaAbilityWithTriggeredMana {
            activation,
            accepted: bind(accepted, |source| context.object(source))?,
        }),
    }
}

pub(super) fn offers(
    context: &Context,
    offer: &ActionOffer,
    selected: &[SemanticTriggeredManaSelection],
) -> bool {
    let mut seen = BTreeSet::new();
    selected.iter().all(|choice| {
        seen.insert((choice.source, choice.ability))
            && offer.triggered_mana_options.iter().any(|option| {
                context.handle(option.source) == Ok(choice.source)
                    && option.ability == choice.ability
                    && option.amount == choice.amount
                    && option.produced_kind == choice.produced_kind
            })
    })
}

pub(super) fn bind(
    selected: &[SemanticTriggeredManaSelection],
    object: impl Fn(AnalysisHandle) -> Result<vizier_core::ObjectId, SimulationError>,
) -> Result<Vec<TriggeredManaSelection>, SimulationError> {
    selected
        .iter()
        .map(|choice| {
            Ok(TriggeredManaSelection {
                source: object(choice.source)?,
                ability: choice.ability,
                amount: choice.amount,
                produced_kind: choice.produced_kind,
            })
        })
        .collect()
}

pub(super) fn bind_payment(
    selected: &super::SemanticPaymentTriggeredMana,
    object: impl Fn(AnalysisHandle) -> Result<vizier_core::ObjectId, SimulationError>,
) -> Result<crate::PaymentTriggeredMana, SimulationError> {
    selected
        .iter()
        .map(|(source, accepted)| Ok((object(*source)?, bind(accepted, &object)?)))
        .collect()
}

pub(super) fn project_payment(
    selected: &crate::PaymentTriggeredMana,
    object: impl Fn(vizier_core::ObjectId) -> Result<AnalysisHandle, SimulationError>,
) -> Result<super::SemanticPaymentTriggeredMana, SimulationError> {
    selected
        .iter()
        .map(|(source, accepted)| {
            let accepted = accepted
                .iter()
                .map(|choice| {
                    Ok(SemanticTriggeredManaSelection {
                        source: object(choice.source)?,
                        ability: choice.ability,
                        amount: choice.amount,
                        produced_kind: choice.produced_kind,
                    })
                })
                .collect::<Result<_, SimulationError>>()?;
            Ok((object(*source)?, accepted))
        })
        .collect()
}
