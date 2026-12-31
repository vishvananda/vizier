//! Values that a player chooses as a spell or ability resolves, and the
//! effects that read them, on printed card texts.
use crate::gather::Gather as _;
use crate::oracle_node::context::Lowering;
use crate::oracle_node::tests::{audit, probe_source};
use oracle_ir_grammar::model::ir;
use vizier_content_magic::StaticOperation;
use vizier_rules::{ContributionKind, DecisionKind, Operation, ValueType};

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

/// Every operation of a compiled card, blocks included.
fn operations(operations: &[Operation], found: &mut Vec<Operation>) {
    for operation in operations {
        found.push(operation.clone());
        if let Operation::If {
            then_operations,
            else_operations,
            ..
        } = operation
        {
            self::operations(then_operations, found);
            self::operations(else_operations, found);
        }
    }
}

#[test]
fn a_listed_keyword_is_one_choice_and_one_test_for_each_option() {
    let text =
        "{T}: Target creature gains your choice of flying, trample, or haste until end of turn.";
    let card = crate::OracleGrammarCompiler::shared()
        .expect("grammar")
        .compile(
            &probe_source("Artifact", text),
            &crate::default_ruleset().expect("ruleset"),
        )
        .expect("compiles");
    let mut found = Vec::new();
    operations(&card.abilities[0].program.operations, &mut found);
    let chosen = found
        .iter()
        .filter(|operation| {
            matches!(
                operation,
                Operation::Choose {
                    kind: DecisionKind::Branch,
                    ..
                }
            )
        })
        .count();
    let tests = found
        .iter()
        .filter(|operation| matches!(operation, Operation::If { .. }))
        .count();
    assert_eq!((chosen, tests), (1, 3));
}

#[test]
fn a_listed_keyword_reaches_every_subject_and_resolution() {
    lowers(&[
        (
            "Creature — Angel",
            "At the beginning of each combat, choose first strike, vigilance, or lifelink. Creatures you control gain that ability until end of turn.",
        ),
        (
            "Enchantment",
            "{1}: Creatures you control gain your choice of flying or trample until end of turn.",
        ),
        (
            "Creature — Golem",
            "{2}: Target artifact creature gains your choice of flying, trample, or haste until end of turn.",
        ),
        (
            "Creature — Soldier",
            "{0}: Node Probe gets -1/-1 and gains your choice of banding, flying, first strike, or trample until end of turn.",
        ),
    ]);
}

#[test]
fn a_chosen_color_or_creature_type_stands_where_the_text_puts_it() {
    lowers(&[
        (
            "Creature — Human Soldier",
            "When Node Probe enters, target creature you control gains protection from the color of your choice until end of turn.",
        ),
        (
            "Instant",
            "Put a +1/+1 counter on target creature you control. It gains protection from the color of your choice until end of turn.",
        ),
        (
            "Creature — Elf Wizard",
            "When Node Probe enters, choose a creature type. Creatures of the chosen type get +2/+2 until end of turn.",
        ),
        (
            "Creature — Bird",
            "{T}: Choose a creature type. Target creature becomes that type in addition to its other types until end of turn.",
        ),
    ]);
}

#[test]
fn a_chosen_basic_land_type_is_captured_as_a_type() {
    let text = "{T}: Target land becomes the basic land type of your choice until end of turn.";
    let rules = crate::default_ruleset().expect("ruleset");
    let card = crate::OracleGrammarCompiler::shared()
        .expect("grammar")
        .compile(&probe_source("Creature — Bird", text), &rules)
        .expect("compiles");
    let program = card.abilities[0].continuous_programs[0].clone();
    assert!(matches!(
        vizier_content_magic::decode_static_operation(&program),
        Ok(StaticOperation::SetCapturedBasicLandType {
            until_controller_untap: false,
            ..
        })
    ));
    // The number form of the capture belongs to the printed types only.
    let mut number = program.clone();
    number.captures[1].value_type = ValueType::Int;
    assert!(vizier_content_magic::decode_static_operation(&number).is_err());
    assert_eq!(
        ContributionKind::from_tag(52),
        Some(ContributionKind::SetChosenBasicLandType)
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).expect("linked");
    let catalog = crate::build_catalog(vec![card], &linked).expect("catalog");
    vizier_content_magic::validate_catalog(&catalog, &linked).expect("valid");
}

#[test]
fn a_choice_that_the_engine_cannot_ask_or_apply_names_the_gap() {
    refuses(
        "Creature — Wizard",
        "{T}: Choose a basic land type. Draw a card.",
        "chosen value that no instruction reads",
    );
    refuses(
        "Instant",
        "Choose a creature type other than Goblin. Creatures of the chosen type get +1/+1 until end of turn.",
        "creature type choice that leaves out a type",
    );
}

#[test]
fn a_counter_on_the_affected_object_bounds_an_effect_by_itself() {
    lowers(&[
        (
            "Creature — Octopus Advisor",
            "When this creature enters, put a shield counter on target noncommander creature you don't control. You gain control of that creature for as long as it has a shield counter on it.",
        ),
        (
            "Land",
            "{3}{B}, {T}: Put a shadow counter on target creature. For as long as that creature has a shadow counter on it, it's a Wraith in addition to its other types.",
        ),
    ]);
}

#[test]
fn only_the_counter_of_the_affected_object_bounds_its_effect() {
    let affected: ir::EffectSubjects = serde_json::from_value(serde_json::json!(
        {"Objects":{"kind":"One","args":{"kind":"Target","args":{"slot":0,"index":0}}}}
    ))
    .expect("affected");
    let admitted = |object: &str, count: i64| {
        let duration: ir::Duration = serde_json::from_value(serde_json::json!({"WhileMatches":{
            "object":{"kind":object},
            "filter":{"kind":"Counters","args":{
                "kind":{"PowerToughness":[1,1]},
                "comparison":"GreaterOrEqual",
                "value":{"kind":"Constant","args":count}
            }}
        }}))
        .expect("duration");
        crate::oracle_node::duration::fact_on_affected(
            &mut Lowering::default(),
            &affected,
            &duration,
        )
        .is_some()
    };
    assert!(admitted("Affected", 1));
    // Another object's counter is not a fact of the affected object.
    assert!(!admitted("Source", 1));
    // The engine holds the interval of one counter or more only.
    assert!(!admitted("Affected", 3));
}

/// A listed keyword and an Army choice can share the spell cursor.
/// An activated ability with the same instructions still needs its own cursor.
#[test]
fn a_listed_keyword_beside_an_amass_names_the_gap() {
    let keyword =
        "Target creature gains your choice of lifelink or indestructible until end of turn.";
    lowers(&[("Instant", keyword)]);
    refuses(
        "Creature — Orc",
        &format!("{{2}}: {keyword} Amass Orcs 1."),
        "choice beside a resolution object choice",
    );
}

/// Rules 608.2c-d and 701.47a. The keyword and Army have different waits.
/// Only the latter takes a selected-object capture.
#[test]
fn listed_keyword_then_amass_uses_two_ordered_choices() {
    use vizier_rules::ActionKind;
    let keyword =
        "Target creature gains your choice of lifelink or indestructible until end of turn.";
    lowers(&[("Instant", keyword)]);
    let text = format!("{keyword}\nAmass Orcs 1.");
    let card = crate::OracleGrammarCompiler::shared()
        .expect("grammar")
        .compile(
            &probe_source("Instant", &text),
            &crate::default_ruleset().expect("ruleset"),
        )
        .expect("compiles");
    let program = &card.abilities[0].program;
    assert!(vizier_rules::choice_prefix::staged_sequence(program));
    let waits = vizier_rules::choice_prefix::waiting_positions(program).unwrap();
    let [branch, selection] = waits.as_slice() else {
        panic!("expected keyword and Army");
    };
    assert!(matches!(
        program.operations[branch.at],
        Operation::Choose {
            kind: DecisionKind::Branch,
            continuation_slot: 0,
            ..
        }
    ));
    assert!(matches!(
        program.operations[selection.at],
        Operation::ApplyAction {
            kind: ActionKind::ObjectSelection,
            continuation_slot: Some(1),
            ..
        }
    ));
    assert_eq!(
        program.operations[branch.at + 1..selection.at]
            .iter()
            .filter(|op| matches!(op, Operation::If { .. }))
            .count(),
        2
    );
    assert!(program.operations[selection.at + 1..].iter().any(|op| {
        matches!(op, Operation::ApplyAction {
            kind: ActionKind::Amass,
            inputs,
            ..
        } if inputs.len() == 4)
    }));
}

#[test]
fn delayed_landwalk_captures_the_resolution_choice_only() {
    use vizier_rules::{ScheduleBoundaryKind, ScheduleStep};

    let text = "{5}: At the beginning of your next upkeep, choose a basic land type. This creature gains landwalk of the chosen type until the end of that turn. (It can't be blocked as long as defending player controls a land of that type.)";
    let rules = crate::default_ruleset().expect("ruleset");
    let card = crate::OracleGrammarCompiler::shared()
        .expect("grammar")
        .compile(&probe_source("Creature — Slug", text), &rules)
        .expect("compiles");
    let creator = &card.abilities[0];
    let payload = &card.abilities[1].program;
    assert!(creator.program.operations.iter().any(|op| matches!(
        op, Operation::ConstScheduleBoundary { value, .. }
        if *value == ScheduleBoundaryKind::controller(ScheduleStep::Upkeep)
    )));
    assert!(
        !creator
            .program
            .operations
            .iter()
            .any(|op| matches!(op, Operation::Choose { .. }))
    );
    let program = &creator.continuous_programs[0];
    let answer = program.captures[1];
    assert_eq!(answer.value_type, ValueType::BasicLandType);
    let register = payload
        .operations
        .iter()
        .find_map(|op| {
            if let Operation::Choose {
                kind: DecisionKind::BasicLandType,
                out,
                ..
            } = op
            {
                Some(*out)
            } else {
                None
            }
        })
        .expect("delayed answer");
    assert!(payload.operations.iter().any(|op| matches!(
        op, Operation::Capture { capture_tag, value }
        if *capture_tag == answer.tag && *value == register
    )));
    assert!(matches!(
        vizier_content_magic::decode_static_operation(program),
        Ok(StaticOperation::GrantCapturedLandTypeLandwalk { .. })
    ));
    for invalid in [ValueType::Int, ValueType::Subtype, ValueType::Color] {
        let mut wrong = program.clone();
        wrong.captures[1].value_type = invalid;
        assert!(vizier_content_magic::decode_static_operation(&wrong).is_err());
    }
    assert_eq!(
        ContributionKind::from_tag(63),
        Some(ContributionKind::GrantChosenLandwalk)
    );
    assert_eq!(ContributionKind::from_tag(255), None);
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).expect("linked");
    let catalog = crate::build_catalog(vec![card], &linked).expect("catalog");
    vizier_content_magic::validate_catalog(&catalog, &linked).expect("valid");
}
