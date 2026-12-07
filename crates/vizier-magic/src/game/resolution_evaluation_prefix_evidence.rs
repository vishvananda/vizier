//! Permission checks and minimal historical evidence for scalar reconstruction.

use crate::SemanticScalarQueryObservation;
use crate::game::EngineFault;
use crate::state::{EvaluationValue, ProgramEvaluation};
use vizier_core::PlayerId;
use vizier_rules::{Operation, Program, QueryKind, ValueType};

pub(super) enum Evidence<'a> {
    Recover {
        retained: &'a ProgramEvaluation,
        observations: Vec<SemanticScalarQueryObservation>,
    },
    Replay {
        observations: &'a [SemanticScalarQueryObservation],
        next: usize,
    },
}

impl Evidence<'_> {
    pub(super) fn query(
        &mut self,
        program: &Program,
        instruction: u32,
        controller: PlayerId,
        evaluation: &mut ProgramEvaluation,
    ) -> Result<(), EngineFault> {
        let Some(Operation::Query { out, .. }) = program.operations.get(instruction as usize)
        else {
            return Ok(());
        };
        let index = usize::from(out.index);
        let value = match self {
            Self::Recover {
                retained,
                observations,
            } => {
                let historical = retained.continuation.registers.values.get(index);
                if historical == evaluation.continuation.registers.values.get(index) {
                    return Ok(());
                }
                let Some(Some(EvaluationValue::Int(value))) = historical else {
                    return Err(EngineFault::InvalidInFlightCursor);
                };
                let player = permitted_query(program, instruction, controller, evaluation)?;
                if observations.len() == 128 {
                    return Err(EngineFault::InvalidInFlightCursor);
                }
                observations.push(SemanticScalarQueryObservation {
                    instruction,
                    player,
                    value: *value,
                });
                *value
            }
            Self::Replay { observations, next } => {
                let Some(observation) = observations.get(*next) else {
                    return Ok(());
                };
                if observation.instruction > instruction {
                    return Ok(());
                }
                if observation.instruction != instruction
                    || permitted_query(program, instruction, controller, evaluation)?
                        != observation.player
                {
                    return Err(EngineFault::InvalidInFlightCursor);
                }
                *next += 1;
                observation.value
            }
        };
        let Operation::Query { kind, .. } = program.operations[instruction as usize] else {
            unreachable!("query checked above")
        };
        if (kind != QueryKind::PlayerLifeTotal && value < 0)
            || evaluation
                .continuation
                .state
                .invalid_registers
                .contains(&out.index)
            || evaluation.continuation.registers.values.get(index)
                == Some(&Some(EvaluationValue::Int(value)))
        {
            return Err(EngineFault::InvalidInFlightCursor);
        }
        evaluation.continuation.registers.values[index] = Some(EvaluationValue::Int(value));
        Ok(())
    }

    pub(super) fn finish(self) -> Result<Vec<SemanticScalarQueryObservation>, EngineFault> {
        match self {
            Self::Recover { observations, .. } => Ok(observations),
            Self::Replay { observations, next } if next == observations.len() => Ok(Vec::new()),
            Self::Replay { .. } => Err(EngineFault::InvalidInFlightCursor),
        }
    }
}

/// Public output alone does not prove public operands. Require the controller
/// parameter of the visible resolving object, not a privately derived player
/// register. Extend this policy only with an operand-disclosure proof.
fn permitted_query(
    program: &Program,
    instruction: u32,
    controller: PlayerId,
    evaluation: &ProgramEvaluation,
) -> Result<PlayerId, EngineFault> {
    let Operation::Query { kind, out, inputs } = &program.operations[instruction as usize] else {
        return Err(EngineFault::InvalidInFlightCursor);
    };
    let input = match (kind, inputs.as_slice()) {
        (QueryKind::ControlledBasicLandCount, [player, mask]) => {
            // This subtype mask must be a pinned constant, not an inferred
            // hidden card property or a private choice made earlier.
            let public_mask = program.operations[..instruction as usize].iter().any(|op| {
                matches!(op, Operation::ConstInt { out, value }
                    if out == mask && matches!(*value, 1 | 2 | 4 | 8 | 16)
                    && evaluation.continuation.registers.values.get(usize::from(mask.index))
                        == Some(&Some(EvaluationValue::Int(*value))))
            });
            if !public_mask {
                return Err(EngineFault::InvalidInFlightCursor);
            }
            player
        }
        (_, [player]) => player,
        _ => return Err(EngineFault::InvalidInFlightCursor),
    };
    if !matches!(
        kind,
        QueryKind::PlayerLifeTotal
            | QueryKind::PlayerHandSize
            | QueryKind::ControlledBasicLandCount
            | QueryKind::ControlledSnowLandCount
    ) || out.value_type != ValueType::Int
        || input.value_type != ValueType::Player
        || !program.parameters.contains(input)
        || evaluation
            .continuation
            .state
            .invalid_registers
            .contains(&input.index)
        || evaluation
            .continuation
            .registers
            .values
            .get(usize::from(input.index))
            != Some(&Some(EvaluationValue::Player(controller)))
    {
        return Err(EngineFault::InvalidInFlightCursor);
    }
    Ok(controller)
}
