//! Copies of paid objects and grants to sets that are fixed on the
//! battlefield.

use super::tests::audit;

fn accepted(type_line: &str, text: &str) {
    let audits = audit(type_line, text);
    assert!(
        !audits.is_empty()
            && audits
                .iter()
                .all(|ability| ability.lowered.is_some() && ability.refusals.is_empty()),
        "{text}: {audits:?}"
    );
}

#[test]
fn a_permanent_becomes_a_copy_of_the_sacrificed_creature() {
    accepted(
        "Creature — Shapeshifter",
        "{1}, Sacrifice another creature: This creature becomes a copy of the sacrificed creature, except it has this ability.",
    );
}

#[test]
fn a_granted_ability_reaches_the_creatures_that_were_chosen() {
    accepted(
        "Legendary Creature — Skunk Rogue",
        "Whenever this creature enters or attacks, for each opponent, put an odor counter on up to one target creature that player controls without an odor counter on it. Each of those creatures has \"At the beginning of your upkeep, you lose 2 life\" for as long as it has an odor counter on it.",
    );
}

#[test]
fn the_other_creature_of_a_block_takes_a_conditional_rule() {
    accepted(
        "Creature \u{2014} Fungus Wall",
        "Whenever this creature blocks a creature, put four fungus counters on that creature. The creature gains \"This creature doesn't untap during your untap step if it has a fungus counter on it\" and \"At the beginning of your upkeep, remove a fungus counter from this creature.\"",
    );
}

#[test]
fn a_card_returns_with_two_counter_kinds() {
    accepted(
        "Sorcery",
        "Return target permanent card from your graveyard to the battlefield with a hexproof counter and an indestructible counter on it.",
    );
}
