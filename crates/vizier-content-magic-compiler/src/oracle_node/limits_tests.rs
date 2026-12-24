//! Typed activation conditions preserve their existing catalog contract.
use super::CompilePath;

#[test]
fn rocket_launcher_preserves_activation_control_and_delayed_program() {
    use vizier_rules::{ActionKind, Operation};
    let source: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id":"11720db4-5b6b-49ba-bf31-4d944921d6f1", "name":"Rocket Launcher",
        "layout":"normal", "mana_cost":"{4}", "type_line":"Artifact",
        "oracle_text":"{2}: This artifact deals 1 damage to any target. Destroy this artifact at the beginning of the next end step. Activate only if you've controlled this artifact continuously since the beginning of your most recent turn."
    })).unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, result) = crate::OracleGrammarCompiler::shared()
        .unwrap()
        .compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    let ability = &card.abilities[0];
    assert_eq!(
        ability.spec.activation.as_ref().unwrap().timing,
        crate::ActivationTiming::ContinuouslyControlledSinceTurnStart
    );
    assert!(ability.program.operations.iter().any(|op| matches!(
        op,
        Operation::ApplyAction {
            kind: ActionKind::ScheduleProgram,
            ..
        }
    )));
    assert!(card.abilities.len() > 1);
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn source_control_and_snow_mountain_limits_preserve_operands() {
    use oracle_ir_grammar::model::ir::ActivationLimits;
    use serde_json::json;
    let parse = |condition| {
        serde_json::from_value::<ActivationLimits>(json!({
            "once":true,"once_each_turn":false,"sorcery":false,"activators":null,
            "keyword":null,"modifiers":[],"condition":condition
        }))
        .unwrap()
    };
    let snow = json!({"kind":"Compare","args":{
        "left":{"kind":"CountObjects","args":{"kind":"Zone","args":{
            "kind":"Permanent","scope":{"Players":{"zone":"Battlefield","players":{"kind":"One","args":{"kind":"AbilityController"}}}},
            "filter":{"kind":"AllOf","args":[{"kind":"Subtype","args":"Mountain"},{"kind":"Supertype","args":"Snow"}]}}}},
        "test":{"kind":"Compare","args":{"comparison":"GreaterOrEqual","value":{"kind":"Constant","args":1}}}}});
    let result = super::limits::lower_limits(
        &mut super::context::Lowering::default(),
        &parse(snow.clone()),
    )
    .unwrap();
    assert_eq!(result.tracking, crate::ActivationTracking::OncePerObject);
    assert_eq!(
        result.conditions[0].value,
        crate::ActivationConditionValue::ActivatorControlsSnowMountain
    );
    assert_eq!(result.conditions[0].operand, 1);
    let mut wrong = snow;
    wrong["args"]["left"]["args"]["args"]["filter"]["args"][1]["args"] = json!("Legendary");
    // Another supertype is a general condition, never the snow form.
    let result =
        super::limits::lower_limits(&mut super::context::Lowering::default(), &parse(wrong));
    assert!(!result.is_ok_and(|limits| {
        limits.conditions[0].value == crate::ActivationConditionValue::ActivatorControlsSnowMountain
    }));

    let control = json!({"kind":"ObjectMatches","args":{"object":{"kind":"Source"},"filter":{"kind":"State","args":"ControlledSinceMostRecentTurn"}}});
    let result = super::limits::lower_limits(
        &mut super::context::Lowering::default(),
        &parse(control.clone()),
    )
    .unwrap();
    assert_eq!(
        result.timing,
        crate::ActivationTiming::ContinuouslyControlledSinceTurnStart
    );
    let mut other_activator = parse(control);
    other_activator.activators = Some(oracle_ir_grammar::model::ir::PlayerSet::All);
    assert!(
        super::limits::lower_limits(&mut super::context::Lowering::default(), &other_activator)
            .is_err()
    );
}

#[test]
fn formidable_total_power_preserves_activation_condition() {
    let card: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id":"00000000-0000-4000-8000-00000000f897", "name":"Power Threshold",
        "layout":"normal", "type_line":"Creature — Bear", "mana_cost":"{1}",
        "power":"2", "toughness":"2", "keywords":["Formidable"],
        "oracle_text":"Formidable — {T}: Add {C}{C}{C}. Activate only if creatures you control have total power 8 or greater."
    })).unwrap();
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, node) = compiler.compile_with_path(&card, &rules);
    assert_eq!(path, CompilePath::Node);
    let node = node.unwrap();
    let condition = &node.abilities[0]
        .spec
        .activation
        .as_ref()
        .unwrap()
        .conditions[0];
    assert_eq!(
        condition.value,
        crate::ActivationConditionValue::ActivatorCreatureTotalPower
    );
    assert_eq!(condition.operand, 8);
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&node)).unwrap();
    let catalog = crate::build_catalog(vec![node], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn printed_blocked_activation_compiles_normally() {
    let source: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id":"da4ed552-a85a-47e1-ab67-5c93a9a20048", "name":"Grizzled Wolverine",
        "layout":"normal", "mana_cost":"{2}{R}", "type_line":"Creature — Wolverine",
        "oracle_text":"{R}: This creature gets +2/+0 until end of turn. Activate only during the declare blockers step, only if at least one creature is blocking this creature, and only once each turn.",
        "power":"2", "toughness":"2"
    })).unwrap();
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node);
    let node = result.unwrap();
    let activation = node.abilities[0].spec.activation.as_ref().unwrap();
    assert_eq!(
        activation.timing,
        crate::ActivationTiming::during_step(crate::TriggerStep::DeclareBlockers, false)
    );
    assert_eq!(activation.tracking, crate::ActivationTracking::OnceEachTurn);
    assert_eq!(
        activation.conditions[0].value,
        crate::ActivationConditionValue::SourceIsBlocked
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&node)).unwrap();
    let catalog = crate::build_catalog(vec![node], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn distinct_power_limit_checks_scope_and_operand() {
    use serde_json::json;
    let base = json!({"once":false,"once_each_turn":false,"sorcery":false,"activators":null,"keyword":null,"modifiers":[],"condition":{
        "kind":"Compare","args":{"left":{"kind":"CountDistinct","args":{"property":"Powers","objects":{"kind":"Zone","args":{"kind":"Permanent","scope":{"Shared":"Battlefield"},"filter":{"kind":"AllOf","args":[{"kind":"CardType","args":"Creature"},{"kind":"ControlledBy","args":{"kind":"One","args":{"kind":"AbilityController"}}}]}}}}},"test":{"kind":"Compare","args":{"comparison":"GreaterOrEqual","value":{"kind":"Constant","args":3}}}}}});
    let parse = |value| {
        serde_json::from_value::<oracle_ir_grammar::model::ir::ActivationLimits>(value).unwrap()
    };
    let mut lowering = super::context::Lowering::default();
    let limit = super::limits::lower_limits(&mut lowering, &parse(base.clone())).unwrap();
    assert_eq!(
        limit.conditions[0].value,
        crate::ActivationConditionValue::ActivatorDistinctCreaturePowerCount
    );
    assert_eq!(limit.conditions[0].operand, 3);
    let mut invalid = base.clone();
    invalid["condition"]["args"]["left"]["args"]["objects"]["args"]["filter"]["args"][1]["args"]
        ["args"]["kind"] = json!("Active");
    let result =
        super::limits::lower_limits(&mut super::context::Lowering::default(), &parse(invalid));
    assert!(!result.is_ok_and(|limits| {
        limits.conditions[0].value
            == crate::ActivationConditionValue::ActivatorDistinctCreaturePowerCount
    }));
    let mut invalid = base;
    invalid["activators"] = json!({"kind":"All"});
    assert!(
        super::limits::lower_limits(&mut super::context::Lowering::default(), &parse(invalid))
            .is_err()
    );
}

#[test]
fn snow_basic_land_tracking_preserves_type_and_rejects_extra_filters() {
    use serde_json::json;
    let base = json!({"once":false,"once_each_turn":false,"sorcery":false,"condition":null,"activators":null,"keyword":null,"modifiers":[{"kind":"ActivationRule","args":{"MaxPerTurn":{"kind":"CountObjects","args":{"kind":"Zone","args":{"kind":"Permanent","scope":{"Shared":"Battlefield"},"filter":{"kind":"AllOf","args":[{"kind":"Supertype","args":"Snow"},{"kind":"Subtype","args":"Swamp"},{"kind":"ControlledBy","args":{"kind":"One","args":{"kind":"AbilityController"}}}]}}}}}}]});
    let parse = |value| {
        serde_json::from_value::<oracle_ir_grammar::model::ir::ActivationLimits>(value).unwrap()
    };
    let result = super::limits::lower_limits(
        &mut super::context::Lowering::default(),
        &parse(base.clone()),
    )
    .unwrap();
    assert_eq!(
        result.tracking,
        crate::ActivationTracking::AtMostEachTurnByControlledSnowBasicLand(
            crate::BasicLandType::Swamp
        )
    );
    let mut invalid = base;
    invalid["modifiers"][0]["args"]["MaxPerTurn"]["args"]["args"]["filter"]["args"]
        .as_array_mut()
        .unwrap()
        .push(json!({"kind":"Tapped"}));
    assert!(
        super::limits::lower_limits(&mut super::context::Lowering::default(), &parse(invalid))
            .is_err()
    );
}

#[test]
fn graveyard_subtype_binds_ability_controller_and_rejects_opponent() {
    use serde_json::json;
    let base = json!({"once":false,"once_each_turn":false,"sorcery":false,"activators":null,"keyword":null,"modifiers":[],"condition":{"kind":"Compare","args":{"left":{"kind":"CountObjects","args":{"kind":"Zone","args":{"kind":"Card","scope":{"Players":{"players":{"kind":"One","args":{"kind":"AbilityController"}},"zone":"Graveyard"}},"filter":{"kind":"Subtype","args":"Elf"}}}},"test":{"kind":"Compare","args":{"comparison":"GreaterOrEqual","value":{"kind":"Constant","args":1}}}}}});
    let parse = |value| {
        serde_json::from_value::<oracle_ir_grammar::model::ir::ActivationLimits>(value).unwrap()
    };
    let result = super::limits::lower_limits(
        &mut super::context::Lowering::default(),
        &parse(base.clone()),
    )
    .unwrap();
    assert_eq!(result.graveyard_subtype.as_deref(), Some("Elf"));
    let mut invalid = base;
    invalid["activators"] = json!({"kind":"All"});
    assert!(
        super::limits::lower_limits(&mut super::context::Lowering::default(), &parse(invalid))
            .is_err()
    );
}

#[test]
fn source_counter_and_hand_thresholds_preserve_comparison_and_scope() {
    use serde_json::{Value, json};
    use vizier_rules::IntegerComparison;
    let lower = |condition: Value| {
        let limits = serde_json::from_value(json!({
            "once":false,"once_each_turn":false,"sorcery":false,"activators":null,
            "keyword":null,"modifiers":[],"condition":condition
        }))
        .unwrap();
        super::limits::lower_limits(&mut super::context::Lowering::default(), &limits)
    };
    let counter = json!({"kind":"ObjectMatches", "args":{
        "object":{"kind":"Source"},
        "filter":{"kind":"Counters", "args":{
            "comparison":"GreaterOrEqual", "kind":{"Named":"OilCounter"},
            "value":{"kind":"Constant","args":5}
        }}
    }});
    let result = lower(counter.clone()).unwrap();
    assert_eq!(
        result.conditions[0].value,
        crate::ActivationConditionValue::SourceCounterCount(crate::CounterKind::Oil)
    );
    assert_eq!(
        result.conditions[0].comparison,
        IntegerComparison::GreaterThanOrEqual
    );
    assert_eq!(result.conditions[0].operand, 5);
    let mut invalid = counter;
    invalid["args"]["filter"]["args"]["value"]["args"] = json!(-1);
    // The fixed form holds a count of zero or more. The ability keeps any
    // other number as a program.
    assert_eq!(
        lower(invalid).unwrap().conditions,
        [super::limits::program_holds()]
    );

    let hand = json!({"kind":"Compare", "args":{
        "left":{"kind":"CountObjects", "args":{"kind":"Zone", "args":{
            "kind":"Card", "filter":{"kind":"Any"},
            "scope":{"Players":{"zone":"Hand","players":{"kind":"One","args":{"kind":"AbilityController"}}}}
        }}},
        "test":{"kind":"Compare","args":{
            "comparison":"GreaterOrEqual","value":{"kind":"Constant","args":7}
        }}
    }});
    let result = lower(hand.clone()).unwrap();
    assert_eq!(
        result.conditions[0].value,
        crate::ActivationConditionValue::ActivatorHandSize
    );
    assert_eq!(
        result.conditions[0].comparison,
        IntegerComparison::GreaterThanOrEqual
    );
    assert_eq!(result.conditions[0].operand, 7);
    let mut invalid = hand;
    invalid["args"]["left"]["args"]["args"]["scope"]["Players"]["zone"] = json!("Exile");
    assert!(!lower(invalid).is_ok_and(|limits| {
        limits.conditions[0].value == crate::ActivationConditionValue::ActivatorHandSize
    }));
}

#[test]
fn land_activation_counts_only_the_listed_subtypes() {
    use vizier_content_magic::{ActivationConditionValue, ActivationObjectCount, BasicLandType};
    let source: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id": "2b8144a0-08d2-4c28-9fd7-5d90f90105e4",
        "name": "Bleachbone Verge", "layout": "normal", "type_line": "Land",
        "oracle_text": "{T}: Add {B}.\n{T}: Add {W}. Activate only if you control a Plains or a Swamp."
    })).unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, card) = crate::OracleGrammarCompiler::shared()
        .unwrap()
        .compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node);
    let card = card.unwrap();
    assert!(
        card.abilities[0]
            .spec
            .activation
            .as_ref()
            .unwrap()
            .conditions
            .is_empty()
    );
    let activation = card.abilities[1].spec.activation.as_ref().unwrap();
    let mask = BasicLandType::Plains.runtime_bit() | BasicLandType::Swamp.runtime_bit();
    let count = ActivationObjectCount::ControlledLandTypes(mask);
    assert_eq!(
        activation.conditions[0].value,
        ActivationConditionValue::ActivatorObjectCount(count)
    );
    assert_eq!(
        ActivationObjectCount::from_encoding(count.encoding()),
        Some(count)
    );
    assert!(!count.accepts_bound(vizier_rules::IntegerComparison::GreaterThanOrEqual, 2));
    for mask in [0, 7, 32, 128] {
        assert!(ActivationObjectCount::from_encoding([5, mask]).is_none());
    }
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}
