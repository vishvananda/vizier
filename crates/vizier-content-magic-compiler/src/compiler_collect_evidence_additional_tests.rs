use crate::{
    ReminderPolicy, RulesTextRenderer, compile_cardpack_artifact, compile_json_line,
    default_ruleset, draft_evidence, load_cardpack,
};

pub(crate) fn additional_evidence_thresholds_round_trip_and_render_without_native_operations() {
    for (requirement, body) in [
        ("0", "Draw a card."),
        ("4", "Destroy target creature."),
        ("65535", "Draw a card."),
        (
            "X, where X is the total mana value of the permanents this spell targets",
            "Destroy up to one target artifact, up to one target creature, up to one target enchantment, and up to one target planeswalker.",
        ),
    ] {
        let text = format!(
            "As an additional cost to cast this spell, collect evidence {requirement}.\n{body}"
        );
        let source = serde_json::json!({
            "oracle_id":"00000000-0000-4000-8000-000000009759",
            "name":"Generic Mandatory Evidence Spell", "layout":"normal",
            "mana_cost":"{1}", "type_line":"Instant", "oracle_text":text, "keywords":[]
        })
        .to_string();
        let compiled = compile_json_line(&source, &default_ruleset().unwrap()).unwrap();
        let evidence = draft_evidence(&[compiled]).unwrap();
        let bytes = compile_cardpack_artifact(&source, &evidence).unwrap();
        let pack = load_cardpack(&bytes).unwrap();
        assert_eq!(crate::encode_cardpack(&pack).unwrap(), bytes);
        let costs = &pack.catalog.abilities[0].additional_costs;
        assert!(matches!(
            costs.as_slice(),
            [vizier_content_magic::AdditionalCostDefinition::CollectEvidence(_)]
        ));
        let report = RulesTextRenderer::new(&pack.catalog, ReminderPolicy::None)
            .render_card(pack.catalog.cards[0].id);
        assert!(report.is_complete(), "{:?}", report.errors);
        assert_eq!(report.plain_text(&pack.catalog).unwrap(), text);
    }
}
