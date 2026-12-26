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
fn x_counters_come_from_among_the_permanents_of_the_payer() {
    lowers(
        "Enchantment",
        "{B}, Remove X +1/+1 counters from among creatures you control: Target creature gets -X/-X until end of turn.",
    );
    // A removal of no stated kind also asks for each kind.
    refuses(
        "Enchantment",
        "{B}, Remove X counters from among creatures you control: Target creature gets -X/-X until end of turn.",
        NodeCapability::Engine("a counted cost of this object pool"),
    );
}
