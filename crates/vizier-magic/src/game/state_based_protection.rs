//! Resume a replacement for destruction in the fenced state-based batch.

use vizier_core::ObjectId;

use super::command::{faulted, rejected};
use super::in_flight::{
    InFlightAction, InFlightStage, InFlightSubject, RuleReplacementProposal,
    RuleReplacementSelection,
};
use super::state_based_choice::{self, Derived, SbaSelections};
use super::{
    CommandRejection, EngineFault, MagicCommand, MagicCommandMeta, MagicEngine, MagicOutcome,
};

pub(super) fn derive(
    engine: &MagicEngine,
    objects: &[ObjectId],
    protections: &[RuleReplacementSelection],
    find_earlier_protection: bool,
) -> Result<Derived, EngineFault> {
    state_based_choice::derive_with_protections(
        &engine.state,
        engine.query_environment(),
        false,
        SbaSelections {
            objects,
            protections,
            deaths: &[],
        },
        &[],
        find_earlier_protection,
    )
}

pub(super) fn validate(engine: &MagicEngine, cursor: &InFlightAction) -> Result<(), EngineFault> {
    let InFlightStage::ReplacementChoice {
        proposal: RuleReplacementProposal::Destruction { prior_objects, .. },
        ..
    } = &cursor.stage
    else {
        return Err(EngineFault::InvalidInFlightCursor);
    };
    if cursor.subject != InFlightSubject::TurnBoundary || cursor.evaluation.is_some() {
        return Err(EngineFault::InvalidInFlightCursor);
    }
    let Derived::Pending(choice) = derive(
        engine,
        prior_objects,
        &cursor.rule_replacement_selections,
        false,
    )?
    else {
        return Err(EngineFault::InvalidInFlightChoices);
    };
    if choice.stage()? != cursor.stage
        || engine
            .rules_query()
            .surviving_rule_chooser(choice.controller)
            != Some(cursor.decision_player)
    {
        return Err(EngineFault::InvalidInFlightChoices);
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
    let Some(cursor) = engine.in_flight.as_ref() else {
        return rejected(CommandRejection::NoPendingDecision);
    };
    if !cursor.matches_resume_meta(meta)
        || cursor.decision != decision_id
        || cursor.decision_revision != decision_revision
        || cursor.decision_player != meta.player
        || engine.validate_in_flight().is_err()
    {
        return rejected(CommandRejection::IllegalObjectDecision);
    }
    let InFlightStage::ReplacementChoice {
        proposal: RuleReplacementProposal::Destruction { prior_objects, .. },
        options,
    } = &cursor.stage
    else {
        return faulted(EngineFault::DecisionRouting);
    };
    let Some(selected) = options
        .iter()
        .copied()
        .find(|candidate| candidate.id == option)
    else {
        return rejected(CommandRejection::IllegalObjectDecision);
    };
    let objects = prior_objects.clone();
    let prior = cursor.clone();
    let mut next = prior.clone();
    let result = (|| {
        next.select_replacement(Some(selected), None)?;
        let derived = derive(engine, &objects, &next.rule_replacement_selections, false)?;
        if matches!(derived, Derived::Complete(_)) {
            engine.in_flight = None;
        }
        state_based_choice::apply_derived(
            engine,
            meta,
            &mut next,
            derived,
            objects,
            super::state_based::STATE_BASED_RULE,
        )
    })();
    let outcome = result.unwrap_or_else(faulted);
    if matches!(
        outcome,
        MagicOutcome::Faulted(_) | MagicOutcome::Rejected(_)
    ) {
        engine.in_flight = Some(prior);
    }
    engine.record_resumed_outcome(key, meta, command, outcome)
}
