fn hash_pump(hash: &mut CanonicalHasher, effect: &crate::EffectSpec) {
    let crate::EffectSpec::Pump {
        power,
        toughness,
        recipient,
    } = effect
    else {
        unreachable!("pump effect")
    };
    hash.tag(6);
    hash_number(hash, Some(power));
    hash_number(hash, Some(toughness));
    hash_effect_recipient(hash, *recipient);
}

fn hash_card_type_change_effect(
    hash: &mut CanonicalHasher,
    recipient: crate::EffectRecipient,
    card_types: &[crate::PermanentType],
    subtype: Option<&str>,
    type_change: crate::CardTypeChangeMode,
) {
    hash.tag(EFFECT_CHANGE_CARD_TYPES);
    hash_effect_recipient(hash, recipient);
    hash_permanent_types(hash, card_types);
    if let Some(subtype) = subtype {
        hash.tag(1);
        hash.bytes(subtype.as_bytes());
    } else {
        hash.tag(0);
    }
    hash.i64(type_change.runtime_tag());
}

fn hash_tap_state_choice(hash: &mut CanonicalHasher, recipient: crate::EffectRecipient) {
    hash.tag(46);
    hash_effect_recipient(hash, recipient);
}
