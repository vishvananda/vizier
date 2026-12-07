//! Compare recognized self-entry conditions without retaining source spelling.

pub(super) fn normalize(card_name: &str, line: &str) -> Option<String> {
    let clause = line.strip_prefix("When ")?;
    let (subject, body) = clause
        .split_once(" enters the battlefield, ")
        .or_else(|| clause.split_once(" enters, "))?;
    super::self_abilities::has_source_reference(card_name, subject).then_some(())?;
    let mut cursor = crate::compiler_clause_parts::ClauseCursor::new(body);
    if !(cursor.take("if it was cast using web-slinging, ")
        || cursor.take("if they were cast using web-slinging, ")
        || cursor.take("if this creature was cast using web-slinging, "))
    {
        return None;
    }
    Some(format!(
        "When this permanent enters, if it was cast using web-slinging, {}",
        cursor.take_remaining()
    ))
}

#[cfg(test)]
pub(super) fn assert_self_reference_preserves_payload_and_condition() {
    let name = "Generic Hero, Many Creatures";
    let normalize =
        |text: &str| super::normalize_oracle_for_card_comparison(text, &[], name).unwrap();
    let tail = "you gain 3 life and create two 2/1 green Spider creature tokens with reach.";
    let rendered = format!("When this creature enters, if it was cast using web-slinging, {tail}");
    for subject in ["Generic Hero", name, "this creature", "this permanent"] {
        for pronoun in ["it was", "they were"] {
            let printed =
                format!("When {subject} enters, if {pronoun} cast using web-slinging, {tail}");
            assert_eq!(normalize(&printed), normalize(&rendered), "{printed}");
        }
    }
    for changed in [
        rendered.replace("gain 3", "gain 4"),
        rendered.replace("two 2/1", "three 2/1"),
        rendered.replace("with reach", "with flying"),
        rendered.replace("this creature enters", "another creature enters"),
        rendered.replace("this creature enters", "Foreign Hero enters"),
        rendered.replace("if it was cast using web-slinging, ", ""),
        rendered.replace("using web-slinging", "using sneak"),
    ] {
        assert_ne!(normalize(&changed), normalize(&rendered), "{changed}");
    }
}
