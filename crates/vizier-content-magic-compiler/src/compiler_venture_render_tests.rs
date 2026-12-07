//! Venture text must retain restrictions and optional reminder policy across artifacts.

pub(crate) fn venture_timing_and_reminder_render_from_artifact() {
    let ruleset = crate::default_ruleset().unwrap();
    for oracle in [
        "{4}{U}: Venture into the dungeon. Activate only as a sorcery.",
        "{0}: Venture into the dungeon.",
        "Whenever this creature is dealt damage, venture into the dungeon.",
    ] {
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-000000000d25",
            "name": "Generic Venture Text Subject",
            "layout": "normal",
            "type_line": "Creature",
            "mana_cost": "{U}",
            "power": "0",
            "toughness": "4",
            "oracle_text": oracle,
        });
        let compiled = crate::compile_oracle_fixture(&source.to_string(), &ruleset).unwrap();
        let evidence = crate::draft_evidence(std::slice::from_ref(&compiled)).unwrap();
        let bytes = crate::compile_oracle_fixture_artifact(&source.to_string(), &evidence).unwrap();
        let loaded = crate::load_cardpack(&bytes).unwrap();
        assert_eq!(crate::encode_cardpack(&loaded).unwrap(), bytes);
        let card = loaded
            .catalog
            .cards
            .iter()
            .find(|card| card.oracle_id == "00000000-0000-4000-8000-000000000d25")
            .unwrap();
        for policy in [crate::ReminderPolicy::None, crate::ReminderPolicy::Standard] {
            let report =
                crate::RulesTextRenderer::new(&loaded.catalog, policy).render_card(card.id);
            assert!(report.is_complete(), "{:?}", report.errors);
            let text = report.plain_text(&loaded.catalog).unwrap();
            let expected = if policy == crate::ReminderPolicy::Standard {
                format!("{oracle} (Enter the first room or advance to the next room.)")
            } else {
                oracle.to_owned()
            };
            assert_eq!(text, expected);
        }
    }
}

pub(crate) fn assert_reusable_counter_and_venture_roundtrips() {
    crate::compiler::composed_targeted_counter::tests::repeated_targeted_counter_clauses_keep_independent_targets();
    venture_timing_and_reminder_render_from_artifact();
}
