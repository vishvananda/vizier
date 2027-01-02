//! Resolve a self-contained basic-land search through the shared evaluator.
use crate::game::command::BoundaryPlan;
use crate::game::in_flight::{InFlightAction, InFlightStage, ObjectGroupChoiceSpec};
use crate::game::{EngineFault, MagicEngine, ObjectGroupChoiceKind};
use crate::state::{
    BasicLandSearchInstruction, CauseRef, EvaluationRequest, ProgramEvaluation, TargetRef, ZoneKind,
};
use vizier_core::ObjectId;

pub(in crate::game) fn pending(engine: &MagicEngine) -> bool {
    engine
        .in_flight
        .as_ref()
        .and_then(|cursor| cursor.evaluation.as_ref())
        .is_some_and(|evaluation| {
            matches!(
                evaluation.requests.front(),
                Some(EvaluationRequest::BasicLandSearch(_))
            )
        })
}

/// Current chooser-only inspection, authenticated against the production stage.
pub(in crate::game) fn current_choice(
    engine: &MagicEngine,
    object: ObjectId,
) -> Option<(vizier_core::PlayerId, Vec<ObjectId>)> {
    let cursor = engine.in_flight.as_ref()?;
    if cursor.subject.object_opt() != Some(object) {
        return None;
    }
    let EvaluationRequest::BasicLandSearch(request) =
        cursor.evaluation.as_ref()?.requests.front()?
    else {
        return None;
    };
    validate(engine, cursor, *request).ok()?;
    Some((request.player, choice(engine, object, *request).candidates))
}

pub(super) fn evaluated_request(
    effects: &[crate::game::evaluator::ProgramEffect],
) -> Option<EvaluationRequest> {
    use crate::game::evaluator::{CoreActionEffect, ProgramEffect};
    let [
        ProgramEffect::CoreAction(CoreActionEffect::SearchBasicLandToBattlefield {
            player,
            tapped,
        }),
    ] = effects
    else {
        return None;
    };
    Some(EvaluationRequest::BasicLandSearch(
        BasicLandSearchInstruction {
            player: *player,
            tapped: *tapped,
        },
    ))
}

pub(super) fn choice(
    engine: &MagicEngine,
    object: ObjectId,
    request: BasicLandSearchInstruction,
) -> ObjectGroupChoiceSpec {
    let catalog = engine.pack.catalog();
    let mut candidates = if let (Some(land), Some(basic)) = (
        catalog.registries.card_types.id_for("Land"),
        catalog.registries.supertypes.id_for("Basic"),
    ) {
        let predicate = vizier_content_magic::TargetPredicate::ZoneCards {
            zone: vizier_content_magic::AbilityZone::Library,
            card_types: vec![land],
            required_supertypes: vec![basic],
            required_subtypes: Vec::new(),
        };
        engine
            .objects_in(engine.location(ZoneKind::Library, Some(request.player)))
            .iter()
            .copied()
            .filter(|object| {
                crate::game::query::predicate_matches(
                    engine.rules_query(),
                    &predicate,
                    request.player,
                    None,
                    &TargetRef::Object(*object),
                )
            })
            .collect::<Vec<_>>()
    } else {
        Vec::new()
    };
    let query = engine.rules_query();
    crate::game::library_search_act::restrict(query, request.player, &mut candidates);
    candidates.sort_unstable();
    ObjectGroupChoiceSpec {
        source: Some(object),
        kind: ObjectGroupChoiceKind::LibrarySelection,
        minimum: 0,
        maximum: u32::from(!candidates.is_empty()),
        ordered: false,
        candidates,
    }
}

pub(super) fn validate(
    engine: &MagicEngine,
    cursor: &InFlightAction,
    request: BasicLandSearchInstruction,
) -> Result<(), EngineFault> {
    let expected = choice(engine, cursor.subject.object(), request);
    if cursor.decision_player != request.player
        || !super::object_group::matches_stage(&cursor.stage, &expected)
    {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    Ok(())
}

pub(super) fn step(
    view: &MagicEngine,
    object: ObjectId,
    evaluation: &mut ProgramEvaluation,
    cause: CauseRef,
    request: BasicLandSearchInstruction,
) -> Result<super::Step, EngineFault> {
    let choice = choice(view, object, request);
    let mut searched = Vec::new();
    let decision = if choice.candidates.is_empty() {
        evaluation.requests.pop_front();
        searched.extend(crate::game::library_search_act::performed(
            view.rules_query(),
            request.player,
        ));
        None
    } else {
        Some((
            request.player,
            InFlightStage::ObjectGroupChoice {
                source: choice.source,
                kind: choice.kind,
                minimum: choice.minimum,
                maximum: choice.maximum,
                ordered: choice.ordered,
                candidates: choice.candidates,
            },
        ))
    };
    let mut plan = super::resolution_prefix(view, object);
    plan.after.extend(searched);
    let (state, initial, events) = super::stage_prepared(view, object, cause, plan)?;
    Ok(super::Step {
        state,
        initial,
        events,
        decision,
        pending: None,
        complete: false,
        work_required: None,
    })
}

pub(super) fn apply_answer(
    engine: &MagicEngine,
    evaluation: &mut ProgramEvaluation,
    selected: &[ObjectId],
) -> Result<BoundaryPlan, EngineFault> {
    let Some(EvaluationRequest::BasicLandSearch(request)) = evaluation.requests.front() else {
        return Err(EngineFault::InvalidInFlightCursor);
    };
    let requests = selected
        .iter()
        .map(|object| {
            crate::game::zone_move::plan_with_tapped(
                engine.rules_query(),
                &TargetRef::Object(*object),
                engine.location(ZoneKind::Battlefield, None),
                request.player,
                request.tapped,
            )
        })
        .collect::<Result<Vec<_>, _>>()?
        .into_iter()
        .flatten()
        .collect::<Vec<_>>();
    let searched = crate::game::library_search_act::performed(engine.rules_query(), request.player);
    evaluation.requests.pop_front();
    Ok(BoundaryPlan {
        after: searched.into_iter().collect(),
        zone_change_batches: (!requests.is_empty())
            .then_some(requests)
            .into_iter()
            .collect(),
        ..BoundaryPlan::default()
    })
}
