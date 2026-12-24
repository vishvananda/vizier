use super::CompilePath;

fn source(
    id: &str,
    name: &str,
    type_line: &str,
    text: &str,
    keywords: &[&str],
) -> crate::CardSource {
    let mut json = serde_json::json!({
        "oracle_id":id, "name":name, "layout":"normal", "mana_cost":if type_line == "Instant" { "{3}{W}" } else { "{3}{R}{R}{R}" },
        "type_line":type_line, "oracle_text":text, "keywords":keywords
    });
    if type_line != "Instant" {
        json["power"] = "4".into();
        json["toughness"] = "4".into();
    }
    serde_json::from_value(json).unwrap()
}

#[test]
fn rampage_node_graph_matches_the_printed_keyword() {
    let card = source(
        "56ed6af3-8f85-4907-9364-eca71f21bb11",
        "Frost Giant",
        "Creature — Giant",
        "Rampage 2 (Whenever this creature becomes blocked, it gets +2/+2 until end of turn for each creature blocking it beyond the first.)",
        &["Rampage"],
    );
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, result) = grammar.compile_with_path(&card, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let compiled = result.unwrap();
    assert_eq!(compiled.abilities.len(), 2);
    assert!(
        compiled
            .abilities
            .iter()
            .all(|ability| ability.spec.effects.is_empty())
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&compiled)).unwrap();
    let catalog = crate::build_catalog(vec![compiled], &linked).unwrap();
    let grant = catalog
        .abilities
        .iter()
        .find(|ability| ability.kind == crate::AbilityKind::Static)
        .unwrap();
    let rampage = crate::decode_rampage_keyword(&catalog, grant).expect("typed rampage graph");
    assert_eq!(rampage.amount, 2);
    assert!(
        catalog
            .ability(rampage.granted_ability)
            .unwrap()
            .traits
            .contains(&crate::AbilityTrait::Rampage)
    );
    let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
        .render_card(catalog.cards[0].id);
    assert!(report.is_complete(), "{:?}", report.errors);
    assert_eq!(
        report.plain_text(&catalog).unwrap(),
        card.oracle_text.unwrap()
    );
}

#[test]
fn rampage_marker_is_specific_and_preserves_granted_rapid_fire() {
    let rules = crate::default_ruleset().unwrap();
    let nonkeyword = source(
        "00000000-0000-4000-8000-00000000c911",
        "Blocking Witness",
        "Creature — Giant",
        "Whenever this creature becomes blocked, it gets +1/+1 until end of turn for each creature blocking it beyond the first.",
        &[],
    );
    let rapid = source(
        "63c7248e-a7a2-4e32-b4d2-55dbc63e51e5",
        "Rapid Fire",
        "Instant",
        "Cast this spell only before blockers are declared.\nTarget creature gains first strike until end of turn. If it doesn't have rampage, that creature gains rampage 2 until end of turn. (Whenever the creature becomes blocked, it gets +2/+2 until end of turn for each creature blocking it beyond the first.)",
        &[],
    );
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    for (card, expected) in [(nonkeyword, false), (rapid, true)] {
        let (path, result) = grammar.compile_with_path(&card, &rules);
        assert_eq!(
            path,
            CompilePath::Node,
            "{}: {:?}",
            card.name,
            grammar.audit_nodes(&card)
        );
        let compiled = result.unwrap();
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&compiled)).unwrap();
        let catalog = crate::build_catalog(vec![compiled], &linked).unwrap();
        assert_eq!(
            catalog
                .abilities
                .iter()
                .any(|ability| ability.traits.contains(&crate::AbilityTrait::Rampage)),
            expected,
            "{}",
            card.name
        );
    }
}

#[test]
fn rampage_refuses_nonpositive_or_dynamic_amount() {
    use oracle_ir_grammar::model::ir;
    for amount in [
        ir::Expr::Constant(0),
        ir::Expr::Constant(-1),
        ir::Expr::AnnouncedX,
    ] {
        let ability = ir::Ability::Mechanic {
            mechanic: ir::Mechanic::Rampage,
            cost: None,
            amount: Some(amount),
            filter: None,
        };
        let ir::Ability::Mechanic {
            cost,
            amount,
            filter,
            ..
        } = &ability
        else {
            unreachable!()
        };
        let mut lowering = super::context::Lowering::default();
        lowering.source_creature = true;
        let parameters = super::mechanic::Parameters {
            cost: cost.as_ref(),
            amount: amount.as_ref(),
            filter: filter.as_ref(),
        };
        assert!(super::rampage::lower(&mut lowering, &ability, parameters).is_err());
    }
}
