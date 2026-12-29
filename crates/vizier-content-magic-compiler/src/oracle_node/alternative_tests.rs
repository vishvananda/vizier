//! Announcement-time alternatives and controller decisions on resolution.
use crate::oracle_node::{CompilePath, tests::probe_source};
use vizier_rules::{ActionKind, Operation};

#[test]
fn awaken_extends_only_the_paid_program_and_refuses_mismatched_print() {
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let mut source = probe_source("Sorcery", "Draw two cards.\nAwaken 5—{4}{U}");
    source.keywords = vec!["Awaken".into()];
    let (path, result) = grammar.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    let ability = &card.abilities[0];
    let choice = ability.spec.mode_choice.as_ref().unwrap();
    assert_eq!(choice.extension.awaken.as_ref().unwrap().amount, 5);
    assert!(choice.modes[0].targets.is_empty());
    assert_eq!(choice.modes[1].targets.len(), 1);
    for (index, mode) in ability.modes.iter().enumerate() {
        assert!(choice.modes[index].effects.is_empty());
        assert_eq!(
            mode.program.operations.iter().any(|op| matches!(
                op,
                Operation::ApplyAction {
                    kind: ActionKind::Awaken,
                    ..
                }
            )),
            index == 1
        );
    }
    source.oracle_text = Some("Draw two cards.\nAwaken five—{4}{U}".into());
    let (_, result) = grammar.compile_with_path(&source, &rules);
    assert!(result.is_err());
}

#[test]
fn cleave_retains_separate_target_predicates() {
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let mut source = probe_source(
        "Instant",
        "Cleave {5}{W}\nDestroy target [attacking] creature.",
    );
    source.keywords = vec!["Cleave".into()];
    let (path, result) = grammar.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    let choice = card.abilities[0].spec.mode_choice.as_ref().unwrap();
    assert!(choice.extension.cleave.is_some());
    assert!(!choice.extension.choose_on_resolution);
    assert!(choice.modes.iter().all(|mode| mode.effects.is_empty()));
    assert_ne!(choice.modes[0].targets, choice.modes[1].targets);
}

#[test]
fn cleave_with_defined_x_renders_its_attributed_display() {
    use vizier_rules::{QueryKind, ValueType};

    let text = "Cleave {X}{R}{W} (You may cast this spell for its cleave cost. If you do, remove the words in square brackets.)\nLantern Flare deals X damage to target creature or planeswalker and you gain X life. [X is the number of creatures you control.]";
    let source = serde_json::from_value(serde_json::json!({
        "oracle_id": "06a1c404-d76f-4206-8740-7ad7488fac33",
        "name": "Lantern Flare",
        "layout": "normal",
        "mana_cost": "{1}{W}",
        "type_line": "Instant",
        "oracle_text": text,
        "keywords": ["Cleave"],
    }))
    .unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, result) = crate::OracleGrammarCompiler::shared()
        .unwrap()
        .compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    let [ability] = card.abilities.as_slice() else {
        panic!("expected one ability: {:?}", card.abilities);
    };
    assert!(ability.display.is_some());
    let choice = ability.spec.mode_choice.as_ref().unwrap();
    assert!(choice.extension.cleave.is_some());
    assert_eq!(choice.modes.len(), 2);
    assert_eq!(choice.modes[0].targets, choice.modes[1].targets);
    let [normal, paid] = ability.modes.as_slice() else {
        panic!("expected two casting forms");
    };
    assert!(normal.program.operations.iter().any(|operation| matches!(
        operation,
        Operation::Query {
            kind: QueryKind::ObjectSetSize,
            ..
        }
    )));
    assert!(
        paid.program
            .parameters
            .iter()
            .any(|parameter| parameter.value_type == ValueType::Int)
    );
    assert!(!paid.program.operations.iter().any(|operation| matches!(
        operation,
        Operation::Query {
            kind: QueryKind::ObjectSetSize,
            ..
        }
    )));
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    assert_eq!(catalog.abilities.len(), 1);
    let definition = catalog.abilities.first().unwrap();
    assert!(definition.display.is_some());
    assert!(definition.mode_choice.as_ref().unwrap().cleave.is_some());
    let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
        .render_card(catalog.cards[0].id);
    assert!(rendered.is_complete(), "{:?}", rendered.errors);
    assert_eq!(
        rendered.plain_text(&catalog).unwrap(),
        "Cleave {X}{R}{W}\nLantern Flare deals X damage to target creature or planeswalker and you gain X life. [X is the number of creatures you control.]"
    );
}

#[test]
fn resolution_counter_choice_keeps_announcement_and_costs() {
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let source = probe_source(
        "Artifact",
        "{R}, {T}, Discard a card: Put a +0/+1 counter or a +1/+0 counter on target creature.",
    );
    let (path, result) = grammar.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    let ability = &card.abilities[0];
    assert_eq!(ability.spec.additional_costs.len(), 1);
    let choice = ability.spec.mode_choice.as_ref().unwrap();
    assert!(choice.extension.choose_on_resolution);
    assert_eq!(choice.modes.len(), 2);
    assert_eq!(ability.spec.targets.len(), 1);
    assert!(
        choice
            .modes
            .iter()
            .all(|mode| mode.targets == ability.spec.targets && mode.effects.is_empty())
    );
    assert_ne!(ability.modes[0].program, ability.modes[1].program);
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    crate::build_catalog(vec![card], &linked).unwrap();
}
