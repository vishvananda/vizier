//! A player's temporary exception to one static ability's restrictions.
use super::{
    EffectKind, MagicState, ObjectReference, RuleQueryEffect, RuleQueryKind, RuleTag, RulesSource,
    TypedValue, duration_active,
};
use vizier_content_magic::AbilityDefId;
use vizier_core::{ObjectId, PlayerId};

pub(crate) const IGNORE_ATTACHED_RESTRICTIONS: RuleTag = RuleTag(116_007);

pub(crate) fn ignored(
    state: &MagicState,
    source: ObjectId,
    ability: AbilityDefId,
    player: Option<PlayerId>,
) -> bool {
    state.active_effects().any(|(_, effect)| {
        effect.controller == player
            && effect.source == RulesSource::Object(ObjectReference::Live(source))
            && effect.captured.as_slice() == [TypedValue::AbilityDefinition(ability)]
            && matches!(
                &effect.kind,
                EffectKind::Query(RuleQueryEffect {
                    kind: RuleQueryKind::Permission,
                    query: IGNORE_ATTACHED_RESTRICTIONS,
                    ..
                })
            )
            && duration_active(state, &effect.duration)
    })
}
