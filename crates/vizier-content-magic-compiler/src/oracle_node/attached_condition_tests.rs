//! Conditional Aura modifiers follow the attached permanent (rule 604.1).
use super::CompilePath;

#[test]
fn equipment_host_intervening_condition_and_destruction_compile_normally() {
    use vizier_rules::{ActionKind, Operation, QueryKind, SelectorKind};
    let source: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id":"d14d9f44-9cff-4a11-be86-0cea5fe9b551", "name":"Artificer's Hex",
        "layout":"normal", "mana_cost":"{B}", "type_line":"Enchantment — Aura",
        "keywords":["Enchant"],
        "oracle_text":"Enchant Equipment\nAt the beginning of your upkeep, if enchanted Equipment is attached to a creature, destroy that creature."
    })).unwrap();
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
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
                    Operation::ApplyAction {
                        kind: ActionKind::DestroyObjects,
                        ..
                    }
                )
            })
        })
        .expect("related host destruction");
    assert!(ability.program.operations.iter().any(|op| matches!(
        op,
        Operation::Query {
            kind: QueryKind::TargetObject,
            ..
        }
    )));
    assert!(ability.program.operations.iter().any(|op| matches!(
        op,
        Operation::Select {
            selector: SelectorKind::RelatedObjectsOfObject,
            ..
        }
    )));
    let trigger = ability.spec.trigger.as_ref().unwrap();
    assert_eq!(trigger.subject, crate::TriggerSubject::AttachedObject);
    assert_eq!(
        trigger.intervening_condition,
        Some(
            crate::TriggerConditionSpec::AttachedObjectHasRelatedPermanent {
                relation: crate::ObjectRelationKind::Attachment,
                permanent_type: crate::PermanentType::Creature,
            }
        )
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn nested_attachment_requires_source_binding() {
    use super::bindings::{Bindings, Extent, Resolution, Scope};
    use super::context::Lowering;
    use oracle_ir_grammar::model::ir;
    let objects: ir::ObjectSet = serde_json::from_value(serde_json::json!({
        "kind":"One","args":{"kind":"AttachedTo","args":{
            "kind":"AttachedToCurrentOrLastKnown","args":{"kind":"Source"}
        }}
    }))
    .unwrap();
    assert!(
        super::objects::lower_objects(&mut Lowering::default(), &mut Scope::default(), &objects)
            .is_err()
    );
    let mut scope = Scope {
        bindings: Bindings::with_source(),
        resolution: Resolution::Triggered,
        extent: Extent::Whole,
        ..Scope::default()
    };
    assert!(super::objects::lower_objects(&mut Lowering::default(), &mut scope, &objects).is_ok());
}

#[test]
fn attached_color_and_type_conditions_admit_catalog() {
    for (name, text) in [
        (
            "Edge of the Divinity",
            "Enchant creature\nAs long as enchanted creature is white, it gets +1/+2.\nAs long as enchanted creature is black, it gets +2/+1.",
        ),
        (
            "Runes of the Deus",
            "Enchant creature\nAs long as enchanted creature is red, it gets +1/+1 and has double strike.\nAs long as enchanted creature is green, it gets +1/+1 and has trample.",
        ),
        (
            "Type Probe",
            "Enchant creature\nAs long as enchanted creature is an artifact, it gets +2/+1.",
        ),
    ] {
        let source: crate::CardSource = serde_json::from_value(serde_json::json!({
            "oracle_id":"00000000-0000-4000-8000-00000000f879", "name":name,
            "layout":"normal", "mana_cost":"{1}", "type_line":"Enchantment — Aura",
            "oracle_text":text,
        }))
        .unwrap();
        let ruleset = crate::default_ruleset().unwrap();
        let compiler = crate::OracleGrammarCompiler::shared().unwrap();
        let (path, result) = compiler.compile_with_path(&source, &ruleset);
        assert_eq!(path, CompilePath::Node, "{name}");
        let node = result.unwrap();
        let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&node)).unwrap();
        let catalog = crate::build_catalog(vec![node], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }
}

#[test]
fn attached_attacker_counter_threshold_normal_path() {
    use super::CompilePath;
    let source: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id":"00000000-0000-4000-8000-00000000f202", "name":"Aura Probe",
        "layout":"normal", "mana_cost":"{1}{U}", "type_line":"Enchantment — Aura", "keywords":["Enchant"],
        "oracle_text":"Enchant creature\nWhenever enchanted creature attacks, put a +1/+1 counter on it. Then if it has three or more +1/+1 counters on it, sacrifice this Aura.\nWhen you sacrifice this Aura, draw two cards."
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
            vizier_content_magic::attached_counter_threshold::decode(&ability.program) == Some(3)
        })
        .expect("attached attack counter program");
    let trigger = ability.spec.trigger.as_ref().unwrap();
    assert_eq!(trigger.event, crate::TriggerEventKind::AttackersDeclared);
    assert_eq!(trigger.subject, crate::TriggerSubject::AttachedObject);
    assert!(ability.uses_attached_object);
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn attached_attacker_counter_stage_requires_its_guard_and_sacrifice() {
    use super::bindings::{Extent, Resolution, Scope};
    use oracle_ir_grammar::model::ir;
    let placement: ir::Instruction = serde_json::from_value(serde_json::json!({
      "kind":"Effect", "args":{"result":4_294_967_295_u32,"operation":{"kind":"PutCounters","args":{"placements":[{
        "recipients":{"kind":"Objects","args":{"kind":"One","args":{"kind":"EventSubject"}}},
        "kind":{"PowerToughness":[1,1]},"amount":{"kind":"Constant","args":1},"selection":null
      }]}}}
    })).unwrap();
    let program = ir::Program {
        instructions: vec![placement.clone(), placement],
    };
    let mut scope = Scope {
        resolution: Resolution::Triggered,
        extent: Extent::Whole,
        subject_role: super::event_subject::Role::AttachedAttacker,
        ..Scope::default()
    };
    assert!(
        super::body::lower_program(
            &mut super::context::Lowering::default(),
            &mut scope,
            &program
        )
        .is_err()
    );
}

#[test]
fn attached_counter_operands_bind_one_attacker_and_source() {
    use super::bindings::{Extent, Resolution, Scope};
    use oracle_ir_grammar::model::ir;
    use vizier_rules::ProgramKind;

    let program: ir::Program = serde_json::from_value(serde_json::json!({"instructions":[
        {"kind":"Effect","args":{"result":4_294_967_295_u32,"operation":{"kind":"PutCounters","args":{"placements":[{
            "amount":{"kind":"Constant","args":1},"kind":{"PowerToughness":[1,1]},
            "recipients":{"kind":"Objects","args":{"kind":"One","args":{"kind":"EventSubject"}}},"selection":null
        }]}}}},
        {"kind":"If","args":{"condition":{"kind":"ObjectMatches","args":{
            "object":{"kind":"EventSubject"},"filter":{"kind":"Counters","args":{
                "comparison":"GreaterOrEqual","kind":{"PowerToughness":[1,1]},"value":{"kind":"Constant","args":3}
            }}
        }},"otherwise":{"instructions":[]},"then":{"instructions":[
            {"kind":"Effect","args":{"result":4_294_967_294_u32,"operation":{"kind":"Sacrifice","args":{
                "choose":null,"objects":{"kind":"One","args":{"kind":"Source"}},
                "players":{"kind":"One","args":{"kind":"AbilityController"}}
            }}}}
        ]}}}
    ]})).unwrap();
    let scope = || Scope {
        resolution: Resolution::Triggered,
        extent: Extent::Whole,
        subject_role: super::event_subject::Role::AttachedAttacker,
        ..Scope::default()
    };
    let mut supported = scope();
    super::body::lower_program(
        &mut super::context::Lowering::default(),
        &mut supported,
        &program,
    )
    .unwrap();
    let decoded = supported.emitter.finish(ProgramKind::TriggerResolution);
    assert_eq!(
        vizier_content_magic::attached_counter_threshold::decode(&decoded),
        Some(3)
    );

    let mut wrong = program.clone();
    if let ir::Instruction::If {
        condition: ir::Condition::ObjectMatches { object, .. },
        ..
    } = &mut wrong.instructions[1]
    {
        *object = ir::ObjectRef::Source;
    }
    assert!(
        super::body::lower_program(
            &mut super::context::Lowering::default(),
            &mut scope(),
            &wrong
        )
        .is_err()
    );
    let mut wrong_event = scope();
    wrong_event.subject_role = super::event_subject::Role::Attacker;
    assert!(
        super::body::lower_program(
            &mut super::context::Lowering::default(),
            &mut wrong_event,
            &program
        )
        .is_err()
    );
}

#[test]
fn armament_conditional_grant_and_prevention_normal() {
    use crate::{
        EffectCondition, GrantedKeyword, PermanentType, StaticDamageCondition, StaticDamageOutcome,
        StaticDamageRecipient, StaticDamageSource, StaticObjectRelation, StaticRestriction,
    };
    use vizier_rules::{ContributionKind, Operation};
    let source: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id":"1a4d16eb-343e-41ca-9363-90dc79da4769", "name":"Armament of Nyx",
        "layout":"normal", "mana_cost":"{2}{W}", "type_line":"Enchantment — Aura",
        "oracle_text":"Enchant creature\nEnchanted creature has double strike as long as it's an enchantment. Otherwise, prevent all damage that would be dealt by enchanted creature. (A creature with double strike deals both first-strike and regular combat damage.)",
        "keywords":["Enchant"]
    })).unwrap();
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    assert!(card.abilities.iter().any(|ability| {
        ability.static_condition
            == Some(EffectCondition::AttachedObjectHasPermanentType(
                PermanentType::Enchantment,
            ))
            && ability.static_selector.as_ref().is_some_and(|selector| {
                selector.object_relation == StaticObjectRelation::AttachedToSource
            })
            && ability.keywords.contains(&GrantedKeyword::DoubleStrike)
            && ability.program.operations.iter().any(|op| {
                matches!(
                    op,
                    Operation::EmitContribution {
                        kind: ContributionKind::GrantKeyword,
                        ..
                    }
                )
            })
    }));
    assert!(
        card.abilities
            .iter()
            .any(|ability| crate::decode_static_restriction(&ability.program)
                == Ok(StaticRestriction::DamageInterception {
                    source: StaticDamageSource::AttachedObject,
                    recipient: StaticDamageRecipient::All,
                    condition: StaticDamageCondition::AttachedObjectNotEnchantment,
                    outcome: StaticDamageOutcome::Prevent,
                }))
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn inverse_attached_damage_guard_rejects_other_conditions_and_sources() {
    use oracle_ir_grammar::model::ir;
    let base = serde_json::json!({"kind":"Conditional","args":{
        "condition":{"kind":"ObjectMatches","args":{"object":{"kind":"AttachedTo","args":{"kind":"Source"}},"filter":{"kind":"CardType","args":"Enchantment"}}},
        "then":[{"kind":"Static","args":{"kind":"Ordinary","affected":{"Objects":{"kind":"One","args":{"kind":"AttachedTo","args":{"kind":"Source"}}}},"changes":[{"kind":"GrantKeyword","args":{"kind":"DoubleStrike"}}]}}],
        "otherwise":[{"kind":"Replacement","args":{"active":"Battlefield","event":{"Damage":{"grouping":"SourceRecipient","kind":"Any","recipients":"Any","source_kind":"Permanent","sources":{"kind":"SameObject","args":{"kind":"AttachedTo","args":{"kind":"Source"}}},"subject":"Recipient"}},"body":{"instructions":[{"kind":"Effect","args":{"result":u32::MAX,"operation":{"kind":"ModifyEvent","args":{"change":{"PreventDamage":"All"}}}}}]}}}]
    }});
    // The enchantment condition has a native inverse damage guard. Another
    // permanent type guards the "Otherwise" ability with the negated
    // condition (rules 604.1 and 611.3a). So does the prevention of damage
    // from the Aura itself, which the damage rule holds. No rule names the
    // object of an event as the source.
    for (edit, guard_program) in [
        (0, Some(false)),
        (1, Some(true)),
        (2, Some(true)),
        (3, None),
    ] {
        let mut node = base.clone();
        if edit == 1 {
            node["args"]["condition"]["args"]["filter"]["args"] = "Artifact".into();
        }
        if edit == 2 || edit == 3 {
            let source = if edit == 2 { "Source" } else { "EventSubject" };
            node["args"]["otherwise"][0]["args"]["event"]["Damage"]["sources"]["args"] =
                serde_json::json!({"kind":source});
        }
        let ability: ir::Ability = serde_json::from_value(node).unwrap();
        let mut lowering = super::context::Lowering::default();
        lowering.host = Some(super::context::Host::Typed(crate::PermanentType::Creature));
        let lowered = super::frame::lower_ability(&mut lowering, &ability).ok();
        let guarded = lowered.as_ref().map(|node| match node {
            super::frame::NodeAbility::Group(group) => {
                group.parts.iter().any(|part| part.condition.is_some())
            }
            super::frame::NodeAbility::Spell(_)
            | super::frame::NodeAbility::Activated(_)
            | super::frame::NodeAbility::Triggered(_)
            | super::frame::NodeAbility::Keyword(_)
            | super::frame::NodeAbility::Prototype
            | super::frame::NodeAbility::DeckRule(_)
            | super::frame::NodeAbility::Enchant(_)
            | super::frame::NodeAbility::Static(_)
            | super::frame::NodeAbility::Replacement(_) => false,
        });
        assert_eq!(guarded, guard_program, "edit {edit}");
        if edit != 2 {
            continue;
        }
        let Some(super::frame::NodeAbility::Group(group)) = lowered else {
            panic!("edit {edit}: a group");
        };
        let rule = group
            .parts
            .iter()
            .filter(|part| part.condition.is_some())
            .find_map(|part| {
                let super::frame::NodeAbility::Static(node) = &part.ability else {
                    return None;
                };
                match crate::decode_static_restriction(&node.program) {
                    Ok(crate::StaticRestriction::DamageRule(rule)) => Some(rule),
                    _ => None,
                }
            })
            .expect("a guarded damage rule");
        assert_eq!(rule.change, vizier_rules::DamageChange::PreventAll);
        let [event] = rule.events.as_slice() else {
            panic!("one event: {rule:?}");
        };
        let vizier_rules::DamageParty::Described { inputs, .. } = &event.source else {
            panic!("a described source: {rule:?}");
        };
        assert_eq!(inputs, &[vizier_content_magic::DamageRuleInput::Source]);
    }
}

#[test]
fn attached_counter_power_damage_normal_compilation() {
    use vizier_rules::{ActionKind, Operation, ProposalKind, QueryKind};
    let source = super::tests::probe_source(
        "Enchantment — Aura",
        "Enchant non-Wall creature\nEnchanted creature gets +1/+0.\nAt the beginning of your upkeep, put a +1/+0 counter on enchanted creature. If that creature has three or more +1/+0 counters on it, it deals damage equal to its power to its controller, then destroy that creature and it can't be regenerated.",
    );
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
            ability.program
                == vizier_content_magic::attached_counter_power_damage_destroy_program(
                    crate::CounterKind::PlusOnePlusZero,
                    1,
                    3,
                )
        })
        .unwrap();
    let trigger = ability.spec.trigger.as_ref().unwrap();
    assert_eq!(trigger.step, Some(crate::TriggerStep::Upkeep));
    assert_eq!(trigger.subject, crate::TriggerSubject::AttachedObject);
    assert_eq!(
        trigger.controller_scope,
        crate::TriggerControllerScope::SourceController
    );
    assert!(ability.uses_attached_object);
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    let executable = catalog
        .abilities
        .iter()
        .filter_map(|ability| ability.programs.resolution)
        .filter_map(|id| catalog.program(id))
        .find(|program| {
            **program
                == vizier_content_magic::attached_counter_power_damage_destroy_program(
                    crate::CounterKind::PlusOnePlusZero,
                    1,
                    3,
                )
        })
        .unwrap();
    assert!(executable.operations.iter().any(|op| matches!(
        op,
        Operation::Query {
            kind: QueryKind::ObjectReferenceCounterCount,
            ..
        }
    )));
    assert!(executable.operations.iter().any(|op| matches!(op, Operation::If { then_operations, .. } if
        then_operations.iter().any(|op| matches!(op, Operation::ProposeEvent { kind: ProposalKind::Damage, .. })) &&
        then_operations.iter().any(|op| matches!(op, Operation::ApplyAction { kind: ActionKind::DestroyObject, .. })) )));
}

#[test]
fn attached_counter_power_damage_refuses_different_operand() {
    use super::bindings::{Bindings, Extent, Resolution, Scope};
    use oracle_ir_grammar::model::ir;
    let program: ir::Program = serde_json::from_value(serde_json::json!({"instructions":[
        {"kind":"Effect","args":{"result":4_294_967_295_u32,"operation":{"kind":"PutCounters","args":{"placements":[{"amount":{"kind":"Constant","args":1},"kind":{"PowerToughness":[1,0]},"recipients":{"kind":"Objects","args":{"kind":"One","args":{"kind":"AttachedToCurrentOrLastKnown","args":{"kind":"Source"}}}},"selection":null}]}}}},
        {"kind":"If","args":{"condition":{"kind":"ObjectMatches","args":{"object":{"kind":"AttachedToCurrentOrLastKnown","args":{"kind":"Source"}},"filter":{"kind":"Counters","args":{"comparison":"GreaterOrEqual","kind":{"PowerToughness":[1,0]},"value":{"kind":"Constant","args":3}}}}},"otherwise":{"instructions":[]},"then":{"instructions":[
            {"kind":"Effect","args":{"result":4_294_967_294_u32,"operation":{"kind":"DealDamage","args":{"additional":[],"amount":{"kind":"ObjectProperty","args":{"information":"CurrentOrLastKnown","object":{"kind":"AttachedToCurrentOrLastKnown","args":{"kind":"Source"}},"property":"Power"}},"preventable":true,"recipients":{"kind":"Players","args":{"kind":"One","args":{"kind":"ControllerOf","args":{"kind":"Source"}}}},"rider":null,"source":{"kind":"AttachedToCurrentOrLastKnown","args":{"kind":"Source"}}}}}},
            {"kind":"Effect","args":{"result":4_294_967_293_u32,"operation":{"kind":"Destroy","args":{"objects":{"kind":"One","args":{"kind":"AttachedToCurrentOrLastKnown","args":{"kind":"Source"}}},"regeneration":false}}}}
        ]}}}
    ]})).unwrap();
    let mut lowering = super::context::Lowering::default();
    lowering.host = Some(super::context::Host::Typed(crate::PermanentType::Creature));
    let mut scope = Scope {
        resolution: Resolution::Triggered,
        extent: Extent::Whole,
        bindings: Bindings::with_source(),
        ..Scope::default()
    };
    assert!(super::body::lower_program(&mut lowering, &mut scope, &program).is_err());
}
