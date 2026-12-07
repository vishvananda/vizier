//! Move the selected card before asking how to order the remaining library prefix.

use super::{Choice, ChoiceMode, EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome};
use crate::game::command::{BoundaryPlan, ResolutionAnswers, ResolutionDecision, faulted};
use crate::game::in_flight::{InFlightStage, InFlightSubject};
use crate::state::{ObjectReference, ObjectRole, RulesSource, TargetRef};
use vizier_core::ObjectId;

pub(super) fn pause(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    stack_object: ObjectId,
    choice: &Choice,
    selected: ObjectId,
    remaining: Vec<ObjectId>,
) -> MagicOutcome {
    let ChoiceMode::MoveOne { destination } = choice.mode else {
        return faulted(EngineFault::InvalidInFlightCursor);
    };
    let query = engine.rules_query();
    let request = match crate::game::zone_move::plan(
        query,
        &TargetRef::Object(selected),
        destination,
        choice.controller,
    ) {
        Ok(Some(request)) => request,
        Ok(None) => return faulted(EngineFault::ZoneChange),
        Err(error) => return faulted(error),
    };
    let mut mutations = crate::game::resolve::resolving_mutations(engine, stack_object);
    if let Err(error) = super::record_inspection(query, stack_object, choice, &mut mutations) {
        return faulted(error);
    }
    pause_with_plan(
        engine,
        meta,
        stack_object,
        choice.controller,
        BoundaryPlan {
            before: mutations,
            zone_change_batches: vec![vec![request]],
            ..BoundaryPlan::default()
        },
        remaining,
    )
}

pub(super) fn pause_with_plan(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    stack_object: ObjectId,
    player: vizier_core::PlayerId,
    plan: BoundaryPlan,
    remaining: Vec<ObjectId>,
) -> MagicOutcome {
    let subject = match engine
        .rules_query()
        .object(stack_object)
        .map(|object| &object.role)
    {
        Some(ObjectRole::Spell(_)) => InFlightSubject::ResolutionSpell(stack_object),
        Some(ObjectRole::StackAbility(_)) => InFlightSubject::ResolutionAbility(stack_object),
        _ => return faulted(EngineFault::StackObject),
    };
    engine.commit_resolution_pause(
        meta,
        RulesSource::Object(ObjectReference::Live(stack_object)),
        plan,
        ResolutionDecision {
            subject,
            player,
            stage: InFlightStage::ObjectChoice {
                candidates: remaining,
                chosen: Vec::new(),
            },
            mana_abilities: Vec::new(),
            special_mana: Vec::new(),
            evaluation: None,
            answers: ResolutionAnswers::default(),
        },
    )
}
