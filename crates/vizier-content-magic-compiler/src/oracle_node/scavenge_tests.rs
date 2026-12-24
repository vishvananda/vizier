//! Scavenge binds a graveyard activation to the source-power program.
use super::CompilePath;

fn source(name: &str, cost: &str, power: &str, text: &str) -> crate::CardSource {
    serde_json::from_value(serde_json::json!({
        "oracle_id":"00000000-0000-4000-8000-00000000f601", "name":name,
        "layout":"normal", "mana_cost":cost, "type_line":"Creature — Zombie",
        "power":power, "toughness":"1", "oracle_text":text, "keywords":["Scavenge"]
    }))
    .unwrap()
}

#[test]
fn scavenge_matches_the_typed_graveyard_activation_and_power_program() {
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    for (name, cost, power, text) in [
        ("Slitherhead", "{B/G}", "1", "Scavenge {0}"),
        ("Terrus Wurm", "{6}{B}", "5", "Scavenge {6}{B}"),
    ] {
        let card = source(name, cost, power, text);
        let (path, result) = compiler.compile_with_path(&card, &rules);
        assert_eq!(path, CompilePath::Node, "{name}: {result:?}");
        let node = result.unwrap();
        let matched = compiler.compile(&card, &rules).unwrap();
        assert_eq!(node.card.keywords, matched.card.keywords);
        assert_eq!(node.abilities.len(), matched.abilities.len());
        let actual = &node.abilities[0];
        let expected = &matched.abilities[0];
        assert_eq!(actual.program, expected.program);
        let mut left = actual.spec.clone();
        let mut right = expected.spec.clone();
        left.effects.clear();
        right.effects.clear();
        assert_eq!(left, right);
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&node)).unwrap();
        let catalog = crate::build_catalog(vec![node], &linked).unwrap();
        let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(report.is_complete(), "{name}: {:?}", report.errors);
        assert_eq!(report.plain_text(&catalog).unwrap(), text);
    }
}

#[test]
fn scavenge_refuses_nonmana_and_unproved_source_characteristics() {
    use oracle_ir_grammar::model::ir;
    let ability = |parts| ir::Ability::Mechanic {
        mechanic: ir::Mechanic::Scavenge,
        cost: Some(ir::Cost { parts }),
        amount: None,
        filter: None,
    };
    let accepts = |value| super::lower(0, &value, std::slice::from_ref(&value)).is_ok();
    assert!(accepts(ability(vec![ir::CostPart::Mana(vec![
        ir::ManaSymbol::Generic(0)
    ])])));
    assert!(!accepts(ability(vec![ir::CostPart::Life(
        ir::Expr::Constant(1)
    )])));
    assert!(!accepts(ability(vec![ir::CostPart::Mana(vec![
        ir::ManaSymbol::X
    ])])));
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    for (power, kind, text) in [
        ("*", "Creature", "Scavenge {1}"),
        ("1", "Artifact", "Scavenge {1}"),
        ("1", "Creature", "Scavenge {1}\n{T}: You gain 1 life."),
    ] {
        let mut card = source("Scavenge Probe", "{1}", power, text);
        card.type_line = Some(kind.to_owned());
        let (path, result) = compiler.compile_with_path(&card, &rules);
        assert!(result.is_err(), "{power}/{kind}/{text}: {path:?}");
    }
}

#[test]
fn graveyard_scavenge_grant_binds_the_recipient_mana_cost() {
    let card: crate::CardSource =
        serde_json::from_str(include_str!("../testdata/varolz-exact.jsonl")).unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, result) = compiler.compile_with_path(&card, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let node = result.unwrap();
    let grant = node
        .abilities
        .iter()
        .find(|ability| ability.intrinsic && ability.ordinal == 0)
        .unwrap();
    assert!(grant.program.operations.iter().any(|op| matches!(
        op,
        vizier_rules::Operation::EmitContribution {
            kind: vizier_rules::ContributionKind::GrantAbility,
            ..
        }
    )));
    let companion = node
        .abilities
        .iter()
        .find(|ability| {
            !ability.intrinsic
                && ability.spec.activation.as_ref().is_some_and(|activation| {
                    activation.dynamic_mana_cost
                        == Some(crate::ActivationManaCost::SourceObjectManaCost)
                })
        })
        .unwrap();
    let activation = companion.spec.activation.as_ref().unwrap();
    assert_eq!(
        activation.active_zones,
        Some(vec![crate::AbilityZone::Graveyard])
    );
    assert_eq!(activation.timing, crate::ActivationTiming::Sorcery);
    assert_eq!(
        activation.source_disposition,
        crate::ActivationSourceDisposition::Exile
    );
    assert_eq!(activation.mana_cost, None);
}

#[test]
fn graveyard_scavenge_rejects_other_zone_and_cost_reference() {
    use oracle_ir_grammar::model::ir;
    let original: serde_json::Value =
        serde_json::from_str(include_str!("../testdata/varolz-ability-ast.json")).unwrap();
    let ability: ir::Ability = serde_json::from_value(original.clone()).unwrap();
    assert!(super::lower(0, &ability, std::slice::from_ref(&ability)).is_ok());
    let mut wrong_zone = original.clone();
    wrong_zone["args"]["ability"]["args"]["affected"]["Objects"]["args"]["scope"]["Players"]["zone"] =
        "Hand".into();
    let wrong_zone: ir::Ability = serde_json::from_value(wrong_zone).unwrap();
    assert!(super::lower(0, &wrong_zone, std::slice::from_ref(&wrong_zone)).is_err());
    let mut wrong_cost = original.clone();
    wrong_cost["args"]["ability"]["args"]["changes"][0]["args"]["args"]["cost"]["parts"][0]["ManaCostOf"] =
        serde_json::json!({"kind":"AttachedTo", "args":{"kind":"Source"}});
    let wrong_cost: ir::Ability = serde_json::from_value(wrong_cost).unwrap();
    assert!(super::lower(0, &wrong_cost, std::slice::from_ref(&wrong_cost)).is_err());
}
