//! Tests of a set whose objects share a quality or have exactly the same one.

#[test]
fn a_static_bonus_reads_a_color_that_each_creature_has() {
    let audit = super::tests::audit(
        "Enchantment",
        "Nonartifact creatures get +2/+2 as long as they all share a color.",
    );
    assert!(audit.iter().all(|ability| ability.refusals.is_empty()));
}

#[test]
fn a_resolution_reads_two_targets_of_the_same_colors() {
    let audit = super::tests::audit(
        "Sorcery",
        "Destroy two target nonblack creatures unless either one is a color the other isn't. They can't be regenerated.",
    );
    assert!(audit.iter().all(|ability| ability.refusals.is_empty()));
}

#[test]
fn a_resolution_reads_two_cards_of_the_same_card_types() {
    let audit = super::tests::audit(
        "Enchantment",
        "At the beginning of your end step, create a 5/5 black Demon creature token with flying, then mill two cards. If two cards that share all their card types were milled this way, sacrifice this enchantment.",
    );
    assert!(audit.iter().all(|ability| ability.refusals.is_empty()));
}

#[test]
fn a_departed_source_still_names_the_tokens_that_it_made() {
    let audit = super::tests::audit(
        "Creature — Human Artificer",
        "When this creature leaves the battlefield, exile all tokens created with it at the beginning of the next end step.",
    );
    assert!(audit.iter().all(|ability| ability.refusals.is_empty()));
}

#[test]
fn a_step_and_departure_trigger_destroys_the_tokens_of_the_source() {
    let audit = super::tests::audit(
        "World Enchantment",
        "At the beginning of each end step and when this enchantment leaves the battlefield, destroy all tokens created with this enchantment. They can't be regenerated.",
    );
    assert!(audit.iter().all(|ability| ability.refusals.is_empty()));
}

#[test]
fn a_departed_source_is_read_as_it_was_attached() {
    let audit = super::tests::audit(
        "Enchantment Creature — Insect Monk",
        "Landfall — Whenever a land you control enters, you may pay {1}{G} if this permanent is attached to a creature you control. If you do, create a token that's a copy of that creature. If you didn't create a token this way, create a 1/1 green Insect creature token.",
    );
    assert!(audit.iter().all(|ability| ability.refusals.is_empty()));
}

#[test]
fn a_graveyard_named_through_every_zone_is_a_pile_of_a_choice() {
    let audit = super::tests::audit(
        "Legendary Enchantment",
        "Whenever you lose life, for each 1 life you lost, exile a permanent you control or a card from your hand or graveyard.",
    );
    assert!(audit.iter().all(|ability| ability.refusals.is_empty()));
}
