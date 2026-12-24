//! CR 701.65: Airbend triggers share the same typed resolution action.
use crate::EffectSpec;
#[path = "compiler_airbend_lower.rs"]
mod lowering;
pub(super) use lowering::lower;
#[cfg(feature = "oracle-grammar")]
pub(crate) use lowering::program;

pub(super) fn hash_effect(hash: &mut vizier_core::CanonicalHasher, effect: &EffectSpec) -> bool {
    let EffectSpec::Airbend { optional } = effect else {
        return false;
    };
    hash.bytes(b"airbend-v1");
    hash.bool(*optional);
    true
}
