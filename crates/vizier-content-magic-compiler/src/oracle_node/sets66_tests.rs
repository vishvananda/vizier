//! Tests of operands and filters: the Ring-bearer, and the numbers of a card
//! that an instruction selects from a hidden zone.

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

#[test]
fn a_payment_moves_a_creature_card_by_its_power_and_toughness() {
    assert!(lowers(
        "Enchantment",
        "{1}{R}: You may put a creature card with total power and toughness 5 or less from your \
         hand onto the battlefield. That creature gains haste. At the beginning of the next end \
         step, sacrifice that creature.",
    ));
}

#[test]
fn an_entry_counter_rule_reads_the_type_that_its_source_chose() {
    assert!(lowers(
        "Artifact Creature — Shapeshifter",
        "As this creature enters, choose a creature type.\n\
         Each other creature you control of the chosen type enters with an additional +1/+1 counter \
         on it.",
    ));
}

#[test]
fn a_subtype_test_of_the_source_can_gate_counters() {
    assert!(lowers(
        "Creature — Human",
        "{3}: If this creature is a Spirit, put five +1/+1 counters on it.",
    ));
}
