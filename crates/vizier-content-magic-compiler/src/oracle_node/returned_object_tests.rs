//! The one card that an instruction returns from exile is "it" for the
//! instructions and the delayed triggers that follow (rules 400.7j, 603.7c
//! and 608.2c).
use super::context::NodeCapability;
use super::tests::audit;

fn lowers(text: &str) {
    let audits = audit("Sorcery", text);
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
fn a_returned_card_is_named_by_later_instructions() {
    lowers("Exile target creature. Return it to the battlefield under your control. Tap it.");
    lowers(
        "Exile target creature. Return it to the battlefield under its owner's control. Exile it \
         at the beginning of the next end step.",
    );
    // Two returned cards are no one card.
    let audits = audit(
        "Sorcery",
        "Exile two target creatures. Return those cards to the battlefield under your control. \
         Tap it.",
    );
    assert!(
        audits
            .iter()
            .flat_map(|audit| &audit.refusals)
            .any(|refusal| refusal.capability
                == NodeCapability::Engine("one object of a group of targets"))
    );
}
