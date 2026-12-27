//! Costs, mana, turn parts and permissions: each test states an accepted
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
fn an_offered_cost_asks_energy_or_a_price_by_the_mana_value() {
    lowers(
        "Creature \u{2014} Elf",
        "You may pay eight {E} rather than pay the mana cost for permanent spells you cast.",
    );
    lowers(
        "Creature \u{2014} Human",
        "You may pay {X} rather than pay the mana cost for Samurai spells you cast, where X is that spell's mana value.",
    );
    lowers(
        "Creature \u{2014} Demon",
        "Once during each of your turns, you may cast an enchantment spell by paying life equal to its mana value rather than paying its mana cost.",
    );
    // No component pays by milling cards.
    refuses(
        "Enchantment",
        "You may mill three cards rather than pay the mana cost for creature spells you cast.",
        NodeCapability::Engine("component of an offered cost other than mana"),
    );
}

#[test]
fn a_cumulative_upkeep_draws_a_card_for_each_counter() {
    lowers(
        "Enchantment",
        "Cumulative upkeep\u{2014}Draw a card. (At the beginning of your upkeep, put an age counter on this permanent, then sacrifice it unless you pay its upkeep cost for each age counter on it.)",
    );
}
