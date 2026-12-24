use super::replacement_tests::probe;
use crate::CardSource;

#[test]
fn attached_shield_preserves_event_operands_and_refuses_other_shapes() {
    use super::bindings::{Bindings, Extent, Scope};
    use super::context::Lowering;
    use oracle_ir_grammar::model::ir;
    use vizier_rules::{ActionKind, Operation, ProgramKind, QueryKind};
    let original = serde_json::json!({"instructions":[{"kind":"Effect","args":{"result":0,"operation":{"kind":"CreateReplacement","args":{
        "event":{"Damage":{"grouping":"SourceRecipient","subject":"Recipient","kind":"Any","source_kind":"Any","sources":{"kind":"Any"},"recipients":{"Objects":{"kind":"SameObject","args":{"kind":"AttachedToCurrentOrLastKnown","args":{"kind":"Source"}}}}}},
        "limit":{"TotalDamage":{"kind":"Constant","args":1}},"duration":"EndOfTurn",
        "body":{"instructions":[{"kind":"Effect","args":{"result":1,"operation":{"kind":"ModifyEvent","args":{"change":{"PreventDamage":"All"}}}}}]}
    }}}}]});
    for edit in 0..6 {
        let mut json = original.clone();
        let args = &mut json["instructions"][0]["args"]["operation"]["args"];
        match edit {
            0 => args["event"]["Damage"]["kind"] = "Combat".into(),
            1 => args["event"]["Damage"]["source_kind"] = "Permanent".into(),
            2 => {
                args["event"]["Damage"]["sources"] =
                    serde_json::json!({"kind":"SameObject","args":{"kind":"Source"}});
            }
            3 => {
                args["event"]["Damage"]["recipients"]["Objects"]["args"]["args"]["kind"] =
                    "EventSubject".into();
            }
            4 => args["limit"]["TotalDamage"]["args"] = 0.into(),
            5 => {
                args["body"]["instructions"][0]["args"]["operation"]["args"]["change"] =
                    "Cancel".into();
            }
            _ => unreachable!(),
        }
        let program: ir::Program = serde_json::from_value(json).unwrap();
        let mut scope = Scope {
            bindings: Bindings::with_source(),
            extent: Extent::Whole,
            ..Scope::default()
        };
        // Edits 0 and 4 give the damage another subject that the shield reads.
        assert_eq!(
            super::body::lower_program(&mut Lowering::default(), &mut scope, &program).is_ok(),
            matches!(edit, 0 | 4),
            "edit {edit}"
        );
    }
    // The shield lasts as long as the effect states (rule 615.3).
    let mut json = original.clone();
    json["instructions"][0]["args"]["operation"]["args"]["duration"] = "EndOfCombat".into();
    let program: ir::Program = serde_json::from_value(json).unwrap();
    let mut scope = Scope {
        bindings: Bindings::with_source(),
        extent: Extent::Whole,
        ..Scope::default()
    };
    super::body::lower_program(&mut Lowering::default(), &mut scope, &program).unwrap();
    let program = scope.emitter.finish(ProgramKind::Resolution);
    assert!(program.operations.iter().any(|op| matches!(
        op,
        Operation::ConstDuration {
            value: vizier_rules::DurationKind::UntilEndOfCombat,
            ..
        }
    )));
    let program: ir::Program = serde_json::from_value(original).unwrap();
    let mut scope = Scope {
        bindings: Bindings::with_source(),
        extent: Extent::Whole,
        ..Scope::default()
    };
    super::body::lower_program(&mut Lowering::default(), &mut scope, &program).unwrap();
    let program = scope.emitter.finish(ProgramKind::Resolution);
    assert!(program.operations.iter().any(|op| matches!(
        op,
        Operation::Query {
            kind: QueryKind::AttachedObject,
            ..
        }
    )));
    assert!(program.operations.iter().any(|op| matches!(
        op,
        Operation::ApplyAction {
            kind: ActionKind::CreatePreventionShield,
            ..
        }
    )));
}

#[test]
fn source_owner_damage_redirection_and_departure_life_loss() {
    use crate::oracle_node::CompilePath;
    use vizier_rules::{ActionKind, Operation, QueryKind};
    let source: crate::CardSource = serde_json::from_str(r#"{"oracle_id":"6e49a5b8-6bc4-4c7b-82c1-957f1fb0ca5f","name":"Personal Incarnation","layout":"normal","mana_cost":"{3}{W}{W}{W}","type_line":"Creature — Avatar Incarnation","oracle_text":"{0}: The next 1 damage that would be dealt to this creature this turn is dealt to its owner instead. Only this creature's owner may activate this ability.\nWhen this creature dies, its owner loses half their life, rounded up.","power":"6","toughness":"6","colors":["W"]}"#).unwrap();
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    assert_eq!(
        card.abilities[0]
            .spec
            .activation
            .as_ref()
            .unwrap()
            .authority,
        crate::ActivationAuthority::SourceOwner
    );
    assert!(
        card.abilities[0]
            .program
            .operations
            .iter()
            .any(|op| matches!(
                op,
                Operation::ApplyAction {
                    kind: ActionKind::CreateDamageRedirectionToPlayer,
                    ..
                }
            ))
    );
    assert!(
        card.abilities[1]
            .program
            .operations
            .iter()
            .any(|op| matches!(
                op,
                Operation::Query {
                    kind: QueryKind::ObjectOwner,
                    ..
                }
            ))
    );
    assert!(
        card.abilities[1]
            .program
            .operations
            .iter()
            .any(|op| matches!(
                op,
                Operation::CheckedDivide {
                    rounding: vizier_rules::IntegerDivisionRounding::Ceiling,
                    ..
                }
            ))
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn damage_redirection_refuses_unrepresentable_operands() {
    use crate::oracle_node::{bindings::Scope, context::Lowering};
    use oracle_ir_grammar::model::ir;

    let base = serde_json::json!({"kind":"CreateReplacement","args":{
        "event":{"Damage":{"grouping":"SourceRecipient","kind":"Any","recipients":{"Objects":{"kind":"SameObject","args":{"kind":"Source"}}},"source_kind":"Any","sources":{"kind":"Any"},"subject":"Recipient"}},
        "limit":{"TotalDamage":{"kind":"Constant","args":1}},"duration":"EndOfTurn",
        "body":{"instructions":[{"kind":"Effect","args":{"result":0,"operation":{"kind":"ModifyEvent","args":{"change":{"RedirectDamage":{"amount":"All","recipients":{"kind":"Players","args":{"kind":"One","args":{"kind":"OwnerOf","args":{"kind":"Source"}}}}}}}}}}]}
    }});
    // Only an open duration is refused. A shared amount of zero makes no
    // effect in the engine, and combat damage is a kind of the general effect.
    for edit in 0..4 {
        let mut input = base.clone();
        if edit == 1 {
            input["args"]["limit"]["TotalDamage"]["args"] = 0.into();
        }
        if edit == 2 {
            input["args"]["duration"] = "Indefinite".into();
        }
        if edit == 3 {
            input["args"]["event"]["Damage"]["kind"] = "Combat".into();
        }
        let operation: ir::Operation = serde_json::from_value(input).unwrap();
        let ir::Operation::CreateReplacement {
            event,
            limit,
            duration,
            body,
        } = &operation
        else {
            panic!("replacement")
        };
        let mut scope = Scope {
            bindings: super::bindings::Bindings::with_source(),
            ..Scope::default()
        };
        let result = super::replacement::create(
            &mut Lowering::default(),
            &mut scope,
            &operation,
            event,
            limit,
            duration,
            body,
        );
        assert_eq!(result.is_ok(), edit != 2, "edit {edit}");
        if edit != 1 && edit != 3 {
            continue;
        }
        let program = scope.emitter.finish(vizier_rules::ProgramKind::Resolution);
        assert!(
            !program.operations.iter().any(|operation| matches!(
                operation,
                vizier_rules::Operation::ApplyAction {
                    kind: vizier_rules::ActionKind::CreateDamageRedirectionToPlayer,
                    ..
                }
            )),
            "edit {edit}: {program:?}"
        );
        let effects = super::replacements_tests::damage_effects(&program);
        let [(values, _)] = effects.as_slice() else {
            panic!("edit {edit}: {program:?}");
        };
        let (kind, budget) = if edit == 1 {
            (vizier_rules::PreventedDamage::All, 0)
        } else {
            (vizier_rules::PreventedDamage::Combat, 1)
        };
        assert_eq!(
            [values[0], values[1], values[4]],
            [
                Some(kind.tag()),
                Some(vizier_rules::REDIRECT_DAMAGE_CHANGE),
                Some(budget)
            ],
            "edit {edit}"
        );
    }
}

#[test]
fn attached_one_damage_redirection_compiles_normally() {
    use crate::oracle_node::CompilePath;
    let source: CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id":"0fe4767b-2023-49fc-bc93-b73b43f70b76", "name":"Ward of Piety",
        "layout":"normal", "mana_cost":"{1}{W}", "type_line":"Enchantment — Aura",
        "oracle_text":"Enchant creature\n{1}{W}: The next 1 damage that would be dealt to enchanted creature this turn is dealt to any target instead."
    })).unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, card) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{card:?}");
    let card = card.unwrap();
    let ability = &card.abilities[1];
    assert!(ability.display.is_some());
    assert!(vizier_content_magic::is_attached_damage_redirection_to_target(&ability.program));
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn attached_redirection_rejects_changed_operands() {
    use super::bindings::{Extent, Scope};
    use super::context::Lowering;
    use oracle_ir_grammar::model::ir;
    use vizier_rules::{ActionKind, Operation, ValueType};
    let base = serde_json::json!({"kind":"CreateReplacement","args":{
        "event":{"Damage":{"grouping":"SourceRecipient","kind":"Any","recipients":{"Objects":{"kind":"SameObject","args":{"kind":"AttachedToCurrentOrLastKnown","args":{"kind":"Source"}}}},"source_kind":"Any","sources":{"kind":"Any"},"subject":"Recipient"}},
        "limit":{"TotalDamage":{"kind":"Constant","args":1}},"duration":"EndOfTurn",
        "body":{"instructions":[{"kind":"Effect","args":{"operation":{"kind":"ModifyEvent","args":{"change":{"RedirectDamage":{"amount":"All","recipients":{"kind":"Targets","args":3}}}}},"result":u32::MAX}}]}
    }});
    for edit in 0..9 {
        let mut value = base.clone();
        if edit == 1 {
            value["args"]["limit"]["TotalDamage"]["args"] = 2.into();
        }
        if edit == 2 {
            value["args"]["duration"] = "EndOfCombat".into();
        }
        if edit == 3 {
            value["args"]["event"]["Damage"]["kind"] = "Combat".into();
        }
        if edit == 4 {
            value["args"]["event"]["Damage"]["grouping"] = "Batch".into();
        }
        if edit == 5 {
            value["args"]["event"]["Damage"]["subject"] = "Source".into();
        }
        if edit == 6 {
            value["args"]["event"]["Damage"]["source_kind"] = "Permanent".into();
        }
        if edit == 7 {
            value["args"]["body"]["instructions"][0]["args"]["operation"]["args"]["change"]["RedirectDamage"]
                ["recipients"]["args"] = 4.into();
        }
        if edit == 8 {
            value["args"]["event"]["Damage"]["recipients"]["Objects"]["args"]["args"]["kind"] =
                "EventSubject".into();
        }
        let operation: ir::Operation = serde_json::from_value(value).unwrap();
        let ir::Operation::CreateReplacement {
            event,
            limit,
            duration,
            body,
        } = &operation
        else {
            panic!()
        };
        let mut scope = Scope {
            extent: Extent::Whole,
            final_step: true,
            ..Scope::default()
        };
        let target = scope.emitter.target(ValueType::Target);
        scope.bindings.bind_target(3, 0, target, false);
        let accepted = super::replacement::create(
            &mut Lowering::default(),
            &mut scope,
            &operation,
            event,
            limit,
            duration,
            body,
        )
        .is_ok();
        assert_eq!(accepted, edit == 0, "edit {edit}");
        let program = scope.emitter.finish(vizier_rules::ProgramKind::Resolution);
        assert_eq!(
            program.operations.iter().any(|op| matches!(
                op,
                Operation::ApplyAction {
                    kind: ActionKind::RedirectAttachedDamageToTarget,
                    ..
                }
            )),
            edit == 0
        );
    }
}

#[test]
fn source_redirection_and_combat_dealer_cantrip_compile_normally() {
    use crate::oracle_node::CompilePath;
    use vizier_rules::{ActionKind, Operation};
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    for (type_line, text, expected) in [
        (
            "Creature — Human Soldier",
            "{T}: All combat damage that would be dealt to you by unblocked creatures this turn is dealt to this creature instead.",
            Some(crate::CreatedReplacement::UnblockedCombatDamageToSource),
        ),
        (
            "Creature — Nightstalker",
            "{B}, {T}: All damage that would be dealt to you this turn by target attacking creature is dealt to this creature instead.",
            Some(crate::CreatedReplacement::TargetDamageToSource {
                target_capture: vizier_content_magic::TARGET_DAMAGE_REDIRECTION_CAPTURE,
            }),
        ),
        (
            "Instant",
            "Until end of turn, if damage would be dealt to any creature, you may have that damage dealt to you instead.",
            Some(crate::CreatedReplacement::CreatureDamageToController),
        ),
        (
            "Instant",
            "Prevent all combat damage that would be dealt by target attacking creature this turn.\nDraw a card.",
            None,
        ),
    ] {
        let source = probe(type_line, text);
        let (path, card) = compiler.compile_with_path(&source, &rules);
        assert_eq!(path, CompilePath::Node, "{text}: {card:?}");
        let card = card.unwrap();
        let ability = &card.abilities[0];
        assert!(ability.display.is_some());
        if let Some(expected) = expected {
            assert_eq!(
                crate::decode_created_replacement(&ability.program),
                Some(expected)
            );
        } else {
            assert!(ability.program.operations.iter().any(|op| matches!(
                op,
                Operation::ApplyAction {
                    kind: ActionKind::CreateObjectCombatDamagePrevention,
                    ..
                }
            )));
            assert_eq!(ability.spec.targets.len(), 1);
            assert!(ability.program.operations.iter().any(|op| matches!(
                op,
                Operation::ProposeEvent {
                    kind: vizier_rules::ProposalKind::Draw,
                    ..
                } | Operation::ProposeEventWithResult {
                    kind: vizier_rules::ProposalKind::Draw,
                    ..
                }
            )));
        }
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }
}

#[test]
fn source_redirection_refuses_changed_event_operands() {
    use super::bindings::{Extent, Scope};
    use super::context::Lowering;
    use oracle_ir_grammar::model::ir;
    let base = serde_json::json!({"kind":"CreateReplacement","args":{
        "event":{"Damage":{"grouping":"SourceRecipient","kind":"Combat", "recipients":{"Players":{"kind":"One","args":{"kind":"AbilityController"}}},"source_kind":"Permanent","sources":{"kind":"AllOf","args":[{"kind":"CardType","args":"Creature"},{"kind":"State","args":"Unblocked"}]},"subject":"Recipient"}},
        "limit":"UntilExpired","duration":"EndOfTurn", "body":{"instructions":[{"kind":"Effect","args":{"operation":{"kind":"ModifyEvent","args":{"change":{"RedirectDamage":{"amount":"All","recipients":{"kind":"Objects","args":{"kind":"One","args":{"kind":"Source"}}}}}}},"result":u32::MAX}}]}
    }});
    for edit in 0..8 {
        let mut value = base.clone();
        if edit == 1 {
            value["args"]["event"]["Damage"]["kind"] = "Any".into();
        }
        if edit == 2 {
            value["args"]["event"]["Damage"]["source_kind"] = "Any".into();
        }
        if edit == 3 {
            value["args"]["event"]["Damage"]["recipients"] = "Any".into();
        }
        if edit == 4 {
            value["args"]["event"]["Damage"]["sources"]["args"][1]["args"] =
                "BlockedThisTurn".into();
        }
        if edit == 5 {
            value["args"]["limit"] = "NextOccurrence".into();
        }
        if edit == 6 {
            value["args"]["duration"] = "Indefinite".into();
        }
        if edit == 7 {
            value["args"]["event"]["Damage"]["grouping"] = "Batch".into();
        }
        let operation: ir::Operation = serde_json::from_value(value).unwrap();
        let ir::Operation::CreateReplacement {
            event,
            limit,
            duration,
            body,
        } = &operation
        else {
            panic!()
        };
        let mut scope = Scope {
            extent: Extent::Whole,
            final_step: true,
            created_replacement_frame: Some(true),
            ..Scope::default()
        };
        assert_eq!(
            super::replacement::create(
                &mut Lowering::default(),
                &mut scope,
                &operation,
                event,
                limit,
                duration,
                body
            )
            .is_ok(),
            edit == 0,
            "edit {edit}"
        );
    }
}

#[test]
fn source_redirection_locks_only_the_announced_permanent_dealer() {
    use super::bindings::{Extent, Scope};
    use super::context::Lowering;
    use oracle_ir_grammar::model::ir;
    use vizier_rules::{Operation, ValueType};
    let base = serde_json::json!({"kind":"CreateReplacement","args":{
        "event":{"Damage":{"grouping":"SourceRecipient","kind":"Any", "recipients":{"Players":{"kind":"One","args":{"kind":"AbilityController"}}},"source_kind":"Permanent","sources":{"kind":"SameObject","args":{"kind":"Target","args":{"slot":0,"index":0}}},"subject":"Recipient"}},
        "limit":"UntilExpired","duration":"EndOfTurn", "body":{"instructions":[{"kind":"Effect","args":{"operation":{"kind":"ModifyEvent","args":{"change":{"RedirectDamage":{"amount":"All","recipients":{"kind":"Objects","args":{"kind":"One","args":{"kind":"Source"}}}}}}},"result":u32::MAX}}]}
    }});
    for edit in 0..6 {
        let mut value = base.clone();
        if edit == 1 {
            value["args"]["event"]["Damage"]["kind"] = "Combat".into();
        }
        if edit == 2 {
            value["args"]["event"]["Damage"]["sources"]["args"]["args"]["slot"] = 1.into();
        }
        if edit == 3 {
            value["args"]["event"]["Damage"]["subject"] = "Source".into();
        }
        if edit == 4 {
            value["args"]["body"]["instructions"][0]["args"]["operation"]["args"]["change"]["RedirectDamage"]
                ["recipients"]["args"]["args"]["kind"] = "EventSubject".into();
        }
        let operation: ir::Operation = serde_json::from_value(value).unwrap();
        let ir::Operation::CreateReplacement {
            event,
            limit,
            duration,
            body,
        } = &operation
        else {
            panic!()
        };
        let mut scope = Scope {
            extent: Extent::Whole,
            final_step: true,
            created_replacement_frame: Some(true),
            ..Scope::default()
        };
        let target = scope.emitter.target(ValueType::Target);
        scope.bindings.bind_target(0, 0, target, edit != 5);
        let accepted = super::replacement::create(
            &mut Lowering::default(),
            &mut scope,
            &operation,
            event,
            limit,
            duration,
            body,
        )
        .is_ok();
        assert_eq!(accepted, edit == 0, "edit {edit}");
        let program = scope.emitter.finish(vizier_rules::ProgramKind::Resolution);
        assert_eq!(program.operations.iter().any(|op| matches!(op, Operation::Capture { capture_tag, value } if *capture_tag == vizier_content_magic::TARGET_DAMAGE_REDIRECTION_CAPTURE && *value == target)), edit == 0);
    }
}

#[test]
fn optional_creature_redirection_keeps_choice_and_scope() {
    use super::bindings::{Extent, Scope};
    use super::context::Lowering;
    use oracle_ir_grammar::model::ir;
    let base = serde_json::json!({"kind":"CreateReplacement","args":{
        "event":{"Damage":{"grouping":"SourceRecipient","kind":"Any","recipients":{"Objects":{"kind":"CardType","args":"Creature"}},"source_kind":"Any","sources":{"kind":"Any"},"subject":"Recipient"}},
        "limit":"UntilExpired","duration":"EndOfTurn","body":{"instructions":[{"kind":"Optional","args":{"decider":{"kind":"AbilityController"},"body":{"instructions":[{"kind":"Effect","args":{"operation":{"kind":"ModifyEvent","args":{"change":{"RedirectDamage":{"amount":"All","recipients":{"kind":"Players","args":{"kind":"One","args":{"kind":"AbilityController"}}}}}}},"result":u32::MAX}}]}}}]}
    }});
    for edit in 0..7 {
        let mut value = base.clone();
        if edit == 1 {
            value["args"]["event"]["Damage"]["kind"] = "Combat".into();
        }
        if edit == 2 {
            value["args"]["event"]["Damage"]["recipients"]["Objects"]["args"] = "Artifact".into();
        }
        if edit == 3 {
            value["args"]["body"]["instructions"][0]["args"]["decider"]["kind"] = "Active".into();
        }
        if edit == 4 {
            value["args"]["duration"] = "Indefinite".into();
        }
        if edit == 5 {
            value["args"]["limit"] = "NextOccurrence".into();
        }
        if edit == 6 {
            value["args"]["event"]["Damage"]["source_kind"] = "Permanent".into();
        }
        let operation: ir::Operation = serde_json::from_value(value).unwrap();
        let ir::Operation::CreateReplacement {
            event,
            limit,
            duration,
            body,
        } = &operation
        else {
            panic!()
        };
        let mut scope = Scope {
            extent: Extent::Whole,
            final_step: true,
            created_replacement_frame: Some(false),
            ..Scope::default()
        };
        assert_eq!(
            super::replacement::create(
                &mut Lowering::default(),
                &mut scope,
                &operation,
                event,
                limit,
                duration,
                body
            )
            .is_ok(),
            edit == 0,
            "edit {edit}"
        );
    }
}
