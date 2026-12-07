//! Completed independent return modes have no live values in a later discard.
use crate::game::{EngineFault, MagicEngine};
use crate::state::ProgramEvaluation;
use vizier_rules::{ActionKind, Operation, QueryKind, RegionKind};

pub(super) fn start(
    engine: &MagicEngine,
    context: &super::context::Context<'_>,
) -> Result<ProgramEvaluation, EngineFault> {
    let query = engine.rules_query();
    let mut evaluation = context.new_evaluation(query)?;
    for _ in 0..32 {
        let (program, report) = engine
            .pack
            .verified_program(evaluation.program)
            .ok_or(EngineFault::AbilityProgram)?;
        if evaluation.mode_ordinal.is_none() || !plain_return(program) {
            return Ok(evaluation);
        }
        // Every instruction has a fixed charge, no branch, suspension or
        // result-bearing proposal. All its registers die at the mode boundary.
        // Do not query the departed card or stage its relocation again.
        let consumed = program
            .operations
            .iter()
            .try_fold(0_u64, |total, op| {
                total.checked_add(
                    crate::game::evaluator::operation_work(engine.pack.ruleset(), op).ok()?,
                )
            })
            .ok_or(EngineFault::ProgramEvaluation)?;
        evaluation.continuation.state.remaining_work = report
            .worst_case_work
            .checked_sub(consumed)
            .ok_or(EngineFault::ProgramEvaluation)?;
        evaluation = super::modal::next(query, context, &evaluation)?
            .ok_or(EngineFault::InvalidInFlightCursor)?;
    }
    Err(EngineFault::InvalidInFlightCursor)
}

fn plain_return(program: &vizier_rules::Program) -> bool {
    let [target, controller, ability] = program.parameters.as_slice() else {
        return false;
    };
    let [
        Operation::ValidateTarget {
            target: validated,
            target_spec: 1,
        },
        Operation::Query {
            out: owner,
            kind: QueryKind::Owner,
            inputs: owner_inputs,
        },
        Operation::ResolveRegion {
            out: region,
            kind: RegionKind::Hand,
            owner: Some(region_owner),
        },
        Operation::ConstInt {
            out: ordinal,
            value: 0,
        },
        Operation::ConstBool {
            out: grant,
            value: false,
        },
        Operation::ConstBool {
            out: exile,
            value: false,
        },
        Operation::ApplyAction {
            kind: ActionKind::RelocateObject,
            inputs,
            continuation_slot: None,
            item_bound: 1,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return false;
    };
    program.captures.is_empty()
        && target == validated
        && owner_inputs.as_slice() == [*target]
        && region_owner == owner
        && inputs.as_slice()
            == [
                *target,
                *region,
                *controller,
                *ability,
                *ordinal,
                *grant,
                *exile,
            ]
}
