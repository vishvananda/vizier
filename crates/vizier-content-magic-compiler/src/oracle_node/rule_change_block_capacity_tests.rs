//! Typed source block capacity does not imply a temporary or selected rule.
use super::*;
use crate::oracle_node::CompilePath;

fn source(text: &str) -> crate::CardSource {
    serde_json::from_value(serde_json::json!({"oracle_id":"00000000-0000-4000-8000-00000000cb71","name":"Block Capacity Witness","layout":"normal","mana_cost":"{0}","type_line":"Creature — Bear","power":"2","toughness":"4","oracle_text":text})).unwrap()
}

#[test]
fn source_additional_capacity_uses_typed_restriction_without_bridge() {
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let text = "This creature can block an additional creature each combat.";
    let (path, card) = grammar.compile_with_path(&source(text), &rules);
    assert_eq!(path, CompilePath::Node, "{text}: {card:?}");
    let card = card.unwrap();
    assert!(card.abilities[0].spec.effects.is_empty());
    assert_eq!(
        vizier_content_magic::decode_static_restriction(&card.abilities[0].program),
        Ok(vizier_content_magic::StaticRestriction::AdditionalBlockCapacity { additional: 1 })
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    let ability = &catalog.abilities[0];
    assert!(ability.static_contributions.is_empty());
    assert_eq!(ability.programs.continuous.len(), 1);
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn typed_additional_count_above_one_uses_the_same_restriction() {
    let mut lowering = Lowering::default();
    let rule = ir::RuleChange::BlockCapacity(ir::BlockCapacity::Additional(ir::Expr::Constant(2)));
    let rule = lower(&mut lowering, &rule).unwrap();
    let mut emitter = Emitter::default();
    rule.emit(&mut emitter);
    let program = emitter.finish(ProgramKind::ContinuousContribution);
    assert_eq!(
        vizier_content_magic::decode_static_restriction(&program),
        Ok(vizier_content_magic::StaticRestriction::AdditionalBlockCapacity { additional: 2 })
    );
}

#[test]
fn capacity_refuses_invalid_amounts_and_temporary_use() {
    for capacity in [
        ir::BlockCapacity::Additional(ir::Expr::Constant(0)),
        ir::BlockCapacity::Additional(ir::Expr::Constant(-1)),
        ir::BlockCapacity::Additional(ir::Expr::Constant(i64::from(u16::MAX) + 1)),
        ir::BlockCapacity::Additional(ir::Expr::AnnouncedX),
    ] {
        let mut lowering = Lowering::default();
        assert!(lower(&mut lowering, &ir::RuleChange::BlockCapacity(capacity)).is_err());
    }
    let mut lowering = Lowering::default();
    let unlimited = ir::RuleChange::BlockCapacity(ir::BlockCapacity::Unlimited);
    assert!(temporary(&mut lowering, &unlimited).is_err());
    let mut lowering = Lowering::default();
    let rule = ir::RuleChange::BlockCapacity(ir::BlockCapacity::Additional(ir::Expr::Constant(1)));
    assert!(temporary(&mut lowering, &rule).is_err());
    assert_eq!(
        lowering.into_refusals()[0].capability,
        NodeCapability::Engine("this rule change for a duration")
    );
}

/// Each printed line adds one to the capacity (rule 509.1b), so the two
/// changes of one static node are two restrictions of the source.
#[test]
fn multiple_capacity_changes_in_one_static_node_add_up() {
    let text = "This creature can block an additional creature each combat.\nThis creature can block an additional creature each combat.";
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, card) = grammar.compile_with_path(&source(text), &rules);
    assert_eq!(path, CompilePath::Node, "{text}: {card:?}");
    let card = card.unwrap();
    let restrictions: Vec<_> = card
        .abilities
        .iter()
        .map(|ability| vizier_content_magic::decode_static_restriction(&ability.program))
        .collect();
    let one =
        Ok(vizier_content_magic::StaticRestriction::AdditionalBlockCapacity { additional: 1 });
    assert_eq!(restrictions, [one.clone(), one]);
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();

    // A counted change beside a fixed one refuses the whole node.
    let text = "This creature can block an additional creature each combat.\nThis creature can block an additional creature each combat for each Aura attached to it.";
    let audits = grammar.audit_nodes(&source(text)).unwrap();
    assert!(
        audits
            .iter()
            .flat_map(|audit| &audit.refusals)
            .any(|refusal| refusal.form == "RuleChange::BlockCapacity"
                && refusal.capability == NodeCapability::Engine("counted block capacity"))
    );
}

#[test]
fn selected_creatures_hold_capacity_as_their_own_contribution() {
    let text = "Other creatures you control can block an additional creature each combat.";
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, card) = grammar.compile_with_path(&source(text), &rules);
    assert_eq!(path, CompilePath::Node, "{text}: {card:?}");
    let card = card.unwrap();
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    let ability = &catalog.abilities[0];
    let [contribution] = ability.static_contributions.as_slice() else {
        panic!("{ability:?}");
    };
    assert_eq!(
        contribution.selector.object_relation,
        vizier_content_magic::StaticObjectRelation::OtherThanSource
    );
    assert_eq!(
        vizier_content_magic::decode_static_operations(
            catalog.program(contribution.program).unwrap()
        ),
        Ok(vec![
            vizier_content_magic::StaticOperation::AdditionalBlockCapacity { additional: 1 }
        ])
    );
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn kembas_legion_printed_counted_capacity_has_exact_restriction_program() {
    let source: crate::CardSource = serde_json::from_value(serde_json::json!({
        "id": "30731756-81a8-480b-938f-48c1d0cb95d7",
        "oracle_id": "338ad8c4-c89f-4e78-be28-7224fac0fd0f",
        "name": "Kemba's Legion", "layout": "normal", "mana_cost": "{5}{W}{W}",
        "type_line": "Creature — Cat Soldier", "power": "4", "toughness": "6",
        "oracle_text": "Vigilance\nThis creature can block an additional creature each combat for each Equipment attached to this creature.",
        "keywords": ["Vigilance"], "set": "mbs", "collector_number": "9",
        "games": ["paper", "mtgo"]
    })).unwrap();
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, result) = grammar.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    assert!(
        card.card
            .keywords
            .iter()
            .any(|keyword| keyword == "Vigilance")
    );
    let abilities: Vec<_> = card
        .abilities
        .iter()
        .filter(|ability| {
            ability.program.operations.iter().any(|op| {
                matches!(
                    op,
                    Operation::EmitRestriction {
                        kind: RestrictionKind::BlockCapacityPerEquipment,
                        ..
                    }
                )
            })
        })
        .collect();
    let [ability] = abilities.as_slice() else {
        panic!("{abilities:?}")
    };
    assert!(ability.spec.effects.is_empty());
    assert_eq!(ability.program.kind, ProgramKind::ContinuousContribution);
    assert!(ability.program.parameters.is_empty());
    assert!(ability.program.captures.is_empty());
    assert_eq!(
        ability.program.operations,
        vec![
            Operation::EmitRestriction {
                kind: RestrictionKind::BlockCapacityPerEquipment,
                inputs: vec![]
            },
            Operation::Return,
        ]
    );
    assert_eq!(
        vizier_content_magic::decode_static_restriction(&ability.program),
        Ok(vizier_content_magic::StaticRestriction::BlockCapacityPerEquipment)
    );
    let mut malformed = ability.program.clone();
    if let Operation::EmitRestriction { inputs, .. } = &mut malformed.operations[0] {
        inputs.push(vizier_rules::Register::new(0, vizier_rules::ValueType::Int));
    } else {
        panic!("missing restriction");
    }
    assert!(vizier_content_magic::decode_static_restriction(&malformed).is_err());
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

// Mutate the attachment operands independently of the printed compilation.
fn counted_attachments(
    filter: &serde_json::Value,
    scope: &serde_json::Value,
    kind: &str,
) -> ir::RuleChange {
    let count: ir::Expr = serde_json::from_value(serde_json::json!({
        "kind": "CountObjects", "args": {
            "kind": "Zone", "args": { "scope": scope, "kind": kind, "filter": filter }
        }
    }))
    .unwrap();
    ir::RuleChange::BlockCapacity(ir::BlockCapacity::Additional(count))
}

#[test]
fn counted_capacity_refuses_changed_attachment_operands() {
    let equipment = serde_json::json!({"kind":"Subtype", "args":"Equipment"});
    let aura = serde_json::json!({"kind":"Subtype", "args":"Aura"});
    let source = serde_json::json!({"kind":"AttachedTo", "args":{
        "kind":"SameObject", "args":{"kind":"Source"}
    }});
    let affected = serde_json::json!({"kind":"AttachedTo", "args":{
        "kind":"SameObject", "args":{"kind":"Affected"}
    }});
    let controlled = serde_json::json!({"kind":"ControlledBy", "args":{
        "kind":"One", "args":{"kind":"AbilityController"}
    }});
    let all = |parts: Vec<serde_json::Value>| serde_json::json!({"kind":"AllOf", "args":parts});
    let battlefield = serde_json::json!({"Shared":"Battlefield"});
    let valid = counted_attachments(
        &all(vec![equipment.clone(), source.clone()]),
        &battlefield,
        "Permanent",
    );
    assert!(block_capacity_per_equipment(&valid));
    // The general reader has no proof that the printed source is the subject.
    assert!(lower(&mut Lowering::default(), &valid).is_err());
    assert!(temporary(&mut Lowering::default(), &valid).is_err());
    for invalid in [
        counted_attachments(&all(vec![aura, source.clone()]), &battlefield, "Permanent"),
        counted_attachments(
            &all(vec![equipment.clone(), affected]),
            &battlefield,
            "Permanent",
        ),
        counted_attachments(
            &all(vec![equipment.clone(), source.clone(), controlled]),
            &battlefield,
            "Permanent",
        ),
        counted_attachments(&all(vec![equipment.clone()]), &battlefield, "Permanent"),
        counted_attachments(
            &all(vec![equipment.clone(), source.clone()]),
            &battlefield,
            "Card",
        ),
        counted_attachments(
            &all(vec![equipment, source]),
            &serde_json::json!({"Shared":"Graveyard"}),
            "Permanent",
        ),
    ] {
        let mut lowering = Lowering::default();
        assert!(!block_capacity_per_equipment(&invalid), "{invalid:?}");
        assert!(lower(&mut lowering, &invalid).is_err(), "{invalid:?}");
        assert!(
            lowering
                .into_refusals()
                .iter()
                .any(|refusal| refusal.form == "RuleChange::BlockCapacity"
                    && refusal.capability == NodeCapability::Engine("counted block capacity")),
            "{invalid:?}"
        );
    }
}
