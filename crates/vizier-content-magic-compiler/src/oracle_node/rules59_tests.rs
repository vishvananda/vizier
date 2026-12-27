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
fn a_granted_cost_taps_or_exiles_the_object_that_grants_it() {
    lowers(
        "Artifact \u{2014} Equipment",
        "Equipped creature has \"{T}, Tap Node Probe: Draw a card.\"",
    );
    lowers(
        "Artifact \u{2014} Equipment",
        "Equipped creature has \"{T}, Exile this Equipment: Draw a card.\"",
    );
    // A payment as an ability resolves still finds no granting object.
    refuses(
        "Artifact \u{2014} Equipment",
        "Equipped creature has \"Whenever this creature deals combat damage to a player, you may sacrifice Node Probe. If you do, draw a card.\"",
        NodeCapability::Engine("a cost that names the object that granted the ability"),
    );
}
