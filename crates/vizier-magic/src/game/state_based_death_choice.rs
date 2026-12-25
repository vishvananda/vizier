//! Controller choices for simultaneous state-based moves to graveyards.

use super::command::{faulted, rejected};
use super::damage_death_replacement::{DeathAnswer, DeathChoice, DeathReplacement};
use super::in_flight::{
    InFlightAction, InFlightStage, InFlightSubject, RuleReplacementProposal,
    RuleReplacementSelection,
};
use super::state_based_choice::{self, Derived};
use super::{
    CommandRejection, EngineFault, MagicCommand, MagicCommandMeta, MagicEngine, MagicOutcome,
    PendingReplacementOption, ReplacementChoiceKind,
};
use vizier_core::ObjectId;

pub(super) fn options(choice: &DeathChoice) -> Result<Vec<PendingReplacementOption>, EngineFault> {
    choice
        .candidates
        .iter()
        .enumerate()
        .map(|(index, candidate)| {
            let (kind, source) = match *candidate {
                DeathReplacement::Exile { source, .. } => {
                    (ReplacementChoiceKind::DeathExile, source)
                }
                DeathReplacement::ReturnToHand(source) => {
                    (ReplacementChoiceKind::DeathReturnToHand, Some(source))
                }
                DeathReplacement::FinalityCounter(source)
                | DeathReplacement::GraveyardExile(source, _) => {
                    (ReplacementChoiceKind::DeathExile, Some(source))
                }
                DeathReplacement::Library { source, .. } => {
                    (ReplacementChoiceKind::DeathToLibrary, Some(source))
                }
            };
            Ok(PendingReplacementOption {
                id: u32::try_from(index + 1).map_err(|_| EngineFault::InvalidInFlightChoices)?,
                kind,
                source,
                effect: None,
            })
        })
        .collect()
}

/// The waiting choice of a death by a state-based action.
pub(super) fn pending(engine: &MagicEngine) -> Option<&InFlightAction> {
    waiting(engine).filter(|cursor| cursor.subject == InFlightSubject::TurnBoundary)
}

/// The waiting choice of a death by a destruction that resolves.
pub(super) fn resolving(engine: &MagicEngine) -> Option<&InFlightAction> {
    waiting(engine).filter(|cursor| cursor.subject != InFlightSubject::TurnBoundary)
}

fn waiting(engine: &MagicEngine) -> Option<&InFlightAction> {
    engine.in_flight.as_ref().filter(|cursor| {
        matches!(
            cursor.stage,
            InFlightStage::ReplacementChoice {
                proposal: RuleReplacementProposal::DeathZoneMove { .. },
                ..
            }
        )
    })
}

pub(super) fn split_history(
    selections: &[RuleReplacementSelection],
) -> Result<(&[RuleReplacementSelection], Vec<DeathAnswer>), EngineFault> {
    let prefix = selections
        .iter()
        .take_while(|selection| {
            matches!(
                selection.proposal,
                RuleReplacementProposal::Destruction { .. }
            )
        })
        .count();
    let (protections, deaths) = selections.split_at(prefix);
    let answers = deaths
        .iter()
        .map(|selection| {
            let RuleReplacementProposal::DeathZoneMove { target, .. } = selection.proposal else {
                return Err(EngineFault::InvalidInFlightChoices);
            };
            let option = selection
                .selected
                .filter(|_| selection.is_valid())
                .ok_or(EngineFault::InvalidInFlightChoices)?;
            Ok(DeathAnswer {
                target,
                ordinal: option.id,
            })
        })
        .collect::<Result<_, _>>()?;
    Ok((protections, answers))
}

pub(super) fn derive(
    engine: &MagicEngine,
    prior_objects: &[ObjectId],
    protections: &[RuleReplacementSelection],
    prior: &[DeathAnswer],
) -> Result<Derived, EngineFault> {
    state_based_choice::derive_with_protections(
        &engine.state,
        engine.query_environment(),
        false,
        state_based_choice::SbaSelections {
            objects: prior_objects,
            protections,
            deaths: prior,
        },
        &[],
        false,
    )
}

pub(super) fn validate(
    engine: &MagicEngine,
    cursor: &InFlightAction,
    proposal: &RuleReplacementProposal,
    options: &[PendingReplacementOption],
) -> Result<(), EngineFault> {
    let invalid = EngineFault::InvalidInFlightChoices;
    let RuleReplacementProposal::DeathZoneMove { prior_objects, .. } = proposal else {
        return Err(invalid);
    };
    if cursor.subject != InFlightSubject::TurnBoundary || cursor.evaluation.is_some() {
        return Err(invalid);
    }
    let (protections, prior) = split_history(&cursor.rule_replacement_selections)?;
    let Derived::Pending(choice) = derive(engine, prior_objects, protections, &prior)? else {
        return Err(invalid);
    };
    let expected = InFlightStage::ReplacementChoice {
        proposal: proposal.clone(),
        options: options.to_vec(),
    };
    if engine
        .rules_query()
        .surviving_rule_chooser(choice.controller)
        != Some(cursor.decision_player)
        || choice.stage()? != expected
    {
        return Err(invalid);
    }
    Ok(())
}

pub(super) fn resume(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    command: MagicCommand,
) -> MagicOutcome {
    let MagicCommand::ChooseReplacement {
        decision_id,
        decision_revision,
        option,
    } = command
    else {
        return faulted(EngineFault::DecisionRouting);
    };
    let (key, _) = match engine.stored_resume(meta, &command) {
        Ok(found) => found,
        Err(outcome) => return *outcome,
    };
    if let Err(code) = engine.validate_meta(meta) {
        return rejected(code);
    }
    let Some(cursor) = pending(engine) else {
        return rejected(CommandRejection::NoPendingDecision);
    };
    let InFlightStage::ReplacementChoice {
        proposal: RuleReplacementProposal::DeathZoneMove { prior_objects, .. },
        options,
    } = &cursor.stage
    else {
        return faulted(EngineFault::DecisionRouting);
    };
    if !cursor.matches_resume_meta(meta)
        || cursor.decision != decision_id
        || cursor.decision_revision != decision_revision
        || cursor.decision_player != meta.player
        || engine.validate_in_flight().is_err()
    {
        return rejected(CommandRejection::IllegalObjectDecision);
    }
    let Some(selected) = options
        .iter()
        .copied()
        .find(|candidate| candidate.id == option)
    else {
        return rejected(CommandRejection::IllegalObjectDecision);
    };
    let prior_objects = prior_objects.clone();
    let prior_cursor = cursor.clone();
    let mut next = prior_cursor.clone();
    let result = (|| {
        next.select_replacement(Some(selected), None)?;
        let (protections, prior) = split_history(&next.rule_replacement_selections)?;
        match derive(engine, &prior_objects, protections, &prior)? {
            Derived::Pending(choice) => {
                let chooser = engine
                    .rules_query()
                    .surviving_rule_chooser(choice.controller)
                    .ok_or(EngineFault::DecisionRouting)?;
                let InFlightStage::ReplacementChoice { proposal, options } = choice.stage()? else {
                    return Err(EngineFault::DecisionRouting);
                };
                next.continue_replacement_choice(chooser, proposal, options)?;
                engine.in_flight = Some(next);
                let pending = engine
                    .pending_replacement_decision()
                    .ok_or(EngineFault::DecisionRouting)?;
                Ok(MagicOutcome::SuspendedReplacement(pending))
            }
            Derived::Complete(mutations) => {
                engine.in_flight = None;
                Ok(engine.commit(
                    meta,
                    crate::state::RulesSource::Rule(super::state_based::STATE_BASED_RULE),
                    mutations,
                ))
            }
        }
    })();
    let outcome = result.unwrap_or_else(faulted);
    if matches!(
        outcome,
        MagicOutcome::Faulted(_) | MagicOutcome::Rejected(_)
    ) {
        engine.in_flight = Some(prior_cursor);
    }
    engine.record_resumed_outcome(key, meta, command, outcome)
}
