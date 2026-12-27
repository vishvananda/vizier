//! Another cost for a keyword that a static of the card states.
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

/// A crew cost that the Vehicle offers to pay with something else is a second
/// ability of the Vehicle (rule 702.122a).
#[test]
fn another_crew_cost_of_the_source_lowers() {
    lowers(
        "Artifact — Vehicle",
        "Flying, vigilance\nCrew 3\nYou may remove a loyalty counter from a planeswalker \
         you control rather than pay Node Probe's crew cost.",
    );
}

#[test]
fn another_echo_cost_stays_refused() {
    refuses(
        "Creature — Goblin",
        "You may pay {0} rather than pay the echo cost for permanents you control.",
        NodeCapability::Engine("no static offers an alternative to a keyword cost"),
    );
}

/// A share for each permanent type, and one for the land play.
#[test]
fn a_share_for_each_permanent_type_lowers() {
    lowers(
        "Creature — Elemental",
        "During each of your turns, you may play a land and cast a permanent spell of each \
         permanent type from your graveyard. (If a card has multiple permanent types, choose \
         one as you play it.)",
    );
}
