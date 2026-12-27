//! Bind a destruction replacement to an active effect or an attached Aura.
#![forbid(clippy::wildcard_enum_match_arm)]

use vizier_core::{ObjectId, PlayerId};

use super::in_flight::{InFlightStage, RuleReplacementProposal, RuleReplacementSelection};
use super::query::RulesQuery;
use super::umbra_armor::{PlanError, Protection};
use crate::state::{EffectId, ObjectReference, RulesSource};
use crate::{EngineFault, PendingReplacementOption, ReplacementChoiceKind};

pub(super) fn options(
    query: RulesQuery<'_>,
    target: ObjectId,
    protections: &[Protection],
) -> Result<Vec<PendingReplacementOption>, EngineFault> {
    if protections.len() > crate::MAX_ENUMERATED_OBJECT_CANDIDATES {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    let permanent = protections
        .contains(&Protection::ShieldCounter)
        .then_some(target);
    protections
        .iter()
        .copied()
        .zip(1..)
        .map(|(protection, id)| {
            let (kind, source, effect) = match protection {
                Protection::Aura(source) => (ReplacementChoiceKind::UmbraArmor, Some(source), None),
                Protection::AuraIndestructible { aura, .. } => {
                    (ReplacementChoiceKind::AuraIndestructible, Some(aura), None)
                }
                Protection::ShieldCounter => {
                    (ReplacementChoiceKind::ShieldCounter, permanent, None)
                }
                Protection::StaticRegeneration(permanent) => {
                    (ReplacementChoiceKind::Regeneration, Some(permanent), None)
                }
                Protection::Regeneration(effect) => (
                    ReplacementChoiceKind::Regeneration,
                    live_effect_source(query, effect)?,
                    Some(effect),
                ),
                Protection::CounterRemoval(source) => (
                    ReplacementChoiceKind::DestructionRemoveDamage,
                    Some(source),
                    None,
                ),
                Protection::DamageRemoval(effect) => (
                    ReplacementChoiceKind::DestructionRemoveDamage,
                    live_effect_source(query, effect)?,
                    Some(effect),
                ),
            };
            Ok(PendingReplacementOption {
                id,
                kind,
                source,
                effect,
            })
        })
        .collect()
}

fn live_effect_source(
    query: RulesQuery<'_>,
    effect: EffectId,
) -> Result<Option<ObjectId>, EngineFault> {
    let effect = query
        .effect(effect)
        .ok_or(EngineFault::InvalidInFlightSource)?;
    match effect.source {
        RulesSource::Object(ObjectReference::Live(source)) => Ok(Some(source)),
        RulesSource::Object(ObjectReference::LastKnown(_)) => Ok(None),
        RulesSource::Rule(_) | RulesSource::Ability(_) | RulesSource::Format(_) => {
            Err(EngineFault::InvalidInFlightSource)
        }
    }
}

pub(super) fn needs_effect_identity(protections: &[Protection]) -> bool {
    protections.iter().any(|protection| {
        matches!(
            protection,
            Protection::DamageRemoval(_)
                | Protection::ShieldCounter
                | Protection::CounterRemoval(_)
        )
    }) || protections
        .iter()
        .filter(|protection| {
            matches!(
                protection,
                Protection::Regeneration(_) | Protection::StaticRegeneration(_)
            )
        })
        .nth(1)
        .is_some()
}

pub(super) fn offered(
    query: RulesQuery<'_>,
    target: ObjectId,
    protections: &[Protection],
    prior_objects: Vec<ObjectId>,
) -> Result<(PlayerId, InFlightStage), EngineFault> {
    let controller = query
        .current_controller(target)
        .map_err(|_| EngineFault::Characteristics)?
        .ok_or(EngineFault::CreatureOwner)?;
    let chooser = query
        .surviving_rule_chooser(controller)
        .ok_or(EngineFault::DecisionRouting)?;
    Ok((
        chooser,
        InFlightStage::ReplacementChoice {
            proposal: RuleReplacementProposal::Destruction {
                target,
                player: chooser,
                prior_objects,
            },
            options: options(query, target, protections)?,
        },
    ))
}

pub(super) fn select(
    proposal: &RuleReplacementProposal,
    options: &[PendingReplacementOption],
    protections: &[Protection],
    answer: &RuleReplacementSelection,
) -> Result<Protection, EngineFault> {
    if answer.proposal != *proposal || !answer.is_valid() {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    options
        .iter()
        .copied()
        .zip(protections.iter().copied())
        .find_map(|(option, protection)| (Some(option) == answer.selected).then_some(protection))
        .ok_or(EngineFault::InvalidInFlightChoices)
}

pub(super) fn replay_spell(
    query: RulesQuery<'_>,
    selections: &[RuleReplacementSelection],
    plan: impl Fn(&[(ObjectId, Protection)]) -> Result<super::resolve::DestructionPlan, PlanError>,
) -> Result<super::resolve::DestructionPlan, PlanError> {
    let mut choices = Vec::new();
    for answer in selections {
        let Err(PlanError::Choice { target, options }) = plan(&choices) else {
            return Err(EngineFault::InvalidInFlightChoices.into());
        };
        let (_, stage) = offered(query, target, &options, Vec::new())?;
        let InFlightStage::ReplacementChoice {
            proposal,
            options: offered,
        } = stage
        else {
            return Err(EngineFault::InvalidInFlightCursor.into());
        };
        choices.push((target, select(&proposal, &offered, &options, answer)?));
    }
    plan(&choices)
}
