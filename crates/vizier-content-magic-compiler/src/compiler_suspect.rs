//! Suspect's Oracle action and ordinary compositions, independent of card identity.
use crate::{EffectRecipient, EffectSpec};

/// An untargeted designation removal over a resolution-time selected set.
pub(crate) fn unsuspect_set(selector: crate::ObjectSetSelector) -> EffectSpec {
    EffectSpec::ForEachObjectSet {
        selector: crate::ability_spec::ObjectSetOperand::Region(Box::new(selector)),
        effect: Box::new(EffectSpec::Primitive(
            crate::EffectPrimitive::RemoveDesignation {
                designation: crate::ObjectDesignation::Suspected,
                recipient: EffectRecipient::Target,
            },
        )),
    }
}
