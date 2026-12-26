use crate::{ReminderPolicy, RulesTextRenderer, StaticRestriction};

pub(crate) fn player_hexproof_compiles_roundtrips_and_renders_for_generic_permanents() {
    let rules = crate::default_ruleset().unwrap();
    for types in ["Enchantment", "Creature", "Legendary Planeswalker — Jace"] {
        for reminder in [
            "",
            " (You can't be the target of spells or abilities your opponents control.)",
        ] {
            let source = serde_json::json!({
                "oracle_id": "00000000-0000-4000-8000-00000000f801",
                "name": "Generic Player Ward", "layout": "normal", "type_line": types,
                "oracle_text": format!("You have hexproof.{reminder}"),
                "power": "2", "toughness": "3", "loyalty": "4",
            })
            .to_string();
            let compiled = crate::compile_json_line(&source, &rules).unwrap();
            assert!(compiled.card.keywords.is_empty());
            assert_eq!(compiled.abilities.len(), 1);
            assert_eq!(
                compiled.abilities[0].spec.active_zones,
                [crate::AbilityZone::Battlefield]
            );
            assert_eq!(
                crate::decode_static_restriction(&compiled.abilities[0].program),
                Ok(StaticRestriction::ControllerHasHexproof)
            );
            let evidence = crate::draft_evidence(&[compiled]).unwrap();
            let artifact = crate::compile_cardpack_artifact(&source, &evidence).unwrap();
            let pack = crate::load_cardpack(&artifact).unwrap();
            assert_eq!(crate::encode_cardpack(&pack).unwrap(), artifact);
            let rendered = RulesTextRenderer::new(&pack.catalog, ReminderPolicy::None)
                .render_card(pack.catalog.cards[0].id);
            assert!(rendered.is_complete(), "{:?}", rendered.errors);
            assert_eq!(
                rendered.plain_text(&pack.catalog).unwrap(),
                "You have hexproof."
            );
        }
    }
    assert_eq!(
        vizier_rules::RestrictionKind::ControllerHasHexproof.tag(),
        121
    );
    assert!(
        vizier_rules::RestrictionKind::ControllerHasHexproof
            .inputs()
            .is_empty()
    );
}

pub(crate) fn player_hexproof_does_not_admit_other_subjects_durations_or_keywords() {
    let rules = crate::default_ruleset().unwrap();
    for text in ["You have hexproofish.", "You have hexproof from purple."] {
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-00000000f802",
            "name": "Generic Near Miss", "layout": "normal", "type_line": "Enchantment",
            "oracle_text": text,
        })
        .to_string();
        assert!(crate::compile_json_line(&source, &rules).is_err(), "{text}");
    }
}

pub(crate) fn a_rule_that_ignores_the_hexproof_of_opponents_compiles() {
    let rules = crate::default_ruleset().unwrap();
    let compile = |types: &str, text: &str| {
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-00000000f803",
            "name": "Generic Light", "layout": "normal", "type_line": types,
            "oracle_text": text, "loyalty": "4",
        })
        .to_string();
        crate::compile_json_line(&source, &rules)
    };
    let spells = "can be the targets of spells and abilities you control as though they didn't have hexproof.";
    let creatures = format!("Creatures your opponents control with hexproof {spells}");
    assert!(compile("Artifact", &creatures).is_ok());
    let players =
        format!("Your opponents and permanents your opponents control with hexproof {spells}");
    assert!(compile("Legendary Planeswalker — Jace", &players).is_ok());
    let resolved = format!(
        "{{1}}, {{T}}: Until end of turn, your opponents and creatures your opponents control with hexproof {spells}"
    );
    assert!(compile("Land", &resolved).is_ok());
    let shroud = "{G}: Until end of turn, Generic Light can be the target of spells and abilities controlled by target player as though it didn't have shroud.";
    assert!(compile("Creature — Elemental", shroud).is_ok());
    for text in [
        "Creatures your opponents control with shroud can be the targets of spells and abilities you control as though they didn't have shroud.",
        "Creatures your opponents control with hexproof can be the targets of spells and abilities your opponents control as though they didn't have hexproof.",
    ] {
        assert!(compile("Artifact", text).is_err(), "{text}");
    }
}
