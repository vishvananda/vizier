//! Private typed evaluator boundary; the owning checkpoint supplies program identity.
#![forbid(clippy::wildcard_enum_match_arm)]

use std::collections::{BTreeMap, BTreeSet};

use prost::Message;
use vizier_protocol::vizier::mtg::private::v2 as private;
use vizier_rules::{Program, VerificationReport};

use super::{MAXIMUM_CHECKPOINT_BYTES, WireError, WireErrorKind, required};
use crate::state::{
    EvaluationBlockStep, EvaluationBranch, EvaluationContinuation, EvaluationCursor,
    EvaluationFrame, EvaluationIteration, EvaluationRegisterFile, EvaluationState,
};

use super::{evaluation_group as group, evaluation_value as value};

#[cfg(test)]
#[path = "evaluation_attacking_copy_tests.rs"]
mod attacking_copy_tests;
#[cfg(test)]
#[path = "evaluation_matrix_tests.rs"]
mod matrix_tests;
#[cfg(test)]
#[path = "evaluation_modal_tests.rs"]
mod modal_tests;
#[cfg(test)]
#[path = "evaluation_tests.rs"]
mod tests;

#[must_use]
pub fn encode_evaluation_continuation(value: &EvaluationContinuation) -> Vec<u8> {
    encode(value).encode_to_vec()
}

/// Decodes owned evaluator state for an already-verified program.
///
/// The enclosing checkpoint must supply its pinned program and report, and
/// validate the flow, deciding player and revision before resuming execution.
///
/// # Errors
/// Returns an error for oversized input, malformed Protobuf, invalid typed
/// values, duplicate captures, or a cursor inconsistent with the program.
pub fn decode_evaluation_continuation(
    bytes: &[u8],
    program: &Program,
    report: VerificationReport,
) -> Result<EvaluationContinuation, WireError> {
    if bytes.len() > MAXIMUM_CHECKPOINT_BYTES {
        return Err(WireError::new(WireErrorKind::MessageTooLarge, "evaluation"));
    }
    let encoded = private::EvaluationContinuation::decode(bytes)
        .map_err(|_| WireError::new(WireErrorKind::MalformedProtobuf, "evaluation"))?;
    let result = decode(encoded)?;
    result
        .validate_for_program(program, report)
        .map_err(|_| invalid())?;
    Ok(result)
}

fn encode(input: &EvaluationContinuation) -> private::EvaluationContinuation {
    // Exhaustive on purpose: extending evaluator state requires a wire decision.
    let EvaluationContinuation {
        registers: EvaluationRegisterFile { values },
        state:
            EvaluationState {
                validated_targets,
                invalid_registers,
                captures,
                invalid_captures,
                remaining_work,
            },
        cursor:
            EvaluationCursor {
                root_next,
                frames,
                complete,
            },
        failed,
    } = input;
    private::EvaluationContinuation {
        registers: values
            .iter()
            .map(|entry| private::EvaluationRegister {
                value: entry.as_ref().map(value::encode),
            })
            .collect(),
        validated_targets: validated_targets
            .iter()
            .map(|index| u32::from(*index))
            .collect(),
        invalid_registers: invalid_registers
            .iter()
            .map(|index| u32::from(*index))
            .collect(),
        captures: captures
            .iter()
            .map(|(tag, entry)| private::EvaluationCapture {
                tag: u32::from(*tag),
                value: Some(value::encode(entry)),
            })
            .collect(),
        invalid_captures: invalid_captures
            .iter()
            .map(|index| u32::from(*index))
            .collect(),
        remaining_work: *remaining_work,
        root_next: *root_next,
        frames: frames.iter().map(encode_frame).collect(),
        complete: *complete,
        failed: *failed,
    }
}

pub(super) fn encode_bound(input: &crate::state::ProgramEvaluation) -> private::ProgramEvaluation {
    let crate::state::ProgramEvaluation {
        program,
        splice_ordinal,
        mode_ordinal,
        completed_mode_credit,
        clash_replenished_work,
        completed_vote,
        entry_copy_answers,
        awaits_discard_placement,
        continuation,
        requests,
        caller,
    } = input;
    private::ProgramEvaluation {
        caller: caller.as_deref().map(|frame| {
            let crate::state::CallerFrame {
                object,
                since,
                draw_floor,
                illegal_slots,
                evaluation,
            } = frame;
            Box::new(private::CallerFrame {
                object: Some(super::encode_object_id(*object)),
                since: since.map(|time| time.0),
                draw_floor: *draw_floor,
                illegal_slots: illegal_slots.clone(),
                evaluation: Some(Box::new(encode_bound(evaluation))),
            })
        }),
        program: program.index(),
        splice_ordinal: *splice_ordinal,
        mode_ordinal: *mode_ordinal,
        completed_mode_credit: *completed_mode_credit,
        clash_replenished_work: *clash_replenished_work,
        completed_vote: completed_vote.as_deref().map(super::voting::encode),
        entry_copy_answers: entry_copy_answers
            .iter()
            .map(|answer| private::EntryCopyAnswer {
                answer: Some(match answer {
                    Some(object) => private::entry_copy_answer::Answer::CopyFrom(
                        super::encode_object_id(*object),
                    ),
                    None => private::entry_copy_answer::Answer::Decline(true),
                }),
            })
            .collect(),
        awaits_discard_placement: *awaits_discard_placement,
        continuation: Some(encode(continuation)),
        requests: requests.iter().map(request::encode).collect(),
    }
}

pub(super) fn decode_bound(
    input: private::ProgramEvaluation,
) -> Result<crate::state::ProgramEvaluation, WireError> {
    decode_frames(input, 0)
}

fn decode_frames(
    input: private::ProgramEvaluation,
    depth: usize,
) -> Result<crate::state::ProgramEvaluation, WireError> {
    let caller = match input.caller {
        None => None,
        Some(frame) => {
            if depth >= vizier_magic::state::MAXIMUM_CALLER_FRAMES {
                return Err(invalid());
            }
            Some(Box::new(crate::state::CallerFrame {
                object: super::decode_object_id(required(
                    frame.object,
                    "evaluation.caller.object",
                )?)?,
                since: frame.since.map(crate::state::Timestamp),
                draw_floor: frame.draw_floor,
                illegal_slots: frame.illegal_slots,
                evaluation: decode_frames(
                    *required(frame.evaluation, "evaluation.caller.evaluation")?,
                    depth + 1,
                )?,
            }))
        }
    };
    bounded_items(input.requests.len())?;
    if input.entry_copy_answers.len() > vizier_magic::MAX_ENUMERATED_OBJECT_POSITIONS {
        return Err(invalid());
    }
    let entry_copy_answers = input
        .entry_copy_answers
        .into_iter()
        .map(
            |entry| match required(entry.answer, "evaluation.entry_copy_answer")? {
                private::entry_copy_answer::Answer::CopyFrom(object) => {
                    super::decode_object_id(object).map(Some)
                }
                private::entry_copy_answer::Answer::Decline(true) => Ok(None),
                private::entry_copy_answer::Answer::Decline(false) => Err(invalid()),
            },
        )
        .collect::<Result<_, _>>()?;
    Ok(crate::state::ProgramEvaluation {
        caller,
        program: vizier_content_magic::ProgramId::from_index(input.program),
        splice_ordinal: input.splice_ordinal,
        mode_ordinal: input.mode_ordinal,
        completed_mode_credit: input.completed_mode_credit,
        clash_replenished_work: input.clash_replenished_work,
        completed_vote: input
            .completed_vote
            .map(super::voting::decode)
            .transpose()?
            .map(Box::new),
        entry_copy_answers,
        awaits_discard_placement: input.awaits_discard_placement,
        continuation: decode(required(input.continuation, "evaluation.continuation")?)?,
        requests: input
            .requests
            .into_iter()
            .map(request::decode)
            .collect::<Result<_, _>>()?,
    })
}

#[path = "evaluation_draw.rs"]
mod draw;

#[path = "evaluation_damage.rs"]
pub(super) mod damage;
#[path = "evaluation_entry_devour.rs"]
mod entry_devour;
#[path = "evaluation_entry_integer.rs"]
mod entry_integer;
#[path = "evaluation_entry_integer_conditional.rs"]
mod entry_integer_conditional;
#[path = "evaluation_entry_integer_zone.rs"]
mod entry_integer_zone;
#[path = "evaluation_request.rs"]
mod request;
#[path = "evaluation_source_choice.rs"]
mod source_choice;

pub(super) fn encode_work(input: &crate::state::EvaluationWork) -> private::EvaluationWork {
    let crate::state::EvaluationWork {
        object,
        evaluation,
        initial_remaining_work,
        initial_clash_replenished_work,
        credit,
        last_decision_revision,
        resume_hash,
    } = input;
    private::EvaluationWork {
        object: Some(super::encode_object_id(*object)),
        evaluation: Some(encode_bound(evaluation)),
        initial_remaining_work: *initial_remaining_work,
        initial_clash_replenished_work: *initial_clash_replenished_work,
        credit: *credit,
        last_decision_revision: last_decision_revision
            .map(|revision| vizier_protocol::vizier::core::v1::StateRevision { value: revision.0 }),
        resume_hash: Some(super::encode_hash(*resume_hash)),
    }
}

pub(super) fn decode_work(
    input: private::EvaluationWork,
) -> Result<crate::state::EvaluationWork, WireError> {
    Ok(crate::state::EvaluationWork {
        object: super::decode_object_id(required(input.object, "evaluation.work.object")?)?,
        evaluation: decode_bound(required(input.evaluation, "evaluation.work.program")?)?,
        initial_remaining_work: input.initial_remaining_work,
        initial_clash_replenished_work: input.initial_clash_replenished_work,
        credit: input.credit,
        last_decision_revision: input
            .last_decision_revision
            .map(|revision| vizier_core::StateRevision(revision.value)),
        resume_hash: super::decode_hash(
            required(input.resume_hash, "evaluation.work.hash")?,
            "evaluation.work.hash",
        )?,
    })
}

fn decode(input: private::EvaluationContinuation) -> Result<EvaluationContinuation, WireError> {
    bounded_registers(input.registers.len())?;
    bounded_registers(input.captures.len())?;
    bounded_frames(input.frames.len())?;
    let registers = input
        .registers
        .into_iter()
        .map(|entry| entry.value.map(value::decode).transpose())
        .collect::<Result<_, _>>()?;
    let mut captures = BTreeMap::new();
    for entry in input.captures {
        if captures
            .insert(
                index16(entry.tag)?,
                value::decode(required(entry.value, "evaluation.capture.value")?)?,
            )
            .is_some()
        {
            return Err(WireError::new(
                WireErrorKind::DuplicateKey,
                "evaluation.captures",
            ));
        }
    }
    Ok(EvaluationContinuation {
        registers: EvaluationRegisterFile { values: registers },
        state: EvaluationState {
            validated_targets: decode_indices(input.validated_targets)?,
            invalid_registers: decode_indices(input.invalid_registers)?,
            captures,
            invalid_captures: decode_indices(input.invalid_captures)?,
            remaining_work: input.remaining_work,
        },
        cursor: EvaluationCursor {
            root_next: input.root_next,
            frames: input
                .frames
                .into_iter()
                .map(decode_frame)
                .collect::<Result<_, _>>()?,
            complete: input.complete,
        },
        failed: input.failed,
    })
}

fn encode_frame(frame: &EvaluationFrame) -> private::EvaluationFrame {
    let EvaluationFrame {
        path,
        next,
        iteration,
        group,
    } = frame;
    private::EvaluationFrame {
        path: path
            .iter()
            .map(
                |EvaluationBlockStep {
                     instruction,
                     branch,
                 }| private::EvaluationBlockStep {
                    instruction: *instruction,
                    branch: match branch {
                        EvaluationBranch::Then => 1,
                        EvaluationBranch::Else => 2,
                        EvaluationBranch::Iteration => 3,
                        EvaluationBranch::Simultaneous => 4,
                        EvaluationBranch::ZoneMoveThen => 5,
                    },
                },
            )
            .collect(),
        next: *next,
        iteration: iteration
            .as_ref()
            .map(
                |EvaluationIteration { item, values, next }| private::EvaluationIteration {
                    item: u32::from(*item),
                    values: values.iter().map(value::encode).collect(),
                    next: *next,
                },
            ),
        group: group.as_ref().map(group::encode),
    }
}

fn decode_frame(frame: private::EvaluationFrame) -> Result<EvaluationFrame, WireError> {
    bounded_frames(frame.path.len())?;
    let path = frame
        .path
        .into_iter()
        .map(|step| {
            Ok(EvaluationBlockStep {
                instruction: step.instruction,
                branch: match step.branch {
                    1 => EvaluationBranch::Then,
                    2 => EvaluationBranch::Else,
                    3 => EvaluationBranch::Iteration,
                    4 => EvaluationBranch::Simultaneous,
                    5 => EvaluationBranch::ZoneMoveThen,
                    _ => return Err(invalid()),
                },
            })
        })
        .collect::<Result<_, WireError>>()?;
    let iteration = frame
        .iteration
        .map(|iteration| {
            bounded_items(iteration.values.len())?;
            Ok(EvaluationIteration {
                item: index16(iteration.item)?,
                values: iteration
                    .values
                    .into_iter()
                    .map(value::decode)
                    .collect::<Result<_, _>>()?,
                next: iteration.next,
            })
        })
        .transpose()?;
    Ok(EvaluationFrame {
        path,
        next: frame.next,
        iteration,
        group: frame.group.map(group::decode).transpose()?,
    })
}

fn decode_indices(values: Vec<u32>) -> Result<BTreeSet<u16>, WireError> {
    bounded_registers(values.len())?;
    let mut result = BTreeSet::new();
    for value in values {
        if !result.insert(index16(value)?) {
            return Err(WireError::new(
                WireErrorKind::DuplicateKey,
                "evaluation.indices",
            ));
        }
    }
    Ok(result)
}

pub(super) fn index16(value: u32) -> Result<u16, WireError> {
    u16::try_from(value).map_err(|_| invalid())
}

pub(super) fn invalid() -> WireError {
    WireError::new(WireErrorKind::InvalidCursor, "evaluation")
}

fn bounded_registers(count: usize) -> Result<(), WireError> {
    if count > usize::from(u16::MAX) + 1 {
        Err(invalid())
    } else {
        Ok(())
    }
}

fn bounded_frames(count: usize) -> Result<(), WireError> {
    if count > vizier_rules::MAXIMUM_OPERATION_DEPTH {
        Err(invalid())
    } else {
        Ok(())
    }
}

pub(super) fn bounded_items(count: usize) -> Result<(), WireError> {
    if count > usize::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS) {
        Err(invalid())
    } else {
        Ok(())
    }
}
