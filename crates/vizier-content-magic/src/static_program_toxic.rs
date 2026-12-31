//! Numeric toxic is an intrinsic static contribution, not a damage trigger.
use vizier_rules::{ContributionKind, Operation, Program, ProgramKind, ValueType};

use super::{StaticOperation, StaticProgramError};

pub(super) fn decode(program: &Program) -> Result<Option<StaticOperation>, StaticProgramError> {
    let [
        Operation::ConstInt { out, value },
        Operation::EmitContribution {
            kind: ContributionKind::Toxic,
            inputs,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return Ok(None);
    };
    if program.kind != ProgramKind::ContinuousContribution
        || !program.parameters.is_empty()
        || !program.captures.is_empty()
        || out.value_type != ValueType::Int
        || inputs.as_slice() != [*out]
    {
        return Err(StaticProgramError);
    }
    let amount = u32::try_from(*value).map_err(|_| StaticProgramError)?;
    Ok(Some(StaticOperation::Toxic { amount }))
}

impl crate::DefinitionCatalog {
    /// Numeric instances of toxic on one ability. Membership is independent
    /// of the sum used by the damage rule (702.164).
    pub fn toxic_values<'a>(
        &'a self,
        ability: &'a crate::AbilityDefinition,
    ) -> impl Iterator<Item = i64> + 'a {
        ability
            .programs
            .continuous
            .iter()
            .filter_map(|program| self.static_operations(*program).ok())
            .flatten()
            .filter_map(|operation| {
                if let StaticOperation::Toxic { amount } = operation {
                    Some(i64::from(*amount))
                } else {
                    None
                }
            })
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::collections::BTreeSet;
    use vizier_rules::{CONTINUATION_VERSION, IR_VERSION, Register};

    pub(crate) fn typed_toxic_decoder_rejects_invalid_operands_and_context() {
        let amount = Register::new(0, ValueType::Int);
        let mut program = Program {
            version: IR_VERSION,
            continuation_version: CONTINUATION_VERSION,
            kind: ProgramKind::ContinuousContribution,
            parameters: Vec::new(),
            captures: Vec::new(),
            required_capabilities: BTreeSet::new(),
            operations: vec![
                Operation::ConstInt {
                    out: amount,
                    value: 3,
                },
                Operation::EmitContribution {
                    kind: ContributionKind::Toxic,
                    inputs: vec![amount],
                },
                Operation::Return,
            ],
        };
        assert_eq!(
            decode(&program),
            Ok(Some(StaticOperation::Toxic { amount: 3 }))
        );
        program.kind = ProgramKind::Resolution;
        assert!(decode(&program).is_err());
        program.kind = ProgramKind::ContinuousContribution;
        program.parameters.push(amount);
        assert!(decode(&program).is_err());
        program.parameters.clear();
        for value in [-1, i64::from(u32::MAX) + 1] {
            program.operations[0] = Operation::ConstInt { out: amount, value };
            assert!(decode(&program).is_err());
        }
        program.operations[0] = Operation::ConstInt {
            out: amount,
            value: 3,
        };
        program.operations[1] = Operation::EmitContribution {
            kind: ContributionKind::Toxic,
            inputs: Vec::new(),
        };
        assert!(decode(&program).is_err());
    }
}
