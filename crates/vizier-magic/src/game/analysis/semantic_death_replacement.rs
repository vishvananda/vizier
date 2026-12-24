//! Public state-based graveyard replacement choices.
#![forbid(clippy::wildcard_enum_match_arm)]

use super::{AnalysisHandle, Context, SemanticEffectHandle, SimulationError, effect_handles};
use crate::game::damage_death_replacement::DeathReplacement;
use crate::game::in_flight::{InFlightStage, RuleReplacementProposal};
use crate::game::state_based_choice::{Action, Derived};
use crate::game::state_based_death_choice as death;
use crate::state::EffectId;
use crate::{CommandOrigin, MagicEngine};
use std::collections::BTreeMap;
use vizier_core::{ObjectId, PlayerId};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SemanticDeathOption {
    Exile {
        effect: SemanticEffectHandle,
        source: Option<AnalysisHandle>,
    },
    ReturnToHand(AnalysisHandle),
    /// The finality counters of the permanent that would die.
    FinalityCounter(AnalysisHandle),
    /// A static ability of this source that exiles what would go to a
    /// graveyard.
    GraveyardExile(AnalysisHandle),
    /// The permanent's own move to its owner's library instead of dying.
    Library {
        source: AnalysisHandle,
        bottom: bool,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SemanticDeathAnswer {
    pub target: AnalysisHandle,
    /// The distinct effect occurrence selected at that target's decision.
    pub option: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SemanticPendingDeathReplacement {
    pub command_player: PlayerId,
    pub decision_player: PlayerId,
    pub target: AnalysisHandle,
    pub options: Vec<SemanticDeathOption>,
    pub prior_objects: Vec<AnalysisHandle>,
    pub prior: Vec<SemanticDeathAnswer>,
    pub prior_protections: Vec<crate::SemanticDestructionProtectionAnswer>,
}

pub(in crate::game::analysis) fn bind_option(
    value: DeathReplacement,
    handles: &BTreeMap<EffectId, SemanticEffectHandle>,
    bind: &impl Fn(ObjectId) -> Result<AnalysisHandle, SimulationError>,
) -> Result<SemanticDeathOption, SimulationError> {
    Ok(match value {
        DeathReplacement::Exile { effect, source } => SemanticDeathOption::Exile {
            effect: *handles
                .get(&effect)
                .ok_or(SimulationError::InvalidObservation)?,
            source: source.map(bind).transpose()?,
        },
        DeathReplacement::ReturnToHand(source) => SemanticDeathOption::ReturnToHand(bind(source)?),
        DeathReplacement::FinalityCounter(permanent) => {
            SemanticDeathOption::FinalityCounter(bind(permanent)?)
        }
        DeathReplacement::GraveyardExile(source, _) => {
            SemanticDeathOption::GraveyardExile(bind(source)?)
        }
        DeathReplacement::Library { source, bottom } => SemanticDeathOption::Library {
            source: bind(source)?,
            bottom,
        },
    })
}

pub(super) fn export(
    engine: &MagicEngine,
    context: &Context,
) -> Result<Option<SemanticPendingDeathReplacement>, SimulationError> {
    use SimulationError as Error;

    let Some(cursor) = death::pending(engine) else {
        return Ok(None);
    };
    let InFlightStage::ReplacementChoice {
        proposal:
            RuleReplacementProposal::DeathZoneMove {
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
        || cursor.evaluation.is_some()
        || cursor.boundary_damage.is_some()
        || prior_objects.len() > crate::MAX_ENUMERATED_OBJECT_CANDIDATES
        || options.len() > crate::MAX_ENUMERATED_OBJECT_CANDIDATES
        || cursor.rule_replacement_selections.len() > crate::MAX_ENUMERATED_OBJECT_CANDIDATES
        || engine.validate_in_flight().is_err()
    {
        return Ok(None);
    }
    let (protections, prior) = death::split_history(&cursor.rule_replacement_selections)
        .map_err(|_| Error::InvalidObservation)?;
    let Derived::Pending(derived) = death::derive(engine, prior_objects, protections, &prior)
        .map_err(|_| Error::InvalidObservation)?
    else {
        return Err(Error::InvalidObservation);
    };
    let Action::Death { choice, .. } = derived.action else {
        return Err(Error::InvalidObservation);
    };
    let handles = effect_handles(engine)?;
    let bind = |object| context.bound_object(object);
    let options = choice
        .candidates
        .into_iter()
        .map(|candidate| bind_option(candidate, &handles, &bind))
        .collect::<Result<_, _>>()?;
    Ok(Some(SemanticPendingDeathReplacement {
        command_player: cursor.meta.player,
        decision_player: cursor.decision_player,
        prior_protections: super::export_destruction_answers(engine, context, protections)?,
        target: bind(*target)?,
        options,
        prior_objects: prior_objects
            .iter()
            .map(|&object| bind(object))
            .collect::<Result<_, _>>()?,
        prior: prior
            .into_iter()
            .map(|answer| {
                Ok(SemanticDeathAnswer {
                    target: bind(answer.target)?,
                    option: answer.ordinal,
                })
            })
            .collect::<Result<_, _>>()?,
    }))
}
