//! Source-entry investigation composes the shared entry trigger and Clue definition.

#[cfg(test)]
pub(crate) mod tests {
    pub(crate) fn assert_entry_investigate_contract() {
        entry_investigate_compiles_renders_and_roundtrips();
        combat_investigate_with_blue_hybrid_disguise_compiles_and_roundtrips();
    }

    fn combat_investigate_with_blue_hybrid_disguise_compiles_and_roundtrips() {
        let source = r#"{"oracle_id":"3ba223b7-743f-4f99-836e-869778fb2e99","name":"Undercover Crocodelf","layout":"normal","mana_cost":"{4}{G}{U}","type_line":"Creature — Elf Crocodile Detective","oracle_text":"Whenever this creature deals combat damage to a player, investigate. (Create a Clue token. It's an artifact with \"{2}, Sacrifice this token: Draw a card.\")\nDisguise {3}{G/U}{G/U} (You may cast this card face down for {3} as a 2/2 creature with ward {2}. Turn it face up any time for its disguise cost.)","power":"5","toughness":"5","colors":["G","U"],"color_identity":["G","U"],"keywords":["Investigate","Disguise"]}"#;
        let ruleset = crate::default_ruleset().expect("ruleset");
        let card = crate::compile_oracle_fixture(source, &ruleset).expect("exact Crocodelf");
        let trigger = card
            .abilities
            .iter()
            .find_map(|ability| ability.spec.trigger.as_ref())
            .expect("combat trigger");
        assert_eq!(trigger.event, crate::TriggerEventKind::Damage);
        assert_eq!(trigger.subject, crate::TriggerSubject::SourceCombatDamage);
        assert_eq!(
            trigger.object_filter,
            Some(crate::TargetSpecPredicate::Player)
        );
        assert_eq!(card.tokens.len(), 1);
        let evidence = crate::draft_evidence(&[card]).expect("evidence");
        let artifact = crate::compile_oracle_fixture_artifact(source, &evidence).expect("artifact");
        let pack = crate::load_cardpack(&artifact).expect("roundtrip");
        let report = crate::RulesTextRenderer::new(&pack.catalog, crate::ReminderPolicy::None)
            .render_card(pack.catalog.cards[0].id);
        assert!(report.is_complete(), "{:?}", report.errors);
        assert_eq!(
            report.plain_text(&pack.catalog).expect("text"),
            "Whenever this creature deals combat damage to a player, investigate.\nDisguise {3}{G/U}{G/U}"
        );
    }

    fn entry_investigate_compiles_renders_and_roundtrips() {
        let ruleset = crate::default_ruleset().expect("ruleset");
        let reminder = " (Create a Clue token. It's an artifact with \"{2}, Sacrifice this token: Draw a card.\")";
        for prefix in ["", "Flying\n"] {
            let text = format!("{prefix}When this creature enters, investigate.");
            let source = serde_json::json!({
                "oracle_id": "00000000-0000-4000-8000-000000000001",
                "name": "Generic Entry Investigator",
                "layout": "normal", "type_line": "Creature — Scout",
                "power": "2", "toughness": "3", "oracle_text": format!("{text}{reminder}"),
            })
            .to_string();
            let card = crate::compile_oracle_fixture(&source, &ruleset).expect("compiled entry");
            // A node-lowered ability prints its text without reminder text.
            let reminder = if card
                .abilities
                .iter()
                .all(crate::catalog_builder::display::is_node_lowered)
            {
                ""
            } else {
                reminder
            };
            assert_eq!(card.tokens.len(), 1);
            assert_eq!(card.tokens[0].abilities.len(), 1);
            let evidence = crate::draft_evidence(&[card]).expect("evidence");
            let bytes =
                crate::compile_oracle_fixture_artifact(&source, &evidence).expect("artifact");
            let pack = crate::load_cardpack(&bytes).expect("roundtrip");
            let report = crate::RulesTextRenderer::new(&pack.catalog, crate::ReminderPolicy::None)
                .render_card(pack.catalog.cards[0].id);
            assert!(report.is_complete(), "{:?}", report.errors);
            assert_eq!(
                report.plain_text(&pack.catalog).expect("text"),
                format!("{text}{reminder}")
            );
        }
    }
}
