//! Equivalent layout and self-reference for two recognized entry replacements.

pub(super) fn normalize(text: &str) -> String {
    let mut lines = Vec::new();
    for line in text.lines() {
        if let Some((tapped, choice)) = crate::compiler_chosen_player::split_tapped_entry(line) {
            let Some(subject) = tapped.strip_suffix(" enters tapped.") else {
                lines.push(line.to_owned());
                continue;
            };
            lines.push(tapped.to_owned());
            lines.push(choice.replacen(
                "As it enters",
                &format!("As {} enters", subject.to_lowercase()),
                1,
            ));
            continue;
        }
        let normalized = lines.last().and_then(|previous: &String| {
            // Reuse the production grammar for both replacements. Arbitrary
            // nouns, events and payloads must remain distinct in evidence.
            let combined = format!("{previous} {line}");
            crate::compiler_chosen_player::split_tapped_entry(&combined)?;
            let subject = previous.strip_suffix(" enters tapped.")?;
            let mut cursor = crate::compiler_clause_parts::ClauseCursor::new(line);
            cursor.take("As ").then_some(())?;
            crate::compiler_clause_parts::take_source_reference(&mut cursor)?;
            Some(format!(
                "As {}{}",
                subject.to_lowercase(),
                cursor.take_remaining()
            ))
        });
        lines.push(normalized.unwrap_or_else(|| line.to_owned()));
    }
    lines.join("\n")
}

#[cfg(test)]
pub(super) fn assert_entry_layout_preserves_domains_and_order() {
    tests::assert_multitype_self_reference_normalizes();
    let normalize =
        |text| super::normalize_oracle_for_card_comparison(text, &[], "Generic Land").unwrap();
    let printed = "This land enters tapped. As it enters, choose a color other than red.";
    let rendered = "This land enters tapped.\nAs this land enters, choose a color other than red.";
    assert_eq!(normalize(printed), normalize(rendered));
    for changed in [
        "This land enters tapped. As it enters, choose a color.",
        "This land enters tapped. As it enters, choose a color other than blue.",
        "As this land enters, choose a color other than red.\nThis land enters tapped.",
        "This land enters tapped. As another land enters, choose a color other than red.",
        "This land enters tapped. As it leaves, choose a color other than red.",
    ] {
        assert_ne!(normalize(printed), normalize(changed), "{changed}");
    }
}

#[cfg(test)]
#[path = "oracle_comparison_entry_tests.rs"]
mod tests;
