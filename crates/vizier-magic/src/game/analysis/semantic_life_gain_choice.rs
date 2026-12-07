//! Public source choices for a positive life gain.
#![forbid(clippy::wildcard_enum_match_arm)]

use super::{AnalysisHandle, Context, SimulationError};
use crate::game::in_flight::{InFlightStage, RuleReplacementProposal};
use crate::{CommandOrigin, MagicEngine};
use vizier_core::PlayerId;

pub(in crate::game) const MAXIMUM_LIFE_GAIN_ANSWERS: usize = 64;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SemanticPendingLifeGainReplacement {
    pub stack_object: AnalysisHandle,
    pub command_player: PlayerId,
    pub decision_player: PlayerId,
    pub gain: i64,
    pub occurrence: u32,
    pub options: Vec<AnalysisHandle>,
    /// Source choices already made by this viewer in the same uncommitted plan.
    pub prior: Vec<AnalysisHandle>,
}

pub(super) fn export(
    engine: &MagicEngine,
    context: &Context,
) -> Result<Option<SemanticPendingLifeGainReplacement>, SimulationError> {
    use crate::game::life_replacement as life;
    let Some(cursor) = life::pending(engine) else {
        return Ok(None);
    };
    let InFlightStage::ReplacementChoice {
        proposal:
            RuleReplacementProposal::LifeGain {
                player,
                amount,
                occurrence,
            },
        options,
    } = &cursor.stage
    else {
        return Ok(None);
    };
    let Some(stack_object) = life::pending_stack_object(engine) else {
        return Ok(None);
    };
    if engine.decision_authority(*player) != Some(context.view.viewer)
        || cursor.meta.origin != CommandOrigin::Player
        || engine.boundary_work.is_some()
        || cursor.rule_replacement_selections.len() > MAXIMUM_LIFE_GAIN_ANSWERS
        || options.len() > crate::MAX_ENUMERATED_OBJECT_CANDIDATES
        || engine.validate_in_flight().is_err()
    {
        return Ok(None);
    }
    let mut prior = Vec::new();
    for answer in &cursor.rule_replacement_selections {
        let RuleReplacementProposal::LifeGain { player, .. } = answer.proposal else {
            return Ok(None);
        };
        let Some(source) = answer.selected.and_then(|selected| selected.source) else {
            return Ok(None);
        };
        if engine.decision_authority(player) != Some(context.view.viewer) {
            return Ok(None);
        }
        prior.push(context.bound_object(source)?);
    }
    let options = options
        .iter()
        .map(|option| {
            context.bound_object(option.source.ok_or(SimulationError::InvalidObservation)?)
        })
        .collect::<Result<_, _>>()?;
    Ok(Some(SemanticPendingLifeGainReplacement {
        stack_object: context.bound_object(stack_object)?,
        command_player: cursor.meta.player,
        decision_player: *player,
        gain: *amount,
        occurrence: *occurrence,
        options,
        prior,
    }))
}
