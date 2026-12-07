//! Normalize self references in the renderer comparison while preserving the payload.

pub(super) fn normalize(card_name: &str, line: &str) -> Option<String> {
    const CRAFTED_ABILITIES: &str = " has each activated ability of the exiled cards used to craft it. You may activate each of those abilities only once each turn.";
    if let Some(subject) = line.strip_suffix(CRAFTED_ABILITIES) {
        has_source_reference(card_name, subject).then_some(())?;
        return Some(format!("This permanent{CRAFTED_ABILITIES}"));
    }
    let (subject, suffix) = line.split_once(" enters tapped")?;
    has_source_reference(card_name, subject).then_some(())?;
    if suffix != "." {
        suffix
            .strip_prefix(" unless a player has ")?
            .strip_suffix(" or less life.")?
            .parse::<i64>()
            .ok()?;
    }
    Some(format!("This permanent enters tapped{suffix}"))
}

pub(crate) fn has_source_reference(card_name: &str, subject: &str) -> bool {
    (!card_name.is_empty()
        && (subject == card_name
            || card_name
                .split_once(", ")
                .is_some_and(|(short, _)| short == subject)))
        || matches!(
            subject
                .strip_prefix("this ")
                .or_else(|| subject.strip_prefix("This ")),
            Some(
                "creature"
                    | "artifact"
                    | "enchantment"
                    | "land"
                    | "planeswalker"
                    | "Aura"
                    | "permanent"
                    | "card"
                    | "token"
            )
        )
}

#[cfg(test)]
pub(super) fn assert_source_names_preserve_subject_and_payload() {
    let name = "Generic Crafted Relic";
    let normalize =
        |text: &str| super::normalize_oracle_for_card_comparison(text, &[], name).unwrap();
    assert_eq!(
        normalize("Generic Crafted Relic enters tapped."),
        normalize("This artifact enters tapped.")
    );
    assert_ne!(
        normalize("Foreign Relic enters tapped."),
        normalize("This artifact enters tapped.")
    );
    assert_ne!(
        normalize("Generic Crafted Relic enters tapped unless a player has 3 or less life."),
        normalize("This artifact enters tapped unless a player has 4 or less life.")
    );
    let body = " has each activated ability of the exiled cards used to craft it. You may activate each of those abilities only once each turn.";
    let expected = format!("This artifact{body}");
    assert_eq!(normalize(&format!("{name}{body}")), normalize(&expected));
    for changed in [
        format!("Foreign Relic{body}"),
        expected.replace("once", "twice"),
        expected.replace("exiled cards", "cards in your graveyard"),
    ] {
        assert_ne!(normalize(&changed), normalize(&expected), "{changed}");
    }
}
