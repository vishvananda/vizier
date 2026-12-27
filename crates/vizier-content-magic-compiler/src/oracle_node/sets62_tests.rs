//! Reductions that count something of the object that an ability targets.

#[test]
fn an_equip_reduction_reads_the_counters_of_its_target() {
    let audit = super::tests::audit(
        "Artifact — Equipment",
        "Equipped creature gets +2/+1.\nEquip {3}. This ability costs {1} less to activate for each +1/+1 counter on the creature it targets.",
    );
    assert!(audit.iter().all(|ability| ability.refusals.is_empty()));
}

#[test]
fn a_branch_deals_to_each_of_the_targets_of_a_division() {
    let audit = super::tests::audit(
        "Sorcery",
        "Node Probe deals 7 damage divided as you choose among one, two, or three targets. If at least seven red mana was spent to cast this spell, instead Node Probe deals 7 damage to each of those permanents and/or players.",
    );
    assert!(audit.iter().all(|ability| ability.refusals.is_empty()));
}

#[test]
fn an_otherwise_change_of_the_host_reads_the_negated_test_of_the_host() {
    let audit = super::tests::audit(
        "Artifact — Equipment",
        "When this Equipment enters, attach it to target creature you control.\nEquipped creature gets +1/+1. If it's a Warrior, it gets +2/+1 instead.\nEquip {2}",
    );
    assert!(audit.iter().all(|ability| ability.refusals.is_empty()));
}

#[test]
fn a_trigger_on_a_loyalty_activation_copies_that_ability() {
    let audit = super::tests::audit(
        "Artifact",
        "Whenever you activate a loyalty ability of a Chandra planeswalker, you may pay {1}. If you do, copy that ability. You may choose new targets for the copy.",
    );
    assert!(audit.iter().all(|ability| ability.refusals.is_empty()));
}
