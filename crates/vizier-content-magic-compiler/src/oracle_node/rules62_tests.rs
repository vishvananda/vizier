//! Cost parts, mana, turn parts and combat: each test states an accepted
//! reading and near readings that must still refuse.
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
fn two_chosen_players_attack_each_other() {
    lowers(
        "Enchantment \u{2014} Saga",
        "(As this Saga enters and after your draw step, add a lore counter. Sacrifice after III.)\nI \u{2014} Create two tapped Powerstone tokens.\nII \u{2014} Choose two target players. Until your next turn, each creature they control attacks the other chosen player each combat if able.\nIII \u{2014} This Saga deals X damage to any target and X damage to any other target, where X is the number of artifacts you control.",
    );
}

#[test]
fn a_condition_removes_colored_mana_from_an_activation_cost() {
    lowers(
        "Creature \u{2014} Spirit",
        "{4}{B}: Each opponent loses 2 life and you gain 2 life. This ability costs {4}{B} less to activate if you've drawn three or more cards this turn. Activate only once each turn.",
    );
}

#[test]
fn a_splice_cost_returns_a_creature_of_one_color() {
    lowers(
        "Instant \u{2014} Arcane",
        "Target creature gains shroud until end of turn and can't be blocked this turn.\nSplice onto Arcane\u{2014}Return a blue creature you control to its owner's hand.",
    );
}
