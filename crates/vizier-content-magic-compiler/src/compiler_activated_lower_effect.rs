pub(super) fn lower_effect(effect: &crate::EffectSpec) -> Option<vizier_rules::Program> {
    match effect {
        crate::EffectSpec::Meld(meld) => Some(crate::compiler_meld_program::resolution(
            meld.attacking,
            vizier_rules::ProgramKind::Resolution,
        )),
        crate::EffectSpec::Transform {
            recipient: crate::EffectRecipient::Source,
        } => Some(transform::lower_source()),
        crate::EffectSpec::ObjectValueChange {
            object: crate::EffectRecipient::AdditionalCostObject,
            player,
            value,
            proposal,
            divisor,
        } => crate::compiler_numeric::object_value_change(*player, *value, *proposal, *divisor),
        _ => None,
    }
}
