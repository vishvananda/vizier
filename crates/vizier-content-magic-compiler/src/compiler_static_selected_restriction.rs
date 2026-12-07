use vizier_rules::{Operation, Register, RestrictionKind, ValueType};

pub(super) fn emit(kind: RestrictionKind) -> Operation {
    Operation::EmitRestriction {
        kind,
        inputs: Vec::new(),
    }
}

pub(super) fn append_blocker_power_at_least(
    minimum_power: i64,
    next_register: &mut u16,
    operations: &mut Vec<Operation>,
) {
    let minimum_power_register = Register::new(*next_register, ValueType::Int);
    *next_register += 1;
    operations.extend([
        Operation::ConstInt {
            out: minimum_power_register,
            value: minimum_power,
        },
        Operation::EmitRestriction {
            kind: RestrictionKind::CantBeBlockedByBlockerPowerAtLeast,
            inputs: vec![minimum_power_register],
        },
    ]);
}
