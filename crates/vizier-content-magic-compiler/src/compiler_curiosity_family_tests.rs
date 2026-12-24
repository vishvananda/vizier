use crate::{ReminderPolicy, RulesTextRenderer, default_ruleset};

pub(crate) fn assigned_card_aura_oracles_compile_and_render() {
    let ruleset = default_ruleset().expect("default ruleset");
    for (oracle_id, name, mana_cost, oracle_text) in [
        (
            "22a23706-a5fe-46f3-b845-6f58d558c723",
            "Curious Obsession",
            "{U}",
            "Enchant creature\nEnchanted creature gets +1/+1 and has \"Whenever this creature deals combat damage to a player, you may draw a card.\"\nAt the beginning of your end step, if you didn't attack with a creature this turn, sacrifice this Aura.",
        ),
        (
            "223fa044-d387-4884-bf4e-75f1b61c6a46",
            "Curiosity",
            "{U}",
            "Enchant creature\nWhenever enchanted creature deals damage to an opponent, you may draw a card.",
        ),
        (
            "8d47b78b-11cc-4351-91d6-c891eb63dd98",
            "Keen Sense",
            "{G}",
            "Enchant creature\nWhenever enchanted creature deals damage to an opponent, you may draw a card.",
        ),
        (
            "25d35e3e-ece8-4c94-9dbc-d076a52fca0d",
            "Sixth Sense",
            "{G}",
            "Enchant creature\nEnchanted creature has \"Whenever this creature deals combat damage to a player, you may draw a card.\"",
        ),
    ] {
        let source = serde_json::json!({
            "oracle_id": oracle_id,
            "name": name,
            "layout": "normal",
            "mana_cost": mana_cost,
            "type_line": "Enchantment — Aura",
            "oracle_text": oracle_text,
            "keywords": ["Enchant"],
        })
        .to_string();
        let compiled = crate::compile_oracle_fixture(&source, &ruleset)
            .unwrap_or_else(|error| panic!("{name} did not compile: {error:#?}"));
        let evidence = crate::draft_evidence(std::slice::from_ref(&compiled)).unwrap();
        let artifact = crate::compile_oracle_fixture_artifact(&source, &evidence).unwrap();
        let loaded = crate::load_cardpack(&artifact).unwrap();
        assert_eq!(crate::encode_cardpack(&loaded).unwrap(), artifact);
        let catalog = loaded.catalog;
        let rendered =
            RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
        assert!(rendered.is_complete(), "{name}: {:?}", rendered.errors);
        assert_eq!(
            rendered.plain_text(&catalog).unwrap(),
            oracle_text,
            "{name}"
        );
        // A node-lowered ability prints its source text as its display;
        // only a decoded program can render the wrong controller.
        if !compiled
            .abilities
            .iter()
            .any(crate::catalog_builder::display::is_node_lowered)
        {
            assert_wrong_controller_does_not_render(&catalog);
        }
    }
}

fn assert_wrong_controller_does_not_render(catalog: &crate::DefinitionCatalog) {
    for ability in &catalog.abilities {
        let Some(program_id) = ability.programs.resolution else {
            continue;
        };
        let program = catalog.program(program_id).unwrap();
        if !program.operations.iter().any(|op| {
            matches!(
                op,
                vizier_rules::Operation::ApplyAction {
                    kind: vizier_rules::ActionKind::MayDrawCards,
                    ..
                }
            )
        }) {
            continue;
        }
        let mut changed = catalog.clone();
        let index = usize::try_from(program_id.index()).unwrap();
        changed.programs[index].captures.clear();
        changed.programs[index].operations.remove(0);
        let rendered =
            RulesTextRenderer::new(&changed, ReminderPolicy::None).render_card(changed.cards[0].id);
        assert!(
            !rendered.is_complete(),
            "uncaptured event player must not render as you"
        );
    }
}
