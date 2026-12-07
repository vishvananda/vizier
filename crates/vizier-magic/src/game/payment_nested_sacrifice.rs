//! A single chosen permanent as the cost of a mana source in another payment.

use vizier_content_magic::{AbilityDefinition, AdditionalCostDefinition};
use vizier_core::PlayerId;

use super::super::in_flight::InFlightSubject;
use super::super::{AbilityActivation, MagicEngine, ManaAbilityActivation};
use crate::state::{LastKnownId, ObjectReference, StackChoices, ZoneChangeRequest, ZoneKind};

pub(in crate::game) fn supported(ability: &AbilityDefinition) -> bool {
    matches!(
        ability.additional_costs.as_slice(),
        [AdditionalCostDefinition::SacrificePermanent(_)
            | AdditionalCostDefinition::SacrificeAnotherPermanent(_)]
    ) && ability.mode_choice.is_none()
        && ability.activation.as_ref().is_some_and(|cost| {
            cost.is_mana_ability
                && !cost.source_disposition.leaves_battlefield()
                && cost.source_counter_cost.is_none()
        })
        && ability.activation_time_source_counter_payment().is_none()
}

pub(super) fn supports_parent(subject: InFlightSubject) -> bool {
    matches!(
        subject,
        InFlightSubject::Cast(_)
            | InFlightSubject::CastBack(_)
            | InFlightSubject::CombatDeclaration
    )
}

pub(in crate::game) fn offers(
    engine: &MagicEngine,
    player: PlayerId,
    activation: ManaAbilityActivation,
) -> Vec<ManaAbilityActivation> {
    let Some(cost) = cost(engine, activation) else {
        return Vec::new();
    };
    let choices = StackChoices::default();
    engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .iter()
        .copied()
        .filter(|object| {
            engine.additional_cost_object_matches(
                player,
                subject(activation),
                cost,
                *object,
                &choices,
            )
        })
        .map(|object| ManaAbilityActivation {
            sacrifice: Some(object),
            ..activation
        })
        .collect()
}

fn cost(
    engine: &MagicEngine,
    activation: ManaAbilityActivation,
) -> Option<&AdditionalCostDefinition> {
    let ability =
        engine.effective_mana_ability_definition(activation.source, activation.ability_ordinal)?;
    supported(ability).then(|| &ability.additional_costs[0])
}

fn subject(activation: ManaAbilityActivation) -> InFlightSubject {
    InFlightSubject::ActivatedAbility(AbilityActivation {
        source: activation.source,
        ability_ordinal: activation.ability_ordinal,
    })
}

pub(super) fn plan(
    engine: &MagicEngine,
    payer: PlayerId,
    activation: ManaAbilityActivation,
    preceding_zone_changes: usize,
) -> Option<(ZoneChangeRequest, LastKnownId)> {
    let choices = StackChoices {
        ordered_objects: vec![ObjectReference::Live(activation.sacrifice?)],
        ..StackChoices::default()
    };
    engine.plan_single_sacrifice_cost(
        payer,
        subject(activation),
        &choices,
        &choices.ordered_objects,
        cost(engine, activation)?,
        preceding_zone_changes,
    )
}
