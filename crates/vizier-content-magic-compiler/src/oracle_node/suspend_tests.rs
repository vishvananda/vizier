//! Suspend declares a face cost and an exile upkeep trigger.
use super::CompilePath;

fn source(name: &str, kind: &str, text: &str) -> crate::CardSource {
    serde_json::from_value(serde_json::json!({
        "oracle_id":"00000000-0000-4000-8000-00000000f301", "name":name,
        "layout":"normal", "mana_cost":"{4}{G}{G}", "type_line":kind,
        "oracle_text":text, "keywords":["Suspend"],
        "power":kind.contains("Creature").then_some("5"), "toughness":kind.contains("Creature").then_some("5")
    })).unwrap()
}

#[test]
fn suspend_renders_face_and_upkeep_program() {
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    for (name, kind, text, counters, color) in [
        (
            "Durkwood Baloth",
            "Creature — Beast",
            "Suspend 5—{G}",
            5,
            crate::ManaKind::Green,
        ),
        (
            "Rift Bolt",
            "Sorcery",
            "Suspend 1—{R}\nRift Bolt deals 3 damage to any target.",
            1,
            crate::ManaKind::Red,
        ),
    ] {
        let card = source(name, kind, text);
        let (path, result) = compiler.compile_with_path(&card, &rules);
        assert_eq!(path, CompilePath::Node, "{name}: {result:?}");
        let node = result.unwrap();
        let suspend = node.card.faces[0].suspend.as_ref().unwrap();
        assert_eq!(suspend.time_counters, counters, "{name}");
        assert_eq!(
            suspend.mana_cost.symbols,
            [crate::ManaSymbol::Kind(color)],
            "{name}"
        );
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&node)).unwrap();
        let catalog = crate::build_catalog(vec![node], &linked).unwrap();
        let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(rendered.is_complete(), "{:?}", rendered.errors);
        assert_eq!(rendered.plain_text(&catalog).unwrap(), text);
    }
}

#[test]
fn suspend_refuses_zero_and_nonmana_costs() {
    use oracle_ir_grammar::model::ir;
    let ability = |count, cost| ir::Ability::Mechanic {
        mechanic: ir::Mechanic::Suspend,
        cost: Some(cost),
        amount: Some(ir::Expr::Constant(count)),
        filter: None,
    };
    let valid = ir::Cost {
        parts: vec![ir::CostPart::Mana(vec![ir::ManaSymbol::Generic(1)])],
    };
    let accepts = |value| super::lower(0, &value, std::slice::from_ref(&value)).is_ok();
    assert!(accepts(ability(1, valid.clone())));
    assert!(!accepts(ability(0, valid.clone())));
    let mut mixed = valid;
    mixed.parts.push(ir::CostPart::Life(ir::Expr::Constant(1)));
    assert!(!accepts(ability(1, mixed)));
}
