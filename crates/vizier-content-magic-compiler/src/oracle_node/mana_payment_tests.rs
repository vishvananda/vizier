//! Mana paid by one instruction of a resolving program, on printed texts.
use crate::gather::Gather as _;
use crate::oracle_node::tests::audit;

fn refusals(type_line: &str, text: &str) -> Vec<String> {
    audit(type_line, text)
        .iter()
        .flat_map(|row| row.refusals.iter().map(|refusal| format!("{refusal:?}")))
        .gather()
}

#[test]
fn each_referenced_payer_pays_mana_inside_the_program() {
    for (type_line, text) in [
        (
            "Instant",
            "Unless target player pays {3}, that player loses 5 life and you gain 5 life.",
        ),
        (
            "Instant",
            "Counter target spell unless its controller pays {2}. If they do, you gain 2 life.",
        ),
        (
            "Creature — Bird",
            "Whenever this creature attacks, defending player may pay {U}. If that player does, prevent all combat damage that would be dealt by this creature this turn.",
        ),
        (
            "Enchantment",
            "Whenever an opponent casts a spell, that player may pay {1}. If they do, you gain 1 life.",
        ),
        (
            "Enchantment",
            "At the beginning of each player's upkeep, that player may pay {1}. If they do, you gain 1 life and draw a card.",
        ),
        (
            "Enchantment",
            "Whenever a player draws a card, that player may pay {2}. If they do, they draw a card.",
        ),
        (
            "Enchantment",
            "Whenever a player casts a creature spell, that player loses 2 life unless they pay {2}.",
        ),
        (
            "Enchantment",
            "Whenever an opponent casts an artifact spell, that player loses 2 life unless they pay {2}.",
        ),
        (
            "Legendary Creature — Elf Scout",
            "Whenever Node Probe or another Elf you control dies, you may pay {1} and 1 life. If you do, draw a card.",
        ),
        (
            "Creature — Human Artificer",
            "At the beginning of combat on your turn, you may pay {1} and sacrifice an artifact. If you do, create a 3/1 red Construct artifact creature token with haste.",
        ),
    ] {
        assert_eq!(refusals(type_line, text), Vec::<String>::new(), "{text}");
    }
}

#[test]
fn a_cost_that_the_payment_cannot_ask_for_stays_refused() {
    for text in [
        // The payer would choose X.
        "Whenever this creature attacks, defending player may pay {X}. If that player does, draw a card.",
        // The payment cannot elect life for a Phyrexian symbol.
        "Whenever this creature attacks, defending player may pay {U/P}. If that player does, draw a card.",
    ] {
        assert_ne!(
            refusals("Creature — Cat", text),
            Vec::<String>::new(),
            "{text}"
        );
    }
}
