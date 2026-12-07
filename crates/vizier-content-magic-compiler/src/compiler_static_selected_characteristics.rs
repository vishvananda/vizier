use crate::StaticPermanentEffect;
use vizier_rules::{ContributionKind, Operation, Register, ValueType};

pub(super) fn append(
    effect: &StaticPermanentEffect,
    next_register: &mut u16,
    operations: &mut Vec<Operation>,
) -> bool {
    match effect {
        StaticPermanentEffect::SetCardName(name) => {
            let hash = vizier_content_magic::semantic_descriptor_hash(
                vizier_rules::SemanticNamespace::CardName,
                name,
            );
            let registers = (0..4)
                .map(|offset| Register::new(*next_register + offset, ValueType::Int))
                .collect::<Vec<_>>();
            *next_register += 4;
            operations.extend(registers.iter().zip(hash.0.as_chunks::<8>().0).map(
                |(register, bytes)| Operation::ConstInt {
                    out: *register,
                    value: i64::from_le_bytes(*bytes),
                },
            ));
            operations.push(Operation::EmitContribution {
                kind: ContributionKind::SetCardName,
                inputs: registers,
            });
            true
        }
        _ => false,
    }
}
