use super::*;

#[test]
fn operations_and_activation_choices_are_directly_typed() {
    let combat_source = include_str!("testdata/clockwork-combat-original.mtg");
    let combat = parse_input(combat_source, "clockwork-combat.mtg").expect("parse combat");
    let Some(proto::local_definition::Kind::Card(card)) = &combat.definitions[0].kind else {
        panic!("Clockwork combat card")
    };
    assert_eq!(
        card.abilities[0].operations[0].operation_key,
        "enters_with_counters"
    );
    assert_eq!(
        card.abilities[1].operations[0].operation_key,
        "end_of_combat_participated_change_source_counter"
    );
    crate::compile_local_definitions(&combat.definitions).expect("combat definition compiles");

    let wind_source = include_str!("testdata/freyalise-s-winds-original.mtg");
    let wind = parse_input(wind_source, "wind-entry.mtg").expect("parse wind entry");
    let Some(proto::local_definition::Kind::Card(card)) = &wind.definitions[0].kind else {
        panic!("Wind entry card")
    };
    assert_eq!(
        card.abilities[0].operations[0].operation_key,
        "enters_with_counters"
    );
    crate::compile_local_definitions(&wind.definitions).expect("wind entry compiles");

    let activation_source = include_str!("testdata/clockwork-activation-original.mtg");
    let activation =
        parse_input(activation_source, "clockwork-activation.mtg").expect("parse activation");
    let Some(proto::local_definition::Kind::Card(card)) = &activation.definitions[0].kind else {
        panic!("Clockwork activation card")
    };
    assert_eq!(
        card.abilities[0].operations[0].operation_key,
        "put_source_counters_up_to_x"
    );
    assert!(matches!(
        card.abilities[0]
            .activation_mana_cost
            .as_ref()
            .map(|cost| cost.requirements.as_slice()),
        Some([
            proto::ManaRequirement {
                kind,
                amount: 1,
            }
        ]) if *kind == proto::ManaKind::Variable as i32
    ));
    let Some(proto::action::Kind::Activate(action)) = &activation.actions[0].kind else {
        panic!("Clockwork activation action")
    };
    let choices = action.choices.as_ref().expect("inline X choice");
    assert_eq!(choices.variables[0].variable, "x");
    assert_eq!(choices.variables[0].value, 3);
    let choice = activation
        .actions
        .iter()
        .find_map(|action| match &action.kind {
            Some(proto::action::Kind::ChooseVariables(choice)) => Some(choice),
            _ => None,
        })
        .expect("Clockwork resolution choice");
    assert_eq!(choice.variables[0].variable, "y");
    assert_eq!(choice.variables[0].value, 2);
    crate::compile_local_definitions(&activation.definitions)
        .expect("activation definition compiles");

    let altar_source = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../compliance/cases/sets/2X2/phyrexian-altar.mtg"
    ));
    let altar = parse_input(altar_source, "phyrexian-altar.mtg").expect("parse altar");
    let Some(proto::action::Kind::Activate(action)) = altar.actions[0].kind.as_ref() else {
        panic!("altar activation action")
    };
    let choices = action.choices.as_ref().expect("mana and payment choices");
    assert!(matches!(
        choices.choices.as_slice(),
        [proto::ChoiceValue {
            occurrence: 1,
            label: None,
            value: Some(proto::Value {
                kind: Some(proto::value::Kind::ManaKind(kind))
            })
        }] if *kind == proto::ManaKind::Green as i32
    ));
    assert_eq!(
        choices.payment.as_ref().expect("payment").sacrifices,
        ["fodder"]
    );

    let target_and_payment = parse_input(
        r#"compliance = 3;
id = "activation-target-and-payment";
case = "An activation selects a target and pays a sacrifice cost";
rules = "mcr-2026-08-07";
oracle = "oracle-2026-08-22";
defaults = isolated_action_v3;
tags = ["activated-ability", "target", "sacrifice"];
covers = ["602.2b", "115.1a"];

state {
  mana A = { black: 1 };
  card "Generic Activated Source" as $source { owner = A; controller = A; zone = battlefield; }
  card "Generic Payment Creature" as $payment { owner = A; controller = A; zone = battlefield; }
  card "Generic Target Creature" as $target { owner = B; controller = B; zone = battlefield; }
}

actions {
  A activate $source ability printed 1 targeting $target choosing { sacrifice = $payment; };
}"#,
        "activation-target-and-payment.mtg",
    )
    .expect("parse target and payment choices together");
    let Some(proto::action::Kind::Activate(action)) = target_and_payment.actions[0].kind.as_ref()
    else {
        panic!("target and payment activation action")
    };
    let choices = action.choices.as_ref().expect("activation choices");
    assert_eq!(choices.target_groups.len(), 1);
    assert_eq!(
        choices.payment.as_ref().expect("payment").sacrifices,
        ["payment"]
    );
}
