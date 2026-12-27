//! Tests of facts that are read of an object that left.

#[test]
fn a_departed_source_reads_what_was_attached_to_it() {
    for (types, text) in [
        (
            "Legendary Creature — Human Samurai",
            "Whenever this creature attacks, if it's equipped, choose one —\n• This creature deals damage equal to the greatest mana value among Equipment attached to it to any target.\n• You may cast an instant or sorcery spell from your hand with mana value less than or equal to the greatest mana value among Equipment attached to this creature without paying its mana cost.",
        ),
        (
            "Creature — Fox Monk",
            "At the beginning of the end step, if this creature is enchanted by two or more Auras, destroy it.",
        ),
    ] {
        let audit = super::tests::audit(types, text);
        assert!(audit.iter().all(|ability| ability.refusals.is_empty()));
    }
}

/// The host of the source is another object than the source. No reader gives
/// what that host had attached as it left.
#[test]
fn the_attachments_of_a_departed_host_are_refused() {
    let audit = super::tests::audit(
        "Artifact — Equipment",
        "Sacrifice this Equipment: Destroy all Auras attached to enchanted creature.",
    );
    assert!(audit.iter().any(|ability| !ability.refusals.is_empty()));
}

#[test]
fn a_scheduled_sacrifice_keeps_the_host_of_a_sacrificed_equipment() {
    let audit = super::tests::audit(
        "Artifact — Equipment",
        "Sacrifice this Equipment: Equipped creature can't be blocked this turn. Sacrifice it at the beginning of the next end step.",
    );
    assert!(audit.iter().all(|ability| ability.refusals.is_empty()));
}

#[test]
fn a_departed_source_knows_that_it_was_the_ring_bearer() {
    let audit = super::tests::audit(
        "Legendary Creature — Halfling Scout",
        "Whenever this creature attacks, draw a card if this creature is your Ring-bearer.",
    );
    assert!(audit.iter().all(|ability| ability.refusals.is_empty()));
}

#[test]
fn a_departed_creature_knows_the_player_that_it_attacked() {
    let audit = super::tests::audit(
        "Legendary Creature — Inkling Bird",
        "Whenever this creature enters or attacks, create a white Aura enchantment token named \
         Contract attached to target creature an opponent controls. The token has enchant \
         creature and \"Whenever enchanted creature attacks, it gets +2/+0 until end of turn if \
         it's attacking one of your opponents. Otherwise, its controller loses 2 life.\"",
    );
    assert!(audit.iter().all(|ability| ability.refusals.is_empty()));
}

#[test]
fn a_departed_creature_knows_that_it_was_goaded() {
    let audit = super::tests::audit(
        "Legendary Creature — Elf Shaman",
        "Whenever a goaded attacking or blocking creature dies, you create a Treasure token.",
    );
    assert!(audit.iter().all(|ability| ability.refusals.is_empty()));
}

#[test]
fn a_block_trigger_keeps_the_described_creature_of_its_pair() {
    let audit = super::tests::audit(
        "Creature — Ooze",
        "Whenever this creature blocks or becomes blocked by an equipped creature, destroy all \
         Equipment attached to that creature at end of combat.",
    );
    assert!(audit.iter().all(|ability| ability.refusals.is_empty()));
}

#[test]
fn a_token_counts_the_graveyard_of_its_controller() {
    let audit = super::tests::audit(
        "Sorcery",
        "Each player creates a green Elephant creature token. Those creatures have \"This token's \
         power and toughness are each equal to the number of creature cards in its controller's \
         graveyard.\"",
    );
    assert!(audit.iter().all(|ability| ability.refusals.is_empty()));
}

#[test]
fn each_creature_counts_its_own_colors() {
    let audit = super::tests::audit(
        "Creature — Human",
        "Each other multicolored creature you control gets +1/+1 for each of its colors.",
    );
    assert!(audit.iter().all(|ability| ability.refusals.is_empty()));
}

#[test]
fn power_and_toughness_of_an_exiled_card_are_two_changes() {
    let audit = super::tests::audit(
        "Creature — Horror",
        "Imprint — When this creature enters, you may exile target nontoken creature.\nThis \
         creature gets +X/+Y, where X is the exiled creature card's power and Y is its toughness.",
    );
    assert!(audit.iter().all(|ability| ability.refusals.is_empty()));
}
