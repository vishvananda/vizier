//! Exact reconstruction proves that a payoff prefix has no hidden dependencies.
#![forbid(clippy::wildcard_enum_match_arm)]
use super::{PayoffKind, PayoffProgram, build};
use vizier_rules::{
    Operation, Program, VOTE_FIRST_COUNT_CAPTURE, VOTE_FIRST_VOTERS_CAPTURE, VoteDomain,
};

#[must_use]
pub fn decode(program: &Program) -> Option<PayoffProgram> {
    let Operation::ConstVoteDomain { value: domain, .. } = program.operations.get(1)? else {
        return None;
    };
    let VoteDomain::Named(names) = domain else {
        return None;
    };
    if names.len() != 2 || !domain.is_valid() {
        return None;
    }
    let Operation::LoadCapture { capture_tag, .. } = program.operations.get(3)? else {
        return None;
    };
    let Operation::ForEach { operations, .. } = program.operations.get(6)? else {
        return None;
    };
    let (kind, selection) = if *capture_tag == VOTE_FIRST_COUNT_CAPTURE {
        let Operation::If {
            then_operations, ..
        } = operations.get(1)?
        else {
            return None;
        };
        (PayoffKind::OpponentResources, then_operations)
    } else if *capture_tag == VOTE_FIRST_VOTERS_CAPTURE {
        (
            PayoffKind::VoterTurnsControl {
                exile_source: program.operations.len() == 11,
            },
            operations,
        )
    } else {
        return None;
    };
    let card_types = if let Some(Operation::ConstInt { value, .. }) = selection.get(3) {
        // The unfiltered control program's choice-count constant also occupies
        // position 3. Only a following Select makes this a type mask.
        if matches!(selection.get(4), Some(Operation::Select { .. })) {
            u8::try_from(*value).ok()?
        } else {
            0
        }
    } else {
        0
    };
    let spec = PayoffProgram {
        domain: domain.clone(),
        card_types,
        kind,
    };
    (build(&spec) == *program).then_some(spec)
}
