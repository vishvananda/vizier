use crate::ability_spec::spell_effects;
use crate::{AbilityAst, EffectSpec, ResourceSequenceKind};
use vizier_rules::Program;

pub(super) fn each_player_permanent_entry() -> (AbilityAst, &'static str, &'static str) {
    (
        spell_effects(
            Vec::new(),
            vec![EffectSpec::ResourceSequence(
                ResourceSequenceKind::EachPlayerMayPutPermanentFromHand,
            )],
            None,
        ),
        "spell.each_player_may_put_permanent_from_hand_until_none",
        "zone.each_player_may_put_permanent_from_hand",
    )
}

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
