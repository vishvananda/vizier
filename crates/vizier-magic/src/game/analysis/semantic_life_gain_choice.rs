//! Public source choices for a positive life gain, and for the order of the
//! rules that change a number of counters.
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
    /// Whether the order is that of count rules. Such a question has no gain.
    pub counted: bool,
    pub gain: i64,
    pub occurrence: u32,
    pub options: Vec<AnalysisHandle>,
    /// Source choices already made by this viewer in the same uncommitted plan.
    pub prior: Vec<AnalysisHandle>,
    /// The permanents or cards of a payment that was chosen before the
    /// question, in the same uncommitted plan.
    pub paid: Vec<AnalysisHandle>,
}

pub(super) fn export(
    engine: &MagicEngine,
    context: &Context,
) -> Result<Option<SemanticPendingLifeGainReplacement>, SimulationError> {
    use crate::game::life_replacement as life;
    let Some(cursor) = life::pending(engine) else {
        return Ok(None);
    };
    let InFlightStage::ReplacementChoice { proposal, options } = &cursor.stage else {
        return Ok(None);
    };
    let Some((player, amount, occurrence)) = asked(proposal) else {
        return Ok(None);
    };
    let counted = matches!(proposal, RuleReplacementProposal::CountedEvent { .. });
    let Some(stack_object) = life::pending_stack_object(engine) else {
        return Ok(None);
    };
    if engine.decision_authority(player) != Some(context.view.viewer)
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
        let Some((player, _, _)) = asked(&answer.proposal) else {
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
    let paid = life::paid(engine)
        .into_iter()
        .flat_map(|selection| selection.objects)
        .map(|object| context.bound_object(object))
        .collect::<Result<_, _>>()?;
    Ok(Some(SemanticPendingLifeGainReplacement {
        stack_object: context.bound_object(stack_object)?,
        command_player: cursor.meta.player,
        decision_player: player,
        counted,
        gain: amount,
        occurrence,
        options,
        prior,
        paid,
    }))
}

/// The player, the life and the occurrence that one question of this family
/// states.
pub(in crate::game) const fn asked(
    proposal: &RuleReplacementProposal,
) -> Option<(PlayerId, i64, u32)> {
    match proposal {
        RuleReplacementProposal::LifeGain {
            player,
            amount,
            occurrence,
        } => Some((*player, *amount, *occurrence)),
        RuleReplacementProposal::CountedEvent { player, occurrence } => {
            Some((*player, 0, *occurrence))
        }
        RuleReplacementProposal::Destruction { .. }
        | RuleReplacementProposal::DeathZoneMove { .. }
        | RuleReplacementProposal::Draw { .. }
        | RuleReplacementProposal::Turn { .. } => None,
    }
}
