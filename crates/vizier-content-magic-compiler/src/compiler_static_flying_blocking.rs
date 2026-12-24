use vizier_rules::{Program, RestrictionKind};

pub(crate) fn program() -> Program {
    crate::compiler_effects::constant_restriction_program(
        Vec::new(),
        RestrictionKind::MustBeBlockedByAllFlying,
    )
}
