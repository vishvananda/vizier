use crate::{AbilitySpec, ActivationSourceDisposition, AdditionalCostSpec};
fn source(recipe: &str, cost: &str) -> String {
    serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000c167", "name": "Generic Vessel // Generic Bird", "layout": "transform", "keywords": ["Craft", "Transform", "Flying", "Vigilance", "Haste"],
        "card_faces": [
            {"name": "Generic Vessel", "mana_cost": "{3}", "type_line": "Artifact", "oracle_text": format!("Craft with {recipe} {cost}")},
            {"name": "Generic Bird", "type_line": "Artifact Creature — Bird", "oracle_text": "Flying, vigilance, haste\nGeneric Bird's power and toughness are each equal to the number of colors among the exiled cards used to craft it.\n{T}: For each color among the exiled cards used to craft this creature, add one mana of that color.", "power": "*", "toughness": "*"}
        ]
    }).to_string()
}

pub(crate) fn recipes_compile_render_and_artifact_round_trip() {
    for recipe in [
        "one or more",
        "artifact",
        "creature",
        "two artifacts",
        "three artifacts",
        "one or more creatures",
        "four creatures with different creature types",
        "a Dinosaur, a Merfolk, a Pirate, and a Vampire",
    ] {
        let input = source(recipe, "{2}{U}");
        let base = crate::default_ruleset().unwrap();
        let card = crate::compile_json_line(&input, &base).unwrap();
        assert_eq!(card.abilities.len(), 3, "{:?}", card.coverage);
        let spec = AbilitySpec::from_ast(&card.abilities[0].ast);
        assert_eq!(
            spec.activation.unwrap().source_disposition,
            ActivationSourceDisposition::Exile
        );
        assert!(matches!(
            spec.additional_costs.as_slice(),
            [AdditionalCostSpec::Extension(
                crate::AdditionalCostExtension::CraftMaterials(_)
            )]
        ));
        let evidence = crate::draft_evidence(std::slice::from_ref(&card)).unwrap();
        let bytes = crate::compile_cardpack_artifact(&input, &evidence).unwrap();
        let pack = crate::load_cardpack(&bytes).unwrap();
        let report = crate::RulesTextRenderer::new(&pack.catalog, crate::ReminderPolicy::None)
            .render_card(pack.catalog.cards[0].id);
        assert!(report.is_complete(), "{:?}", report.errors);
        let text = report.plain_text(&pack.catalog).unwrap();
        assert!(
            text.contains(&format!("Craft with {recipe} {{2}}{{U}}")),
            "{text}"
        );
        let back = crate::RulesTextRenderer::new(&pack.catalog, crate::ReminderPolicy::None)
            .render_face(pack.catalog.cards[0].id, pack.catalog.cards[0].faces[1]);
        assert!(back.is_complete(), "{:?}", back.errors);
        let text = back.plain_text(&pack.catalog).unwrap();
        assert!(
            text.contains("Generic Bird's power and toughness"),
            "{text}"
        );
        assert!(!text.contains("Generic Vessel // Generic Bird"), "{text}");
        assert!(
            text.contains("colors among the exiled cards used to craft it"),
            "{text}"
        );
        assert!(text.contains("For each color among the exiled cards used to craft this creature, add one mana of that color."), "{text}");
    }
}

pub(crate) fn standard_reminder_and_keyword_metadata_are_not_second_abilities() {
    let reminder = "Craft with one or more {5} ({5}, Exile this artifact, Exile one or more other permanents you control and/or cards from your graveyard: Return this card transformed under its owner's control. Craft only as a sorcery.)";
    let mut value: serde_json::Value = serde_json::from_str(&source("one or more", "{5}")).unwrap();
    value["card_faces"][0]["oracle_text"] = reminder.into();
    let input = value.to_string();
    let base = crate::default_ruleset().unwrap();
    let card = crate::compile_json_line(&input, &base).unwrap();
    let evidence = crate::draft_evidence(std::slice::from_ref(&card)).unwrap();
    let bytes = crate::compile_cardpack_artifact(&input, &evidence).unwrap();
    let pack = crate::load_cardpack(&bytes).unwrap();
    assert_eq!(pack.catalog.faces[0].abilities.len(), 1);
    let report = crate::RulesTextRenderer::new(&pack.catalog, crate::ReminderPolicy::Standard)
        .render_card(pack.catalog.cards[0].id);
    assert!(report.is_complete(), "{:?}", report.errors);
    assert!(
        report
            .plain_text(&pack.catalog)
            .unwrap()
            .starts_with(reminder)
    );
}
