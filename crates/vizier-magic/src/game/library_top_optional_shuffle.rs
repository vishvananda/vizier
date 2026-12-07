//! Complete a library reorder before opening the optional shuffle decision.

use super::{Choice, EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome, ObjectId};
use crate::game::command::{BoundaryPlan, ResolutionAnswers, ResolutionDecision, faulted};
use crate::game::in_flight::{InFlightStage, InFlightSubject};
use crate::state::{ObjectReference, ObjectRole, RulesSource};

pub(super) fn pause(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    stack_object: ObjectId,
    choice: &Choice,
    order: &[ObjectId],
) -> MagicOutcome {
    let query = engine.rules_query();
    let subject = match query.object(stack_object).map(|object| &object.role) {
        Some(ObjectRole::Spell(_)) => InFlightSubject::ResolutionSpell(stack_object),
        Some(ObjectRole::StackAbility(_)) => InFlightSubject::ResolutionAbility(stack_object),
        _ => return faulted(EngineFault::StackObject),
    };
    let mut mutations = crate::game::resolve::resolving_mutations(engine, stack_object);
    match super::reorder_event(query, choice, order, 0) {
        Ok(event) => mutations.extend(event),
        Err(error) => return faulted(error),
    }
    if let Err(error) = super::record_inspection(query, stack_object, choice, &mut mutations) {
        return faulted(error);
    }
    engine.commit_resolution_pause(
        meta,
        RulesSource::Object(ObjectReference::Live(stack_object)),
        BoundaryPlan {
            before: mutations,
            ..BoundaryPlan::default()
        },
        ResolutionDecision {
            subject,
            player: choice.controller,
            stage: InFlightStage::ObjectChoice {
                candidates: vec![stack_object],
                chosen: order.to_vec(),
            },
            mana_abilities: Vec::new(),
            special_mana: Vec::new(),
            evaluation: None,
            answers: ResolutionAnswers::default(),
        },
    )
}
