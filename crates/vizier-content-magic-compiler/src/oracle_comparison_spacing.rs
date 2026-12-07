//! Presentation whitespace after reminders are removed, retaining punctuation.

pub(super) fn prose_whitespace(text: &str) -> String {
    let mut output = String::new();
    for word in text.split_whitespace() {
        let punctuation = word
            .chars()
            .next()
            .is_some_and(|ch| matches!(ch, '.' | ',' | ';' | ':'));
        if !output.is_empty() && !punctuation {
            output.push(' ');
        }
        output.push_str(word);
    }
    output
}

#[cfg(test)]
pub(super) fn assert_reminder_gap_contract() {
    let normalize = |text| super::normalize_oracle_for_comparison(text, &[]).unwrap();
    let energy = "When this creature enters, you get {E}{E}{E}.";
    assert_eq!(
        normalize("When this creature enters, you get {E}{E}{E} (three energy counters)."),
        energy
    );
    assert_eq!(
        normalize("When this creature enters, you get {E}{E}{E} (three energy counters) ."),
        energy
    );
    assert_ne!(
        normalize("When this creature enters, you get {E}{E} (two energy counters)."),
        energy
    );
    assert_ne!(
        normalize("When this creature enters, you get {E}{E}{E};"),
        energy
    );
    assert_eq!(
        normalize("You gain 1 life (a reminder), then draw a card."),
        "You gain 1 life, then draw a card."
    );
    assert_eq!(
        normalize("You gain 1 life. (A reminder.) Draw a card."),
        "You gain 1 life. Draw a card."
    );
}
