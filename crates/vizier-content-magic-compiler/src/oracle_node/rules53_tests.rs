//! Costs, payments, mana and permissions: each test states an accepted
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
fn a_mana_ability_reads_the_number_of_counters_it_removes() {
    lowers(
        "Land",
        "{1}, Remove X storage counters from this land: Add X mana in any combination of {W} and/or {U}.",
    );
    lowers(
        "Creature \u{2014} Tyranid",
        "{T}, Remove X +1/+1 counters from this creature: Add X mana of any one color.",
    );
    // Without a tap or a mana cost, a payment could use the source again
    // and again.
    refuses(
        "Land",
        "Remove X storage counters from this land: Add X mana of any one color.",
        NodeCapability::Engine("counted mana beside this activation cost"),
    );
    // The payment holds no X that the mana cost announces.
    refuses(
        "Artifact",
        "{X}, {T}: Add X mana in any combination of colors.",
        NodeCapability::Engine("mana amount from a value that a payment does not give"),
    );
}

#[test]
fn a_mana_ability_creates_a_watcher_of_later_casts() {
    lowers(
        "Artifact",
        "{T}: Add {U}. When you next cast an instant or sorcery spell this turn, copy that spell. You may choose new targets for the copy.",
    );
    // A watcher of another event could miss what the cost of the ability
    // did.
    refuses(
        "Land",
        "{T}: Add {G}. Whenever a creature dies this turn, draw a card.",
        NodeCapability::Engine("created trigger after a state change"),
    );
}
