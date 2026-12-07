use crate::{
    StaticObjectRelation, build_catalog, compile_json_line, default_ruleset, ruleset_for_cards,
};

pub(crate) fn chosen_type_bonuses_lower_with_controller_scope_and_typed_choices() {
    for (index, (kind, text)) in [
        ("Enchantment", "As this enchantment enters, choose a creature type.\nCreatures you control of the chosen type get +1/+1."),
        ("Artifact", "As this artifact enters, choose a creature type.\nCreatures you control of the chosen type get +2/+3."),
        ("Instant", "Choose a creature type. Creatures you control of the chosen type get +1/+0 and gain indestructible until end of turn."),
        ("Instant", "Choose a creature type. Creatures you control of the chosen type get +3/+2 until end of turn."),
    ].iter().enumerate() {
        let source = serde_json::json!({"oracle_id": format!("00000000-0000-4000-8000-{:012}", index + 9990), "name": format!("Generic Tribal Bonus {index}"), "layout": "normal", "mana_cost": "{0}", "type_line": kind, "oracle_text": text}).to_string();
        let base = default_ruleset().unwrap();
        let card = compile_json_line(&source, &base).unwrap();
        for ability in &card.abilities {
            base.verify(&ability.program).unwrap();
            assert!(!ability.program.operations.iter().any(|operation| matches!(operation, vizier_rules::Operation::NativeCall { .. })));
        }
        let rules = ruleset_for_cards(&base, std::slice::from_ref(&card)).unwrap();
        let catalog = build_catalog(vec![card], &rules).unwrap();
        vizier_content_magic::catalog_ability_shapes(&catalog).unwrap_or_else(|error| panic!("{index}: {error:?}; {:?}", catalog.abilities));
        if index < 2 {
            let selector = &catalog.abilities[1].static_contributions[0].selector;
            assert_eq!(selector.object_relation, StaticObjectRelation::ChosenCreatureType);
            assert_eq!(selector.controller, crate::StaticControllerScope::SourceController);
        }
        for name in vizier_content_magic::CREATURE_SUBTYPES.lines() { assert!(catalog.registries.subtypes.id_for(name).is_some(), "{name}"); }
        let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None).render_card(catalog.cards[0].id);
        assert!(report.errors.is_empty(), "{:?}", report.errors);
        assert_eq!(report.plain_text(&catalog).unwrap(), *text);
    }
}
