//! Hash only the new composition; existing token effects keep their tags.
use super::CanonicalHasher;
use crate::{EffectPrimitive, EffectSpec, ResolutionNumberExpression};
pub(super) fn hash(hash: &mut CanonicalHasher, effect: &EffectSpec) -> bool {
    let EffectSpec::Primitive(EffectPrimitive::TokenCreationWithSourceAttachment { token }) =
        effect
    else {
        return false;
    };
    hash.bytes(b"create-token-with-source-attached-v1");
    super::hash_token_spec(hash, &ResolutionNumberExpression::Constant(1), token);
    true
}
