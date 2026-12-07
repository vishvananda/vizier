fn static_damage_recipient_matches(
    recipient: &DamageRecipient,
    objects: &BTreeSet<ObjectId>,
    player: Option<PlayerId>,
    matches_all: bool,
) -> bool {
    if matches_all {
        return matches!(recipient, DamageRecipient::Object { amount, .. } | DamageRecipient::Player { amount, .. }
            if *amount > CheckedI64::ZERO);
    }
    matches!(recipient, DamageRecipient::Object { object, amount }
        if *amount > CheckedI64::ZERO && objects.contains(object))
        || matches!(recipient, DamageRecipient::Player { player: target, amount, .. }
            if *amount > CheckedI64::ZERO && Some(*target) == player)
}

