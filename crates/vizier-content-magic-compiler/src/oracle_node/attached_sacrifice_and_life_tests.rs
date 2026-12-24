use super::super::bindings::Bindings;
use super::*;
use vizier_rules::{ProgramKind, QueryKind};

#[test]
fn damaged_attachment_source_sacrifice_compiles() {
    use super::super::CompilePath;
    let source: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id":"33d6f4f0-e1ad-4363-a012-46a1bd9daeb7", "name":"Sleep Magic",
        "layout":"normal", "mana_cost":"{U}", "type_line":"Enchantment — Aura",
        "oracle_text":"Enchant creature\nWhen this Aura enters, tap enchanted creature.\nEnchanted creature doesn't untap during its controller's untap step.\nWhen enchanted creature is dealt damage, sacrifice this Aura.",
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
            ability.spec.trigger.as_ref().is_some_and(|trigger| {
                trigger.subject == crate::TriggerSubject::DamagedAttachedObject
            })
        })
        .expect("damage on the attached permanent");
    assert_eq!(
        ability.program,
        crate::compiler_effects::source_sacrifice_program(ProgramKind::TriggerResolution)
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

fn sacrifice() -> ir::Operation {
    serde_json::from_value(serde_json::json!({"kind":"Sacrifice","args":{
        "players":{"kind":"One","args":{"kind":"ControllerOf","args":{
            "kind":"AttachedToCurrentOrLastKnown","args":{"kind":"Source"}}}},
        "objects":{"kind":"One","args":{"kind":"AttachedToCurrentOrLastKnown",
            "args":{"kind":"Source"}}},"choose":null
    }}))
    .unwrap()
}

#[test]
fn attached_sacrifice_reads_one_host_for_either_actor() {
    let mut scope = Scope {
        bindings: Bindings::with_source(),
        ..Scope::default()
    };
    lower_operation(&mut Lowering::default(), &mut scope, &sacrifice()).unwrap();
    let program = scope.emitter.finish(ProgramKind::Resolution);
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
    assert!(
        program
            .operations
            .iter()
            .any(|op| matches!(op, Operation::AsTarget { input, .. } if *input == host))
    );
    assert!(program.operations.iter().any(|op| matches!(
        op,
        Operation::ApplyAction {
            kind: ActionKind::SacrificeObject,
            ..
        }
    )));
    let mut different = sacrifice();
    if let ir::Operation::Sacrifice { players, .. } = &mut different {
        *players = ir::PlayerSet::One(ir::PlayerRef::AbilityController);
    }
    let mut scope = Scope {
        bindings: Bindings::with_source(),
        ..Scope::default()
    };
    lower_operation(&mut Lowering::default(), &mut scope, &different).unwrap();
    let program = scope.emitter.finish(ProgramKind::Resolution);
    let host = program.operations.iter().find_map(|op| {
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
    });
    let controller = program
        .parameters
        .iter()
        .find(|parameter| parameter.value_type == vizier_rules::ValueType::Player);
    let (Some(host), Some(&controller)) = (host, controller) else {
        panic!("{program:?}");
    };
    // You sacrifice the host only if you control it (rule 701.21a).
    let owned = program.operations.iter().find_map(|op| {
        if let Operation::SelectMatching {
            out,
            predicate: vizier_rules::ObjectPredicate::All(parts),
            inputs,
            ..
        } = op
            && *parts
                == [
                    vizier_rules::ObjectPredicate::ControlledBy(0),
                    vizier_rules::ObjectPredicate::SameObject(1),
                ]
            && *inputs == [controller, host]
        {
            Some(*out)
        } else {
            None
        }
    });
    let Some(owned) = owned else {
        panic!("{program:?}");
    };
    assert!(program.operations.iter().any(|op| matches!(
        op,
        Operation::ApplyAction {
            kind: ActionKind::BatchSacrifice,
            inputs,
            ..
        } if *inputs == [owned]
    )));
    // An entry trigger holds the attachment as it was at entry.
    let mut scope = Scope {
        bindings: Bindings::with_source(),
        source_entry: true,
        ..Scope::default()
    };
    assert!(lower_operation(&mut Lowering::default(), &mut scope, &different).is_err());
}

#[test]
fn set_life_total_emits_difference_from_current_life() {
    let operation: ir::Operation = serde_json::from_value(serde_json::json!({
        "kind":"SetLifeTotal", "args":{
            "players":{"kind":"One","args":{"kind":"AbilityController"}},
            "amount":{"kind":"Constant","args":12}
        }
    }))
    .unwrap();
    let mut scope = Scope::default();
    lower_operation(&mut Lowering::default(), &mut scope, &operation).unwrap();
    let program = scope.emitter.finish(ProgramKind::Resolution);
    assert!(program.operations.iter().any(|op| matches!(
        op,
        Operation::Query {
            kind: QueryKind::PlayerLifeTotal,
            ..
        }
    )));
    assert!(
        program
            .operations
            .iter()
            .any(|op| matches!(op, Operation::CheckedSubtract { .. }))
    );
    assert!(program.operations.iter().any(|op| matches!(
        op,
        Operation::ProposeEvent {
            kind: ProposalKind::LifeChange,
            ..
        }
    )));
    let mut unsupported = operation;
    if let ir::Operation::SetLifeTotal { players, .. } = &mut unsupported {
        *players = ir::PlayerSet::All;
    }
    assert!(
        lower_operation(
            &mut Lowering::default(),
            &mut Scope::default(),
            &unsupported
        )
        .is_err()
    );
}

#[test]
fn attached_combat_double_life_uses_the_observed_object() {
    use super::super::CompilePath;
    let source: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id":"00000000-0000-4000-8000-000000000933", "name":"Generic Combat Life Aura",
        "layout":"normal", "mana_cost":"{3}{W}{W}{W}", "type_line":"Enchantment — Aura",
        "keywords": ["Enchant", "Double"],
        "oracle_text":"Enchant creature\nEnchanted creature gets +3/+3.\nWhenever enchanted creature deals combat damage to a player, double its controller's life total."
    })).unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    let ability = card
        .abilities
        .iter()
        .find(|a| a.spec.trigger.is_some())
        .unwrap();
    let trigger = ability.spec.trigger.as_ref().unwrap();
    assert_eq!(
        trigger.subject,
        crate::TriggerSubject::EnchantedCreatureCombatDamage
    );
    assert!(matches!(
        ability.program.operations.as_slice(),
        [
            Operation::Query {
                kind: QueryKind::Controller,
                ..
            },
            Operation::Query {
                kind: QueryKind::PlayerLifeTotal,
                ..
            },
            Operation::ProposeEvent {
                kind: ProposalKind::LifeChange,
                ..
            },
            Operation::Return
        ]
    ));
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn parasitic_implant_normal_path_has_sacrifice_and_token_program() {
    use super::super::CompilePath;
    let source: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id":"4fc0f58c-5f7f-4a32-8f14-cae696672beb", "name":"Parasitic Implant",
        "layout":"normal", "mana_cost":"{3}{B}", "type_line":"Enchantment — Aura",
        "oracle_text":"Enchant creature\nAt the beginning of your upkeep, enchanted creature's controller sacrifices it and you create a 1/1 colorless Phyrexian Myr artifact creature token.",
        "colors":["B"], "keywords":["Enchant"]
    })).unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    let ability = card
        .abilities
        .iter()
        .find(|a| a.spec.trigger.is_some())
        .unwrap();
    assert!(ability.program.operations.iter().any(|op| matches!(
        op,
        Operation::ApplyAction {
            kind: ActionKind::SacrificeObject,
            ..
        }
    )));
    assert!(ability.program.operations.iter().any(|op| matches!(
        op,
        Operation::ProposeEvent {
            kind: ProposalKind::CreateToken,
            ..
        }
    )));
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn entry_sacrifice_excludes_attached_creature_in_normal_compilation() {
    use super::super::CompilePath;
    let source: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id":"659a259d-f75e-4af3-b568-c63225e647de", "name":"Sporogenic Infection",
        "layout":"normal", "mana_cost":"{1}{B}", "type_line":"Enchantment — Aura",
        "oracle_text":"Enchant creature\nWhen this Aura enters, target player sacrifices a creature of their choice other than enchanted creature.\nWhen enchanted creature is dealt damage, destroy it.",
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
    let entry = card
        .abilities
        .iter()
        .find(|ability| {
            ability
                .spec
                .trigger
                .as_ref()
                .is_some_and(|trigger| trigger.event == crate::TriggerEventKind::ZoneChange)
        })
        .unwrap();
    let trigger = entry.spec.trigger.as_ref().unwrap();
    let choice = trigger.resolution_sacrifice.as_ref().unwrap();
    assert_eq!(
        choice.controller,
        crate::TriggerPlayer::TargetPlayer { target_group: 1 }
    );
    assert_eq!(
        choice.predicate,
        crate::TargetSpecPredicate::PermanentTypesOtherThanAttachedObject(vec![
            crate::PermanentType::Creature
        ])
    );
    assert_eq!(choice.effect_on, crate::ResolutionSacrificeOutcome::Always);
    assert!(matches!(
        entry.program.operations.as_slice(),
        [
            Operation::ValidateTarget { target_spec: 1, .. },
            Operation::Return
        ]
    ));
    let damage = card
        .abilities
        .iter()
        .find(|ability| {
            ability.spec.trigger.as_ref().is_some_and(|trigger| {
                trigger.subject == crate::TriggerSubject::DamageRecipientAttachedObject
            })
        })
        .unwrap();
    assert!(damage.program.operations.iter().any(|op| matches!(
        op,
        Operation::ApplyAction {
            kind: ActionKind::DestroyObject,
            ..
        }
    )));
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn entry_sacrifice_requires_the_attached_host_and_target_player() {
    use super::super::bindings::Resolution;
    use super::super::context::Host;
    use vizier_rules::ValueType;
    let operation: ir::Operation = serde_json::from_value(serde_json::json!({
        "kind":"Sacrifice", "args":{
            "players":{"kind":"One","args":{"kind":"Target","args":{"slot":0,"index":0}}},
            "objects":{"kind":"Zone","args":{"scope":{"Shared":"Battlefield"},"kind":"Permanent",
                "filter":{"kind":"AllOf","args":[{"kind":"CardType","args":"Creature"},
                    {"kind":"Not","args":{"kind":"SameObject","args":{"kind":"AttachedToCurrentOrLastKnown","args":{"kind":"Source"}}}}]}}},
            "choose":{"AsManyAsCan":{"kind":"Constant","args":1}}
        }
    })).unwrap();
    let mut lowering = Lowering::default();
    lowering.host = Some(Host::Typed(crate::PermanentType::Creature));
    let make_scope = || {
        let mut scope = Scope {
            resolution: Resolution::Triggered,
            source_entry: true,
            ..Scope::default()
        };
        let player = scope.emitter.target(ValueType::Player);
        scope.bindings.bind_target(0, 0, player, false);
        scope
    };
    let mut scope = make_scope();
    lower_operation(&mut lowering, &mut scope, &operation).unwrap();
    assert!(scope.controller_sacrifice.is_some());
    let mut no_entry = make_scope();
    no_entry.source_entry = false;
    assert!(lower_operation(&mut lowering, &mut no_entry, &operation).is_err());
    let mut other = operation.clone();
    if let ir::Operation::Sacrifice { players, .. } = &mut other {
        *players = ir::PlayerSet::One(ir::PlayerRef::AbilityController);
    }
    assert!(lower_operation(&mut lowering, &mut make_scope(), &other).is_err());
    let mut noncreature = Lowering::default();
    noncreature.host = Some(Host::Typed(crate::PermanentType::Land));
    assert!(lower_operation(&mut noncreature, &mut make_scope(), &operation).is_err());
}
