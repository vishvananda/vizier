//! A finite object choice; the resolving program owns the performed effects.
use super::Step;
use crate::game::command::BoundaryPlan;
use crate::game::evaluator::{CoreActionEffect, ProgramEffect};
use crate::game::in_flight::{InFlightAction, InFlightStage, ObjectGroupChoiceSpec};
use crate::game::{EngineFault, MagicEngine, ObjectGroupChoiceKind};
use crate::state::{
    CauseRef, EvaluationRequest, EvaluationValue, ObjectReference, ObjectSelectionInstruction,
    ProgramEvaluation,
};
use vizier_core::ObjectId;
use vizier_engine::mode_selection::SelectionPolicy;

#[path = "resolution_evaluation_object_selection_request.rs"]
mod request;
pub(in crate::game) use request::current;

pub(super) fn evaluated_request(effects: &[ProgramEffect]) -> Option<EvaluationRequest> {
    let [
        ProgramEffect::CoreAction(CoreActionEffect::ObjectSelection {
            player,
            objects,
            count,
            library_owner,
            policy,
        }),
    ] = effects
    else {
        return None;
    };
    let mut candidates = objects
        .iter()
        .map(|object| match object {
            ObjectReference::Live(id) => Some(*id),
            ObjectReference::LastKnown(_) => None,
        })
        .collect::<Option<Vec<_>>>()?;
    if library_owner.is_some() {
        candidates.sort_unstable();
    }
    Some(EvaluationRequest::ObjectSelection(
        ObjectSelectionInstruction {
            player: *player,
            candidates,
            library_owner: *library_owner,
            policy: *policy,
            count: u16::try_from((*count).min(i64::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS)))
                .ok()?,
        },
    ))
}
pub(in crate::game) fn pending(engine: &MagicEngine) -> bool {
    engine
        .in_flight
        .as_ref()
        .and_then(|cursor| cursor.evaluation.as_ref())
        .is_some_and(|e| {
            matches!(
                e.requests.front(),
                Some(EvaluationRequest::ObjectSelection(_))
            )
        })
}
pub(super) fn validate_instruction(
    engine: &MagicEngine,
    request: &ObjectSelectionInstruction,
) -> Result<(), EngineFault> {
    if (request.library_owner.is_none() && request.policy.ordered)
        || !engine.active_game().players.contains_key(&request.player)
        || request.count > vizier_rules::MAXIMUM_BOUNDED_ITEMS
        || request.candidates.len() > usize::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS)
    {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    if let Some(owner) = request.library_owner {
        let library = engine.location(crate::state::ZoneKind::Library, Some(owner));
        if !engine.active_game().players.contains_key(&owner)
            || (request.policy.ordered && owner != request.player)
            || request.candidates.windows(2).any(|pair| pair[0] >= pair[1])
            || request.candidates.iter().any(|id| {
                engine
                    .state
                    .objects()
                    .get(*id)
                    .is_none_or(|card| card.location != library)
            })
        {
            return Err(EngineFault::InvalidInFlightChoices);
        }
    } else if request.candidates.iter().enumerate().any(|(i, id)| {
        request.candidates[..i].contains(id) || engine.state.objects().get(*id).is_none()
    }) {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    Ok(())
}
pub(in crate::game) use super::attached_choice_prefix::optional_attachment;

pub(in crate::game) fn choice(
    engine: &MagicEngine,
    object: ObjectId,
    request: &ObjectSelectionInstruction,
) -> Result<ObjectGroupChoiceSpec, EngineFault> {
    validate_instruction(engine, request)?;
    let host = (request.library_owner.is_none())
        .then(|| super::optional_equipment::host(engine, object))
        .flatten();
    let mut candidates = request.candidates.clone();
    if let Some(host) = host {
        let query = engine.rules_query();
        candidates.retain(|equipment| query.can_attach_equipment(*equipment, host));
    }
    let count = u32::from(request.count)
        .min(u32::try_from(candidates.len()).map_err(|_| EngineFault::InvalidInFlightChoices)?);
    let optional = !request.policy.require_count
        || (request.library_owner.is_none()
            && (host.is_some() || optional_attachment(engine, object)));
    let sacrifice = request.library_owner.is_none() && is_sacrifice_choice(engine, object);
    let maximum = if (optional || request.library_owner.is_some())
        && !engine.rules_query().player_is_playing(request.player)
    {
        0
    } else {
        count
    };
    let (source, kind) = if sacrifice {
        candidates.sort_unstable();
        (None, ObjectGroupChoiceKind::SacrificePermanents)
    } else {
        (Some(object), ObjectGroupChoiceKind::LibrarySelection)
    };
    Ok(ObjectGroupChoiceSpec {
        source,
        kind,
        minimum: if optional { 0 } else { maximum },
        maximum,
        ordered: request.policy.ordered,
        candidates,
    })
}

pub(in crate::game) fn current_library_choice(
    engine: &MagicEngine,
    object: ObjectId,
) -> Option<(vizier_core::PlayerId, Vec<ObjectId>)> {
    let cursor = engine.in_flight.as_ref()?;
    if cursor.subject.object_opt() != Some(object) {
        return None;
    }
    let request = current(cursor.evaluation.as_ref()?.requests.front()).ok()?;
    let owner = request.library_owner?;
    let selection = choice(engine, object, request).ok()?;
    (request.player == cursor.decision_player
        && super::object_group::matches_stage(&cursor.stage, &selection))
    .then_some((owner, selection.candidates))
}

fn is_sacrifice_choice(engine: &MagicEngine, object: ObjectId) -> bool {
    engine
        .stack_ability(object)
        .and_then(|ability| engine.pack.catalog().program(ability.program))
        .is_some_and(vizier_content_magic::selected_sacrifice::observes_batch)
}
pub(in crate::game) fn validate(
    engine: &MagicEngine,
    cursor: &InFlightAction,
    request: &ObjectSelectionInstruction,
) -> Result<(), EngineFault> {
    if cursor
        .evaluation
        .as_ref()
        .is_some_and(|evaluation| crate::game::crafted_attack_selection::owns(engine, evaluation))
    {
        crate::game::crafted_attack_selection::validate(engine, cursor.subject.object(), request)?;
    }
    let expected = choice(engine, cursor.subject.object(), request)?;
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
    request: &ObjectSelectionInstruction,
) -> Result<Step, EngineFault> {
    let choice = choice(view, object, request)?;
    let all_required = choice.kind == ObjectGroupChoiceKind::SacrificePermanents
        && usize::try_from(choice.minimum) == Ok(choice.candidates.len());
    let sole_order = choice.maximum == 1
        && choice.candidates.len() == 1
        && super::ordered_observation::pending(view, evaluation);
    let decision = if choice.maximum == 0 || all_required || sole_order {
        let selected = if all_required || sole_order {
            choice.candidates.as_slice()
        } else {
            &[]
        };
        store_selection(evaluation, selected);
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
    let (state, initial, events) =
        super::stage_prepared(view, object, cause, super::resolution_prefix(view, object))?;
    Ok(Step {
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
    let Some(EvaluationRequest::ObjectSelection(request)) = evaluation.requests.front() else {
        return Err(EngineFault::InvalidInFlightCursor);
    };
    let object = engine
        .in_flight
        .as_ref()
        .ok_or(EngineFault::InvalidInFlightCursor)?
        .subject
        .object();
    let choice = choice(engine, object, request)?;
    let policy = SelectionPolicy {
        minimum: choice.minimum,
        maximum: choice.maximum,
        allow_repetition: false,
    };
    if !policy.accepts(&choice.candidates, selected) {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    if crate::game::crafted_attack_selection::owns(engine, evaluation) {
        return crate::game::crafted_attack_selection::answer(
            engine,
            object,
            evaluation,
            selected.first().copied(),
        );
    }
    if crate::game::milled_card_selection::owns(engine, evaluation) {
        let [chosen] = selected else {
            return Err(EngineFault::InvalidInFlightChoices);
        };
        let plan = crate::game::milled_card_selection::enter_selected(
            engine.rules_query(),
            request.player,
            &request.candidates,
            Some(*chosen),
        )?;
        evaluation.requests.pop_front();
        return Ok(plan);
    }
    store_selection(evaluation, selected);
    Ok(super::resolution_prefix(engine, object))
}

fn store_selection(evaluation: &mut ProgramEvaluation, selected: &[ObjectId]) {
    evaluation.continuation.state.captures.insert(
        vizier_rules::SELECTED_OBJECTS_CAPTURE,
        EvaluationValue::ObjectSet(
            selected
                .iter()
                .copied()
                .map(ObjectReference::Live)
                .collect(),
        ),
    );
    evaluation.requests.pop_front();
}
