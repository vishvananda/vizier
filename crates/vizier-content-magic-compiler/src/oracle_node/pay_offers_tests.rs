//! The costs that a resolving effect or a cast offers, on printed text.
use crate::gather::Gather as _;
use crate::oracle_node::tests::audit;

fn refusals(type_line: &str, text: &str) -> Vec<String> {
    audit(type_line, text)
        .iter()
        .flat_map(|row| row.refusals.iter().map(|refusal| format!("{refusal:?}")))
        .gather()
}

fn accepted(cases: &[(&str, &str)]) {
    for (type_line, text) in cases {
        assert_eq!(refusals(type_line, text), Vec::<String>::new(), "{text}");
    }
}

fn refused(cases: &[(&str, &str)]) {
    for (type_line, text) in cases {
        assert!(!refusals(type_line, text).is_empty(), "{text}");
    }
}

#[test]
fn a_payment_computes_the_generic_mana_that_it_repeats() {
    accepted(&[
        (
            "Creature — Beast",
            "When this creature enters, sacrifice it unless you pay {1} for each card in your hand.",
        ),
        (
            "Creature — Spirit",
            "At the beginning of your upkeep, sacrifice this creature unless you pay {1} for each other creature you control.",
        ),
        // The count includes the counter that the same ability puts on.
        (
            "Creature — Illusion",
            "At the beginning of your upkeep, put a +1/+1 counter on this creature, then sacrifice this creature unless you pay {1} for each +1/+1 counter on it.",
        ),
        // The granted ability pays the printed cost of the creature that has
        // it (rule 118.7).
        (
            "Enchantment — Aura",
            "Enchant creature\nEnchanted creature has \"At the beginning of your upkeep, sacrifice this creature unless you pay its mana cost.\"",
        ),
    ]);
    refused(&[
        // Only generic mana is repeated by a computed count.
        (
            "Creature — Beast",
            "When this creature enters, sacrifice it unless you pay {G} for each card in your hand.",
        ),
    ]);
}

#[test]
fn a_payment_carries_out_the_parts_that_other_costs_own() {
    accepted(&[
        (
            "Creature — Faerie Rogue",
            "Flying\nWhen this creature enters, you may blight 1. If you do, each opponent discards a card.",
        ),
        (
            "Creature — Goblin",
            "At the beginning of your first main phase, you may blight 2. If you don't, you lose 3 life.",
        ),
        (
            "Enchantment",
            "At the beginning of your upkeep, you may pay {4} and 2 life. If you do, draw a card.",
        ),
        (
            "Instant",
            "Counter target spell unless its controller exiles all cards from their graveyard.\nDraw a card.",
        ),
        (
            "Creature — Human Soldier",
            "Whenever this creature attacks, you may tap any number of untapped creatures you control. This creature gets +1/+1 until end of turn for each creature tapped this way.",
        ),
        (
            "Legendary Snow Creature — Yeti",
            "Whenever another snow permanent you control enters, you may pay {G}, {W}, or {U}. If you do, put a +1/+1 counter on this creature.",
        ),
        // The player names which of the two costs to pay (rule 118.12a).
        // The payer chooses the permanent and the kind of counter.
        (
            "Legendary Creature — Spirit",
            "At the beginning of your upkeep, sacrifice this creature unless you remove a counter from a permanent you control.",
        ),
        (
            "Creature — Djinn",
            "Flying\nAt the beginning of each player's upkeep, that player may pay {R}{R} or 2 life. If the player does, they gain control of this creature.",
        ),
    ]);
    refused(&[
        // A branch of a payment has no delayed trigger of its own.
        (
            "Instant",
            "Shuffle a card from your hand into your library. If you do, draw two cards at the beginning of the next turn's upkeep.",
        ),
    ]);
}

#[test]
fn a_payment_reads_the_x_that_its_ability_defines() {
    accepted(&[(
        "Creature — Phoenix",
        "At the beginning of combat on your turn, you may pay {X}{R}, where X is this card's power. If you do, return it from your graveyard to the battlefield.",
    )]);
    // The payer chooses the number while paying.
    accepted(&[(
        "Creature — Devil",
        "When this creature enters, you may pay {X}. If you do, draw X cards.",
    )]);
}

#[test]
fn an_additional_cost_takes_mana_or_a_sacrifice_in_either_order() {
    accepted(&[(
        "Instant",
        "As an additional cost to cast this spell, pay {4} or sacrifice an artifact or creature.\nDestroy target creature or planeswalker.",
    )]);
    // The chosen card states the alternative.
    accepted(&[(
        "Instant",
        "As an additional cost to cast this spell, discard a card or pay {5}.\nThis spell deals 5 damage to target creature.",
    )]);
}
