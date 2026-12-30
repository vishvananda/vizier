//! The v248 reading of Phyrexian Dreadnought's resolving payment.
use oracle_ir_grammar::model::ir;
use vizier_rules::{ActionKind, ObjectNumber, Operation, SelectionSetTest};

fn card_value() -> serde_json::Value {
    serde_json::from_str(r#"{"abilities":[{"args":{"kind":"Trample"},"kind":"Keyword"},{"args":{"announcement":{"modes":null,"targets":[]},"body":{"instructions":[{"args":{"operation":{"args":{"cost":{"parts":[{"Constrained":{"constraints":[{"TotalProperty":{"amount":{"args":12,"kind":"Constant"},"comparison":"GreaterOrEqual","property":"Power"}}],"part":{"Sacrifice":{"choose":"AnyNumber","objects":{"args":{"filter":{"args":"Creature","kind":"CardType"},"kind":"Permanent","scope":{"Shared":"Battlefield"}},"kind":"Zone"}}}}}]},"optional":true,"player":{"kind":"AbilityController"}},"kind":"PayCost"},"result":0},"kind":"Effect"},{"args":{"condition":{"args":{"args":0,"kind":"PaymentChosen"},"kind":"Not"},"otherwise":{"instructions":[]},"then":{"instructions":[{"args":{"operation":{"args":{"choose":null,"objects":{"args":{"kind":"Source"},"kind":"One"},"players":{"args":{"kind":"AbilityController"},"kind":"One"}},"kind":"Sacrifice"},"result":4294967295},"kind":"Effect"}]}},"kind":"If"}]},"event":{"ZoneChange":{"from":null,"objects":{"args":{"kind":"Source"},"kind":"SameObject"},"to":"Battlefield"}},"intervening_if":null,"limits":{"per_turn":null,"total":null},"resolution_exception":null},"kind":"Triggered"}],"characteristics":{"card_types":["Artifact","Creature"],"color_indicator":[],"defense":null,"loyalty":null,"mana_cost":[{"Generic":1}],"power_toughness":[12,12],"subtypes":["Phyrexian","Dreadnought"],"supertypes":[]},"name":"Phyrexian Dreadnought","schema_version":248}"#).unwrap()
}

fn card(value: serde_json::Value) -> ir::Card {
    serde_json::from_value(value).unwrap()
}

#[test]
fn dreadnought_whole_card_uses_tested_public_selection() {
    let card = card(card_value());
    let lowered: Vec<_> = card
        .abilities
        .iter()
        .enumerate()
        .map(|(index, ability)| super::lower_in(index, ability, &card).unwrap())
        .collect();
    assert_eq!(lowered.len(), 2);
    let super::NodeAbility::Triggered(triggered) = &lowered[1] else {
        panic!("entry trigger expected")
    };
    assert_eq!(
        triggered.trigger.spec.subject,
        crate::TriggerSubject::Source
    );
    assert_eq!(
        triggered.trigger.spec.to_zone,
        Some(crate::AbilityZone::Battlefield)
    );
    assert!(triggered.body.targets.is_empty());
    assert!(vizier_content_magic::selected_sacrifice::pays_with_selection(&triggered.body.program));
    assert!(!vizier_content_magic::selected_sacrifice::observes_batch(
        &triggered.body.program
    ));
    // Merely carrying a power test does not identify the payment.
    let mut unrelated = triggered.body.program.clone();
    let branch = unrelated
        .operations
        .iter_mut()
        .find_map(|op| {
            if let Operation::If {
                else_operations, ..
            } = op
            {
                Some(else_operations)
            } else {
                None
            }
        })
        .expect("payment branch");
    branch.clear();
    assert!(!vizier_content_magic::selected_sacrifice::pays_with_selection(&unrelated));
    let ops = &triggered.body.program.operations;
    let (position, inputs) = ops
        .iter()
        .enumerate()
        .find_map(|(index, op)| {
            let Operation::ApplyAction {
                kind: ActionKind::ObjectSelection,
                inputs,
                ..
            } = op
            else {
                return None;
            };
            Some((index, inputs))
        })
        .expect("public object selection");
    assert!(inputs.len() >= 6, "{inputs:?}");
    let constant = |reg| {
        ops[..position].iter().find_map(|op| {
            let Operation::ConstInt { out, value } = op else {
                return None;
            };
            if *out != reg {
                return None;
            }
            Some(*value)
        })
    };
    assert_eq!(
        constant(inputs[4]),
        Some(SelectionSetTest::EmptyOrTotalAtLeast(ObjectNumber::Power).code())
    );
    assert_eq!(constant(inputs[5]), Some(12));
    assert!(ops[position + 1..].iter().any(|op| matches!(
        op,
        Operation::LoadCapture {
            capture_tag: vizier_rules::SELECTED_OBJECTS_CAPTURE,
            ..
        }
    )));
}

#[test]
fn different_constraint_and_nonpositive_bound_are_not_this_payment() {
    for (field, replacement) in [("comparison", "LessOrEqual"), ("property", "Toughness")] {
        let mut value = card_value();
        value["abilities"][1]["args"]["body"]["instructions"][0]["args"]["operation"]["args"]["cost"]
            ["parts"][0]["Constrained"]["constraints"][0]["TotalProperty"][field] =
            replacement.into();
        let card = card(value);
        assert!(
            super::lower_in(1, &card.abilities[1], &card).is_err(),
            "{field}"
        );
    }
    let mut value = card_value();
    value["abilities"][1]["args"]["body"]["instructions"][0]["args"]["operation"]["args"]["cost"]
        ["parts"][0]["Constrained"]["constraints"][0]["TotalProperty"]["amount"]["args"] = 0.into();
    let card = card(value);
    assert!(super::lower_in(1, &card.abilities[1], &card).is_err());
}
