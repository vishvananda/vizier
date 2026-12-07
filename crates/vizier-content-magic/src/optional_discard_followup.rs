//! Optional acceptance composes around the canonical conditional discard/draw program.
use vizier_rules::{
    DecisionKind, Operation, Program, ProgramKind, Register, SelectorKind, ValueType,
};

#[must_use]
pub fn program(count: u16, kind: ProgramKind) -> Option<Program> {
    let mut program = crate::discard_followup_program(count, kind)?;
    let player = program.parameters[0];
    let options = Register::new(5, ValueType::DecisionOptionSet);
    let answer = Register::new(6, ValueType::Bool);
    let Operation::If {
        then_operations, ..
    } = program.operations.get_mut(3)?
    else {
        return None;
    };
    let accepted = std::mem::take(then_operations);
    *then_operations = vec![
        Operation::Select {
            out: options,
            selector: SelectorKind::BooleanOptions,
            inputs: Vec::new(),
            maximum: 2,
        },
        Operation::Choose {
            out: answer,
            player,
            options,
            kind: DecisionKind::Boolean,
            continuation_slot: 1,
            maximum: 1,
        },
        Operation::If {
            condition: answer,
            then_operations: accepted,
            else_operations: Vec::new(),
        },
    ];
    Some(program)
}

#[must_use]
pub fn decode(candidate: &Program) -> Option<u16> {
    let Operation::If {
        then_operations, ..
    } = candidate.operations.get(3)?
    else {
        return None;
    };
    let Operation::If {
        then_operations, ..
    } = then_operations.get(2)?
    else {
        return None;
    };
    let Operation::ConstInt { value, .. } = then_operations.get(1)? else {
        return None;
    };
    let count = u16::try_from(*value).ok()?;
    (program(count, candidate.kind).as_ref() == Some(candidate)).then_some(count)
}

#[cfg(test)]
pub(crate) mod tests {
    pub(crate) fn optional_program_preserves_discard_guard_and_refuses_mutations() {
        for kind in [
            vizier_rules::ProgramKind::Resolution,
            vizier_rules::ProgramKind::TriggerResolution,
        ] {
            for count in [1, 2, 7] {
                let program = super::program(count, kind).unwrap();
                assert_eq!(super::decode(&program), Some(count));
                let mut mutant = program.clone();
                mutant.operations.remove(1);
                assert_eq!(super::decode(&mutant), None);
                assert_eq!(crate::decode_discard_followup(&program), None);
            }
        }
        assert!(super::program(0, vizier_rules::ProgramKind::Resolution).is_none());
    }
}
