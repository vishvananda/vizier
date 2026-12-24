use super::{ReminderPolicy, RulesTextRenderer, default_ruleset, ruleset_for_cards};
use crate::DefinitionCatalog;
use vizier_rules::{ActionKind, Operation};

// Pin display text and the executable counter-payment operands.
const PLAIN: &str = "Counter target spell unless its controller pays {1}.";
const ALTERNATIVES: &str =
    "Counter target black spell unless that spell's controller pays {B} or {3}.";
const ACTIVATED_ALTERNATIVES: &str =
    "{1}{B}: Counter target black spell unless that spell's controller pays {B} or {3}.";
const ACTIVATED_GENERIC: &str = "{U}, {T}: Counter target spell unless its controller pays {1}.";
const POWER_SINK: &str = "Counter target spell unless its controller pays {X}. If that player doesn't, they tap all lands with mana abilities they control and lose all unspent mana.";

fn source(text: &str) -> String {
    serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-000000000397",
        "name": "Generic Payment Counter",
        "layout": "normal",
        "mana_cost": "{X}{U}",
        "type_line": "Instant",
        "oracle_text": text,
    })
    .to_string()
}

fn activated_source(text: &str) -> String {
    serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-000000000398",
        "name": "Generic Activated Payment Counter",
        "layout": "normal",
        "mana_cost": "{2}{B}",
        "type_line": "Creature — Thrull Wizard",
        "oracle_text": text,
        "power": "1",
        "toughness": "1",
    })
    .to_string()
}

fn catalog(text: &str) -> DefinitionCatalog {
    let ruleset = default_ruleset().unwrap();
    let compiled = crate::compiler::compile_oracle_fixture(&source(text), &ruleset).unwrap();
    let linked = ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled)).unwrap();
    crate::build_catalog(vec![compiled], &linked).unwrap()
}

fn rendered_text(catalog: &DefinitionCatalog) -> String {
    let renderer = RulesTextRenderer::new(catalog, ReminderPolicy::None);
    let card = &catalog.cards[0];
    let face = catalog.face(card.default_face).unwrap();
    let canonical = renderer.render_card(card.id);
    let current = renderer.render_current(face.name, &face.abilities, &card.keywords, &[]);
    assert!(canonical.is_complete(), "{:?}", canonical.errors);
    assert!(current.is_complete(), "{:?}", current.errors);
    let text = canonical.plain_text(catalog).unwrap();
    assert_eq!(current.plain_text(catalog).unwrap(), text);
    text
}

fn assert_rendered_payment(text: &str, amount: Option<i64>, unpaid_mana: bool) {
    let catalog = catalog(text);
    let rendered = rendered_text(&catalog);
    assert_eq!(rendered, text);
    let id = catalog.abilities[0].programs.resolution.unwrap();
    let program = catalog.program(id).unwrap();
    default_ruleset().unwrap().verify(program).unwrap();
    let inputs = program
        .operations
        .iter()
        .find_map(|operation| match operation {
            Operation::ApplyAction {
                kind: ActionKind::CounterTargetUnlessControllerPays,
                inputs,
                ..
            } => Some(inputs),
            _ => None,
        })
        .unwrap();
    for flag in &inputs[2..] {
        assert!(program.operations.iter().any(|operation| matches!(operation, Operation::ConstBool { out, value } if out == flag && *value == unpaid_mana)));
    }
    match amount {
        Some(expected) => assert!(program.operations.iter().any(|operation| matches!(operation, Operation::ConstInt { out, value } if *out == inputs[1] && *value == expected))),
        None => assert!(program.parameters.contains(&inputs[1])),
    }
}

#[test]
fn counter_payment_renders_typed_amounts() {
    for value in [0, 1, 5, i64::from(u32::MAX)] {
        assert_rendered_payment(
            &PLAIN.replace("{1}", &format!("{{{value}}}")),
            Some(value),
            false,
        );
    }
    assert_rendered_payment(&PLAIN.replace("{1}", "{X}"), None, false);
}

#[test]
fn counter_payment_power_sink_policy_roundtrips() {
    assert_rendered_payment(POWER_SINK, None, true);
    let ruleset = default_ruleset().unwrap();
    let compiled =
        crate::compiler::compile_oracle_fixture(&source(ALTERNATIVES), &ruleset).unwrap();
    let linked = ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled)).unwrap();
    let catalog = crate::build_catalog(vec![compiled], &linked).unwrap();
    assert_eq!(rendered_text(&catalog), ALTERNATIVES);
    for (text, alternatives) in [
        (ACTIVATED_GENERIC, None),
        (ACTIVATED_ALTERNATIVES, Some((crate::ManaColor::Black, 3))),
    ] {
        let compiled =
            crate::compiler::compile_oracle_fixture(&activated_source(text), &ruleset).unwrap();
        let program = &compiled.abilities[0].program;
        ruleset.verify(program).unwrap();
        let inputs = program
            .operations
            .iter()
            .find_map(|operation| match operation {
                Operation::ApplyAction {
                    kind: ActionKind::CounterTargetUnlessControllerPays,
                    inputs,
                    ..
                } => Some(inputs),
                _ => None,
            })
            .unwrap();
        let expected = match alternatives {
            None => 1,
            Some((color, amount)) => {
                crate::CounterPaymentSpec::encode_mana_alternatives(color, amount).unwrap()
            }
        };
        assert!(program.operations.iter().any(|operation| matches!(operation, Operation::ConstInt { out, value } if *out == inputs[1] && *value == expected)));
        for flag in &inputs[2..] {
            assert!(program.operations.iter().any(|operation| matches!(operation, Operation::ConstBool { out, value: false } if out == flag)));
        }
        let linked = ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled)).unwrap();
        let catalog = crate::build_catalog(vec![compiled], &linked).unwrap();
        assert_eq!(rendered_text(&catalog), text);
    }
}
