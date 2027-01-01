use super::bindings::{Bindings, Extent, Resolution, Scope};
use super::context::Lowering;
use oracle_ir_grammar::model::ir;

#[test]
fn upkeep_chosen_landwalk_compiles_to_captured_contribution() {
    use super::CompilePath;
    use vizier_content_magic::StaticOperation;
    use vizier_rules::{DecisionKind, Operation, SelectorKind};
    let source: crate::CardSource = serde_json::from_str(r#"{"oracle_id":"8f319b31-efb0-4f48-a2a3-1f308e7b1dda","name":"Illusionary Presence","layout":"normal","mana_cost":"{1}{U}{U}","type_line":"Creature — Illusion","oracle_text":"Cumulative upkeep {U} (At the beginning of your upkeep, put an age counter on this permanent, then sacrifice it unless you pay its upkeep cost for each age counter on it.)\nAt the beginning of your upkeep, choose a land type. This creature gains landwalk of the chosen type until end of turn. (It can't be blocked as long as defending player controls a land of that type.)","power":"2","toughness":"2"}"#).unwrap();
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
            ability.program.operations.iter().any(|op| {
                matches!(
                    op,
                    Operation::Choose {
                        kind: DecisionKind::LandType,
                        ..
                    }
                )
            })
        })
        .unwrap();
    assert!(ability.program.operations.iter().any(|op| matches!(
        op,
        Operation::Select {
            selector: SelectorKind::LandTypeOptions,
            maximum: 17,
            ..
        }
    )));
    assert_eq!(
        vizier_content_magic::decode_static_operation(&ability.continuous_programs[0]).unwrap(),
        StaticOperation::GrantCapturedLandTypeLandwalk {
            target_capture: 0,
            land_type_capture: 1
        }
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn land_type_choice_refuses_secret_and_incompatible_consumers() {
    let choice = choose(ir::ValueKind::LandType);
    let grant: ir::Instruction = serde_json::from_value(serde_json::json!({"kind":"Effect","args":{"result":1,"operation":{"kind":"CreateContinuousEffect","args":{"source":{"kind":"Source"},"affected":{"Objects":{"kind":"One","args":{"kind":"Source"}}},"changes":[{"kind":"GrantKeyword","args":{"kind":"Landwalk","args":{"kind":"Chosen","args":"LandType"}}}],"duration":"EndOfTurn","evaluation":"Snapshot"}}}})).unwrap();
    let lower = |instructions| {
        let program = ir::Program { instructions };
        let mut scope = Scope {
            bindings: Bindings::with_source(),
            resolution: Resolution::Triggered,
            extent: Extent::Whole,
            ..Scope::default()
        };
        let mut lowering = Lowering::default();
        super::body::lower_program(&mut lowering, &mut scope, &program).ok()?;
        let choice = scope.choice.take()?;
        super::chosen::finish(&mut lowering, &scope, &program, choice, Vec::new()).ok()
    };
    assert!(lower(vec![choice.clone(), grant.clone()]).is_some());
    let mut secret = choice.clone();
    if let ir::Instruction::Effect {
        operation: ir::Operation::ChooseValue { terms, .. },
        ..
    } = &mut secret
    {
        terms.secret = true;
    }
    assert!(lower(vec![secret, grant.clone()]).is_none());
    let mut wrong = grant;
    if let ir::Instruction::Effect {
        operation: ir::Operation::CreateContinuousEffect { duration, .. },
        ..
    } = &mut wrong
    {
        *duration = ir::Duration::Indefinite;
    }
    assert!(lower(vec![choice, wrong]).is_none());
}

#[test]
fn shyft_optional_color_set_compiles_normally() {
    use super::CompilePath;
    let source: crate::CardSource = serde_json::from_str(r#"{"oracle_id":"40c3007a-be6c-4400-9139-12b9ca098ac4","name":"Shyft","layout":"normal","mana_cost":"{4}{U}","type_line":"Creature — Shapeshifter","oracle_text":"At the beginning of your upkeep, you may have this creature become the color or colors of your choice. (This effect lasts indefinitely.)","power":"4","toughness":"2"}"#).unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, card) = compiler.compile_with_path(&source, &rules);
    assert_eq!(
        path,
        CompilePath::Node,
        "{:?}",
        compiler.audit_nodes(&source)
    );
    let card = card.unwrap();
    let ability = &card.abilities[0];
    assert!(ability.program.operations.iter().any(|op| matches!(
        op,
        vizier_rules::Operation::Select {
            selector: vizier_rules::SelectorKind::ColorOptions,
            maximum: 5,
            ..
        }
    )));
    assert!(ability.program.operations.iter().any(|op| matches!(
        op,
        vizier_rules::Operation::ApplyAction {
            kind: vizier_rules::ActionKind::CreateContinuousEffect,
            ..
        }
    )));
    assert!(
        ability.continuous_programs[0]
            .operations
            .iter()
            .any(|op| matches!(
                op,
                vizier_rules::Operation::EmitContribution {
                    kind: vizier_rules::ContributionKind::SetSourceChosenColor,
                    ..
                }
            ))
    );
    assert!(ability.trigger_optional);
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    let ability = &catalog.abilities[0];
    assert!(
        ability
            .traits
            .contains(&vizier_content_magic::AbilityTrait::OptionalResolution)
    );
    assert!(
        catalog
            .program(ability.programs.resolution.unwrap())
            .unwrap()
            .operations
            .iter()
            .any(|op| matches!(
                op,
                vizier_rules::Operation::ApplyAction {
                    kind: vizier_rules::ActionKind::CreateContinuousEffect,
                    ..
                }
            ))
    );
}

#[test]
fn optional_color_payment_requires_its_receipt_and_public_choice() {
    let base = serde_json::json!({"instructions":[
        {"kind":"Effect","args":{"result":0,"operation":{"kind":"PayCost","args":{"player":{"kind":"AbilityController"},"optional":true,"cost":{"parts":[{"PlayerAction":{"player":{"kind":"AbilityController"},"body":{"instructions":[{"kind":"Effect","args":{"result":4_294_967_295_u32,"operation":{"kind":"ChooseValue","args":{"choosers":{"kind":"One","args":{"kind":"AbilityController"}},"kind":"Color","terms":{"count":{"AtLeast":{"kind":"Constant","args":1}},"except":[],"options":[],"ordered":false,"random":false,"secret":false,"unchosen":false}}}}}]}}}]}}}}},
        {"kind":"If","args":{"condition":{"kind":"PaymentChosen","args":0},"otherwise":{"instructions":[]},"then":{"instructions":[{"kind":"Effect","args":{"result":4_294_967_294_u32,"operation":{"kind":"CreateContinuousEffect","args":{"source":{"kind":"Source"},"affected":{"Objects":{"kind":"One","args":{"kind":"Source"}}},"changes":[{"kind":"ChosenColor","args":{"mode":"Set"}}],"duration":"Indefinite","evaluation":"Snapshot"}}}}]}}}
    ]});
    let lower = |value: serde_json::Value| {
        let program: ir::Program = serde_json::from_value(value).unwrap();
        let mut scope = Scope {
            bindings: Bindings::with_source(),
            resolution: Resolution::Triggered,
            extent: Extent::Whole,
            ..Scope::default()
        };
        let mut lowering = Lowering::default();
        super::body::lower_program(&mut lowering, &mut scope, &program).ok()?;
        let choice = scope.choice.take()?;
        super::chosen::finish(&mut lowering, &scope, &program, choice, Vec::new()).ok()
    };
    assert!(lower(base.clone()).is_some());
    let mut wrong_receipt = base.clone();
    wrong_receipt["instructions"][1]["args"]["condition"]["args"] = 1.into();
    assert!(lower(wrong_receipt).is_none());
    let mut secret = base;
    secret["instructions"][0]["args"]["operation"]["args"]["cost"]["parts"][0]["PlayerAction"]["body"]
        ["instructions"][0]["args"]["operation"]["args"]["terms"]["secret"] = true.into();
    assert!(lower(secret).is_none());
}

fn choose(kind: ir::ValueKind) -> ir::Instruction {
    ir::Instruction::Effect {
        result: ir::ResultId(0),
        operation: ir::Operation::ChooseValue {
            choosers: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
            kind,
            terms: ir::ChoiceTerms {
                count: ir::ChoiceCount::Exactly(ir::Expr::Constant(1)),
                options: Vec::new(),
                except: Vec::new(),
                secret: false,
                ordered: false,
                random: false,
                unchosen: false,
            },
        },
    }
}

#[test]
fn direction_requires_one_public_choice_and_an_implicit_attack_origin() {
    let mut choice = choose(ir::ValueKind::Direction);
    let lower = |choice: ir::Instruction| {
        let mut scope = Scope {
            bindings: Bindings::with_source(),
            resolution: Resolution::Triggered,
            extent: Extent::Whole,
            ..Scope::default()
        };
        super::body::lower_program(
            &mut Lowering::default(),
            &mut scope,
            &ir::Program {
                instructions: vec![choice],
            },
        )
        .is_ok()
    };
    assert!(lower(choice.clone()));
    let ir::Instruction::Effect {
        operation: ir::Operation::ChooseValue { terms, .. },
        ..
    } = &mut choice
    else {
        unreachable!()
    };
    terms.secret = true;
    assert!(!lower(choice));
    let rule = |from, among| {
        ir::PlayerRule::AttackOnly(ir::AttackDefenders::PlayersAndPlaneswalkers(
            ir::PlayerSet::One(ir::PlayerRef::InChosenDirection {
                from,
                among: Some(Box::new(among)),
            }),
        ))
    };
    let everyone = ir::PlayerSet::All;
    let opponents = ir::PlayerSet::OpponentsOf(ir::PlayerRef::AbilityController);
    assert!(super::rule_change::directional_attack(
        &everyone,
        &rule(None, opponents.clone())
    ));
    assert!(!super::rule_change::directional_attack(
        &everyone,
        &rule(None, everyone.clone())
    ));
    assert!(!super::rule_change::directional_attack(
        &everyone,
        &rule(Some(Box::new(ir::PlayerRef::Active)), opponents),
    ));
}

#[test]
fn resolution_color_choice_requires_the_public_unrestricted_domain() {
    let operation =
        |value: serde_json::Value| -> ir::Operation { serde_json::from_value(value).unwrap() };
    let original = serde_json::json!({"kind":"ChooseValue","args":{
        "choosers":{"kind":"One","args":{"kind":"AbilityController"}},
        "kind":"Color",
        "terms":{"count":{"Exactly":{"kind":"Constant","args":1}},
            "options":[{"kind":"Term","args":{"family":"ChoosableColor","form":"AnyColor","operands":[]}}],
            "except":[],"secret":false,"ordered":false,"random":false,"unchosen":false}
    }});
    let bind = |value: serde_json::Value| {
        let operation = operation(value);
        let ir::Operation::ChooseValue {
            choosers,
            kind,
            terms,
        } = &operation
        else {
            panic!("expected value choice")
        };
        let mut scope = Scope {
            resolution: Resolution::Spell,
            extent: Extent::Step,
            ..Scope::default()
        };
        let accepted = super::chosen::bind(
            &mut Lowering::default(),
            &mut scope,
            &operation,
            choosers,
            *kind,
            terms,
        )
        .is_ok();
        accepted && matches!(scope.choice, Some(super::chosen::Choice::Color))
    };
    assert!(bind(original.clone()));
    let mut implicit = original.clone();
    implicit["args"]["terms"]["options"] = serde_json::json!([]);
    assert!(bind(implicit));
    for (pointer, replacement) in [
        ("/args/choosers", serde_json::json!({"kind":"All"})),
        ("/args/kind", serde_json::json!("ColorOrColorless")),
        ("/args/terms/count/Exactly/args", serde_json::json!(2)),
        ("/args/terms/secret", serde_json::json!(true)),
        ("/args/terms/ordered", serde_json::json!(true)),
        ("/args/terms/random", serde_json::json!(true)),
        ("/args/terms/unchosen", serde_json::json!(true)),
        (
            "/args/terms/except",
            serde_json::json!([{"kind":"Vocabulary","args":{"family":"SimpleColor","form":"White"}}]),
        ),
        (
            "/args/terms/options/0/args/form",
            serde_json::json!("Other"),
        ),
        (
            "/args/terms/options/0/args/operands",
            serde_json::json!([{"kind":"Vocabulary","args":{"family":"SimpleColor","form":"White"}}]),
        ),
    ] {
        let mut invalid = original.clone();
        *invalid.pointer_mut(pointer).unwrap() = replacement;
        assert!(!bind(invalid), "accepted {pointer}");
    }
}

#[test]
fn mixed_object_color_choice_keeps_validation_before_the_decision() {
    use super::CompilePath;
    use vizier_rules::{DecisionKind, Operation};
    let source: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id":"00000000-0000-4000-8000-00000000dc14",
        "name":"Color Decision Probe", "layout":"normal", "mana_cost":"{0}",
        "type_line":"Instant", "oracle_text":"Target spell or permanent becomes the color of your choice until end of turn."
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
    let operations = &card.abilities[0].program.operations;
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
    assert!(
        operations
            .iter()
            .any(|op| matches!(op, Operation::Capture { value, .. }
        if value.value_type == vizier_rules::ValueType::Target))
    );
    assert!(
        operations
            .iter()
            .any(|op| matches!(op, Operation::Capture { value, .. }
        if value.value_type == vizier_rules::ValueType::Color))
    );
    assert!(operations.iter().any(|op| matches!(
        op,
        Operation::ConstDuration {
            value: vizier_rules::DurationKind::UntilEndOfTurn,
            ..
        }
    )));
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

fn set_type() -> ir::Instruction {
    ir::Instruction::Effect {
        result: ir::ResultId(1),
        operation: ir::Operation::CreateContinuousEffect {
            source: ir::ObjectRef::Source,
            affected: ir::EffectSubjects::Objects(ir::ObjectSet::One(ir::ObjectRef::Source)),
            changes: vec![ir::Change::ChosenType {
                kind: ir::ValueKind::CreatureType,
                mode: ir::ChangeMode::Set,
            }],
            duration: ir::Duration::EndOfTurn,
            evaluation: ir::EffectEvaluation::Snapshot,
        },
    }
}

fn resolution(instructions: Vec<ir::Instruction>) -> Option<super::NodeBody> {
    let program = ir::Program { instructions };
    let mut scope = Scope {
        bindings: Bindings::with_source(),
        resolution: Resolution::Activated,
        extent: Extent::Whole,
        ..Scope::default()
    };
    let mut lowering = Lowering::default();
    super::body::lower_program(&mut lowering, &mut scope, &program).ok()?;
    let choice = scope.choice.take()?;
    super::chosen::finish(&mut lowering, &scope, &program, choice, Vec::new()).ok()
}

#[test]
fn chosen_type_requires_the_exact_domain_and_an_isolated_public_decision() {
    let choice = choose(ir::ValueKind::CreatureType);
    let body = resolution(vec![choice.clone(), set_type()]).unwrap();
    assert_eq!(
        body.program,
        vizier_content_magic::chosen_creature_type::resolution()
    );
    assert_eq!(
        body.continuous,
        [vizier_content_magic::chosen_creature_type::contribution()]
    );
    for instructions in [
        vec![choice.clone()],
        vec![set_type()],
        vec![choose(ir::ValueKind::Color), set_type()],
        vec![choice.clone(), choice.clone(), set_type()],
        vec![choice.clone(), set_type(), set_type()],
        vec![
            ir::Instruction::Group(ir::Program {
                instructions: vec![choice.clone()],
            }),
            set_type(),
        ],
    ] {
        assert!(resolution(instructions).is_none());
    }
    let mut hidden = choice;
    let ir::Instruction::Effect {
        operation: ir::Operation::ChooseValue { terms, .. },
        ..
    } = &mut hidden
    else {
        unreachable!()
    };
    terms.secret = true;
    assert!(resolution(vec![hidden, set_type()]).is_none());
}

#[test]
fn paired_selector_needs_both_members_and_a_live_guard() {
    use ir::{ObjectFilter as F, ObjectRef as R};
    let source = F::SameObject(R::Source);
    let partner = F::SameObject(R::PairedWith(Box::new(R::Source)));
    let bonus = |parts| ir::Ability::Static {
        kind: ir::StaticKind::Ordinary,
        affected: ir::EffectSubjects::Objects(ir::ObjectSet::Zone {
            kind: ir::ObjectKind::Permanent,
            scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
            filter: F::AnyOf(parts),
        }),
        changes: vec![ir::Change::GrantKeyword(ir::Keyword::Vigilance)],
    };
    let guarded = |inner| ir::Ability::Conditional {
        condition: ir::Condition::ObjectMatches {
            object: R::Source,
            filter: F::State(ir::ObjectState::Paired),
        },
        then: vec![inner],
        otherwise: Vec::new(),
    };
    for members in [
        vec![source.clone(), partner.clone()],
        vec![partner, source.clone()],
    ] {
        let inner = bonus(members);
        assert!(super::lower(0, &inner, &[]).is_err());
        let super::NodeAbility::Static(node) = super::lower(0, &guarded(inner), &[]).unwrap()
        else {
            panic!("pair contribution")
        };
        assert_eq!(
            node.contribution.unwrap().selector.object_relation,
            crate::StaticObjectRelation::PairedWithSource
        );
    }
    assert!(super::lower(0, &guarded(bonus(vec![source.clone(), source])), &[]).is_err());
}

#[test]
fn chosen_permanent_filter_builds_two_untargeted_resolution_modes() {
    use vizier_rules::{ActionKind, Operation};
    let rules = crate::default_ruleset().unwrap();
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    let source = super::tests::probe_source(
        "Sorcery",
        "Destroy all enchantments or all nonwhite enchantments.",
    );
    let (path, result) = grammar.compile_with_path(&source, &rules);
    assert_eq!(path, super::CompilePath::Node);
    let card = result.unwrap();
    let spell = &card.abilities[0];
    let choice = spell.spec.mode_choice.as_ref().unwrap();
    assert!(choice.extension.choose_on_resolution);
    assert_eq!((choice.minimum, choice.maximum), (1, 1));
    let [all, limited] = spell.modes.as_slice() else {
        panic!("two filters")
    };
    assert_ne!(all.program, limited.program);
    for mode in [all, limited] {
        assert!(mode.targets.is_empty());
        assert!(mode.program.operations.iter().any(|op| matches!(
            op,
            Operation::ApplyAction {
                kind: ActionKind::DestroyObjects,
                ..
            }
        )));
    }
}

#[test]
fn stored_number_domain_refuses_gaps_and_wrong_decider() {
    let mut operation: ir::Operation =
        serde_json::from_value(serde_json::json!({"kind":"ChooseValue","args":{
        "choosers":{"kind":"One","args":{"kind":"AbilityController"}},"kind":"Number",
        "terms":{"count":{"Exactly":{"kind":"Constant","args":1}},"except":[],"options":[
            {"kind":"Integer","args":0},{"kind":"Integer","args":1},{"kind":"Integer","args":2}],
            "ordered":false,"random":false,"secret":false,"unchosen":false}}}))
        .unwrap();
    if let ir::Operation::ChooseValue {
        choosers,
        kind,
        terms,
    } = &mut operation
    {
        assert_eq!(
            super::chosen::number_range(choosers, *kind, terms),
            Some((0, 2))
        );
        terms.options[1] = ir::Operand::Integer(3);
        assert_eq!(super::chosen::number_range(choosers, *kind, terms), None);
        terms.options[1] = ir::Operand::Integer(1);
        terms.secret = true;
        assert_eq!(super::chosen::number_range(choosers, *kind, terms), None);
        terms.secret = false;
        *choosers = ir::PlayerSet::All;
        assert_eq!(super::chosen::number_range(choosers, *kind, terms), None);
    } else {
        panic!("expected value choice");
    }
}

#[test]
fn stored_number_reader_needs_one_entry_producer() {
    let mut links = super::LinkInputs {
        number_reader: true,
        ..super::LinkInputs::default()
    };
    assert!(!links.number_binding_complete());
    links.number_entries = 1;
    assert!(links.number_binding_complete());
    links.number_entries = 2;
    assert!(!links.number_binding_complete());
}

#[test]
fn activated_source_color_choice_requires_public_single_color_and_entry_binding() {
    let choice = choose(ir::ValueKind::Color);
    let lower = |instruction: &ir::Instruction, entry| {
        let mut lowering = Lowering::default();
        lowering.entry_value = entry;
        let mut scope = Scope {
            bindings: Bindings::with_source(),
            resolution: Resolution::Activated,
            extent: Extent::Step,
            final_step: true,
            ..Scope::default()
        };
        scope.source_counter_choice = scope.source_information_target();
        if let ir::Instruction::Effect {
            operation:
                ir::Operation::ChooseValue {
                    choosers,
                    kind,
                    terms,
                },
            ..
        } = instruction
        {
            super::chosen::bind(
                &mut lowering,
                &mut scope,
                &choice_operation(instruction),
                choosers,
                *kind,
                terms,
            )
            .is_ok()
        } else {
            false
        }
    };
    let entry = Some(super::replacement::EntryChoice::Single(
        crate::EntryValueKind::Color,
    ));
    assert!(lower(&choice, entry));
    assert!(!lower(&choice, None));
    let mut secret = choice.clone();
    if let ir::Instruction::Effect {
        operation: ir::Operation::ChooseValue { terms, .. },
        ..
    } = &mut secret
    {
        terms.secret = true;
    }
    assert!(!lower(&secret, entry));
    let mut two = choice;
    if let ir::Instruction::Effect {
        operation: ir::Operation::ChooseValue { terms, .. },
        ..
    } = &mut two
    {
        terms.count = ir::ChoiceCount::Exactly(ir::Expr::Constant(2));
    }
    assert!(!lower(&two, entry));
}

fn choice_operation(instruction: &ir::Instruction) -> ir::Operation {
    if let ir::Instruction::Effect { operation, .. } = instruction {
        operation.clone()
    } else {
        panic!("expected effect")
    }
}

#[test]
fn chosen_snow_landwalk_schedules_captured_target_return() {
    use super::CompilePath;
    use vizier_content_magic::StaticOperation;
    use vizier_rules::{DecisionKind, Operation, ScheduleBoundaryKind, ScheduleStep, SelectorKind};
    let source: crate::CardSource = serde_json::from_str(r#"{"oracle_id":"ef8c324a-582b-401e-add1-1985c5596908","name":"Barbarian Guides","layout":"normal","mana_cost":"{2}{R}","type_line":"Creature — Human Barbarian","oracle_text":"{2}{R}, {T}: Choose a land type. Target creature you control gains snow landwalk of the chosen type until end of turn. Return that creature to its owner's hand at the beginning of the next end step. (It can't be blocked as long as defending player controls a snow land of that type.)","power":"1","toughness":"2"}"#).unwrap();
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
    let primary = &card.abilities[0];
    let [target] = primary.spec.targets.as_slice() else {
        panic!("one controlled creature target");
    };
    assert_eq!((target.minimum, target.maximum), (1, 1));
    if let crate::TargetSpecPredicate::ObjectMatching {
        predicate: vizier_rules::ObjectPredicate::All(parts),
        inputs,
        ..
    } = &target.predicate
    {
        assert_eq!(inputs, &[crate::TargetSpecPredicateInput::Controller]);
        assert!(parts.contains(&vizier_rules::ObjectPredicate::CardTypes(
            crate::PermanentType::Creature.runtime_bit()
        )));
        assert!(parts.contains(&vizier_rules::ObjectPredicate::ControlledBy(0)));
    } else {
        panic!("controlled creature predicate");
    }
    assert!(primary.program.operations.iter().any(|op| matches!(
        op,
        Operation::Select {
            selector: SelectorKind::LandTypeOptions,
            maximum: 17,
            ..
        }
    )));
    assert!(primary.program.operations.iter().any(|op| matches!(
        op,
        Operation::Choose {
            kind: DecisionKind::LandType,
            ..
        }
    )));
    assert_eq!(
        vizier_content_magic::scheduled_land_type_choice_boundary(&primary.program),
        Some(ScheduleBoundaryKind::any(ScheduleStep::End))
    );
    assert_eq!(
        vizier_content_magic::decode_static_operation(&primary.continuous_programs[0]).unwrap(),
        StaticOperation::GrantCapturedSnowLandTypeLandwalk {
            target_capture: 1,
            land_type_capture: 0
        }
    );
    let later = &card.abilities[1];
    assert_eq!(
        later.program,
        crate::compiler_schedule::linked_captured_object_move_program(
            crate::ZoneMoveDestination::OwnerHand,
            false
        )
    );
    assert_eq!(
        primary.link.as_ref().unwrap().group,
        later.link.as_ref().unwrap().group
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn activated_land_type_choice_refuses_secret_and_wrong_domains() {
    use vizier_rules::ValueType;
    for (kind, secret) in [
        (ir::ValueKind::LandType, true),
        (ir::ValueKind::BasicLandType, true),
        (ir::ValueKind::NonbasicLandType, false),
    ] {
        let mut instruction = choose(kind);
        if let ir::Instruction::Effect {
            operation: ir::Operation::ChooseValue { terms, .. },
            ..
        } = &mut instruction
        {
            terms.secret = secret;
        }
        let mut scope = Scope {
            resolution: Resolution::Activated,
            extent: Extent::Step,
            ..Scope::default()
        };
        let target = scope.emitter.target(ValueType::Target);
        scope.bindings.bind_target(0, 0, target, true);
        scope.emitter.begin_body();
        if let ir::Instruction::Effect {
            operation:
                operation @ ir::Operation::ChooseValue {
                    choosers,
                    kind,
                    terms,
                },
            ..
        } = &instruction
        {
            assert!(
                super::chosen::bind(
                    &mut Lowering::default(),
                    &mut scope,
                    operation,
                    choosers,
                    *kind,
                    terms
                )
                .is_err()
            );
        } else {
            panic!("choice instruction");
        }
    }
}

#[test]
fn chosen_snow_landwalk_refuses_other_qualities_and_durations() {
    let grant = serde_json::json!({"kind":"Effect","args":{"result":1,"operation":{"kind":"CreateContinuousEffect","args":{"source":{"kind":"Source"},"affected":{"Objects":{"kind":"One","args":{"kind":"Target","args":{"slot":0,"index":0}}}},"changes":[{"kind":"GrantKeyword","args":{"kind":"Landwalk","args":{"kind":"AllOf","args":[{"kind":"Chosen","args":"LandType"},{"kind":"Supertype","args":"Snow"}]}}}],"duration":"EndOfTurn","evaluation":"Snapshot"}}}});
    for (pointer, value) in [
        (
            "/args/operation/args/duration",
            serde_json::json!("Indefinite"),
        ),
        (
            "/args/operation/args/changes/0/args/args/args/1/args",
            serde_json::json!("Basic"),
        ),
    ] {
        let mut wrong = grant.clone();
        *wrong.pointer_mut(pointer).unwrap() = value;
        let instruction: ir::Instruction = serde_json::from_value(wrong).unwrap();
        let program = ir::Program {
            instructions: vec![choose(ir::ValueKind::LandType), instruction],
        };
        let mut scope = Scope {
            resolution: Resolution::Activated,
            ..Scope::default()
        };
        let target = scope.emitter.target(vizier_rules::ValueType::Target);
        scope.bindings.bind_target(0, 0, target, true);
        scope.emitter.begin_body();
        assert!(
            super::body::lower_program(&mut Lowering::default(), &mut scope, &program).is_err()
        );
    }
}

#[test]
fn protection_consumes_only_the_local_public_color_choice() {
    use vizier_rules::{CaptureKind, DecisionKind, Operation, ValueType};
    let choice = choose(ir::ValueKind::Color);
    let grant = |duration, kind| ir::Instruction::Effect {
        result: ir::ResultId(1),
        operation: ir::Operation::CreateContinuousEffect {
            source: ir::ObjectRef::Source,
            affected: ir::EffectSubjects::Objects(ir::ObjectSet::One(ir::ObjectRef::Source)),
            changes: vec![ir::Change::GrantKeyword(ir::Keyword::Protection(Box::new(
                ir::Protection::Objects {
                    kind: ir::ObjectKind::Any,
                    filter: ir::ObjectFilter::Chosen(kind),
                },
            )))],
            duration,
            evaluation: ir::EffectEvaluation::Snapshot,
        },
    };
    let protection = grant(ir::Duration::EndOfTurn, ir::ValueKind::Color);
    let body = resolution(vec![choice.clone(), protection.clone()]).unwrap();
    assert!(body.program.operations.iter().any(|op| matches!(
        op,
        Operation::Choose {
            kind: DecisionKind::Color,
            maximum: 1,
            ..
        }
    )));
    assert!(!body.program.operations.iter().any(|op| matches!(
        op,
        Operation::ValidateTarget { .. } | Operation::Query { .. }
    )));
    assert_eq!(body.program.captures[0].kind, CaptureKind::SourceAtCreation);
    assert_eq!(body.program.captures[1].value_type, ValueType::Color);
    let mut contribution = body.continuous[0].clone();
    assert_eq!(contribution.captures, body.program.captures);
    assert!(matches!(
        vizier_content_magic::decode_static_operation(&contribution),
        Ok(
            vizier_content_magic::StaticOperation::ProtectionFromCapturedColors {
                target_capture: 0,
                colors_capture: 1
            }
        )
    ));
    if let Operation::LoadCapture { capture_tag, .. } = &mut contribution.operations[0] {
        *capture_tag = 0;
    }
    assert!(vizier_content_magic::decode_static_operation(&contribution).is_err());
    for instructions in [
        vec![choose(ir::ValueKind::CreatureType), protection.clone()],
        vec![
            choice.clone(),
            grant(ir::Duration::Indefinite, ir::ValueKind::Color),
        ],
        vec![
            choice.clone(),
            grant(ir::Duration::EndOfTurn, ir::ValueKind::LandType),
        ],
        vec![choice, protection, set_type()],
    ] {
        assert!(resolution(instructions).is_none());
    }
}
