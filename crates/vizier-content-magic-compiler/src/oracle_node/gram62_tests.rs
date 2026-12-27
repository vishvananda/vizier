//! An exchange of control that a payment states, and a trigger that resolves
//! although its target is illegal.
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
fn an_exchange_can_be_tested_and_can_resolve_with_an_illegal_target() {
    lowers(
        "Creature \u{2014} Drake",
        "When this creature enters, exchange control of this creature and up to one target \
         creature an opponent controls. If you don't or can't make an exchange, sacrifice this \
         creature. This ability still resolves if its target becomes illegal.",
    );
    // An optional exchange is a decision that no payment of this form asks.
    refuses(
        "Creature \u{2014} Drake",
        "When this creature enters, you may exchange control of this creature and target \
         creature an opponent controls. If you don't, sacrifice this creature.",
        NodeCapability::Engine("no receipt of whether control was exchanged"),
    );
}
