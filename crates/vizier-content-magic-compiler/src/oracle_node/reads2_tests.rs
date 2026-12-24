//! One reader for a reference: the object of an earlier instruction, in each
//! context that names it, and the near misses that refuse.
use vizier_rules::{Operation, Program, ProposalKind};

fn compile(type_line: &str, oracle_text: &str) -> Option<Program> {
    let source: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000f0d2",
        "name": "Reference Probe",
        "layout": "normal",
        "mana_cost": "{2}{R}",
        "type_line": type_line,
        "oracle_text": oracle_text,
        "keywords": [],
    }))
    .expect("card source");
    let rules = crate::default_ruleset().expect("ruleset");
    let compiler = crate::OracleGrammarCompiler::shared().expect("grammar");
    let (_, result) = compiler.compile_with_path(&source, &rules);
    result.ok().map(|card| card.abilities[0].program.clone())
}

fn accepted(type_line: &str, text: &str) -> Program {
    let Some(program) = compile(type_line, text) else {
        panic!("refused: {text}")
    };
    vizier_rules::verify(&program, &vizier_rules::NativeRegistry::default()).unwrap();
    program
}

fn refused(type_line: &str, texts: &[&str]) {
    for text in texts {
        assert!(compile(type_line, text).is_none(), "{text}");
    }
}

fn reports_a_move(program: &Program) -> bool {
    program.operations.iter().any(|operation| {
        matches!(
            operation,
            Operation::ProposeEventWithResult {
                kind: ProposalKind::ZoneMove,
                ..
            }
        )
    })
}

/// A move of at most one chosen or found card names "that card" (rules 400.7j
/// and 608.2c).
#[test]
fn a_move_of_one_chosen_card_reports_its_arrival() {
    for text in [
        "Put a creature card from a graveyard onto the battlefield under your control. It gains haste until end of turn.",
        "Search your library for a Dragon permanent card, put that card onto the battlefield, then shuffle. That Dragon gains haste until end of turn.",
        "Search your library for a basic land card, put it onto the battlefield tapped, then shuffle. Then if you control four or more lands, untap that land.",
    ] {
        let program = accepted("Sorcery", text);
        assert!(reports_a_move(&program), "{program:?}");
    }
}

/// A later instruction and a delayed trigger both name the found card.
#[test]
fn a_second_reader_names_the_same_moved_card() {
    let program = accepted(
        "Sorcery",
        "Search your library for a Dragon permanent card, put that card onto the battlefield, then shuffle. That Dragon gains haste until end of turn. Exile it at the beginning of the next end step.",
    );
    assert!(reports_a_move(&program), "{program:?}");
}

#[test]
fn a_property_of_a_moved_card_is_read_from_the_move() {
    for text in [
        "Exile the top card of your library. Reference Probe deals damage to you equal to that card's mana value.",
        "Return target card from your graveyard to your hand. You gain life equal to that card's mana value.",
    ] {
        accepted("Sorcery", text);
    }
}

/// Two cards have no one "that card".
#[test]
fn a_move_of_several_cards_names_no_single_card() {
    refused(
        "Sorcery",
        &[
            "Exile the top two cards of your library. Reference Probe deals damage to you equal to that card's mana value.",
            "Return all creature cards from your graveyard to your hand. You gain life equal to that card's mana value.",
        ],
    );
}

/// A card that left for a hand is read as it last was (rule 608.2h). One
/// that moved to exile is a new object, which this read does not find.
#[test]
fn a_target_card_that_left_for_a_hand_keeps_its_power() {
    accepted(
        "Sorcery",
        "Return target creature card from your graveyard to your hand. You gain life equal to that card's power.",
    );
    // The number is read before the card is exiled.
    accepted(
        "Sorcery",
        "Exile target creature card from a graveyard. You gain life equal to that card's power.",
    );
}

/// "Up to one target" is one target, so "its controller" reads it. Two
/// targets have no single controller.
#[test]
fn an_optional_target_is_read_like_one_target() {
    accepted(
        "Sorcery",
        "Destroy up to one target creature. Its controller creates a 3/3 green Beast creature token.",
    );
    refused(
        "Sorcery",
        &[
            "Destroy up to two target creatures. Its controller creates a 3/3 green Beast creature token.",
        ],
    );
}

/// One targeted creature and "you" are two recipients of one damage event.
#[test]
fn a_target_and_the_controller_take_damage_together() {
    accepted(
        "Sorcery",
        "This spell deals 1 damage to target creature and 1 damage to you.",
    );
}
