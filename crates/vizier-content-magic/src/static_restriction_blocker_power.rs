use vizier_rules::{Operation, RestrictionKind};

use super::StaticRestriction;

pub(super) fn decode(operations: &[Operation]) -> Option<StaticRestriction> {
    let [
        Operation::ConstInt { out, value },
        Operation::EmitRestriction { kind, inputs },
        Operation::Return,
    ] = operations
    else {
        return None;
    };
    (*kind == RestrictionKind::CantBeBlockedByBlockerPowerAtMost && inputs.as_slice() == [*out])
        .then_some(StaticRestriction::CantBeBlockedByBlockerPowerAtMost {
            maximum_power: *value,
        })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use vizier_rules::Register;

    pub(crate) fn blocker_power_decode_requires_the_bound_threshold_operand() {
        let mut operations = vec![
            Operation::ConstInt {
                out: Register::new(0, vizier_rules::ValueType::Int),
                value: 2,
            },
            Operation::EmitRestriction {
                kind: RestrictionKind::CantBeBlockedByBlockerPowerAtMost,
                inputs: vec![Register::new(0, vizier_rules::ValueType::Int)],
            },
            Operation::Return,
        ];
        assert_eq!(
            decode(&operations),
            Some(StaticRestriction::CantBeBlockedByBlockerPowerAtMost { maximum_power: 2 })
        );
        operations[1] = Operation::EmitRestriction {
            kind: RestrictionKind::CantBeBlockedByBlockerPowerAtMost,
            inputs: vec![Register::new(1, vizier_rules::ValueType::Int)],
        };
        assert_eq!(decode(&operations), None);
        operations[1] = Operation::EmitRestriction {
            kind: RestrictionKind::CantBeBlockedByBlockerPowerAtLeast,
            inputs: vec![Register::new(0, vizier_rules::ValueType::Int)],
        };
        assert_eq!(decode(&operations), None);
    }
}
