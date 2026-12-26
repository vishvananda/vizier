//! Readers of a number that accept any supported `ir::Expr`, and the numbers
//! that they still refuse.

use vizier_content_magic::{CounterKind, StaticOperation, decode_static_operation};

use crate::CardSource;
use crate::oracle_node::CompilePath;
use vizier_rules::{ObjectReduction, Operation, PlayerMeasure, PlayerScope, QueryKind};

fn probe(type_line: &str, text: &str) -> CardSource {
    let cost = if text.contains("create X ") {
        "{X}{1}"
    } else {
        "{1}"
    };
    let mut source: CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000f1a1",
        "name": "Number Probe",
        "layout": "normal",
        "mana_cost": cost,
        "type_line": type_line,
        "oracle_text": text,
        "keywords": [],
    }))
    .expect("card source");
    if type_line.contains("Creature") {
        source.power = Some("1".to_owned());
        source.toughness = Some("1".to_owned());
    }
    source
}

#[test]
fn entry_counters_take_any_supported_number() {
    let ruleset = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    for text in [
        "This creature enters with a +1/+1 counter on it for each creature your opponents control.",
        "This creature enters with X +1/+1 counters on it, where X is your life total.",
        "This creature enters with X +1/+1 counters on it, where X is the total toughness of other creatures you control.",
        "This creature enters with a number of +1/+1 counters on it equal to the greatest number of cards an opponent has drawn this turn.",
    ] {
        let (path, node) = compiler.compile_with_path(&probe("Creature — Bear", text), &ruleset);
        assert_eq!(path, CompilePath::Node, "{text}");
        let node = node.unwrap();
        assert!(
            matches!(
                decode_static_operation(&node.abilities[0].program),
                Ok(StaticOperation::EntersWithCountersByCount {
                    counter: CounterKind::PlusOnePlusOne,
                    ..
                })
            ),
            "{text}"
        );
        let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&node)).unwrap();
        let catalog = crate::build_catalog(vec![node], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }
}

#[test]
fn an_entry_number_without_a_source_of_the_value_is_refused() {
    let ruleset = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    // The permanent keeps the mana that its spell spent (rule 601.2h).
    let text = "This creature enters with a number of +1/+1 counters on it equal to the amount of mana spent to cast it.";
    let (_, node) = compiler.compile_with_path(&probe("Creature — Bear", text), &ruleset);
    assert!(node.is_ok(), "{text}: {node:?}");
    // No cost or effect of this spell sacrifices a creature.
    let text = "This creature enters with a number of +1/+1 counters on it equal to the sacrificed creature's power.";
    let (_, node) = compiler.compile_with_path(&probe("Creature — Bear", text), &ruleset);
    assert!(node.is_err(), "{text}");
}

#[test]
fn an_entry_reads_the_greatest_number_an_opponent_has_drawn() {
    let ruleset = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let text = "This creature enters with a number of +1/+1 counters on it equal to the greatest number of cards an opponent has drawn this turn.";
    let (_, node) = compiler.compile_with_path(&probe("Creature — Bear", text), &ruleset);
    let program = &node.unwrap().abilities[0].program;
    let constant = |register| {
        program.operations.iter().find_map(|operation| {
            if let Operation::ConstInt { out, value } = operation
                && *out == register
            {
                Some(*value)
            } else {
                None
            }
        })
    };
    let inputs = program
        .operations
        .iter()
        .find_map(|operation| {
            if let Operation::Query {
                kind: QueryKind::PlayerExtreme,
                inputs,
                ..
            } = operation
            {
                Some(inputs)
            } else {
                None
            }
        })
        .expect("one read over the opponents");
    let [_, visited, measure, reduction] = inputs.as_slice() else {
        panic!("{:?}", program.operations);
    };
    assert_eq!(
        constant(*visited),
        Some(i64::from(PlayerScope::Opponents.tag()))
    );
    assert_eq!(
        constant(*measure),
        Some(i64::from(PlayerMeasure::CardsDrawn.tag()))
    );
    assert_eq!(
        constant(*reduction),
        Some(i64::from(ObjectReduction::Maximum.tag()))
    );
}

#[test]
fn token_counts_take_any_supported_number() {
    let ruleset = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    for (type_line, text, accepted) in [
        (
            "Creature — Bear",
            "When this creature enters, create X 1/1 white Soldier creature tokens.",
            true,
        ),
        (
            "Creature — Bear",
            "When this creature enters, create a 1/1 white Soldier creature token for each creature in your party.",
            true,
        ),
        // The payments of the loop add up to the number (join forces).
        (
            "Sorcery",
            "Join forces — Starting with you, each player may pay any amount of mana. Each player creates X 1/1 white Soldier creature tokens, where X is the total amount of mana paid this way.",
            true,
        ),
        // The turn history holds whom a player attacked.
        (
            "Creature — Bear",
            "When this creature enters, create a 1/1 white Soldier creature token for each opponent you attacked this turn.",
            true,
        ),
    ] {
        let (_, node) = compiler.compile_with_path(&probe(type_line, text), &ruleset);
        assert_eq!(node.is_ok(), accepted, "{text}: {node:?}");
    }
}

#[test]
fn keyword_amounts_take_a_number_where_no_prefix_replays_it() {
    let ruleset = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    for (type_line, text, accepted) in [
        (
            "Creature — Bear",
            "When this creature enters, you get {E} for each creature you control.",
            true,
        ),
        (
            "Sorcery",
            "Bolster X, where X is the number of cards in your hand.",
            true,
        ),
        (
            "Sorcery",
            "Amass Zombies X, where X is the number of instant and sorcery cards in your graveyard.",
            true,
        ),
        (
            "Creature — Bear",
            "{3}{G}: Monstrosity X, where X is the number of creatures you control.",
            true,
        ),
        // The Army is chosen after the draw, so the count reads the new hand.
        (
            "Sorcery",
            "Draw two cards, then amass Zombies X, where X is the number of cards in your hand.",
            true,
        ),
        // The pending discard cannot replay the count.
        (
            "Creature — Bear",
            "Whenever this creature attacks, it connives X, where X is the number of attacking creatures.",
            false,
        ),
        // Each investigation is a separate event.
        (
            "Creature — Bear",
            "When this creature enters, investigate X times, where X is the number of opponents you have.",
            true,
        ),
    ] {
        let (_, node) = compiler.compile_with_path(&probe(type_line, text), &ruleset);
        assert_eq!(node.is_ok(), accepted, "{text}: {node:?}");
    }
}

#[test]
fn a_player_loop_reads_each_players_own_number() {
    let ruleset = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    for (text, accepted) in [
        (
            "Number Probe deals damage to each player equal to twice the number of nonbasic lands that player controls.",
            true,
        ),
        (
            "Each player loses life equal to the number of creatures they control.",
            true,
        ),
        // The loop makes the set of its own player and then reads it (rule
        // 608.2f).
        (
            "Number Probe deals damage to each player equal to the total power of creatures that player controls.",
            true,
        ),
    ] {
        let (_, node) = compiler.compile_with_path(&probe("Sorcery", text), &ruleset);
        assert_eq!(node.is_ok(), accepted, "{text}: {node:?}");
    }
}

#[test]
fn extrema_of_signed_numbers_and_a_first_search_limit_lower() {
    let ruleset = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    for (type_line, text, accepted) in [
        (
            "Sorcery",
            "Number Probe deals damage to target creature equal to 2 or the greatest power among creatures you control, whichever is greater.",
            true,
        ),
        (
            "Enchantment",
            "Whenever a creature you control enters, target opponent loses life equal to the difference between that creature's power and its toughness.",
            true,
        ),
        // The limit is the number of lands that the earlier instruction
        // sacrificed.
        (
            "Sorcery",
            "Sacrifice any number of lands. Search your library for up to that many land cards, put them onto the battlefield tapped, then shuffle.",
            true,
        ),
        // No instruction states "that many".
        (
            "Sorcery",
            "Search your library for up to that many land cards, put them onto the battlefield tapped, then shuffle.",
            false,
        ),
    ] {
        let (_, node) = compiler.compile_with_path(&probe(type_line, text), &ruleset);
        assert_eq!(node.is_ok(), accepted, "{text}: {node:?}");
    }
}
