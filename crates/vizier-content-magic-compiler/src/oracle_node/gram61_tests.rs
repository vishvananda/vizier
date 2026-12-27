//! Casualty that a rule gives to spells, and the rule for the first spell of
//! a turn: each test states an accepted reading and a near reading that must
//! still refuse.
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
fn the_first_spell_of_a_turn_can_get_casualty() {
    lowers(
        "Creature \u{2014} Vampire",
        "The first instant or sorcery spell you cast each turn has casualty 2.",
    );
    lowers(
        "Enchantment",
        "The first spell you cast from exile each turn has cascade.",
    );
    // A recorded cast names no owner of the graveyard that it left.
    refuses(
        "Enchantment",
        "The first spell you cast from your graveyard each turn has cascade.",
        NodeCapability::Engine("no granted spell ability for one spell by its ordinal"),
    );
}

#[test]
fn radiation_can_give_life_to_its_controller() {
    lowers(
        "Creature \u{2014} Mutant",
        "You gain life rather than lose life from radiation.",
    );
}

#[test]
fn a_timed_permission_reads_the_cards_that_have_a_counter() {
    lowers(
        "Creature",
        "Whenever this creature attacks, you may play a card from exile with a discovery counter on it this turn.",
    );
}
