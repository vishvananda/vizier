//! Tests of operands and filters.

fn lowers(type_line: &str, text: &str) -> bool {
    super::tests::audit(type_line, text)
        .iter()
        .all(|ability| ability.refusals.is_empty())
}

#[test]
fn the_ring_bearer_is_a_value_and_a_counter_recipient() {
    assert!(lowers(
        "Sorcery",
        "The Ring tempts you, then each player mills cards equal to your Ring-bearer's power.",
    ));
    assert!(lowers(
        "Sorcery",
        "The Ring tempts you, then you put a +1/+1 counter on your Ring-bearer.",
    ));
}
