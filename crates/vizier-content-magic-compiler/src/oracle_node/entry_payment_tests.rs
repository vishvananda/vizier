//! Entry programs that make an offer: each instruction is one step, and the
//! steps compose. The near misses must still refuse.
use crate::gather::Gather as _;
use vizier_content_magic::{
    CounterKind, EntryChange, EntryCost, EntryProgram, EntryQuestion, EntryTest, EntryValueKind,
    decode_entry_program,
};

use crate::oracle_node::CompilePath;
use crate::oracle_node::tests::audit;

fn refusals(type_line: &str, text: &str) -> Vec<String> {
    audit(type_line, text)
        .iter()
        .flat_map(|row| row.refusals.iter().map(|refusal| format!("{refusal:?}")))
        .gather()
}

/// The decoded entry program of the first ability of a one-face card, after
/// its catalog validates and registers every subtype the program reads.
fn entry_program(type_line: &str, text: &str) -> EntryProgram {
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let ruleset = crate::default_ruleset().unwrap();
    let source: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000e701",
        "name": "Entry Probe",
        "layout": "normal",
        "mana_cost": if type_line == "Land" { "" } else { "{1}" },
        "type_line": type_line,
        "oracle_text": text,
        "power": type_line.contains("Creature").then_some("1"),
        "toughness": type_line.contains("Creature").then_some("1"),
        "keywords": [],
    }))
    .unwrap();
    let (path, card) = compiler.compile_with_path(&source, &ruleset);
    assert_eq!(path, CompilePath::Node, "{text}");
    let card = card.unwrap();
    let program = decode_entry_program(&card.abilities[0].program)
        .unwrap()
        .expect("an offer");
    let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    for subtype in program.subtype_names() {
        assert!(
            catalog.registries.subtypes.id_for(subtype).is_some(),
            "{subtype}"
        );
    }
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    program
}

fn tapped_unless_paid() -> Vec<EntryChange> {
    vec![EntryChange::If {
        test: EntryTest::Paid(0),
        then: Vec::new(),
        otherwise: vec![EntryChange::Tapped],
    }]
}

#[test]
fn a_refused_payment_of_life_or_reveal_makes_the_land_enter_tapped() {
    for (text, cost) in [
        (
            "As this land enters, you may pay 2 life. If you don't, it enters tapped.",
            EntryCost::Life(2),
        ),
        (
            "As this land enters, you may reveal an Elf card from your hand. If you don't, this land enters tapped.",
            EntryCost::Reveal(vec!["Elf".to_owned()]),
        ),
        (
            "As this land enters, you may reveal a Mountain or Forest card from your hand. If you don't, this land enters tapped.",
            EntryCost::Reveal(vec!["Forest".to_owned(), "Mountain".to_owned()]),
        ),
    ] {
        let program = entry_program("Land", text);
        assert_eq!(
            program.questions,
            vec![EntryQuestion::Offer(cost)],
            "{text}"
        );
        assert_eq!(program.changes, tapped_unless_paid(), "{text}");
    }
}

#[test]
fn a_state_condition_composes_with_the_answer() {
    let program = entry_program(
        "Land",
        "As this land enters, you may reveal a Dragon card from your hand. This land enters tapped unless you revealed a Dragon card this way or you control a Dragon.",
    );
    assert_eq!(program.subtype_names(), ["Dragon", "Dragon"]);
    let [
        EntryChange::If {
            test: EntryTest::Paid(0),
            then,
            otherwise,
        },
    ] = program.changes.as_slice()
    else {
        panic!("{:?}", program.changes);
    };
    assert_eq!(then, &Vec::new());
    assert!(matches!(
        otherwise.as_slice(),
        [EntryChange::If {
            test: EntryTest::Permanents { count: 1, .. },
            ..
        }]
    ));
}

#[test]
fn a_counter_is_a_change_like_the_tapped_state() {
    let program = entry_program(
        "Creature — Human Warrior",
        "As this creature enters, you may reveal a Dragon card from your hand. If you do or if you control a Dragon, this creature enters with a +1/+1 counter on it.",
    );
    let [EntryChange::If { test, then, .. }] = program.changes.as_slice() else {
        panic!("{:?}", program.changes);
    };
    assert_eq!(test, &EntryTest::Paid(0));
    assert_eq!(
        then,
        &[EntryChange::Counters {
            counter: CounterKind::PlusOnePlusOne,
            count: 1,
        }]
    );
}

#[test]
fn a_choice_and_an_offer_are_questions_in_printed_order() {
    let program = entry_program(
        "Land",
        "As this land enters, choose a basic land type. Then you may pay 2 life. If you don't, it enters tapped.",
    );
    assert_eq!(
        program.questions,
        vec![
            EntryQuestion::Choice(EntryValueKind::BasicLandType),
            EntryQuestion::Offer(EntryCost::Life(2)),
        ]
    );
    assert_eq!(program.changes, tapped_unless_paid());
}

#[test]
fn an_unknown_step_or_cost_refuses() {
    for text in [
        // A cost that no entry offer takes.
        "As this land enters, you may discard a card. If you don't, it enters tapped.",
        // A consequence that does not change the entering event.
        "As this land enters, you may pay 2 life. If you don't, sacrifice it.",
    ] {
        assert!(!refusals("Land", text).is_empty(), "{text}");
    }
}

#[test]
fn the_reader_rejects_a_program_that_is_not_a_list_of_entry_steps() {
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let ruleset = crate::default_ruleset().unwrap();
    let source: crate::CardSource = serde_json::from_str(
        r#"{"oracle_id":"00000000-0000-4000-8000-00000000e702","name":"Entry Probe","layout":"normal","mana_cost":"","type_line":"Land","oracle_text":"As this land enters, you may pay 2 life. If you don't, it enters tapped.","keywords":[]}"#,
    )
    .unwrap();
    let card = compiler.compile_with_path(&source, &ruleset).1.unwrap();
    let program = card.abilities[0].program.clone();

    let mut without_capture = program.clone();
    without_capture.captures.clear();
    assert!(decode_entry_program(&without_capture).is_err());

    let mut extra_step = program.clone();
    extra_step
        .operations
        .insert(0, vizier_rules::Operation::Fail { code: 1 });
    assert!(decode_entry_program(&extra_step).is_err());
}

#[test]
fn plain_changes_of_one_entry_are_independent_programs() {
    assert_eq!(
        refusals(
            "Artifact",
            "This artifact enters with a +1/+1 counter, a flying counter, and a deathtouch counter on it.",
        ),
        Vec::<String>::new()
    );
}
