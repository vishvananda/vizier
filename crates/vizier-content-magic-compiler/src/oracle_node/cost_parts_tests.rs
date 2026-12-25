//! Costs paid while an ability resolves, part by part (CR 118.12).
use crate::gather::Gather as _;
use crate::oracle_node::tests::audit;

fn refusals(type_line: &str, text: &str) -> Vec<String> {
    audit(type_line, text)
        .iter()
        .flat_map(|row| row.refusals.iter().map(|refusal| format!("{refusal:?}")))
        .gather()
}

fn accepted(cards: &[(&str, &str)]) {
    for (type_line, text) in cards {
        assert_eq!(refusals(type_line, text), Vec::<String>::new(), "{text}");
    }
}

#[test]
fn life_and_energy_are_paid_in_the_resolving_program() {
    accepted(&[
        (
            "Artifact Creature — Human Wizard",
            "{T}: Tap target creature unless its controller pays 2 life.",
        ),
        (
            "Sorcery",
            "Choose target artifact or creature. You get {E}{E}{E}{E} (four energy counters), then you may pay an amount of {E} equal to that permanent's mana value. If you do, gain control of it.",
        ),
    ]);
}

#[test]
fn each_part_of_a_list_is_tested_and_paid() {
    accepted(&[(
        "Legendary Creature — Zombie Noble",
        "When Node Probe enters, sacrifice him unless you sacrifice three creatures, pay 3 life, and have target opponent draw three cards.",
    )]);
}

#[test]
fn an_instruction_of_a_cost_says_whether_it_is_possible() {
    accepted(&[
        (
            "Creature — Human Cleric",
            "At the beginning of your upkeep, you may reveal a Dinosaur card from your hand. If you do, you gain 2 life.",
        ),
        (
            "Legendary Creature — Demon",
            "Landfall — Whenever a land you control enters, you may have target player lose 3 life. If you do, put three +1/+1 counters on Node Probe.",
        ),
        (
            "Creature — Elemental",
            "{W}, {T}: Remove a -1/-1 counter from target creature. If you do, you gain 2 life.",
        ),
    ]);
}

/// "If a creature is destroyed this way" and "if it regenerates this way"
/// read what happened, not what the player chose.
#[test]
fn an_instruction_without_a_possibility_test_is_named() {
    for (type_line, text, gap) in [
        (
            "Artifact Creature — Construct",
            "When this creature enters, you may destroy another target creature. If a creature is destroyed this way, you gain life equal to its toughness.",
            "no record of the performed amount",
        ),
        (
            "Instant",
            "Regenerate target creature. You gain control of that creature if it regenerates this way.",
            "payment possibility",
        ),
    ] {
        let found = refusals(type_line, text);
        assert!(
            found.iter().any(|refusal| refusal.contains(gap)),
            "{text}: {found:?}"
        );
    }
}
