use crate::{ReminderPolicy, RulesTextRenderer, StaticRestriction};

pub(crate) fn generic_sources_compile_roundtrip_and_render_the_life_gain_prohibition() {
    let rules = crate::default_ruleset().unwrap();
    for types in ["Enchantment", "Artifact", "Creature — Beast"] {
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-00000000f901",
            "name": "Generic Life Gain Prohibition", "layout": "normal", "type_line": types,
            "oracle_text": "Players can't gain life.", "power": "2", "toughness": "3",
        })
        .to_string();
        let compiled = crate::compile_oracle_fixture(&source, &rules).unwrap();
        assert_eq!(
            compiled.abilities[0].spec.active_zones,
            [crate::AbilityZone::Battlefield]
        );
        assert_eq!(
            crate::decode_static_restriction(&compiled.abilities[0].program),
            Ok(StaticRestriction::PlayersCantGainLife)
        );
        let evidence = crate::draft_evidence(&[compiled]).unwrap();
        let artifact = crate::compile_oracle_fixture_artifact(&source, &evidence).unwrap();
        let pack = crate::load_cardpack(&artifact).unwrap();
        assert_eq!(crate::encode_cardpack(&pack).unwrap(), artifact);
        let rendered = RulesTextRenderer::new(&pack.catalog, ReminderPolicy::None)
            .render_card(pack.catalog.cards[0].id);
        assert!(rendered.is_complete(), "{:?}", rendered.errors);
        assert_eq!(
            rendered.plain_text(&pack.catalog).unwrap(),
            "Players can't gain life."
        );
    }
    assert_eq!(
        vizier_rules::RestrictionKind::PlayersCantGainLife.tag(),
        132
    );
    assert!(
        vizier_rules::RestrictionKind::PlayersCantGainLife
            .inputs()
            .is_empty()
    );
}

pub(crate) fn other_subjects_durations_and_near_misses_are_not_global_prohibitions() {
    let rules = crate::default_ruleset().unwrap();
    // "Players can't gain life this turn" is a rule with a duration. A
    // permanent cannot print it as its static ability.
    let source = serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000f902",
        "name": "Generic Near Miss", "layout": "normal", "type_line": "Enchantment",
        "oracle_text": "Players can't gain lifelike.",
    })
    .to_string();
    assert!(crate::compile_oracle_fixture(&source, &rules).is_err());
}
