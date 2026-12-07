//! Source choices reuse the current production offer, both during payment and
//! forced resolution. Resource changes remain owned by the production command.
use super::simulation_actions::Context;
use super::{SemanticDecisionKind, SimulationError};
use crate::state::ManaKind;
use crate::{AnalysisHandle, BoundedDecisionChoices, MagicCommand, ManaAbilityActivation};

/// A mana source in the current recipient binding scope. The ordinal refers to
/// the current effective ability list, not a durable historical ability identity.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct SemanticManaAbility {
    pub source: AnalysisHandle,
    pub ordinal: u32,
    pub mana: Option<ManaKind>,
}

pub(super) fn sources(
    context: &Context,
    offers: &[crate::VisibleManaSourceOffer],
) -> Result<Vec<SemanticManaAbility>, SimulationError> {
    if offers.len() > crate::MAX_ENUMERATED_DECISION_CHOICES {
        return Err(SimulationError::WorkBudget);
    }
    let mut choices = Vec::with_capacity(offers.len());
    for offer in offers {
        // Special actions need semantic effect references; a local EffectId is
        // not a portable substitute for that missing relationship.
        if offer.special_source.is_some() {
            return Err(SimulationError::UnsupportedProfile);
        }
        choices.push(SemanticManaAbility {
            source: context.handle(offer.source.ok_or(SimulationError::UnsupportedProfile)?)?,
            ordinal: offer.ability_ordinal,
            mana: offer.mana_kind,
        });
    }
    choices.sort();
    choices.dedup();
    Ok(choices)
}

pub(super) fn answers(
    context: &Context,
    limit: usize,
) -> Result<BoundedDecisionChoices<SemanticDecisionKind>, SimulationError> {
    if limit > crate::MAX_ENUMERATED_DECISION_CHOICES {
        return Err(SimulationError::WorkBudget);
    }
    let request = context
        .view
        .mana_ability
        .as_ref()
        .ok_or(SimulationError::InvalidAction)?;
    if request.authority != context.view.viewer {
        return Err(SimulationError::InvalidAction);
    }
    let mut choices = sources(context, &request.sources)?;
    if choices.is_empty() {
        return Err(SimulationError::InvalidAction);
    }
    let complete = choices.len() <= limit;
    choices.truncate(limit);
    Ok(BoundedDecisionChoices {
        choices: choices
            .into_iter()
            .map(SemanticDecisionKind::ManaAbility)
            .collect(),
        complete,
    })
}

pub(super) fn command(
    context: &Context,
    answer: &SemanticManaAbility,
) -> Result<MagicCommand, SimulationError> {
    let (id, revision, offers) = if let Some(request) = &context.view.mana_ability {
        (request.id, request.revision, request.sources.as_slice())
    } else if let Some(payment) = &context.view.payment
        && payment.allow_standalone_mana_activation
    {
        (payment.id, payment.revision, payment.sources.as_slice())
    } else {
        return Err(SimulationError::InvalidAction);
    };
    let authority = context
        .view
        .mana_ability
        .as_ref()
        .map(|value| value.authority)
        .or_else(|| context.view.payment.as_ref().map(|value| value.authority));
    let source = context.object(answer.source)?;
    let offered = offers.iter().any(|offer| {
        offer.source.and_then(|handle| context.handle(handle).ok()) == Some(answer.source)
            && offer.ability_ordinal == answer.ordinal
            && offer.mana_kind == answer.mana
            && offer.effect_handle.is_none()
    });
    if authority != Some(context.view.viewer) || !offered {
        return Err(SimulationError::InvalidAction);
    }
    Ok(MagicCommand::ChooseManaAbility {
        decision_id: id,
        decision_revision: revision,
        activation: ManaAbilityActivation {
            source,
            ability_ordinal: answer.ordinal,
            mana_kind: answer.mana,
            sacrifice: None,
            counters_removed: None,
        },
    })
}
