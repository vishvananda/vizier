use crate::{
    ReminderPolicy, RulesTextRenderer, compile_cardpack_artifact, compile_json_line,
    default_ruleset, draft_evidence, load_cardpack,
};

pub(crate) fn evidence_cost_composes_and_round_trips_without_becoming_a_resolution_payment() {
    for (minimum, prefix) in [(1, ""), (4, "{3}{G}, {T}, "), (15, "{1}{W}, "), (65535, "")] {
        let text = format!("{prefix}Collect evidence {minimum}: You gain 2 life.");
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-000000005980",
            "name": "Generic Evidence Activator", "layout": "normal", "type_line": "Creature",
            "power": "1", "toughness": "3", "oracle_text": text, "keywords": ["Collect evidence"]
        })
        .to_string();
        let card = compile_json_line(&source, &default_ruleset().unwrap()).unwrap();
        let evidence = draft_evidence(&[card]).unwrap();
        let bytes = compile_cardpack_artifact(&source, &evidence).unwrap();
        let pack = load_cardpack(&bytes).unwrap();
        assert_eq!(crate::encode_cardpack(&pack).unwrap(), bytes);
        let ability = &pack.catalog.abilities[0];
        assert_eq!(
            ability.additional_costs,
            vec![
                vizier_content_magic::AdditionalCostDefinition::CollectEvidence(
                    vizier_content_magic::EvidenceRequirement::Fixed(minimum)
                )
            ]
        );
        assert!(ability.resolution_payment.is_none());
        assert_eq!(
            ability.activation.as_ref().unwrap().taps_source,
            prefix.contains("{T}")
        );
        let report = RulesTextRenderer::new(&pack.catalog, ReminderPolicy::None)
            .render_card(pack.catalog.cards[0].id);
        assert!(report.is_complete(), "{:?}", report.errors);
        assert_eq!(report.plain_text(&pack.catalog).unwrap(), text);
    }
}

pub(crate) fn printed_characteristic_rewards_compile_from_generic_subjects() {
    for text in [
        "{3}{G}, {T}, Collect evidence 4: Target land you control becomes a 5/5 green Plant Boar creature with haste for as long as this creature remains tapped. It's still a land. Activate only as a sorcery.",
        "{1}{W}, Collect evidence 2: This creature becomes a Human Detective with base power and toughness 4/4 and gains vigilance.",
        "{2}{W}, Collect evidence 4: If this creature is a Detective, it becomes a legendary creature named Generic Named Creature, it has base power and toughness 5/5, and it gains \"Other creatures you control have indestructible.\"",
    ] {
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-000000005989",
            "name": "Generic Characteristic Collector", "layout": "normal", "type_line": "Creature — Human",
            "power": "2", "toughness": "3", "oracle_text": text, "keywords": ["Collect evidence"]
        }).to_string();
        let card = compile_json_line(&source, &default_ruleset().unwrap())
            .unwrap_or_else(|error| panic!("{text}: {error:?}"));
        let evidence = draft_evidence(&[card]).unwrap();
        let bytes = compile_cardpack_artifact(&source, &evidence).unwrap();
        let pack = load_cardpack(&bytes).unwrap();
        assert_eq!(crate::encode_cardpack(&pack).unwrap(), bytes);
        let report = RulesTextRenderer::new(&pack.catalog, ReminderPolicy::None)
            .render_card(pack.catalog.cards[0].id);
        assert!(report.is_complete(), "{:?}", report.errors);
        assert_eq!(report.plain_text(&pack.catalog).unwrap(), text);
    }
}
