use crate::{EffectSpec, ResourceSequenceKind};
use vizier_rules::Program;

pub(super) fn lower_effect(effect: &EffectSpec) -> Option<Program> {
    matches!(
        effect,
        EffectSpec::ResourceSequence(ResourceSequenceKind::EachPlayerMayPutPermanentFromHand)
    )
    .then(|| {
        crate::compiler_discard::lower_each_player_resource_sequence(
            ResourceSequenceKind::<u16>::EachPlayerMayPutPermanentFromHand,
        )
    })
}
