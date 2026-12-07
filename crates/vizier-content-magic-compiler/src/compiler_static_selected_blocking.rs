use vizier_rules::{Operation, Register, RestrictionKind, ValueType};

use crate::StaticPermanentEffect;

pub(super) fn append_blocker_qualification(
    effect: &StaticPermanentEffect,
    next_register: &mut u16,
    operations: &mut Vec<Operation>,
) -> bool {
    let StaticPermanentEffect::RestrictBlockersByPermanentTypesOrColor {
        permanent_types,
        color,
    } = effect
    else {
        return false;
    };
    let permanent_types_register = Register::new(*next_register, ValueType::Int);
    let color_register = Register::new(*next_register + 1, ValueType::Int);
    *next_register += 2;
    operations.extend([
        Operation::ConstInt {
            out: permanent_types_register,
            value: super::permanent_type_mask(permanent_types),
        },
        Operation::ConstInt {
            out: color_register,
            value: i64::from(color.runtime_bit()),
        },
        Operation::EmitRestriction {
            kind: RestrictionKind::BlockableOnlyByPermanentTypesOrColor,
            inputs: vec![permanent_types_register, color_register],
        },
    ]);
    true
}

#[cfg(test)]
pub(crate) fn assert_selected_artifact_or_white_blocker_qualification_support() {
    let effect = StaticPermanentEffect::RestrictBlockersByPermanentTypesOrColor {
        permanent_types: vec![
            crate::PermanentType::Artifact,
            crate::PermanentType::Creature,
        ],
        color: crate::ManaColor::White,
    };
    let program = super::static_selected_permanent_effects_program(&[effect]);
    assert_eq!(
        crate::decode_static_operation(&program),
        Ok(
            crate::StaticOperation::BlockableOnlyByPermanentTypesOrColor {
                permanent_types: vec![
                    crate::PermanentType::Artifact,
                    crate::PermanentType::Creature,
                ],
                color: crate::ManaColor::White,
            }
        )
    );
}
