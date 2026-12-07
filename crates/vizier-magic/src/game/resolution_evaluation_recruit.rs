//! The Recruit reward shares the discard's replacement boundary and creates after its moves.
use crate::game::command::BoundaryPlan;
use crate::game::{EngineFault, MagicEngine};
use crate::state::{EvaluationValue, ProgramEvaluation};
use vizier_core::ObjectId;

pub(super) fn reward_plan(
    engine: &MagicEngine,
    object: ObjectId,
    evaluation: &ProgramEvaluation,
    cards: &[ObjectId],
    mut plan: BoundaryPlan,
) -> Result<BoundaryPlan, EngineFault> {
    let (program, _) = engine
        .pack
        .verified_program(evaluation.program)
        .ok_or(EngineFault::AbilityProgram)?;
    let Some([definition, player]) = instruction(program, &evaluation.continuation.cursor) else {
        return Ok(plan);
    };
    let values = &evaluation.continuation.registers.values;
    let (
        Some(Some(EvaluationValue::TokenDefinition(definition))),
        Some(Some(EvaluationValue::Player(player))),
    ) = (
        values.get(usize::from(definition.index)),
        values.get(usize::from(player.index)),
    )
    else {
        return Err(EngineFault::InvalidInFlightCursor);
    };
    if cards.len() != 1 {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    let card = engine
        .card_definition(cards[0])
        .ok_or(EngineFault::AbilityDefinition)?;
    if !engine.pack.is_land(card) {
        let context = super::context::Context::load(engine.rules_query(), object)?;
        let source = context.source(engine.rules_query(), object)?;
        plan.after.extend(crate::game::token_creation::plan_after(
            engine,
            &source,
            *player,
            *definition,
            1,
            &plan.after,
        )?);
    }
    Ok(plan)
}

fn instruction<'a>(
    program: &'a vizier_rules::Program,
    cursor: &crate::state::EvaluationCursor,
) -> Option<&'a [vizier_rules::Register]> {
    let (block, next) = match cursor.frames.last() {
        Some(frame) => (
            crate::game::evaluator::sequence::block_at(&program.operations, &frame.path).ok()?,
            frame.next,
        ),
        None => (program.operations.as_slice(), cursor.root_next),
    };
    let vizier_rules::Operation::ApplyAction {
        kind: vizier_rules::ActionKind::Recruit,
        inputs,
        ..
    } = block.get(next.checked_sub(1)? as usize)?
    else {
        return None;
    };
    Some(inputs)
}
pub(super) fn pending(engine: &MagicEngine) -> bool {
    engine
        .in_flight
        .as_ref()
        .and_then(|cursor| cursor.evaluation.as_ref())
        .is_some_and(|evaluation| {
            matches!(
                evaluation.requests.front(),
                Some(crate::state::EvaluationRequest::Discard(_))
            ) && engine
                .pack
                .verified_program(evaluation.program)
                .is_some_and(|(program, _)| {
                    instruction(program, &evaluation.continuation.cursor).is_some()
                })
        })
}
