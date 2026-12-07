use vizier_rules::{ContributionKind, Operation, Register, ValueType};

use crate::StaticPermanentEffect;

pub(super) fn append(
    effect: &StaticPermanentEffect,
    next_register: &mut u16,
    operations: &mut Vec<Operation>,
) -> bool {
    let (kind, value) = match effect {
        StaticPermanentEffect::GrantSupertype(supertype) => {
            (ContributionKind::GrantSupertype, supertype.runtime_tag())
        }
        StaticPermanentEffect::RemoveSupertype(supertype) => {
            (ContributionKind::RemoveSupertype, supertype.runtime_tag())
        }
        _ => return false,
    };
    let register = Register::new(*next_register, ValueType::Int);
    *next_register += 1;
    operations.extend([
        Operation::ConstInt {
            out: register,
            value,
        },
        Operation::EmitContribution {
            kind,
            inputs: vec![register],
        },
    ]);
    true
}
