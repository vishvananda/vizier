//! The selector, minimum, typed artifact and renderer agree for activated materials.
pub(crate) fn activated_materials_compile_render_and_round_trip() {
    let sources = include_str!("../../../fixtures/cards/foundation-craft-activated.jsonl");
    let rules = crate::default_ruleset().unwrap();
    let cards = sources
        .lines()
        .map(|line| crate::compile_json_line(line, &rules).unwrap())
        .collect::<Vec<_>>();
    assert!(
        cards
            .iter()
            .all(|card| card.coverage.status != crate::CoverageStatus::Unsupported),
        "{:?}",
        cards.iter().map(|card| &card.coverage).collect::<Vec<_>>()
    );
    let evidence = crate::draft_evidence(&cards).unwrap();
    let bytes = crate::compile_cardpack_artifact(sources, &evidence).unwrap();
    let pack = crate::load_cardpack(&bytes).unwrap();
    for (index, minimum) in [4, 2].into_iter().enumerate() {
        let card = &pack.catalog.cards[index];
        let face = pack.catalog.face(card.faces[0]).unwrap();
        let ability = pack.catalog.ability(face.abilities[0]).unwrap();
        let [vizier_content_magic::AdditionalCostDefinition::CraftMaterials(recipe)] =
            ability.additional_costs.as_slice()
        else {
            panic!("craft recipe");
        };
        assert_eq!(
            recipe.materials,
            vec![vizier_content_magic::craft::CraftMaterial::NonlandWithActivatedAbility; minimum]
        );
        assert!(recipe.repeat_last);
        let report = crate::RulesTextRenderer::new(&pack.catalog, crate::ReminderPolicy::None)
            .render_card(card.id);
        assert!(report.is_complete(), "{:?}", report.errors);
        let number = if minimum == 4 { "four" } else { "two" };
        assert!(report.plain_text(&pack.catalog).unwrap().contains(&format!(
            "Craft with {number} or more nonlands with activated abilities {{0}}"
        )));
    }
}

pub(crate) fn unsupported_material_predicates_are_refused() {
    let ruleset = crate::default_ruleset().unwrap();
    let fixture = include_str!("../../../fixtures/cards/foundation-craft-activated.jsonl")
        .lines()
        .next()
        .expect("activated Craft fixture");
    for material in [
        "four or more nonlands with triggered abilities",
        "four or more lands with activated abilities",
        "four or more nonlands with abilities",
        "zero or more nonlands with activated abilities",
    ] {
        let source = fixture.replace("four or more nonlands with activated abilities", material);
        assert_ne!(source, fixture);
        assert!(
            crate::compile_oracle_fixture(&source, &ruleset).is_err(),
            "{material}"
        );
    }
}

pub(crate) fn crafted_abilities_and_copy_trigger_compile_round_trip() {
    let sources = include_str!("../../../fixtures/cards/foundation-craft-activated.jsonl");
    let rules = crate::default_ruleset().unwrap();
    let cards = sources
        .lines()
        .map(|line| crate::compile_json_line(line, &rules).unwrap())
        .collect::<Vec<_>>();
    let evidence = crate::draft_evidence(&cards).unwrap();
    let bytes = crate::compile_cardpack_artifact(sources, &evidence).unwrap();
    let pack = crate::load_cardpack(&bytes).unwrap();
    assert_eq!(crate::encode_cardpack(&pack).unwrap(), bytes);
    let card = pack.catalog.cards.last().unwrap();
    for (face_index, expected) in ["Spend this mana only to activate abilities.", "has each activated ability of the exiled cards used to craft it. You may activate each of those abilities only once each turn."].into_iter().enumerate() {
        let report = crate::RulesTextRenderer::new(&pack.catalog, crate::ReminderPolicy::None).render_face(card.id, card.faces[face_index]);
        assert!(report.is_complete(), "{:?}", report.errors);
        let text = report.plain_text(&pack.catalog).unwrap();
        assert!(text.contains(expected), "{text}");
        if face_index == 1 { assert!(text.contains("Whenever you activate an ability that isn't a mana ability, copy it. You may choose new targets for the copy."), "{text}"); }
    }
}
