use super::*;
use vizier_rules::{ProgramKind, Register};

fn damage(recipient: &serde_json::Value) -> ir::Operation {
    serde_json::from_value(serde_json::json!({
        "kind": "DealDamage",
        "args": {
            "source": {"kind": "AttachedToCurrentOrLastKnown", "args": {"kind": "Source"}},
            "recipients": recipient,
            "amount": {"kind": "Constant", "args": 1},
            "rider": null, "additional": [], "preventable": true
        }
    }))
    .unwrap()
}

fn owner_recipient() -> serde_json::Value {
    serde_json::json!({"kind":"Players", "args":{"kind":"One", "args":{
        "kind":"OwnerOf", "args":{"kind":"AttachedToCurrentOrLastKnown", "args":{"kind":"Source"}}
    }}})
}

#[test]
fn attached_damage_owner_reads_host_information() {
    let mut scope = Scope {
        bindings: super::super::bindings::Bindings::with_source(),
        ..Scope::default()
    };
    lower(
        &mut Lowering::default(),
        &mut scope,
        &damage(&owner_recipient()),
    )
    .unwrap()
    .unwrap();
    let program = scope.emitter.finish(ProgramKind::Resolution);
    let attached: Vec<_> = program
        .operations
        .iter()
        .filter_map(|op| {
            if let Operation::Query {
                out,
                kind: QueryKind::AttachedObject,
                inputs,
            } = op
            {
                Some((*out, inputs[0]))
            } else {
                None
            }
        })
        .collect();
    assert_eq!(attached.len(), 2);
    assert_eq!(attached[0].1, attached[1].1);
    assert!(program.operations.iter().any(|op| matches!(op,
        Operation::Capture { capture_tag: DAMAGE_SOURCE_CAPTURE, value } if *value == attached[0].0)));
    assert!(program.operations.iter().any(|op| matches!(op,
        Operation::Query { kind: QueryKind::ObjectOwner, inputs, .. }
            if inputs == &[attached[1].0])));
}

#[test]
fn attached_owner_refuses_unbound_source_and_modal_entry() {
    let player: ir::PlayerRef = serde_json::from_value(serde_json::json!({
        "kind":"OwnerOf", "args":{"kind":"AttachedToCurrentOrLastKnown", "args":{"kind":"Source"}}
    }))
    .unwrap();
    assert!(
        players::lower_player(&mut Lowering::default(), &mut Scope::default(), &player).is_err()
    );
    let mut scope = Scope {
        bindings: super::super::bindings::Bindings::with_source(),
        attachment_source_entry: true,
        ..Scope::default()
    };
    assert!(players::lower_player(&mut Lowering::default(), &mut scope, &player).is_err());
}

#[test]
fn enslave_attached_owner_normal_compilation() {
    use super::super::CompilePath;
    let source: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id":"879ba7c4-4557-4166-adb0-b52454816e5a", "name":"Enslave",
        "layout":"normal", "mana_cost":"{4}{B}{B}", "type_line":"Enchantment — Aura",
        "oracle_text":"Enchant creature\nYou control enchanted creature.\nAt the beginning of your upkeep, enchanted creature deals 1 damage to its owner.",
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
        .find(|ability| ability.spec.trigger.is_some())
        .unwrap();
    assert!(ability.display.is_some());
    assert!(ability.program.operations.iter().any(|op| matches!(op,
        Operation::Query { kind: QueryKind::ObjectOwner, inputs, .. }
            if inputs.len() == 1 && inputs[0].value_type == ValueType::Object)));
    assert!(
        ability
            .program
            .captures
            .iter()
            .any(|capture| capture.tag == DAMAGE_SOURCE_CAPTURE)
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn attached_damage_keeps_the_announced_target() {
    let recipient = serde_json::json!({"kind":"Objects", "args":{"kind":"One", "args":{
        "kind":"Target", "args":{"slot":0,"index":0}
    }}});
    let mut scope = Scope {
        bindings: super::super::bindings::Bindings::with_source(),
        ..Scope::default()
    };
    let target = scope.emitter.target(ValueType::Target);
    scope.bindings.bind_target(0, 0, target, true);
    let mut lowering = Lowering::default();
    lower(&mut lowering, &mut scope, &damage(&recipient))
        .unwrap()
        .unwrap();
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
            .captures
            .iter()
            .any(|capture| capture.tag == DAMAGE_SOURCE_CAPTURE)
    );
    assert!(program.operations.iter().any(|op| matches!(op, Operation::Capture { capture_tag: DAMAGE_SOURCE_CAPTURE, value } if *value == host)));
    assert!(program.operations.iter().any(|op| matches!(op, Operation::ProposeEvent { kind: ProposalKind::Damage, inputs } if inputs.first() == Some(&target))));
    assert!(
        program
            .parameters
            .contains(&Register::new(target.index, ValueType::Target))
    );
}

#[test]
fn attached_damage_refuses_unsupported_modifiers_and_entry_snapshot() {
    let mut operation = damage(&owner_recipient());
    if let ir::Operation::DealDamage { preventable, .. } = &mut operation {
        *preventable = false;
    } else {
        panic!("damage operation");
    }
    let mut lowering = Lowering::default();
    let mut scope = Scope {
        bindings: super::super::bindings::Bindings::with_source(),
        ..Scope::default()
    };
    assert!(
        lower(&mut lowering, &mut scope, &operation)
            .unwrap()
            .is_err()
    );
    let mut scope = Scope {
        bindings: super::super::bindings::Bindings::with_source(),
        source_entry: true,
        ..Scope::default()
    };
    assert!(
        lower(&mut lowering, &mut scope, &damage(&owner_recipient()))
            .unwrap()
            .is_err()
    );
}

#[test]
fn attached_damage_normal_compilation_uses_node_lowering() {
    use super::super::CompilePath;
    let source: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id":"e04f46d9-43e7-45ef-b59c-1810f30bec72", "name":"Dizzying Gaze",
        "layout":"normal", "mana_cost":"{R}", "type_line":"Enchantment — Aura",
        "oracle_text":"Enchant creature you control\n{R}: Enchanted creature deals 1 damage to target creature with flying.",
        "colors":["R"], "keywords":["Enchant"]
    })).unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node);
    let card = result.unwrap();
    let ability = card
        .abilities
        .iter()
        .find(|ability| ability.spec.activation.is_some())
        .unwrap();
    assert_eq!(ability.spec.targets.len(), 1);
    assert!(ability.display.is_some());
    assert!(
        ability
            .program
            .captures
            .iter()
            .any(|capture| capture.tag == DAMAGE_SOURCE_CAPTURE)
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn observed_host_damage_normal_compilation() {
    use super::super::CompilePath;
    use crate::{TargetSpecPredicate, TriggerEventKind, TriggerSubject};

    let cases = [
        (
            "1470f614-88eb-4d3c-bc4f-270dfb512b6c",
            "Extra Arms",
            "{4}{R}",
            "Enchant creature\nWhenever enchanted creature attacks, it deals 2 damage to any target.",
            TriggerEventKind::AttackersDeclared,
            TriggerSubject::AttachedObject,
        ),
        (
            "bc1c2203-4cc6-4131-9d3c-6f3da88b97ce",
            "Spiteful Shadows",
            "{1}{B}",
            "Enchant creature\nWhenever enchanted creature is dealt damage, it deals that much damage to its controller.",
            TriggerEventKind::Damage,
            TriggerSubject::DamageRecipientAttachedObject,
        ),
    ];
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    for (id, name, cost, text, event, subject) in cases {
        let source: crate::CardSource = serde_json::from_value(serde_json::json!({
            "oracle_id": id, "name": name, "layout": "normal", "mana_cost": cost,
            "type_line": "Enchantment — Aura", "oracle_text": text
        }))
        .unwrap();
        let (path, result) = compiler.compile_with_path(&source, &rules);
        assert_eq!(path, CompilePath::Node, "{name}: {result:?}");
        let card = result.unwrap();
        let ability = card
            .abilities
            .iter()
            .find(|ability| ability.spec.trigger.is_some())
            .unwrap();
        let trigger = ability.spec.trigger.as_ref().unwrap();
        assert_eq!(trigger.event, event);
        assert_eq!(trigger.subject, subject);
        let program = &ability.program;
        let host = program.parameters[0];
        assert_eq!(host.value_type, ValueType::Object);
        assert!(
            program
                .captures
                .iter()
                .any(|capture| capture.tag == DAMAGE_SOURCE_CAPTURE)
        );
        assert!(program.operations.iter().any(|op| matches!(op,
            Operation::Capture { capture_tag: DAMAGE_SOURCE_CAPTURE, value } if *value == host)));
        if event == TriggerEventKind::AttackersDeclared {
            assert!(ability.uses_attached_object);
            assert_eq!(ability.spec.targets.len(), 1);
            assert_eq!(ability.spec.targets[0].predicate, TargetSpecPredicate::Any);
            let target = program.parameters[1];
            assert_eq!(target.value_type, ValueType::Target);
            assert!(program.operations.iter().any(|op| matches!(op,
                Operation::ValidateTarget { target: validated, target_spec: 1 } if *validated == target)));
            assert!(
                program
                    .operations
                    .iter()
                    .any(|op| matches!(op, Operation::ConstInt { value: 2, .. }))
            );
            assert!(program.operations.iter().any(|op| matches!(op,
                Operation::ProposeEvent { kind: ProposalKind::Damage, inputs } if inputs[0] == target)));
        } else {
            let amount = program.parameters[1];
            assert_eq!(amount.value_type, ValueType::Int);
            assert!(
                program.operations.iter().any(|op| matches!(op,
                Operation::Query { kind: QueryKind::Controller, inputs, .. } if inputs == &[host]))
            );
            assert!(program.operations.iter().any(|op| matches!(op,
                Operation::ProposeEvent { kind: ProposalKind::Damage, inputs } if inputs[1] == amount)));
        }
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
        let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(rendered.is_complete(), "{name}: {:?}", rendered.errors);
        assert_eq!(rendered.plain_text(&catalog).unwrap(), text);
    }
}

#[test]
fn event_damage_source_requires_observed_host() {
    let mut op = damage(
        &serde_json::json!({"kind":"Players", "args":{"kind":"One", "args":{"kind":"AbilityController"}}}),
    );
    if let ir::Operation::DealDamage { source, .. } = &mut op {
        *source = ir::ObjectRef::EventSubject;
    } else {
        panic!("damage operation");
    }
    let mut scope = Scope::default();
    assert!(operation::lower_operation(&mut Lowering::default(), &mut scope, &op).is_err());
}

#[test]
fn damage_union_batches_opponents_and_their_permanents() {
    let mut op = damage(&serde_json::json!({"kind":"Union", "args":[
        {"kind":"Players", "args":{"kind":"OpponentsOf", "args":{"kind":"AbilityController"}}},
        {"kind":"Objects", "args":{"kind":"Zone", "args":{
            "scope":{"Shared":"Battlefield"}, "kind":"Permanent",
            "filter":{"kind":"AllOf", "args":[
                {"kind":"CardType", "args":"Creature"},
                {"kind":"ControlledBy", "args":{"kind":"OpponentsOf", "args":{"kind":"AbilityController"}}}
            ]}
        }}}
    ]}));
    if let ir::Operation::DealDamage { source, amount, .. } = &mut op {
        *source = ir::ObjectRef::Source;
        *amount = serde_json::from_value(serde_json::json!({"kind":"Add", "args":[
            {"kind":"Constant", "args":1},
            {"kind":"EventHistory", "args":{
                "event":{"Spell":{"event":"Cast", "players":{"kind":"One", "args":{"kind":"AbilityController"}},
                    "spells":{"kind":"Not", "args":{"kind":"Cast", "args":{"by":null,
                        "from":{"Players":{"players":{"kind":"One", "args":{"kind":"CasterOf", "args":{"kind":"Candidate"}}}, "zone":"Hand"}}}}}}},
                "measure":"Occurrences", "window":"ThisTurn"
            }}
        ]})).unwrap();
    } else {
        panic!("damage operation");
    }
    let mut scope = Scope {
        bindings: super::super::bindings::Bindings::with_source(),
        ..Scope::default()
    };
    operation::lower_operation(&mut Lowering::default(), &mut scope, &op).unwrap();
    let program = scope.emitter.finish(ProgramKind::Resolution);
    let history = program
        .operations
        .iter()
        .position(|op| {
            matches!(
                op,
                Operation::Query {
                    kind: QueryKind::PlayerNonhandSpellsCastThisTurn,
                    ..
                }
            )
        })
        .unwrap();
    let batch = program
        .operations
        .iter()
        .position(|op| matches!(op, Operation::Simultaneous { .. }))
        .unwrap();
    assert!(history < batch);
    assert!(program.operations.iter().any(|op| matches!(op,
        Operation::Simultaneous { operations, .. } if operations.len() == 2
            && operations.iter().all(|op| matches!(op, Operation::ForEach { .. }))
    )));

    if let ir::Operation::DealDamage {
        recipients: ir::Recipients::Union(parts),
        ..
    } = &mut op
    {
        parts.push(parts[0].clone());
    } else {
        panic!("damage union");
    }
    let mut scope = Scope {
        bindings: super::super::bindings::Bindings::with_source(),
        ..Scope::default()
    };
    assert!(operation::lower_operation(&mut Lowering::default(), &mut scope, &op).is_err());
}

#[test]
fn bind_the_monster_entry_tap_power_damage_normal() {
    use super::super::CompilePath;
    let source: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id":"8d1a3935-8a8c-4754-b474-189611188bc5", "name":"Bind the Monster",
        "layout":"normal", "mana_cost":"{U}", "type_line":"Enchantment — Aura",
        "oracle_text":"Enchant creature\nWhen this Aura enters, tap enchanted creature. It deals damage to you equal to its power.\nEnchanted creature doesn't untap during its controller's untap step.",
        "keywords":["Enchant"]
    })).unwrap();
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    let ability = card
        .abilities
        .iter()
        .find(|ability| {
            vizier_content_magic::attached_entry_power_damage_program::is_program(&ability.program)
        })
        .unwrap();
    assert!(ability.uses_attached_object);
    let trigger = ability.spec.trigger.as_ref().unwrap();
    assert_eq!(trigger.event, crate::TriggerEventKind::ZoneChange);
    assert_eq!(trigger.subject, crate::TriggerSubject::Source);
    assert_eq!(trigger.to_zone, Some(crate::AbilityZone::Battlefield));
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn entry_attachment_tap_requires_matching_damage() {
    use super::super::bindings::{Bindings, Extent, Resolution};
    let program: ir::Program = serde_json::from_value(serde_json::json!({"instructions":[
        {"kind":"Effect","args":{"result":u32::MAX,"operation":{"kind":"SetTapped","args":{
            "objects":{"kind":"One","args":{"kind":"AttachedToCurrentOrLastKnown","args":{"kind":"Source"}}},"tapped":true}}}},
        {"kind":"Effect","args":{"result":u32::MAX-1,"operation":{"kind":"DealDamage","args":{
            "source":{"kind":"AttachedToCurrentOrLastKnown","args":{"kind":"Source"}},
            "recipients":{"kind":"Players","args":{"kind":"One","args":{"kind":"AbilityController"}}},
            "amount":{"kind":"ObjectProperty","args":{"object":{"kind":"Source"},"property":"Power","information":"CurrentOrLastKnown"}},
            "rider":null,"additional":[],"preventable":true}}}}
    ]})).unwrap();
    let mut scope = Scope {
        resolution: Resolution::Triggered,
        extent: Extent::Whole,
        source_entry: true,
        bindings: Bindings::with_source(),
        ..Scope::default()
    };
    assert!(
        super::super::body::lower_program(&mut Lowering::default(), &mut scope, &program).is_err()
    );
}

#[test]
fn entry_attachment_tap_preserves_following_scry() {
    let mut source = super::super::tests::probe_source(
        "Enchantment — Aura",
        "Enchant creature\nWhen this Aura enters, if you control a token, tap enchanted creature, then scry 2.\nEnchanted creature doesn't untap during its controller's untap step.",
    );
    source.keywords = vec!["Enchant".into(), "Scry".into()];
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &crate::default_ruleset().unwrap());
    assert_eq!(path, crate::oracle_node::CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    let trigger = card
        .abilities
        .iter()
        .find(|a| a.spec.trigger.is_some())
        .unwrap();
    assert!(trigger.program.operations.iter().any(|op| matches!(
        op,
        vizier_rules::Operation::ProposeEvent {
            kind: vizier_rules::ProposalKind::TapState,
            ..
        }
    )));
    assert!(
        !vizier_content_magic::attached_entry_power_damage_program::is_program(&trigger.program)
    );
}
