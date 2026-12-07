use crate::{Layout, build_catalog, default_ruleset, ruleset_for_cards};

pub(crate) fn modal_double_faced_lands_keep_distinct_mana_abilities() {
    let rules = default_ruleset().expect("ruleset");
    let card = crate::compile_oracle_fixture(
        r#"{"oracle_id":"00000000-0000-4000-8000-00000000f401","name":"Generic Verdant Gate // Generic Sunlit Gate","layout":"modal_dfc","card_faces":[{"name":"Generic Verdant Gate","type_line":"Land","oracle_text":"{T}: Add {G}.","produced_mana":["G"]},{"name":"Generic Sunlit Gate","type_line":"Land","oracle_text":"{T}: Add {W}.","produced_mana":["W"]}]}"#,
        &rules,
    )
    .expect("modal double-faced card compiles");
    assert_eq!(card.card.layout, Layout::ModalDfc);
    assert_eq!(card.abilities.len(), 2);
    assert_eq!(card.abilities[0].face_index, 0);
    assert_eq!(card.abilities[1].face_index, 1);
    let linked = ruleset_for_cards(&rules, std::slice::from_ref(&card)).expect("linked ruleset");
    let catalog = build_catalog(vec![card], &linked).expect("catalog");
    let definition = &catalog.cards[0];
    assert_eq!(definition.faces.len(), 2);
    let front = catalog.face(definition.faces[0]).expect("front face");
    let back = catalog.face(definition.faces[1]).expect("back face");
    assert_ne!(front.name, back.name);
    assert_ne!(front.abilities, back.abilities);
}

pub(crate) fn modal_double_faced_keyword_is_confined_to_printed_face() {
    let rules = default_ruleset().expect("ruleset");
    let card = crate::compile_oracle_fixture(
        r#"{"oracle_id":"00000000-0000-4000-8000-00000000f402","name":"Generic Groundling // Generic Flyer","layout":"modal_dfc","keywords":["Flying"],"card_faces":[{"name":"Generic Groundling","type_line":"Creature — Human","power":"2","toughness":"2"},{"name":"Generic Flyer","type_line":"Creature — Bird","oracle_text":"Flying","power":"2","toughness":"2"}]}"#,
        &rules,
    )
    .expect("modal double-faced creature compiles");
    let linked = ruleset_for_cards(&rules, std::slice::from_ref(&card)).expect("linked ruleset");
    let catalog = build_catalog(vec![card], &linked).expect("catalog");
    let definition = &catalog.cards[0];
    let front = catalog.face(definition.faces[0]).expect("front face");
    let back = catalog.face(definition.faces[1]).expect("back face");
    assert!(front.keywords.is_empty());
    assert_eq!(back.keywords.len(), 1);
}
