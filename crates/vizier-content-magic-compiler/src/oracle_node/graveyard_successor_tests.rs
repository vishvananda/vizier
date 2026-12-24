use super::tests::probe_source;

#[test]
fn owned_creature_death_returns_the_captured_incarnation() {
    use vizier_rules::{Operation, QueryKind, ValueType};
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let source = probe_source(
        "Enchantment",
        "Play with your hand revealed.\nIf you would draw a card, reveal the top card of your library instead. If it's a creature card, put it into your graveyard. Otherwise, draw a card.\nWhenever a creature is put into your graveyard from the battlefield, return it to your hand.",
    );
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, super::CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    let ability = card.abilities.last().unwrap();
    assert_eq!(
        ability.trigger_captures.as_deref(),
        Some([crate::TriggerCapture::ZoneChangeSuccessor].as_slice())
    );
    assert_eq!(
        ability
            .program
            .parameters
            .iter()
            .map(|p| p.value_type)
            .collect::<Vec<_>>(),
        [ValueType::Object, ValueType::Player]
    );
    assert!(ability.program.operations.iter().any(|op| matches!(
        op,
        Operation::Query {
            kind: QueryKind::ObjectInRegion,
            ..
        }
    )));
    assert!(
        ability
            .program
            .operations
            .iter()
            .any(|op| matches!(op, Operation::If { .. }))
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn attached_permanent_zone_successors_compile_with_distinct_captures() {
    use vizier_rules::{Operation, ProposalKind, QueryKind, RegionKind, ValueType};
    let source: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id":"b15c6203-6311-44eb-916d-a4c271960c74",
        "name":"Kaya's Ghostform", "layout":"normal", "mana_cost":"{B}",
        "type_line":"Enchantment — Aura", "keywords":["Enchant"],
        "oracle_text":"Enchant creature or planeswalker you control\nWhen enchanted permanent dies or is put into exile, return that card to the battlefield under your control."
    })).unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, result) = crate::OracleGrammarCompiler::shared()
        .unwrap()
        .compile_with_path(&source, &rules);
    assert_eq!(path, super::CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    for (zone, region) in [
        (crate::AbilityZone::Graveyard, RegionKind::Graveyard),
        (crate::AbilityZone::Exile, RegionKind::Exile),
    ] {
        let ability = catalog
            .abilities
            .iter()
            .find(|ability| {
                ability.trigger.as_ref().is_some_and(|trigger| {
                    trigger.subject == crate::TriggerSubject::AttachedObject
                        && trigger.to_zone == Some(zone)
                })
            })
            .expect("zone trigger");
        let trigger = ability.trigger.as_ref().unwrap();
        assert_eq!(
            trigger.captures,
            [crate::TriggerCapture::ZoneChangeSuccessor]
        );
        let program = catalog
            .program(ability.programs.resolution.unwrap())
            .unwrap();
        assert_eq!(
            program
                .parameters
                .iter()
                .map(|p| p.value_type)
                .collect::<Vec<_>>(),
            [ValueType::Object, ValueType::Player]
        );
        assert!(program.operations.iter().any(|op| matches!(op,
            Operation::ResolveRegion { kind, .. } if *kind == region)));
        assert!(program.operations.iter().any(|op| matches!(
            op,
            Operation::Query {
                kind: QueryKind::ObjectInRegion,
                ..
            }
        )));
        assert!(program.operations.iter().any(|op| matches!(op,
            Operation::If { then_operations, .. } if then_operations.iter().any(|nested| matches!(nested,
                Operation::ProposeEvent { kind: ProposalKind::ZoneMove, .. }))
        )));
    }
}
