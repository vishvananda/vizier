use super::*;

fn amount() -> ir::Expr {
    serde_json::from_value(serde_json::json!({"kind":"CountObjects","args":{
        "kind":"Zone","args":{"scope":{"Shared":"Battlefield"},"kind":"Permanent",
        "filter":{"kind":"AllOf","args":[
            {"kind":"AnyOf","args":[{"kind":"Subtype","args":"Aura"},{"kind":"Subtype","args":"Equipment"}]},
            {"kind":"Not","args":{"kind":"SameObject","args":{"kind":"GrantingObject"}}},
            {"kind":"AttachedTo","args":{"kind":"SameObject","args":{"kind":"Source"}}}
        ]}}}
    })).unwrap()
}

#[test]
fn attachment_count_operand_requires_both_types_and_granting_incarnation() {
    assert!(attachment_counter_amount(&amount()));
    let mut wrong = amount();
    if let ir::Expr::CountObjects(objects) = &mut wrong
        && let ir::ObjectSet::Zone {
            filter: ir::ObjectFilter::AllOf(parts),
            ..
        } = objects.as_mut()
    {
        parts.pop();
    }
    assert!(!attachment_counter_amount(&wrong));
    assert!(!attachment_counter_amount(&ir::Expr::Constant(1)));
}

#[test]
fn animal_friend_node_program_and_catalog_use_attachment_counter_action() {
    let source: crate::CardSource = serde_json::from_str(r#"{"oracle_id":"ae4249de-1b8c-4b15-8960-180557a15065","name":"Animal Friend","layout":"normal","mana_cost":"{1}{G}","type_line":"Enchantment — Aura","oracle_text":"Enchant creature\nEnchanted creature has \"Whenever this creature attacks, create a 1/1 green Squirrel creature token. Put a +1/+1 counter on that token for each Aura and Equipment attached to this creature other than Animal Friend.\"","keywords":["Enchant"]}"#).unwrap();
    let rules = crate::default_ruleset().unwrap();
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, compiled) = grammar.compile_with_path(&source, &rules);
    assert_eq!(path, super::super::CompilePath::Node, "{compiled:?}");
    let card = compiled.unwrap();
    let ability = card
        .abilities
        .iter()
        .find(|ability| {
            vizier_content_magic::attachment_counter_token::parameters(&ability.program).is_some()
        })
        .unwrap();
    assert_eq!(ability.spec.kind, crate::AbilityKind::Triggered);
    assert!(matches!(
        ability.program.operations.as_slice(),
        [
            vizier_rules::Operation::ApplyAction {
                kind: vizier_rules::ActionKind::CreateTokenWithAttachmentCounters,
                ..
            },
            vizier_rules::Operation::Return
        ]
    ));
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    assert_eq!(catalog.tokens.len(), 1);
    assert_eq!(
        catalog.registries.subtypes.id_for("Squirrel"),
        catalog.tokens[0].type_line.subtypes.first().copied()
    );
}

#[test]
fn attachment_counter_refuses_unbound_creation_receipt() {
    let placement: ir::CounterPlacement = serde_json::from_value(serde_json::json!({
        "amount": amount(), "kind":{"PowerToughness":[1,1]},
        "recipients":{"kind":"Objects","args":{"kind":"Created","args":4}}, "selection":null
    }))
    .unwrap();
    let mut scope = Scope {
        granting_object_available: true,
        attachment_token_receipt: Some(3),
        resolution: super::super::bindings::Resolution::Triggered,
        extent: Extent::Step,
        final_step: true,
        ..Scope::default()
    };
    assert!(put_counters(&mut Lowering::default(), &mut scope, &placement).is_err());
}
