use super::*;

#[test]
fn scalar_mixed_domain_reaches_its_real_announcement_owner() {
    let mut value = serde_json::json!({"modes":null,"targets":[{
        "chooser":null,"constraints":[],"count":{"Exactly":{"kind":"Constant","args":1}},
        "distribute":null,"filter":{"kind":"AnyOf","args":[
            {"kind":"OnStack","args":"Spell"},
            {"kind":"InZone","args":{"Shared":"Battlefield"}}
        ]},
        "kind":{"Object":{"kind":"Any","zones":["Stack","Battlefield"]}},
        "players":null,"slot":0
    }]});
    let program: ir::Program =
        serde_json::from_value(serde_json::json!({"instructions":[]})).unwrap();
    let announcement: ir::Announcement = serde_json::from_value(value.clone()).unwrap();
    assert!(
        lower_union(
            &mut Lowering::default(),
            Frame::Spell,
            &announcement,
            &program
        )
        .is_none()
    );
    value["targets"][0]["kind"]["Object"]["zones"] = serde_json::json!(["Stack"]);
    let announcement: ir::Announcement = serde_json::from_value(value).unwrap();
    assert!(
        lower_union(
            &mut Lowering::default(),
            Frame::Spell,
            &announcement,
            &program
        )
        .is_some()
    );
}

#[test]
fn printed_activated_mixed_color_uses_the_mixed_target() {
    use crate::oracle_node::CompilePath;
    let source: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id":"01c8d29f-4924-4d55-80bc-0c0c06bcb733",
        "name":"Eight-and-a-Half-Tails", "layout":"normal", "mana_cost":"{W}{W}",
        "type_line":"Legendary Creature — Fox Cleric", "power":"2", "toughness":"2",
        "oracle_text":"{1}{W}: Target permanent you control gains protection from white until end of turn.\n{1}: Target spell or permanent becomes white until end of turn."
    })).unwrap();
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, card) = compiler.compile_with_path(&source, &rules);
    assert_eq!(
        path,
        CompilePath::Node,
        "{:?}",
        compiler.audit_nodes(&source)
    );
    let card = card.unwrap();
    assert!(
        card.abilities
            .iter()
            .flat_map(|ability| &ability.continuous_programs)
            .any(
                |program| matches!(vizier_content_magic::decode_static_operation(program),
            Ok(vizier_content_magic::StaticOperation::SetColorSet(mask))
                if mask == vizier_content_magic::ManaColor::White.runtime_bit())
            )
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

/// A typed union whose envelope does not itself carry the mixed domain must
/// still retain one announcement and one resolving decision.
#[test]
fn mixed_union_keeps_one_target_and_resolution_choice() {
    use vizier_rules::{DecisionKind, Operation};
    let announcement: ir::Announcement = serde_json::from_value(serde_json::json!({
        "modes":null,"targets":[{
            "chooser":null,"constraints":[],"count":{"Exactly":{"kind":"Constant","args":1}},
            "distribute":null,"filter":{"kind":"AnyOf","args":[
                {"kind":"OnStack","args":"Spell"},
                {"kind":"InZone","args":{"Shared":"Battlefield"}}
            ]},
            "kind":{"Object":{"kind":"Any","zones":["Stack"]}},
            "players":null,"slot":0
        }]
    }))
    .unwrap();
    let value = serde_json::json!({"instructions":[
        {"kind":"Effect","args":{"result":0,"operation":{"kind":"ChooseValue","args":{
            "choosers":{"kind":"One","args":{"kind":"AbilityController"}},"kind":"Color",
            "terms":{"count":{"Exactly":{"kind":"Constant","args":1}},"except":[],"options":[],
                "ordered":false,"random":false,"secret":false,"unchosen":false}}}}},
        {"kind":"Effect","args":{"result":1,"operation":{"kind":"EffectOn","args":{
            "subject":{"Objects":{"kind":"One","args":{"kind":"Target","args":{"slot":0,"index":0}}}},
            "effects":[{"kind":"Term","args":{"family":"SpellOrPermanentEffect","form":"SetColor",
                "operands":[{"kind":"Term","args":{"family":"SettableColor","form":"TheChosenColor","operands":[]}}]}}],
            "until":"EndOfTurn"}}}}
    ]});
    let program: ir::Program = serde_json::from_value(value.clone()).unwrap();
    let body = lower_union(
        &mut Lowering::default(),
        Frame::Spell,
        &announcement,
        &program,
    )
    .unwrap()
    .unwrap();
    assert_eq!(body.targets.len(), 1);
    assert!(matches!(&body.targets[0].predicate,
        TargetSpecPredicate::KindsMatching { kinds, .. }
        if kinds.len() == 2 && kinds[0].0 == Domain::Spell && kinds[1].0 == Domain::Permanent));
    let validation = body
        .program
        .operations
        .iter()
        .position(|op| matches!(op, Operation::ValidateTarget { .. }))
        .unwrap();
    let decision = body
        .program
        .operations
        .iter()
        .position(|op| {
            matches!(
                op,
                Operation::Choose {
                    kind: DecisionKind::Color,
                    maximum: 1,
                    ..
                }
            )
        })
        .unwrap();
    assert!(validation < decision);
    assert!(
        body.continuous
            .iter()
            .any(|program| program.operations.iter().any(|op| matches!(
                op,
                Operation::EmitContribution {
                    kind: vizier_rules::ContributionKind::SetSourceChosenColor,
                    ..
                }
            )))
    );

    let mut optional = announcement.clone();
    optional.targets[0].count = ir::Count::UpTo(ir::Expr::Constant(1));
    assert!(lower_union(&mut Lowering::default(), Frame::Spell, &optional, &program).is_none());
    let mut another_target = announcement.clone();
    another_target
        .targets
        .push(another_target.targets[0].clone());
    assert!(
        lower_union(
            &mut Lowering::default(),
            Frame::Spell,
            &another_target,
            &program
        )
        .is_none()
    );

    for (pointer, replacement) in [
        (
            "/instructions/0/args/operation/args/terms/secret",
            serde_json::json!(true),
        ),
        (
            "/instructions/0/args/operation/args/terms/count/Exactly/args",
            serde_json::json!(2),
        ),
        (
            "/instructions/1/args/operation/args/until",
            serde_json::json!("Indefinite"),
        ),
        (
            "/instructions/1/args/operation/args/subject/Objects/args/args/slot",
            serde_json::json!(1),
        ),
    ] {
        let mut invalid = value.clone();
        *invalid.pointer_mut(pointer).unwrap() = replacement;
        let program: ir::Program = serde_json::from_value(invalid).unwrap();
        assert!(
            lower_union(
                &mut Lowering::default(),
                Frame::Spell,
                &announcement,
                &program
            )
            .unwrap()
            .is_err(),
            "accepted {pointer}"
        );
    }
}

#[test]
fn implied_spell_or_permanent_keeps_one_resolution_color_decision() {
    use vizier_rules::{CaptureKind, DecisionKind, Operation, ValueType};

    let choice = serde_json::json!({"kind":"Effect","args":{"result":0,"operation":{
        "kind":"ChooseValue","args":{"choosers":{"kind":"One","args":{"kind":"AbilityController"}},
        "kind":"Color","terms":{"count":{"Exactly":{"kind":"Constant","args":1}},
        "except":[],"options":[{"kind":"Term","args":{"family":"ChoosableColor","form":"AnyColor","operands":[]}}],
        "ordered":false,"random":false,"secret":false,"unchosen":false}}}}});
    let target =
        serde_json::json!({"kind":"One","args":{"kind":"Target","args":{"slot":0,"index":0}}});
    let spell_effect = serde_json::json!({"kind":"Effect","args":{"result":1,"operation":{
        "kind":"EffectOn","args":{"subject":{"Objects":target.clone()},
        "effects":[{"kind":"Term","args":{"family":"SpellEffect","form":"SetColor",
            "operands":[{"kind":"Term","args":{"family":"SettableColor","form":"TheChosenColor","operands":[]}}]}}],
        "until":"EndOfTurn"}}}});
    let permanent_effect = serde_json::json!({"kind":"Effect","args":{"result":1,"operation":{
        "kind":"CreateContinuousEffect","args":{"source":{"kind":"Source"},
        "affected":{"Objects":target},"changes":[{"kind":"ChosenColor","args":{"mode":"Set"}}],
        "duration":"EndOfTurn","evaluation":"Snapshot"}}}});
    let mode = |kind: &str, zone: &str, effect: serde_json::Value| -> ir::Mode {
        serde_json::from_value(serde_json::json!({
            "announcement":{"modes":null,"targets":[{"chooser":null,"constraints":[],
                "count":{"Exactly":{"kind":"Constant","args":1}},"distribute":null,
                "filter":{"kind":"Any"},"kind":{"Object":{"kind":kind,"zones":[zone]}},
                "players":null,"slot":0}]},
            "body":{"instructions":[choice.clone(),effect]},"weight":1,"requires":null
        }))
        .unwrap()
    };
    let selection = ir::ModeSelection {
        count: ir::ModeCount {
            minimum: ir::Expr::Constant(1),
            maximum: ir::Expr::Constant(1),
        },
        options: vec![
            mode("Spell", "Stack", spell_effect),
            mode("Permanent", "Battlefield", permanent_effect),
        ],
        rules: ir::ModeRules {
            repetition: ir::ModeRepetition::OnceEach,
            availability: ir::ModeAvailability::Any,
            surcharge: None,
            targets: ir::ModeTargetPolicy::MayShare,
            acceptance: ir::ModeAcceptance::Required,
        },
        mechanism: ir::ModeMechanism::Implied,
        budget: None,
    };
    let announcement = ir::Announcement {
        targets: Vec::new(),
        modes: None,
    };
    let empty = ir::Program {
        instructions: Vec::new(),
    };
    let body = lower(
        &mut Lowering::default(),
        Frame::Spell,
        &announcement,
        &selection,
        &empty,
    )
    .unwrap()
    .unwrap();
    assert!(matches!(&body.targets[0].predicate,
        TargetSpecPredicate::KindsMatching { kinds, .. }
        if kinds.len() == 2 && kinds[0].0 == Domain::Spell && kinds[1].0 == Domain::Permanent));
    assert_eq!(body.targets.len(), 1);
    let operations = &body.program.operations;
    let validation = operations
        .iter()
        .position(|op| matches!(op, Operation::ValidateTarget { .. }))
        .unwrap();
    let decision = operations
        .iter()
        .position(|op| {
            matches!(
                op,
                Operation::Choose {
                    kind: DecisionKind::Color,
                    maximum: 1,
                    ..
                }
            )
        })
        .unwrap();
    assert!(validation < decision);
    for value_type in [ValueType::Target, ValueType::Color] {
        assert!(operations.iter().any(
            |op| matches!(op, Operation::Capture { value, .. } if value.value_type == value_type)
        ));
    }
    assert!(
        body.program
            .captures
            .iter()
            .any(|capture| capture.kind == CaptureKind::LockedTarget)
    );
    assert!(
        body.continuous
            .iter()
            .any(|program| program.operations.iter().any(|op| matches!(
                op,
                Operation::EmitContribution {
                    kind: vizier_rules::ContributionKind::SetSourceChosenColor,
                    ..
                }
            )))
    );

    let mut different = selection.clone();
    if let ir::Instruction::Effect {
        operation: ir::Operation::CreateContinuousEffect { duration, .. },
        ..
    } = &mut different.options[1].body.instructions[1]
    {
        *duration = ir::Duration::Indefinite;
    } else {
        panic!("permanent color effect");
    }
    assert!(
        lower(
            &mut Lowering::default(),
            Frame::Spell,
            &announcement,
            &different,
            &empty
        )
        .unwrap()
        .is_err()
    );
    let mut secret = selection.clone();
    if let ir::Instruction::Effect {
        operation: ir::Operation::ChooseValue { terms, .. },
        ..
    } = &mut secret.options[0].body.instructions[0]
    {
        terms.secret = true;
    } else {
        panic!("color decision");
    }
    assert!(
        lower(
            &mut Lowering::default(),
            Frame::Spell,
            &announcement,
            &secret,
            &empty
        )
        .unwrap()
        .is_err()
    );
}
