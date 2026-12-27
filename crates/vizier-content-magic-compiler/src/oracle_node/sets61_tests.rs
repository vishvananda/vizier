//! Readings of filters, sets, conditions and counters.

fn compiles(text: &str) -> bool {
    let card = serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-000000000061",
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

/// A death observer of the creatures that the source damaged tests further
/// facts of the creature as it last existed (rule 603.10a). A fact that
/// last-known information does not hold stays refused.
#[test]
fn a_damaged_death_observer_tests_the_creature_as_it_was() {
    assert!(compiles(
        "Whenever a creature with flying dealt damage by this creature this turn dies, put \
         a +1/+1 counter on this creature."
    ));
    assert!(compiles(
        "Whenever a blocking creature dealt damage by this creature this turn dies, put a \
         +1/+1 counter on this creature."
    ));
    assert!(!compiles(
        "Whenever a creature you own dealt damage by this creature this turn dies, put a \
         +1/+1 counter on this creature."
    ));
}

/// A discard observer reads a keyword family that the card prints (rule
/// 701.9a).
#[test]
fn a_discard_observer_reads_a_printed_keyword_family() {
    assert!(compiles(
        "Whenever you discard a Spirit card or a card with disturb, put a +1/+1 counter \
         on this creature."
    ));
}

/// Last known information keeps that a creature was blocking (rules 509.1g
/// and 603.10a). It does not keep the block pairs.
#[test]
fn a_departed_creature_answers_whether_it_was_blocking() {
    assert!(compiles(
        "When this creature dies, if it wasn't blocking, draw a card."
    ));
    assert!(compiles(
        "Whenever an attacking creature you control or a blocking creature an opponent \
         controls dies, draw a card."
    ));
}

/// A reflexive ability reads the one card that a move of one printed card
/// exiled (rules 603.12 and 608.2h).
#[test]
fn a_reflexive_ability_reads_the_one_exiled_card() {
    assert!(compiles(
        "{2}{R}, {T}: Exile the top card of your library. You may play that card this turn. \
         When you exile a nonland card this way, this creature deals damage equal to the \
         exiled card's mana value to any target."
    ));
}

/// "From among them" after the mill of an opponent names its cards (rules
/// 608.2g and 701.17c).
#[test]
fn a_spell_is_cast_from_among_the_milled_cards() {
    assert!(compiles(
        "When this creature enters, target opponent mills five cards. You may cast an \
         instant or sorcery spell from among them without paying its mana cost."
    ));
}
