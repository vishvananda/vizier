use crate::{AbilityAst, CardTypeChangeMode, EffectSpec, ReminderPolicy, RulesTextRenderer};

pub(super) fn artifact_creature_animation_retains_types_and_round_trips() {
    let ruleset = crate::default_ruleset().unwrap();
    for (oracle, expected) in [
        (
            "{4}: This artifact becomes a 4/4 artifact creature until end of turn.",
            CardTypeChangeMode::RetainExisting,
        ),
        (
            "{4}: This artifact becomes a 4/4 Golem artifact creature until end of turn.",
            CardTypeChangeMode::RetainCardTypesReplaceCreatureSubtypes,
        ),
        (
            "{4}: Target noncreature artifact becomes an artifact creature with power and toughness each equal to its mana value until end of turn.",
            CardTypeChangeMode::RetainExisting,
        ),
    ] {
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-000000000681",
            "name": "Generic Kindred Animator",
            "layout": "normal",
            "mana_cost": "{3}",
            "type_line": "Kindred Artifact — Eldrazi",
            "oracle_text": oracle,
        });
        let compiled = crate::compile_json_line(&source.to_string(), &ruleset).unwrap();
        let AbilityAst::ActivatedEffects { effects, .. } = &compiled.abilities[0].ast else {
            panic!("animation must lower to typed effects");
        };
        assert!(matches!(
            effects[0],
            EffectSpec::ChangeCardTypes {
                type_change,
                ..
            } if type_change == expected
        ));
        let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled)).unwrap();
        let catalog = crate::build_catalog(vec![compiled], &linked).unwrap();
        let report =
            RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
        assert!(report.is_complete(), "{:?}", report.errors);
        let text = report.plain_text(&catalog).unwrap();
        assert_eq!(text, oracle);
    }
}
