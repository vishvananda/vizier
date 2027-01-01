//! Explore reads its source's information even after it leaves (rule 113.7a).
use super::CompilePath;

#[test]
fn source_explore_is_an_information_reference_not_a_live_target() {
    let source: crate::CardSource = serde_json::from_str(r#"{"oracle_id":"00000000-0000-4000-8000-00000000f851","name":"Last Explorer","layout":"normal","mana_cost":"{0}","type_line":"Creature — Merfolk Scout","power":"1","toughness":"2","oracle_text":"When this creature enters, it explores.","keywords":["Explore"]}"#).unwrap();
    let ruleset = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &ruleset);
    assert_eq!(path, CompilePath::Node);
    let card = result.unwrap();
    let ability = &card.abilities[0];
    assert!(ability.spec.targets.is_empty());
    assert!(ability.program.operations.iter().any(|op| matches!(
        op,
        vizier_rules::Operation::ApplyAction {
            kind: vizier_rules::ActionKind::Explore,
            ..
        }
    )));
    assert!(!ability.program.operations.iter().any(|op| matches!(
        op,
        vizier_rules::Operation::ValidateTarget {
            target_spec: vizier_rules::LIVE_SOURCE_OBJECT_TARGET_SPEC,
            ..
        }
    )));
    crate::compile_catalog(
        &ruleset,
        vec![card],
        None,
        crate::CatalogRulesTextPolicy::RequireComplete,
    )
    .unwrap();
}

#[test]
fn cast_x_explore_guards_a_single_resumable_action() {
    use vizier_rules::{
        ActionKind, IntegerComparison, Operation, QueryKind, REPEAT_COUNT_CAPTURE, choice_prefix,
    };

    let source: crate::CardSource = serde_json::from_str(
        r#"{"oracle_id":"00000000-0000-4000-8000-00000000f852","name":"Deep Explorer","layout":"normal","mana_cost":"{X}{G}","type_line":"Creature — Merfolk Scout","power":"1","toughness":"1","oracle_text":"When this creature enters, it explores X times.","keywords":["Explore"]}"#,
    )
    .unwrap();
    let ruleset = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &ruleset);
    assert_eq!(path, CompilePath::Node);
    let card = result.unwrap();
    let ability = &card.abilities[0];
    assert!(ability.spec.targets.is_empty());
    let program = &ability.program;
    let [
        ..,
        Operation::Query {
            kind: QueryKind::SpellAnnouncedX,
            out: runs,
            inputs: source,
        },
        Operation::ConstInt { out: one, value: 1 },
        Operation::CompareInt {
            left,
            right,
            out,
            comparison: IntegerComparison::GreaterThanOrEqual,
        },
        Operation::ApplyAction {
            kind: ActionKind::ProcessStart,
            ..
        },
        Operation::If {
            condition,
            then_operations,
            else_operations,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        panic!("expected a guarded process: {program:?}");
    };
    assert!(matches!(source.as_slice(), [object] if program.parameters.contains(object)));
    assert_eq!((left, right, out), (runs, one, condition));
    assert!(else_operations.is_empty());
    assert!(matches!(
        then_operations.as_slice(),
        [
            Operation::ApplyAction {
                kind: ActionKind::Explore,
                continuation_slot: Some(0),
                item_bound: 1,
                ..
            },
            Operation::ApplyAction {
                kind: ActionKind::RepeatProcessCapped,
                inputs,
                continuation_slot: None,
                ..
            },
        ] if inputs.as_slice() == [*runs]
    ));
    assert!(choice_prefix::staged_sequence(program));
    let waits = choice_prefix::waiting_positions(program).unwrap();
    assert_eq!(waits.len(), 1);
    let staged = choice_prefix::staged_choice(program, &waits[0]).unwrap();
    assert!(staged.kept_captures.contains(&REPEAT_COUNT_CAPTURE));
    crate::compile_catalog(
        &ruleset,
        vec![card],
        None,
        crate::CatalogRulesTextPolicy::RequireComplete,
    )
    .unwrap();
}
