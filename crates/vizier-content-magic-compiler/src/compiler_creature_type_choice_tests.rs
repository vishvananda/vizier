use crate::{
    EntryValueKind, ReminderPolicy, RulesTextRenderer, StaticObjectRelation, StaticOperation,
    build_catalog, compile_json_line, default_ruleset, ruleset_for_cards,
};

fn source(index: usize, text: &str) -> String {
    serde_json::json!({
        "oracle_id": format!("00000000-0000-4000-8000-{index:012}"),
        "name": format!("Generic Type Declaration {index}"), "layout": "normal",
        "mana_cost": "{0}", "type_line": "Enchantment", "oracle_text": text
    })
    .to_string()
}

pub(crate) fn creature_type_declarations_lower_link_and_render_across_identities() {
    for (index, text) in [
        "As this enchantment enters, choose a creature type.\nCreatures of the chosen type have fear.",
        "As this permanent enters, choose a creature type.\nCreatures of the chosen type have flying.",
    ].iter().enumerate() {
        let base = default_ruleset().unwrap();
        let card = compile_json_line(&source(index, text), &base).unwrap();
        assert!(matches!(crate::decode_static_operation(&card.abilities[0].program),
            Ok(StaticOperation::EntersChooseValues { ref choices }) if choices[0] == EntryValueKind::CreatureType));
        for ability in &card.abilities {
            base.verify(&ability.program).unwrap();
            assert!(!ability.program.operations.iter().any(|op| matches!(op, vizier_rules::Operation::NativeCall { .. })));
        }
        let rules = ruleset_for_cards(&base, std::slice::from_ref(&card)).unwrap();
        let catalog = build_catalog(vec![card], &rules).unwrap();
        for name in vizier_content_magic::CREATURE_SUBTYPES.lines() {
            assert!(catalog.registries.subtypes.id_for(name).is_some(), "{name}");
        }
        assert_eq!(catalog.abilities[1].static_contributions[0].selector.object_relation,
            StaticObjectRelation::ChosenCreatureType);
        let report = RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
        assert!(report.errors.is_empty(), "{:?}", report.errors);
        let rendered = report.plain_text(&catalog).unwrap();
        assert!(rendered.contains("choose a creature type"), "{rendered}");
        assert!(rendered.contains("Creatures of the chosen type have"), "{rendered}");
    }
}

pub(crate) fn creature_type_entry_parser_refuses_triggered_alternatives_and_trailing_text() {
    let base = default_ruleset().unwrap();
    for (index, text) in [
        "As this enchantment enters, choose a creature type or a color.",
        "As this enchantment enters, choose a creature type and.",
        "As this enchantment enters, choose a creature type. Draw a card later.",
        "Whenever this enchantment enters, choose a creature type.",
    ]
    .iter()
    .enumerate()
    {
        let card = crate::compile_oracle_fixture(&source(index + 10, text), &base);
        assert!(card.is_err(), "{text}");
    }
}
