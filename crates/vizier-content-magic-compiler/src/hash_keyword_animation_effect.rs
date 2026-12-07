pub(super) fn hash_keyword_animation_effect(
    hash: &mut CanonicalHasher,
    effect: &crate::EffectSpec,
) -> bool {
    use crate::EffectSpec;
    match effect {
        EffectSpec::GrantKeyword { keyword, recipient } => {
            super::hash_keyword(hash, 7, *keyword, Some(*recipient));
        }
        EffectSpec::RemoveKeywordFromAttachedWhileSource { keyword } => {
            super::hash_keyword(hash, 76, *keyword, None);
        }
        EffectSpec::RemoveKeyword { keyword, recipient } => {
            super::hash_keyword(
                hash,
                crate::semantic_tag::continuous::EFFECT_REMOVE_TARGET_KEYWORD,
                *keyword,
                Some(*recipient),
            );
        }
        EffectSpec::ChangeCardTypes {
            recipient,
            card_types,
            subtype,
            type_change,
        } => super::hash_card_type_change_effect(
            hash,
            *recipient,
            card_types,
            subtype.as_deref(),
            *type_change,
        ),
        EffectSpec::ModifySupertype {
            supertype,
            recipient,
            add,
        } => {
            crate::semantic_tag::hash_extended_tag(
                hash,
                crate::semantic_tag::continuous::EFFECT_CHANGE_SUPERTYPE,
            );
            super::hash_effect_recipient(hash, *recipient);
            hash.i64(supertype.runtime_tag());
            hash.bool(*add);
        }
        _ => return false,
    }
    true
}

