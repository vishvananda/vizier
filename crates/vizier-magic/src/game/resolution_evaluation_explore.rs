//! Resolve the typed explore action and retain its optional top-card choice.

use vizier_content_magic::ReplacedAction;
use vizier_core::{ObjectId, PlayerId};
use vizier_rules::{ActionKind, Operation};

use crate::game::command::BoundaryPlan;
use crate::game::evaluator::RuntimeQueries;
use crate::game::in_flight::{InFlightAction, InFlightStage, ObjectGroupChoiceSpec};
use crate::game::object_act_triggers::{EXPLORED_LAND, EXPLORED_NONLAND};
use crate::game::{EngineFault, MagicEngine, ObjectGroupChoiceKind};
use crate::state::{
    CauseRef, EvaluationRequest, MagicEventKind, ObjectReference, PerformedKeywordAction,
    ProgramEvaluation, RulesSource, ScryInstruction, TargetRef, ZoneKind,
};

use super::{Step, stage_prepared};

/// The action kind in the verified program gives the shared top-card choice
/// carrier its explore meaning without adding a new wire request variant.
pub(super) fn is_explore(engine: &MagicEngine, evaluation: &ProgramEvaluation) -> bool {
    let Some((program, _)) = engine.pack.verified_program(evaluation.program) else {
        return false;
    };
    explored_instruction(program, &evaluation.continuation.cursor)
}

fn explored_instruction(
    program: &vizier_rules::Program,
    cursor: &crate::state::EvaluationCursor,
) -> bool {
    let (block, next) = match cursor.frames.last() {
        Some(frame) => {
            let Ok(block) =
                crate::game::evaluator::sequence::block_at(&program.operations, &frame.path)
            else {
                return false;
            };
            (block, frame.next)
        }
        None => (program.operations.as_slice(), cursor.root_next),
    };
    next.checked_sub(1)
        .and_then(|index| block.get(index as usize))
        .is_some_and(|operation| {
            matches!(
                operation,
                Operation::ApplyAction {
                    kind: ActionKind::Explore,
                    ..
                }
            )
        })
}

pub(in crate::game) fn pending(engine: &MagicEngine) -> bool {
    engine
        .in_flight
        .as_ref()
        .and_then(|cursor| cursor.evaluation.as_ref())
        .is_some_and(|evaluation| {
            matches!(
                evaluation.requests.front(),
                Some(EvaluationRequest::Scry(_))
            ) && is_explore(engine, evaluation)
        })
}

fn top(engine: &MagicEngine, player: PlayerId) -> Option<ObjectId> {
    engine
        .objects_in(engine.location(ZoneKind::Library, Some(player)))
        .last()
        .copied()
}

fn is_land(engine: &MagicEngine, card: ObjectId) -> Result<bool, EngineFault> {
    let definition = engine
        .card_definition(card)
        .ok_or(EngineFault::AbilityDefinition)?;
    Ok(engine.pack.is_land(definition))
}

fn instruction(cursor: &InFlightAction) -> Option<&ScryInstruction> {
    let evaluation = cursor.evaluation.as_ref()?;
    match evaluation.requests.front()? {
        EvaluationRequest::Scry(request) => Some(request),
        _ => None,
    }
}

fn choice(
    engine: &MagicEngine,
    object: ObjectId,
    request: &ScryInstruction,
) -> Result<ObjectGroupChoiceSpec, EngineFault> {
    if request.count != 1 || request.bottom.is_some() {
        return Err(EngineFault::InvalidInFlightCursor);
    }
    let card = top(engine, request.player).ok_or(EngineFault::InvalidInFlightChoices)?;
    if is_land(engine, card)? {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    Ok(ObjectGroupChoiceSpec {
        source: Some(object),
        kind: ObjectGroupChoiceKind::CleanupDiscard,
        minimum: 0,
        maximum: 1,
        ordered: false,
        candidates: vec![card],
    })
}

pub(in crate::game) fn current_choice(
    engine: &MagicEngine,
    object: ObjectId,
) -> Option<(PlayerId, ObjectGroupChoiceSpec)> {
    let cursor = engine.in_flight.as_ref()?;
    (cursor.subject.object_opt() == Some(object)).then_some(())?;
    let evaluation = cursor.evaluation.as_ref()?;
    is_explore(engine, evaluation).then_some(())?;
    let request = instruction(cursor)?;
    Some((request.player, choice(engine, object, request).ok()?))
}

pub(super) fn validate(
    engine: &MagicEngine,
    cursor: &InFlightAction,
    request: &ScryInstruction,
) -> Result<(), EngineFault> {
    if cursor.decision_player != request.player
        || !super::object_group::matches_stage(
            &cursor.stage,
            &choice(engine, cursor.subject.object(), request)?,
        )
    {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    Ok(())
}

fn decision(request: &ScryInstruction, spec: ObjectGroupChoiceSpec) -> (PlayerId, InFlightStage) {
    (
        request.player,
        InFlightStage::ObjectGroupChoice {
            source: spec.source,
            kind: spec.kind,
            minimum: spec.minimum,
            maximum: spec.maximum,
            ordered: spec.ordered,
            candidates: spec.candidates,
        },
    )
}

pub(super) fn choice_step(
    view: &MagicEngine,
    object: ObjectId,
    _evaluation: &mut ProgramEvaluation,
    cause: CauseRef,
    request: &ScryInstruction,
) -> Result<Step, EngineFault> {
    let spec = choice(view, object, request)?;
    let (state, initial, events) =
        stage_prepared(view, object, cause, super::resolution_prefix(view, object))?;
    Ok(Step {
        state,
        initial,
        events,
        decision: Some(decision(request, spec)),
        pending: None,
        complete: false,
        work_required: None,
    })
}

pub(super) fn explorer_controller(
    engine: &MagicEngine,
    explorer: &TargetRef,
) -> Result<PlayerId, EngineFault> {
    let TargetRef::Object(explorer) = explorer else {
        return Err(EngineFault::InvalidResolutionEffect);
    };
    let query = engine.rules_query();
    let mut reference = ObjectReference::Live(*explorer);
    query
        .resume_information_reference(&mut reference)
        .ok_or(EngineFault::InvalidResolutionEffect)?;
    query
        .object_controller(&reference)
        .ok_or(EngineFault::InvalidResolutionEffect)
}

pub(super) fn step(
    view: &MagicEngine,
    object: ObjectId,
    evaluation: &mut ProgramEvaluation,
    cause: CauseRef,
    explorer: &TargetRef,
) -> Result<Step, EngineFault> {
    let player = explorer_controller(view, explorer)?;
    let TargetRef::Object(explorer) = explorer else {
        return Err(EngineFault::InvalidResolutionEffect);
    };
    if !view.active_game().players.contains_key(&player) {
        return Err(EngineFault::InvalidResolutionEffect);
    }
    let mut plan = super::resolution_prefix(view, object);
    let explore = ReplacedAction::Explore;
    if let Some(step) =
        crate::game::action_replacement::step(view, object, cause, explore, (*explorer, player))?
    {
        return Ok(step);
    }
    // Abilities wait until the resolution ends, so the fact can go with the
    // first boundary of the process (rule 701.44b).
    let card = top(view, player);
    let amount = match card {
        Some(card) if is_land(view, card)? => EXPLORED_LAND,
        Some(_) => EXPLORED_NONLAND,
        None => 0,
    };
    plan.after.push(MagicEventKind::KeywordActionPerformed {
        game: view.state.active_game_id(),
        player,
        action: PerformedKeywordAction::Explore,
        amount,
        object: Some(*explorer),
        other: None,
    });
    if card.is_none() {
        add_counter(view, *explorer, &mut plan)?;

        let (state, initial, events) = stage_prepared(view, object, cause, plan)?;
        return Ok(Step {
            state,
            initial,
            events,
            decision: None,
            pending: None,
            complete: false,
            work_required: None,
        });
    }
    let card = card.expect("nonempty library");
    let mut reveals = crate::game::knowledge::objects_mutations(
        view.rules_query(),
        &RulesSource::Object(ObjectReference::Live(object)),
        &view.participating_players(),
        &[card],
    )?;
    for event in &mut reveals {
        crate::game::knowledge::record_observation(
            event,
            player,
            crate::state::CardObservation::Revealed,
        );
    }
    plan.before.extend(reveals);
    if is_land(view, card)? {
        if let Some(move_card) = crate::game::zone_move::plan(
            view.rules_query(),
            &TargetRef::Object(card),
            view.location(ZoneKind::Hand, Some(player)),
            player,
        )? {
            plan.zone_change_batches.push(vec![move_card]);
        }
        let (state, initial, events) = stage_prepared(view, object, cause, plan)?;
        return Ok(Step {
            state,
            initial,
            events,
            decision: None,
            pending: None,
            complete: false,
            work_required: None,
        });
    }
    add_counter(view, *explorer, &mut plan)?;
    let request = ScryInstruction {
        player,
        count: 1,
        bottom: None,
    };
    evaluation
        .requests
        .push_back(EvaluationRequest::Scry(request.clone()));
    let (state, initial, events) = stage_prepared(view, object, cause, plan)?;
    let spec = choice(view, object, &request)?;
    Ok(Step {
        state,
        initial,
        events,
        decision: Some(decision(&request, spec)),
        pending: None,
        complete: false,
        work_required: None,
    })
}

fn add_counter(
    view: &MagicEngine,
    explorer: ObjectId,
    plan: &mut BoundaryPlan,
) -> Result<(), EngineFault> {
    if view
        .rules_query()
        .object(explorer)
        .is_some_and(|state| state.location == view.location(ZoneKind::Battlefield, None))
    {
        crate::game::source_counter::change_target(
            view,
            &TargetRef::Object(explorer),
            vizier_content_magic::CounterKind::PlusOnePlusOne.runtime_tag(),
            1,
            &mut plan.middle,
        )?;
    }
    Ok(())
}

pub(super) fn apply_answer(
    engine: &MagicEngine,
    evaluation: &mut ProgramEvaluation,
    selected: &[ObjectId],
) -> Result<BoundaryPlan, EngineFault> {
    let Some(EvaluationRequest::Scry(request)) = evaluation.requests.front() else {
        return Err(EngineFault::InvalidInFlightCursor);
    };
    let card = top(engine, request.player).ok_or(EngineFault::InvalidInFlightChoices)?;
    if is_land(engine, card)? || selected.iter().any(|chosen| *chosen != card) || selected.len() > 1
    {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    let mut plan = BoundaryPlan::default();
    if let Some(chosen) = selected.first()
        && let Some(move_card) = crate::game::zone_move::plan(
            engine.rules_query(),
            &TargetRef::Object(*chosen),
            engine.location(ZoneKind::Graveyard, Some(request.player)),
            request.player,
        )?
    {
        plan.zone_change_batches.push(vec![move_card]);
    }
    evaluation.requests.pop_front();
    Ok(plan)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::{EvaluationBlockStep, EvaluationBranch, EvaluationCursor, EvaluationFrame};
    use vizier_rules::{Program, ProgramKind, Register, ValueType};

    #[test]
    fn explore_choice_belongs_to_the_suspended_instruction() {
        let action = |kind| Operation::ApplyAction {
            kind,
            inputs: Vec::new(),
            continuation_slot: Some(0),
            item_bound: 1,
        };
        let mut program = Program {
            version: vizier_rules::IR_VERSION,
            continuation_version: vizier_rules::CONTINUATION_VERSION,
            kind: ProgramKind::Resolution,
            parameters: Vec::new(),
            captures: Vec::new(),
            required_capabilities: std::collections::BTreeSet::new(),
            operations: vec![
                action(ActionKind::Explore),
                action(ActionKind::LibraryTopChoiceAfterDraw),
                Operation::Return,
            ],
        };
        let mut cursor = EvaluationCursor {
            root_next: 1,
            frames: Vec::new(),
            complete: false,
        };
        assert!(explored_instruction(&program, &cursor));
        cursor.root_next = 2;
        assert!(!explored_instruction(&program, &cursor));
        cursor.root_next = 0;
        assert!(!explored_instruction(&program, &cursor));
        program.operations = vec![Operation::If {
            condition: Register::new(0, ValueType::Bool),
            then_operations: vec![
                action(ActionKind::Explore),
                action(ActionKind::LibraryTopChoiceAfterDraw),
            ],
            else_operations: Vec::new(),
        }];
        cursor.frames.push(EvaluationFrame {
            path: vec![EvaluationBlockStep {
                instruction: 0,
                branch: EvaluationBranch::Then,
            }],
            next: 1,
            iteration: None,
            group: None,
        });
        assert!(explored_instruction(&program, &cursor));
        cursor.frames[0].next = 2;
        assert!(!explored_instruction(&program, &cursor));
    }
}
