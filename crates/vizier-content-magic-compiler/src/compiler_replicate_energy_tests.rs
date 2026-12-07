//! Nonmana replicate keeps its typed payment through the catalog and renderer.
pub(super) fn energy_costs_lower_render_and_roundtrip() {
    for count in [1, 3, 5] {
        let clause = format!("Replicate—Pay {}.", "{E}".repeat(count));
        let source = serde_json::json!({
            "oracle_id":"00000000-0000-4000-8000-000000099120",
            "name":"Generic Energy Replicate", "layout":"normal",
            "type_line":"Sorcery", "mana_cost":"{0}",
            "oracle_text":format!("{clause} (When you cast this spell, copy it for each time you paid its replicate cost. You may choose new targets for the copies.)\nDraw a card."),
            "keywords":["Replicate"]
        }).to_string();
        let card = crate::compile_json_line(&source, &crate::default_ruleset().unwrap()).unwrap();
        assert!(card.coverage.diagnostics.is_empty(), "{:?}", card.coverage);
        let evidence = crate::draft_evidence(std::slice::from_ref(&card)).unwrap();
        let bytes = crate::compile_cardpack_artifact(&source, &evidence).unwrap();
        let pack = crate::load_cardpack(&bytes).unwrap();
        assert_eq!(crate::encode_cardpack(&pack).unwrap(), bytes);
        assert!(pack.catalog.abilities.iter().any(|ability| {
            ability.trigger.as_ref().is_some_and(|trigger| {
                trigger.captures
                    == [crate::TriggerCapture::ReplicatePayments(
                        vizier_content_magic::ReplicateCost::Energy(u16::try_from(count).unwrap()),
                    )]
            })
        }));
        let report = crate::RulesTextRenderer::new(&pack.catalog, crate::ReminderPolicy::None)
            .render_card(pack.catalog.cards[0].id);
        assert!(report.is_complete(), "{:?}", report.errors);
        assert!(report.plain_text(&pack.catalog).unwrap().contains(&clause));
    }
}
