//! Costs, payments, permissions and rule changes: each test states an accepted
//! reading and near readings that must still refuse.
use super::context::NodeCapability;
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

fn refuses(type_line: &str, text: &str, capability: NodeCapability) {
    let audits = audit(type_line, text);
    assert!(
        audits
            .iter()
            .flat_map(|audit| &audit.refusals)
            .any(|refusal| refusal.capability == capability),
        "{text}: {:?}",
        audits
            .iter()
            .flat_map(|audit| &audit.refusals)
            .collect::<Vec<_>>()
    );
}

#[test]
fn a_maximum_hand_size_may_be_a_number_of_the_game() {
    lowers(
        "Enchantment",
        "Your maximum hand size is equal to the number of hour counters on this enchantment.",
    );
    lowers(
        "Enchantment",
        "Your maximum hand size is equal to seven minus the number of card types among cards in your graveyard.",
    );
    // The engine computes only these two numbers.
    for text in [
        "Your maximum hand size is equal to the number of creatures you control.",
        "Your maximum hand size is equal to seven minus the number of card types among cards in all graveyards.",
        "Your maximum hand size is equal to seven minus the number of creature cards in your graveyard.",
    ] {
        refuses(
            "Enchantment",
            text,
            NodeCapability::Engine("no maximum hand size for this player or value"),
        );
    }
}

#[test]
fn an_offered_cast_keeps_its_mana_spending_term() {
    lowers(
        "Legendary Creature — Human Soldier Rogue",
        "When this creature enters, you may cast target instant or sorcery card from a graveyard, and mana of any type can be spent to cast that spell. If that spell would be put into a graveyard, exile it instead.",
    );
    let offer = vizier_rules::OfferTerms {
        terms: vizier_rules::PlayTerms {
            mana: vizier_rules::GrantMana::AnyType,
            graveyard: vizier_rules::SpellGraveyard::Exile,
            ..vizier_rules::PlayTerms::NORMAL
        },
        ..vizier_rules::OfferTerms::default()
    };
    assert_eq!(
        vizier_rules::OfferTerms::from_code(offer.code()),
        Some(offer)
    );
}

#[test]
fn a_time_and_a_count_of_casts_of_one_sentence_join() {
    lowers(
        "Enchantment",
        "You can cast spells only during your turn and you can cast no more than two spells each turn.\nYou may cast spells with mana value less than or equal to the number of lands you control without paying their mana costs.",
    );
}

#[test]
fn damage_that_costs_no_life_is_a_rule_of_one_player() {
    lowers(
        "Creature \u{2014} Archon",
        "As long as you're the monarch, damage doesn't cause you to lose life.",
    );
}
