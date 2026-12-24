use crate::{EffectSpec, TargetSpec};
use vizier_rules::Program;

pub(super) fn lower_attachment(spec: &crate::AbilitySpec) -> Option<Program> {
    match spec.effects.as_slice() {
        [EffectSpec::AttachSourceToTarget { optional: false }] => Some(lower_effect()),
        [EffectSpec::Primitive(crate::EffectPrimitive::DetachSource)] => {
            Some(crate::compiler_reconfigure::lower_detach())
        }
        _ => None,
    }
}

pub(super) fn lower_effect() -> Program {
    crate::oracle_node::attachment::attach_program()
}

/// The target of Equip must be a creature controlled by the ability's source controller.
#[must_use]
pub fn equip_target_spec() -> TargetSpec {
    crate::oracle_node::attachment::equip_target()
}
