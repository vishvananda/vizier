//! Cost parts and payments, on printed card texts.
use crate::gather::Gather as _;
use crate::oracle_node::tests::audit;

fn refusals(type_line: &str, text: &str) -> Vec<String> {
    audit(type_line, text)
        .iter()
        .flat_map(|row| row.refusals.iter().map(|refusal| format!("{refusal:?}")))
        .gather()
}

fn lowers(cases: &[(&str, &str)]) {
    for (type_line, text) in cases {
        assert_eq!(refusals(type_line, text), Vec::<String>::new(), "{text}");
    }
}

fn refuses(type_line: &str, text: &str, gap: &str) {
    let refused = refusals(type_line, text);
    assert!(
        refused.iter().any(|refusal| refusal.contains(gap)),
        "{text}: {refused:?}"
    );
}

#[test]
fn a_discarded_card_is_described_by_the_object_predicate() {
    lowers(&[
        (
            "Creature — Elf Assassin",
            "{T}, Discard an Elf card: Target creature gets -X/-X until end of turn, where X is the number of Elves you control.",
        ),
        (
            "Creature — Spirit",
            "Discard a historic card: This creature gains indestructible until end of turn.",
        ),
        (
            "Enchantment",
            "{1}, {T}, Discard a legendary card: Draw a card.",
        ),
    ]);
}

#[test]
fn a_fixed_number_of_counters_leaves_chosen_permanents() {
    lowers(&[
        (
            "Creature — Minotaur Berserker",
            "{T}, Remove a +1/+1 counter from a creature you control: This creature deals 2 damage to any target.",
        ),
        (
            "Creature — Human Mutant",
            "{1}, Remove two +1/+1 counters from among creatures you control: Draw a card.",
        ),
    ]);
}

#[test]
fn an_announced_number_of_chosen_counters_is_not_a_fixed_number() {
    refuses(
        "Enchantment",
        "{B}, Remove X +1/+1 counters from among creatures you control: Target creature gets -X/-X until end of turn.",
        "a counter removal amount that the payer divides or bounds",
    );
}

#[test]
fn several_other_permanents_exclude_the_source() {
    lowers(&[(
        "Creature — Demon",
        "{2}{B}, Sacrifice two other creatures: Destroy target creature.",
    )]);
}

#[test]
fn two_object_costs_over_different_pools_lower_together() {
    lowers(&[(
        "Legendary Creature — Human Shaman",
        "Grandeur — Discard another card named Node Probe, Sacrifice two Mountains: Node Probe deals 4 damage to any target.",
    )]);
}

#[test]
fn one_hybrid_symbol_states_two_mana_alternatives() {
    lowers(&[
        ("Creature — Ooze", "Cumulative upkeep {G} or {W}"),
        ("Creature — Ooze", "Cumulative upkeep {U} or {B}"),
        (
            "Artifact — Equipment",
            "Equipped creature gets +1/+0.\nEquip {2} or {B}",
        ),
        (
            "Artifact Creature — Skeleton",
            "{3}, {T} or {U}, {T}: Regenerate target Skeleton.",
        ),
    ]);
}

#[test]
fn the_chosen_object_states_the_paid_alternative() {
    for text in [
        "As an additional cost to cast this spell, discard a card or pay 3 life.\nDestroy target creature or planeswalker.",
        "As an additional cost to cast this spell, sacrifice an artifact or creature or discard a card.\nDestroy target creature.",
        "As an additional cost to cast this spell, sacrifice a legendary creature or pay {2}.\nCounter target spell.",
    ] {
        lowers(&[("Instant", text)]);
    }
    // Two alternatives that take no object leave nothing to choose with.
    refuses(
        "Creature — Skeleton",
        "{3}, {T} or {U}{U}, {T}: Regenerate this creature.",
        "two costs in one alternative of a choice",
    );
    // A removed counter needs a counter choice.
    refuses(
        "Instant",
        "As an additional cost to cast this spell, pay 3 life or remove three counters from among creatures you control.\nDestroy target creature.",
        "a cost alternative that no alternative kind states",
    );
}

#[test]
fn a_reveal_takes_a_card_from_hand_or_the_mana() {
    lowers(&[(
        "Creature — Human Pirate",
        "As an additional cost to cast this spell, reveal a Pirate card from your hand or pay {2}.",
    )]);
}

#[test]
fn the_payer_chooses_an_offered_x_and_the_consequence_reads_it() {
    lowers(&[
        (
            "Enchantment",
            "Whenever a creature you control dies, you may pay {X}. If you do, you gain X life.",
        ),
        // One payment of {R} and of any amount more, which is X.
        (
            "Creature — Dragon",
            "Whenever this creature attacks, you may pay {X}{R}. If you do, this creature deals X damage to any target.",
        ),
        // Beside an announced target the payment stands where it is.
        (
            "Creature — Devil",
            "When this creature enters, you may pay {X}. If you do, target creature gets +X/+0 until end of turn.",
        ),
    ]);
    // {X}{X} spends twice the value of X.
    refuses(
        "Creature — Elf",
        "At the beginning of combat on your turn, you may pay {X}{X}. If you do, you gain X life.",
        "offered X that is paid more than once",
    );
}
