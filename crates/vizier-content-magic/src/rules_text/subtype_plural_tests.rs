pub(crate) fn assert_oracle_plural_forms() {
    use crate::{StaticControllerScope, StaticObjectRelation, StaticSelectorDefinition};

    let catalog = crate::load_cardpack(include_bytes!(
        "../../../../fixtures/cardpacks/supported-playtest.vzc"
    ))
    .expect("supported playtest cardpack")
    .catalog;
    let creature = catalog.registries.card_types.id_for("Creature").unwrap();
    for (subtype, plural) in [
        ("Elf", "Elves"),
        ("Dwarf", "Dwarves"),
        ("Mouse", "Mice"),
        ("Goblin", "Goblins"),
    ] {
        let selector = StaticSelectorDefinition {
            permanent_types: vec![creature],
            excluded_permanent_types: vec![],
            subtypes: vec![catalog.registries.subtypes.id_for(subtype).unwrap()],
            supertype: None,
            color: None,
            color_negated: false,
            controller: StaticControllerScope::SourceController,
            tapped: None,
            source_tapped: None,
            with_counter: None,
            attacking: false,
            blocking: false,
            object_relation: StaticObjectRelation::OtherThanSource,
        };
        let render = |tokens: Vec<super::super::RulesTextToken>| {
            tokens
                .iter()
                .map(|token| token.plain_text(&catalog).unwrap())
                .collect::<String>()
        };
        let (tokens, singular) =
            super::super::static_render::static_subject(&catalog, Some(&selector), true).unwrap();
        assert!(!singular);
        assert_eq!(render(tokens), format!("Other {plural} you control"));

        // An explicit card type makes the subtype an adjective, not a plural noun.
        let (tokens, singular) = super::super::static_render::static_subject_with_types(
            &catalog,
            Some(&selector),
            true,
            true,
        )
        .unwrap();
        assert!(!singular);
        assert_eq!(
            render(tokens),
            format!("Other {subtype} creatures you control")
        );

        let mut source = selector;
        source.object_relation = StaticObjectRelation::Source;
        let (tokens, singular) =
            super::super::static_render::static_subject(&catalog, Some(&source), true).unwrap();
        assert!(singular);
        assert_eq!(render(tokens), format!("This {subtype}"));
    }
}
