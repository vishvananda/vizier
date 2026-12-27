//! Play permissions: each test states an accepted reading.
use super::tests::audit;

fn lowers(type_line: &str, text: &str) {
    let audits = audit(type_line, text);
    assert!(
        audits.iter().all(|audit| audit.lowered.is_some()),
        "{text}: {:?}",
        audits
            .iter()
            .flat_map(|audit| &audit.refusals)
            .collect::<Vec<_>>()
    );
}

#[test]
fn a_resolution_waives_the_mana_cost_of_a_cast_from_its_exile_record() {
    lowers(
        "Artifact",
        "{1}{W}, {T}: Until end of turn, you may cast a creature spell from among cards exiled with this artifact without paying its mana cost.",
    );
    lowers(
        "Enchantment",
        "When this enchantment enters, you become the monarch.\nAt the beginning of your upkeep, exile the top card of target opponent's library. You may play that card for as long as it remains exiled, and mana of any type can be spent to cast it. If you're the monarch, until end of turn, you may cast a spell from among cards exiled with this enchantment without paying its mana cost.",
    );
    // A permission of a permanent waives it too.
    lowers(
        "Legendary Enchantment",
        "At the beginning of your upkeep, exile the top card of your library face down. You may look at that card for as long as it remains exiled.\nOnce during each of your turns, you may play a land or cast a spell from among the cards exiled with this enchantment without paying its mana cost.",
    );
    // A cast from the library top can be priced in life.
    lowers(
        "Legendary Creature \u{2014} Spider Hero",
        "Whenever Node Probe attacks, until end of turn, you may look at the top card of your library any time and you may play cards from the top of your library. If you cast a spell this way, pay life equal to its mana value rather than pay its mana cost.",
    );
}
