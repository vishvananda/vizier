use vizier_rules::{Program, RestrictionKind};

pub(crate) fn static_attack_power_restriction_program(minimum_power: i64) -> Program {
    crate::compiler_effects::constant_restriction_program(
        vec![minimum_power],
        RestrictionKind::CantAttackIfDefenderControlsUntappedCreaturePowerAtLeast,
    )
}
