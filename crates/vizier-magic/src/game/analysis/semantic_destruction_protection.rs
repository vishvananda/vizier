//! Bind each destruction replacement to the public effect or Aura it represents.
#![forbid(clippy::wildcard_enum_match_arm)]

use std::collections::BTreeMap;
use vizier_core::{ObjectId, PlayerId};

use super::{Context, effect_handles};
use crate::game::in_flight::{
    InFlightStage, InFlightSubject, RuleReplacementProposal, RuleReplacementSelection,
};
use crate::state::EffectId;
use crate::{
    AnalysisHandle, CommandOrigin, MagicEngine, PendingReplacementOption, ReplacementChoiceKind,
    SemanticEffectHandle, SimulationError,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum SemanticDestructionProtectionOption {
    Regeneration(SemanticEffectHandle),
    UmbraArmor(AnalysisHandle),
    AuraIndestructible(AnalysisHandle),
    DamageRemoval(SemanticEffectHandle),
    /// The shield counters of the permanent that would be destroyed.
    ShieldCounter(AnalysisHandle),
    /// The rule of the permanent that regenerates it.
    StaticRegeneration(AnalysisHandle),
    CounterRemoval(AnalysisHandle),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SemanticDestructionProtectionAnswer {
    pub target: AnalysisHandle,
    pub selected: SemanticDestructionProtectionOption,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SemanticPendingDestructionProtection {
    pub command_player: PlayerId,
    pub decision_player: PlayerId,
    pub target: AnalysisHandle,
    pub stack_object: Option<AnalysisHandle>,
    pub options: Vec<SemanticDestructionProtectionOption>,
    pub prior_objects: Vec<AnalysisHandle>,
    pub prior: Vec<SemanticDestructionProtectionAnswer>,
    pub coin_flip_count: Option<u16>,
}

pub(in crate::game::analysis) fn bind_option(
    option: PendingReplacementOption,
    handles: &BTreeMap<EffectId, SemanticEffectHandle>,
    bind: impl Fn(ObjectId) -> Result<AnalysisHandle, SimulationError>,
) -> Result<SemanticDestructionProtectionOption, SimulationError> {
    use SemanticDestructionProtectionOption as Protection;
    let invalid = SimulationError::InvalidObservation;
    let effect = || {
        option
            .effect
            .and_then(|effect| handles.get(&effect).copied())
            .ok_or(invalid)
    };
    let permanent = || bind(option.source.ok_or(invalid)?);
    Ok(match option.kind {
        // Only a rule of the permanent has no effect.
        ReplacementChoiceKind::Regeneration if option.effect.is_none() => {
            Protection::StaticRegeneration(permanent()?)
        }
        ReplacementChoiceKind::Regeneration => Protection::Regeneration(effect()?),
        ReplacementChoiceKind::UmbraArmor => Protection::UmbraArmor(permanent()?),
        ReplacementChoiceKind::AuraIndestructible => Protection::AuraIndestructible(permanent()?),
        // Only a rule of another permanent has no effect.
        ReplacementChoiceKind::DestructionRemoveDamage if option.effect.is_none() => {
            Protection::CounterRemoval(permanent()?)
        }
        ReplacementChoiceKind::DestructionRemoveDamage => Protection::DamageRemoval(effect()?),
        ReplacementChoiceKind::ShieldCounter => Protection::ShieldCounter(permanent()?),
        ReplacementChoiceKind::SkipDraw
        | ReplacementChoiceKind::SkipTurn
        | ReplacementChoiceKind::LifeGainWithDraw
        | ReplacementChoiceKind::LifeGainAsLoss
        | ReplacementChoiceKind::LifeGainPrevented
        | ReplacementChoiceKind::DeathExile
        | ReplacementChoiceKind::DeathReturnToHand
        | ReplacementChoiceKind::DeathToLibrary
        | ReplacementChoiceKind::CountMultiplied
        | ReplacementChoiceKind::CountIncreased
        | ReplacementChoiceKind::CountHalved
        | ReplacementChoiceKind::CopyAttachedTokens
        | ReplacementChoiceKind::MayCopyCreatureTokens
        | ReplacementChoiceKind::TokenCopyCreature
        | ReplacementChoiceKind::CountOfTokens => return Err(invalid),
    })
}

pub(super) fn export(
    engine: &MagicEngine,
    context: &Context,
) -> Result<Option<SemanticPendingDestructionProtection>, SimulationError> {
    let Some(cursor) = &engine.in_flight else {
        return Ok(None);
    };
    let InFlightStage::ReplacementChoice {
        proposal:
            RuleReplacementProposal::Destruction {
                target,
                prior_objects,
                ..
            },
        options,
    } = &cursor.stage
    else {
        return Ok(None);
    };
    if cursor.meta.origin != CommandOrigin::Player
        || engine.decision_authority(cursor.decision_player) != Some(context.view.viewer)
        || engine.boundary_work.is_some()
        || cursor.rule_replacement_selections.len() > crate::MAX_ENUMERATED_OBJECT_CANDIDATES
        || engine.validate_in_flight().is_err()
    {
        return Ok(None);
    }
    let bind = |object| context.bound_object(object);
    let stack_object = match cursor.subject {
        InFlightSubject::ResolutionAbility(object) if cursor.evaluation.is_some() => {
            Some(bind(object)?)
        }
        InFlightSubject::TurnBoundary if cursor.evaluation.is_none() => None,
        InFlightSubject::ActivatedAbility(_)
        | InFlightSubject::ResolutionAbility(_)
        | InFlightSubject::TurnBoundary
        | InFlightSubject::Cast(_)
        | InFlightSubject::CastBack(_)
        | InFlightSubject::PlayLand(_)
        | InFlightSubject::ResolutionSpell(_)
        | InFlightSubject::SpecialAction(_)
        | InFlightSubject::TurnUntap(_)
        | InFlightSubject::CombatDamage
        | InFlightSubject::CombatDamageAssignment
        | InFlightSubject::CombatDeclaration
        | InFlightSubject::TriggerPlacement(_)
        | InFlightSubject::ReturnEntry(_)
        | InFlightSubject::OpeningHand => return Ok(None),
    };
    let handles = effect_handles(engine)?;
    let prior = bind_answers(&cursor.rule_replacement_selections, &handles, bind)?;
    Ok(Some(SemanticPendingDestructionProtection {
        command_player: cursor.meta.player,
        decision_player: cursor.decision_player,
        target: bind(*target)?,
        stack_object,
        options: options
            .iter()
            .copied()
            .map(|option| bind_option(option, &handles, bind))
            .collect::<Result<_, _>>()?,
        prior_objects: prior_objects
            .iter()
            .copied()
            .map(bind)
            .collect::<Result<_, _>>()?,
        prior,
        coin_flip_count: cursor
            .evaluation
            .as_ref()
            .and_then(crate::game::resolution_evaluation::object_coins::pending)
            .map(|request| request.next),
    }))
}

pub(in crate::game::analysis) fn export_answers(
    engine: &MagicEngine,
    context: &Context,
    selections: &[RuleReplacementSelection],
) -> Result<Vec<SemanticDestructionProtectionAnswer>, SimulationError> {
    if selections.is_empty() {
        return Ok(Vec::new());
    }
    bind_answers(selections, &effect_handles(engine)?, |object| {
        context.bound_object(object)
    })
}

fn bind_answers(
    selections: &[RuleReplacementSelection],
    handles: &BTreeMap<EffectId, SemanticEffectHandle>,
    bind: impl Fn(ObjectId) -> Result<AnalysisHandle, SimulationError> + Copy,
) -> Result<Vec<SemanticDestructionProtectionAnswer>, SimulationError> {
    let invalid = SimulationError::InvalidObservation;
    selections
        .iter()
        .map(|answer| {
            let RuleReplacementProposal::Destruction { target, .. } = answer.proposal else {
                return Err(invalid);
            };
            Ok(SemanticDestructionProtectionAnswer {
                target: bind(target)?,
                selected: bind_option(answer.selected.ok_or(invalid)?, handles, bind)?,
            })
        })
        .collect()
}
