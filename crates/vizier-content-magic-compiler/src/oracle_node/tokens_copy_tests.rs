use super::super::bindings::Bindings;
use super::super::context::Host;
use super::*;
use vizier_rules::{ActionKind, ProgramKind, ProposalKind, QueryKind};

fn copy_operation() -> ir::Operation {
    serde_json::from_value(serde_json::json!({
        "kind":"CreateTokens", "args":{
            "players":{"kind":"One","args":{"kind":"AbilityController"}},
            "tokens":[{"amount":{"kind":"Constant","args":1}, "words":"CreatingEffect",
                "recipe":{"Copy":{"object":{"kind":"AttachedToCurrentOrLastKnown","args":{"kind":"Source"}},
                    "exceptions":[{"kind":"SetPowerToughness","args":{"power":{"kind":"Constant","args":2},"toughness":{"kind":"Constant","args":3}}}]}}}],
            "entry":{"controller":null,"counters":[],"states":[],"tapped":false}
        }
    })).unwrap()
}

#[test]
fn activated_copy_with_discard_binds_source_and_preserves_cost_and_timing() {
    use super::super::frame::NodeAbility;
    use vizier_rules::{CaptureKind, ScheduleBoundaryKind, ScheduleStep};

    let text = "{2}{U}, {T}, Discard a card: Create a token that's a copy of this creature, except it has flying. Exile that token at the beginning of the next end step. Activate only as a sorcery.";
    let audit = super::super::tests::audit("Creature", text);
    let Some(NodeAbility::Activated(node)) = &audit[0].lowered else {
        panic!("activated copy did not lower: {audit:?}");
    };
    assert_eq!(node.activation.timing, crate::ActivationTiming::Sorcery);
    assert!(node.activation.taps_source);
    assert_eq!(
        node.activation.mana_cost.as_ref().unwrap().symbols,
        [
            crate::ManaSymbol::Generic(2),
            crate::ManaSymbol::Kind(crate::ManaKind::Blue)
        ]
    );
    assert!(matches!(
        node.activation.additional_costs.as_slice(),
        [crate::AdditionalCostSpec::Extension(
            crate::AdditionalCostExtension::DiscardChosenCard
        )]
    ));
    let program = &node.body.program;
    let source = program.parameters[0];
    assert!(program.captures.iter().any(|capture| {
        capture.kind == CaptureKind::SourceAtCreation
            && capture.tag == super::super::emit::EXPLICIT_SOURCE.tag
    }));
    assert!(
        program
            .operations
            .iter()
            .any(|operation| matches!(operation,
                Operation::Capture { capture_tag, value }
                if *capture_tag == super::super::emit::EXPLICIT_SOURCE.tag && *value == source
            ))
    );
    assert!(
        program
            .operations
            .iter()
            .any(|operation| matches!(operation,
                Operation::ConstScheduleBoundary { value, .. }
                if *value == ScheduleBoundaryKind::any(ScheduleStep::End)
            ))
    );
    assert!(program.operations.iter().any(|operation| matches!(operation,
        Operation::ConstInt { value, .. } if *value == crate::GrantedKeyword::Flying.runtime_tag()
    )));
    assert!(node.body.scheduled.is_some());
}

fn lower(operation: &ir::Operation, source: bool) -> (Lowered<()>, Scope) {
    let mut lowering = Lowering::default();
    lowering.host = Some(Host::Typed(PermanentType::Creature));
    let mut scope = Scope {
        bindings: if source {
            Bindings::with_source()
        } else {
            Bindings::default()
        },
        ..Scope::default()
    };
    let ir::Operation::CreateTokens {
        players,
        tokens,
        entry,
    } = operation
    else {
        panic!("token operation")
    };
    let result = create(&mut lowering, &mut scope, operation, players, tokens, entry);
    (result, scope)
}

#[test]
fn attached_copy_fixed_stats_operands_and_refusals() {
    let operation = copy_operation();
    let (result, scope) = lower(&operation, true);
    result.unwrap();
    assert_eq!((scope.tokens[0].power, scope.tokens[0].toughness), (2, 3));
    assert!(scope.tokens[0].copy_target);
    let program = scope.emitter.finish(ProgramKind::TriggerResolution);
    let host = program
        .operations
        .iter()
        .find_map(|op| {
            if let Operation::Query {
                out,
                kind: QueryKind::AttachedObject,
                ..
            } = op
            {
                Some(*out)
            } else {
                None
            }
        })
        .unwrap();
    assert!(program.operations.iter().any(|op| matches!(op,
        Operation::ProposeEvent { kind: ProposalKind::CreateTokenCopy, inputs }
        if inputs.len() == 4 && inputs[0] == host)));
    assert_eq!(
        scope.tokens[0].copy_changes,
        [vizier_content_magic::token_copy_program::CopyChange::SetPowerToughness]
    );
    assert!(lower(&operation, false).0.is_err());
    let mut invalid = operation.clone();
    if let ir::Operation::CreateTokens { tokens, .. } = &mut invalid {
        tokens[0].amount = ir::Expr::Constant(2);
    }
    assert!(lower(&invalid, true).0.is_ok());
    let mut invalid = operation.clone();
    if let ir::Operation::CreateTokens { tokens, .. } = &mut invalid
        && let ir::TokenRecipe::Copy { exceptions, .. } = &mut tokens[0].recipe
    {
        exceptions.clear();
    }
    assert!(lower(&invalid, true).0.is_ok());
    // The source here is attached to a creature, so it is an Aura. A copy of
    // it takes a host as it enters (rule 303.4f).
    let mut of_source = operation.clone();
    if let ir::Operation::CreateTokens { tokens, .. } = &mut of_source
        && let ir::TokenRecipe::Copy { object, .. } = &mut tokens[0].recipe
    {
        *object = ir::ObjectRef::Source;
    }
    let (result, scope) = lower(&of_source, true);
    result.unwrap();
    let program = scope.emitter.finish(ProgramKind::TriggerResolution);
    assert!(
        !program.operations.iter().any(|op| matches!(
            op,
            Operation::Query {
                kind: QueryKind::AttachedObject,
                ..
            }
        )),
        "{program:?}"
    );
    assert!(
        program.operations.iter().any(|op| matches!(op,
            Operation::ProposeEvent { kind: ProposalKind::CreateTokenCopy, inputs }
            if inputs.len() == 4 && program.parameters.contains(&inputs[0]))),
        "{program:?}"
    );
    let mut invalid = operation.clone();
    if let ir::Operation::CreateTokens { tokens, .. } = &mut invalid
        && let ir::TokenRecipe::Copy { exceptions, .. } = &mut tokens[0].recipe
        && let ir::CopyException::SetPowerToughness { power, .. } = &mut exceptions[0]
    {
        *power = ir::Expr::AnnouncedX;
    }
    assert!(lower(&invalid, true).0.is_err());
    let mut invalid = operation.clone();
    if let ir::Operation::CreateTokens { entry, .. } = &mut invalid {
        entry.tapped = true;
    }
    assert!(lower(&invalid, true).0.is_ok());
}

#[test]
fn attached_copy_fixed_stats_normal_compilation() {
    use super::super::CompilePath;
    let source: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id":"00000000-0000-4000-8000-000000000936", "name":"Generic Upkeep Copy Aura",
        "layout":"normal", "type_line":"Enchantment — Aura",
        "oracle_text":"Enchant creature you control\nAt the beginning of your upkeep, create a token that's a copy of enchanted creature, except the token is 2/3.",
        "keywords":["Enchant"]
    })).unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node);
    let card = result.unwrap();
    assert_eq!(card.tokens.len(), 1);
    assert_eq!(
        (card.tokens[0].spec.power, card.tokens[0].spec.toughness),
        (2, 3)
    );
    assert!(card.tokens[0].spec.copy_target);
    let ability = card
        .abilities
        .iter()
        .find(|ability| {
            ability.program.operations.iter().any(|op| {
                matches!(
                    op,
                    Operation::ProposeEvent {
                        kind: ProposalKind::CreateTokenCopy,
                        ..
                    }
                )
            })
        })
        .unwrap();
    assert!(ability.display.is_some());
    assert!(ability.program.operations.iter().any(|op| matches!(
        op,
        Operation::Query {
            kind: QueryKind::AttachedObject,
            ..
        }
    )));
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn entered_creature_token_copy_uses_validated_target_in_normal_compilation() {
    use super::super::CompilePath;
    let source: crate::CardSource =
        serde_json::from_str(include_str!("../testdata/octomancer-v240-source.jsonl").trim())
            .unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    let ability = card
        .abilities
        .iter()
        .find(|ability| {
            ability.program.operations.iter().any(|op| {
                matches!(
                    op,
                    Operation::ProposeEvent {
                        kind: ProposalKind::CreateTokenCopy,
                        ..
                    }
                )
            })
        })
        .unwrap();
    assert!(
        ability
            .program
            .operations
            .iter()
            .any(|op| matches!(op, Operation::ValidateTarget { target_spec: 1, .. }))
    );
    assert_eq!(
        vizier_content_magic::trigger_controller_parameter(&ability.program),
        Some(ability.program.parameters[2])
    );
    assert!(ability.program.operations.iter().any(|op| matches!(op,
        Operation::ProposeEvent { kind: ProposalKind::CreateTokenCopy, inputs }
        if inputs.len() == 3 && inputs[0] == ability.program.parameters[0]
    )));
    assert!(ability.spec.targets.iter().any(|target| matches!(
        target.predicate,
        crate::TargetSpecPredicate::PermanentEnteredThisTurn {
            tokens_only: true,
            ..
        }
    )));
    let program = ability.program.clone();
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    assert!(catalog.abilities.iter().any(|ability| {
        ability
            .programs
            .resolution
            .and_then(|id| catalog.program(id))
            == Some(&program)
    }));
}

#[test]
fn the_three_operand_copy_needs_one_target_and_no_exceptions() {
    let target_object = ir::ObjectRef::Target {
        slot: ir::TargetSlot(0),
        index: 0,
    };
    let mut plain = copy_operation();
    if let ir::Operation::CreateTokens { tokens, .. } = &mut plain
        && let ir::TokenRecipe::Copy { object, exceptions } = &mut tokens[0].recipe
    {
        *object = target_object.clone();
        exceptions.clear();
    }
    let mut excepted = copy_operation();
    if let ir::Operation::CreateTokens { tokens, .. } = &mut excepted
        && let ir::TokenRecipe::Copy { object, .. } = &mut tokens[0].recipe
    {
        *object = target_object;
    }
    // The input count of the copy proposal, with `bound` targets announced.
    let inputs = |operation: &ir::Operation, bound: u16, first_type: Option<PermanentType>| {
        let ir::Operation::CreateTokens {
            players,
            tokens,
            entry,
        } = operation
        else {
            panic!("token operation")
        };
        let mut scope = Scope::default();
        for index in 0..bound {
            let target = scope.emitter.target(vizier_rules::ValueType::Target);
            scope.bindings.bind_target(0, index, target, true);
        }
        scope.bindings.first_target_type = first_type;
        scope.emitter.begin_body();
        create(
            &mut Lowering::default(),
            &mut scope,
            operation,
            players,
            tokens,
            entry,
        )
        .ok()?;
        let program = scope.emitter.finish(ProgramKind::Resolution);
        program.operations.iter().find_map(|op| {
            if let Operation::ProposeEvent {
                kind: ProposalKind::CreateTokenCopy,
                inputs,
            } = op
            {
                Some(inputs.len())
            } else {
                None
            }
        })
    };
    assert_eq!(inputs(&plain, 1, Some(PermanentType::Creature)), Some(3));
    // A target of an unknown type can be an Aura, whose token takes a host
    // (rule 303.4f).
    assert_eq!(inputs(&plain, 1, None), Some(3));
    assert_eq!(inputs(&plain, 2, None), Some(4));
    assert_eq!(inputs(&excepted, 1, None), Some(4));
    // A target that was not announced has no object.
    assert_eq!(inputs(&plain, 0, None), None);
}

#[test]
fn nontoken_creature_target_keeps_type_for_copy_without_erasing_filter() {
    let value = serde_json::json!({"modes":null,"targets":[{
        "chooser":null,"constraints":[],"count":{"Exactly":{"kind":"Constant","args":1}},
        "distribute":null,"filter":{"kind":"AllOf","args":[
            {"kind":"CardType","args":"Creature"},
            {"kind":"Not","args":{"kind":"Token"}}
        ]},"kind":{"Object":{"kind":"Permanent","zones":["Battlefield"]}},"players":null,"slot":0
    }]});
    let announcement: ir::Announcement = serde_json::from_value(value.clone()).unwrap();
    let mut scope = Scope::default();
    let targets = super::super::targets::lower_announcement(
        &mut Lowering::default(),
        &mut scope,
        &announcement,
        false,
    )
    .unwrap();
    assert_eq!(
        scope.bindings.first_target_type,
        Some(PermanentType::Creature)
    );
    assert!(matches!(
        &targets[0].predicate,
        crate::TargetSpecPredicate::ObjectMatching { .. }
    ));
    let mut changed = value;
    *changed
        .pointer_mut("/targets/0/filter/args/0/args")
        .unwrap() = serde_json::json!("Artifact");
    let announcement: ir::Announcement = serde_json::from_value(changed).unwrap();
    let mut scope = Scope::default();
    super::super::targets::lower_announcement(
        &mut Lowering::default(),
        &mut scope,
        &announcement,
        false,
    )
    .unwrap();
    assert_ne!(
        scope.bindings.first_target_type,
        Some(PermanentType::Creature)
    );
}

#[test]
fn dance_of_many_entry_lowers_validated_nontoken_copy() {
    let ability: ir::Ability = serde_json::from_value(serde_json::json!({"kind":"Triggered","args":{
        "announcement":{"modes":null,"targets":[{"chooser":null,"constraints":[],
            "count":{"Exactly":{"kind":"Constant","args":1}},"distribute":null,
            "filter":{"kind":"AllOf","args":[{"kind":"CardType","args":"Creature"},
                {"kind":"Not","args":{"kind":"Token"}}]},
            "kind":{"Object":{"kind":"Permanent","zones":["Battlefield"]}},"players":null,"slot":0}]},
        "body":{"instructions":[{"kind":"Effect","args":{"result":4_294_967_295_u32,
            "operation":{"kind":"CreateTokens","args":{
                "entry":{"controller":null,"counters":[],"states":[],"tapped":false},
                "players":{"kind":"One","args":{"kind":"AbilityController"}},
                "tokens":[{"amount":{"kind":"Constant","args":1},"words":"CreatingEffect",
                    "recipe":{"Copy":{"object":{"kind":"Target","args":{"slot":0,"index":0}},"exceptions":[]}}}]
            }}}}]},
        "event":{"ZoneChange":{"from":null,"to":"Battlefield","objects":{"kind":"SameObject","args":{"kind":"Source"}}}},
        "intervening_if":null,"limits":{"per_turn":null,"total":null}
    }})).unwrap();
    let node = super::super::frame::lower_ability(&mut Lowering::default(), &ability).unwrap();
    let super::super::NodeAbility::Triggered(triggered) = node else {
        panic!("entry trigger")
    };
    assert_eq!(
        triggered.trigger.spec.to_zone,
        Some(crate::AbilityZone::Battlefield)
    );
    assert!(matches!(
        &triggered.body.targets[0].predicate,
        crate::TargetSpecPredicate::ObjectMatching { .. }
    ));
    assert!(
        triggered
            .body
            .program
            .operations
            .iter()
            .any(|op| matches!(op, Operation::ValidateTarget { target_spec: 1, .. }))
    );
    assert!(triggered.body.program.operations.iter().any(|op| matches!(
        op,
        Operation::ProposeEvent {
            kind: ProposalKind::CreateTokenCopy,
            ..
        }
    )));
    assert_eq!(triggered.body.tokens.len(), 1);
}

#[test]
fn paired_source_copy_schedules_its_created_token_at_combat_end() {
    use super::super::CompilePath;
    use vizier_rules::{ScheduleBoundaryKind, ScheduleStep};

    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let text = "Soulbond\nAs long as this creature is paired with another creature, each of those creatures has \"At the beginning of combat on your turn, create a token that's a copy of this creature, except it has haste and loses soulbond. Exile it at end of combat.\"";
    let mut source = super::super::tests::probe_source("Creature", text);
    source.keywords = vec!["Soulbond".into()];
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(
        path,
        CompilePath::Node,
        "{:?}",
        compiler.audit_nodes(&source)
    );
    let card = result.unwrap();
    let expected = vizier_content_magic::token_copy_program::program(
        crate::GrantedKeyword::Haste.runtime_tag(),
        true,
        ScheduleBoundaryKind::any(ScheduleStep::EndOfCombat),
        ProgramKind::TriggerResolution,
    );
    let creation = card
        .abilities
        .iter()
        .find(|ability| ability.program == expected)
        .unwrap();
    let trigger = creation.spec.trigger.as_ref().unwrap();
    assert_eq!(trigger.step, Some(crate::TriggerStep::BeginningOfCombat));
    assert_eq!(
        trigger.controller_scope,
        crate::TriggerControllerScope::SourceController
    );
    assert_eq!(creation.tokens.len(), 1);
    assert!(creation.tokens[0].copy_target);
    assert_eq!(
        creation.tokens[0].keywords,
        vec![crate::GrantedKeyword::Haste]
    );
    let link = creation.link.as_ref().unwrap();
    let movement = crate::compiler_schedule::linked_captured_object_move_program(
        crate::ZoneMoveDestination::SharedRegion {
            region: vizier_rules::RegionKind::Exile,
            placement: crate::ZoneMovePlacement::Top,
        },
        true,
    );
    assert!(card.abilities.iter().any(|ability| {
        ability.program == movement
            && ability
                .link
                .as_ref()
                .is_some_and(|other| other.group == link.group)
    }));
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn created_copy_exile_requires_exact_receipt_and_combat_boundary() {
    use super::super::bindings::Resolution;
    let operation: ir::Operation = serde_json::from_value(serde_json::json!({
        "kind":"CreateDelayedTrigger", "args":{
            "event":{"Turn":{"players":{"kind":"All"},"point":"CombatEnds"}},
            "start":"Immediately", "expires":null, "intervening_if":null,
            "body":{"instructions":[{"kind":"Effect","args":{"result":u32::MAX,
                "operation":{"kind":"Move","args":{
                    "objects":{"kind":"Created","args":0},
                    "destination":{"Exile":{"visibility":"FaceUp","arrival":{"counters":[],"states":[]}}},
                    "qualifiers":[]
                }}
            }}]}
        }
    })).unwrap();
    let run = |operation: &ir::Operation| {
        let mut scope = Scope {
            bindings: Bindings::with_source(),
            resolution: Resolution::Triggered,
            final_step: true,
            copy_creation: Some((0, crate::GrantedKeyword::Haste)),
            ..Scope::default()
        };
        scope.emitter.begin_body();
        let ir::Operation::CreateDelayedTrigger { body, .. } = operation else {
            panic!("delay")
        };
        super::super::delayed::lower(&mut Lowering::default(), &mut scope, operation, body).is_ok()
    };
    assert!(run(&operation));
    let mut value = serde_json::to_value(&operation).unwrap();
    value["args"]["body"]["instructions"][0]["args"]["operation"]["args"]["objects"]["args"] =
        1.into();
    assert!(!run(&serde_json::from_value(value).unwrap()));
    let mut value = serde_json::to_value(&operation).unwrap();
    value["args"]["event"]["Turn"]["point"] = "EndStepBegins".into();
    assert!(!run(&serde_json::from_value(value).unwrap()));
}
#[test]
fn attached_artifact_copy_name_group_normal_compilation() {
    use super::super::CompilePath;
    let source: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id":"39d8406a-90c3-460c-b4e8-0f590573db51", "name":"Mechanized Production",
        "layout":"normal", "mana_cost":"{2}{U}{U}", "type_line":"Enchantment — Aura",
        "oracle_text":"Enchant artifact you control\nAt the beginning of your upkeep, create a token that's a copy of enchanted artifact. Then if you control eight or more artifacts with the same name as one another, you win the game.",
        "keywords":["Enchant"]
    })).unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(
        path,
        CompilePath::Node,
        "{:?}",
        compiler.audit_nodes(&source)
    );
    let card = result.unwrap();
    let ability = card
        .abilities
        .iter()
        .find(|ability| {
            vizier_content_magic::artifact_name_group_program::minimum(&ability.program) == Some(8)
        })
        .unwrap();
    let trigger = ability.spec.trigger.as_ref().unwrap();
    assert_eq!(trigger.step, Some(crate::TriggerStep::Upkeep));
    assert_eq!(trigger.subject, crate::TriggerSubject::AttachedObject);
    assert_eq!(
        trigger.controller_scope,
        crate::TriggerControllerScope::SourceController
    );
    assert!(trigger.intervening_condition.is_none());
    assert!(ability.program.operations.iter().any(|op| matches!(
        op,
        Operation::ApplyAction {
            kind: ActionKind::WinIfArtifactNameGroupAtLeast,
            ..
        }
    )));
    assert_eq!(card.tokens.len(), 1);
    assert!(card.tokens[0].spec.copy_target);
    assert_eq!(
        card.tokens[0].spec.permanent_types,
        [PermanentType::Artifact]
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn artifact_name_group_operands_refuse_other_counts_and_actors() {
    let expr: ir::Expr = serde_json::from_value(serde_json::json!({
        "kind":"LargestSharedGroup", "args":{
            "property":"Names", "objects":{"kind":"Zone", "args":{
                "scope":{"Shared":"Battlefield"}, "kind":"Permanent", "filter":{"kind":"AllOf", "args":[
                    {"kind":"CardType", "args":"Artifact"},
                    {"kind":"ControlledBy", "args":{"kind":"One", "args":{"kind":"AbilityController"}}}
                ]}
            }}
        }
    })).unwrap();
    assert!(super::super::values::controlled_artifact_name_group(&expr));
    let mut different = expr.clone();
    if let ir::Expr::LargestSharedGroup { objects, .. } = &mut different
        && let ir::ObjectSet::Zone {
            filter: ir::ObjectFilter::AllOf(parts),
            ..
        } = objects.as_mut()
    {
        parts.pop();
    }
    assert!(!super::super::values::controlled_artifact_name_group(
        &different
    ));
    let win: ir::Operation = serde_json::from_value(serde_json::json!({
        "kind":"Keyword", "args":{"action":"WinGame", "actor":{"kind":"One", "args":{"kind":"AbilityController"}}}
    })).unwrap();
    assert!(super::super::flow::controller_wins_game(&win));
    let lose: ir::Operation = serde_json::from_value(serde_json::json!({
        "kind":"Keyword", "args":{"action":"LoseGame", "actor":{"kind":"One", "args":{"kind":"AbilityController"}}}
    })).unwrap();
    assert!(!super::super::flow::controller_wins_game(&lose));
}

#[test]
fn attached_artifact_copy_requires_matching_guard_and_upkeep_frame() {
    let input = serde_json::json!({"kind":"Triggered", "args":{
        "announcement":{"modes":null,"targets":[]},
        "event":{"Turn":{"players":{"kind":"One","args":{"kind":"AbilityController"}},"point":"UpkeepBegins"}},
        "intervening_if":null, "limits":{"per_turn":null,"total":null},
        "body":{"instructions":[
            {"kind":"Effect","args":{"result":u32::MAX,"operation":{"kind":"CreateTokens","args":{
                "players":{"kind":"One","args":{"kind":"AbilityController"}},
                "tokens":[{"amount":{"kind":"Constant","args":1},"words":"CreatingEffect","recipe":{"Copy":{"exceptions":[],"object":{"kind":"AttachedToCurrentOrLastKnown","args":{"kind":"Source"}}}}}],
                "entry":{"controller":null,"counters":[],"states":[],"tapped":false}
            }}}},
            {"kind":"If","args":{
                "condition":{"kind":"Compare","args":{"left":{"kind":"LargestSharedGroup","args":{
                    "objects":{"kind":"Zone","args":{"scope":{"Shared":"Battlefield"},"kind":"Permanent","filter":{"kind":"AllOf","args":[{"kind":"CardType","args":"Artifact"},{"kind":"ControlledBy","args":{"kind":"One","args":{"kind":"AbilityController"}}}]} }},"property":"Names"}},
                    "test":{"kind":"Compare","args":{"comparison":"GreaterOrEqual","value":{"kind":"Constant","args":8}}}}},
                "otherwise":{"instructions":[]},
                "then":{"instructions":[{"kind":"Effect","args":{"result":4_294_967_294_u32,"operation":{"kind":"Keyword","args":{"action":"WinGame","actor":{"kind":"One","args":{"kind":"AbilityController"}}}}}}]}
            }}
        ]}
    }});
    let lower = |value: serde_json::Value| {
        let ability: ir::Ability = serde_json::from_value(value).unwrap();
        let mut lowering = Lowering::default();
        lowering.host = Some(Host::Typed(PermanentType::Artifact));
        super::super::frame::lower_ability(&mut lowering, &ability)
    };
    assert!(lower(input.clone()).is_ok());
    for (path, value) in [
        ("/args/event/Turn/point", serde_json::json!("EndStepBegins")),
        (
            "/args/body/instructions/1/args/condition/args/test/args/comparison",
            serde_json::json!("Equal"),
        ),
        (
            "/args/body/instructions/1/args/then/instructions/0/args/operation/args/action",
            serde_json::json!("LoseGame"),
        ),
        (
            "/args/body/instructions/0/args/operation/args/tokens/0/amount/args",
            serde_json::json!(2),
        ),
    ] {
        let mut changed = input.clone();
        *changed.pointer_mut(path).unwrap() = value;
        assert!(
            lower(changed).is_err(),
            "accepted changed operand at {path}"
        );
    }
    let mut guarded = input.clone();
    guarded["args"]["intervening_if"] =
        input["args"]["body"]["instructions"][1]["args"]["condition"].clone();
    assert!(lower(guarded).is_err());
}
