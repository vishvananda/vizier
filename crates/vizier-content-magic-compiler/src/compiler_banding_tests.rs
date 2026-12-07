use crate::{
    AbilityAst, EffectSpec, GrantedKeyword, ManaColor, ReminderPolicy, RulesTextRenderer,
    StaticControllerScope, StaticObjectRelation, Supertype,
};

pub(crate) fn legendary_bands_with_other_is_typed_and_roundtrips_each_color() {
    let ruleset = crate::default_ruleset().expect("ruleset");
    for (word, color) in [
        ("White", ManaColor::White),
        ("Blue", ManaColor::Blue),
        ("Black", ManaColor::Black),
        ("Red", ManaColor::Red),
        ("Green", ManaColor::Green),
    ] {
        let oracle = format!(
            "{word} legendary creatures you control have \"bands with other legendary creatures.\""
        );
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-000000000999",
            "name": "Generic Stronghold",
            "layout": "normal",
            "type_line": "Land",
            "oracle_text": oracle,
        })
        .to_string();
        let compiled =
            crate::compile_oracle_fixture(&source, &ruleset).expect("legendary band grant");
        assert!(matches!(&compiled.abilities[0].ast,
            AbilityAst::StaticEffects { effects, .. } if matches!(effects.as_slice(),
                [EffectSpec::StaticPowerToughness { selector, keyword: Some(GrantedKeyword::BandsWithOtherLegendary), .. }]
                if selector.permanent_types == [crate::PermanentType::Creature]
                    && selector.supertype == Some(Supertype::Legendary)
                    && selector.color == Some(color)
                    && selector.controller == StaticControllerScope::SourceController
                    && selector.object_relation == StaticObjectRelation::Any)));
        let linked =
            crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled)).expect("linked");
        let catalog = crate::build_catalog(vec![compiled], &linked).expect("catalog");
        let report = RulesTextRenderer::new(&catalog, ReminderPolicy::Standard)
            .render_card(catalog.cards[0].id);
        assert_eq!(report.plain_text(&catalog).expect("text"), oracle);
    }
}

pub(crate) fn banding_and_every_bands_with_other_form_are_removed_by_one_typed_effect() {
    let ruleset = crate::default_ruleset().expect("ruleset");
    let oracle = "{T}: Add {U}.\n{T}: Target creature loses banding and all \"bands with other\" abilities until end of turn. Activate only during any upkeep step.";
    let source = serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-000000000998",
        "name": "Generic Quay",
        "layout": "normal",
        "type_line": "Legendary Land",
        "oracle_text": oracle,
    })
    .to_string();
    let compiled = crate::compile_oracle_fixture(&source, &ruleset).expect("grouped removal");
    assert!(compiled.abilities.iter().any(|ability| matches!(&ability.ast,
        AbilityAst::ActivatedEffects { effects, .. } if matches!(effects.as_slice(),
            [EffectSpec::RemoveKeyword { keyword: GrantedKeyword::Banding, recipient: crate::EffectRecipient::Target },
             EffectSpec::RemoveKeyword { keyword: GrantedKeyword::BandsWithOther, recipient: crate::EffectRecipient::Target },
             EffectSpec::RemoveKeyword { keyword: GrantedKeyword::BandsWithOtherLegendary, recipient: crate::EffectRecipient::Target }]))));
    let linked =
        crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled)).expect("linked");
    let catalog = crate::build_catalog(vec![compiled], &linked).expect("catalog");
    let report =
        RulesTextRenderer::new(&catalog, ReminderPolicy::Standard).render_card(catalog.cards[0].id);
    assert_eq!(report.plain_text(&catalog).expect("text"), oracle);
}
