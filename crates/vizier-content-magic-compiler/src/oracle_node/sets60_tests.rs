//! Readings of filters, sets and conditions.

fn compiles(text: &str) -> bool {
    let card = serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-000000000060",
        "name": "Node Probe",
        "layout": "normal",
        "mana_cost": "{1}",
        "type_line": "Creature",
        "power": "1",
        "toughness": "1",
        "oracle_text": text,
    });
    crate::OracleGrammarCompiler::shared()
        .unwrap()
        .compile_with_path(
            &serde_json::from_value(card).unwrap(),
            &crate::default_ruleset().unwrap(),
        )
        .1
        .is_ok()
}

/// A play permission tests how a graveyard card arrived this turn beside its
/// face (rules 400.7 and 601.3). No permission reads that a card was milled.
#[test]
fn a_graveyard_permission_reads_the_arrival_of_the_card() {
    assert!(compiles(
        "Once during each of your turns, you may cast a creature spell from among cards in \
         your graveyard that were put there from anywhere other than the battlefield this turn."
    ));
    assert!(!compiles(
        "Once during each of your turns, you may cast a creature spell from among cards in \
         your graveyard that were milled this turn."
    ));
}

/// "The card exiled this way" is the card of the activation cost in a
/// comparison of characteristics. A cost that names a color stays refused.
#[test]
fn a_comparison_reads_the_card_that_a_cost_exiled_from_the_hand() {
    assert!(compiles(
        "{2}, Exile a card from your hand: Return target card from your graveyard to your \
         hand if it shares a card type with the card exiled this way."
    ));
    assert!(!compiles(
        "{2}, Exile a blue card from your hand: Return target card from your graveyard to \
         your hand if it shares a card type with the card exiled this way."
    ));
}

/// Two slots that share one count are one group of targets over two kinds of
/// object (rule 115.1). A body that tells the slots apart stays refused.
#[test]
fn two_slots_with_one_limit_are_one_group_over_two_kinds() {
    assert!(compiles(
        "When this creature enters, you may exile up to three other target creatures from \
         the battlefield and/or creature cards from graveyards."
    ));
}

/// "Waterbend {X}" announces the X that the spell reads (rules 701.67a and
/// 601.2b). An X beside another symbol stays refused.
#[test]
fn a_waterbend_x_announces_the_x_of_the_spell() {
    let lowers = |cost: &str| {
        let text = format!(
            "As an additional cost to cast this spell, waterbend {cost}.\n\
             Tap up to X target creatures."
        );
        super::tests::audit("Sorcery", &text)
            .iter()
            .all(|row| row.refusals.is_empty())
    };
    assert!(lowers("{X}"));
    assert!(!lowers("{X}{1}"));
}
