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

#[test]
fn a_cost_exiles_the_top_card_of_one_type_from_the_graveyard() {
    lowers(
        "Creature \u{2014} Atog",
        "Exile the top creature card of your graveyard: This creature gets +2/+2 until end of turn.",
    );
    // The top card with a quality other than one card type stays refused.
    refuses(
        "Creature \u{2014} Atog",
        "Exile the top black card of your graveyard: This creature gets +2/+2 until end of turn.",
        NodeCapability::Engine("an exile of the top cards of one kind from a graveyard"),
    );
}

#[test]
fn reinforce_x_puts_the_announced_number_of_counters() {
    lowers(
        "Instant",
        "Creatures you control get +2/+2 until end of turn.\nReinforce X\u{2014}{X}{W}{W} ({X}{W}{W}, Discard this card: Put X +1/+1 counters on target creature.)",
    );
}

#[test]
fn counters_leave_a_source_that_the_same_cost_exiles() {
    lowers(
        "Artifact",
        "{T}, Remove X time counters from this artifact and exile it: Return each nonland permanent card with mana value X from your graveyard to the battlefield. Activate only as a sorcery.",
    );
}
