//! Separate linked entry/leave triggers (CR 607.2a), not an exile duration.
use crate::{AbilityAst, AbilityZone, EffectRecipient, EffectSpec, LinkedExileProcedureKind};
pub(crate) fn return_linked_target() -> AbilityAst {
    super::source_zone_change_effect_ast(
        Some(AbilityZone::Battlefield),
        None,
        EffectSpec::Primitive(crate::EffectPrimitive::ManageLinkedExile {
            recipient: EffectRecipient::Source,
            kind: LinkedExileProcedureKind::ReturnChampion,
        }),
    )
}

#[cfg(test)]
mod tests;

#[cfg(test)]
pub(crate) fn assert_support() {
    tests::linked_target_exile_compiles_renders_and_roundtrips();
}
