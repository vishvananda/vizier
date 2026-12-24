use crate::{
    AbilityAst, EffectCondition, EffectSpec, TriggerConditionSpec, compile_oracle_fixture,
    default_ruleset,
};

const BODIES: &[&str] = &[
    "At the beginning of combat on your turn, if you control your commander, draw a card.",
    "At the beginning of combat on your turn, if you control your commander, each opponent loses 3 life.",
    "At the beginning of combat on your turn, if you control your commander, put a +1/+1 counter on each creature you control.",
    "As long as you control your commander, this creature gets +2/+2 and creatures you control have vigilance.",
    "As long as you control your commander, this creature gets +2/+2 and has flying.",
];

pub(crate) fn commander_guards_roundtrip_and_render_from_typed_programs() {
    use crate::{
        ReminderPolicy, RulesTextRenderer, compile_oracle_fixture_artifact, draft_evidence,
        load_cardpack,
    };
    for (index, body) in BODIES.iter().enumerate() {
        for prefix in ["", "Lieutenant — "] {
            let text = format!("{prefix}{body}");
            let source = serde_json::json!({
                "oracle_id":"00000000-0000-4000-8000-000000009034",
                "name":"Generic Commander Witness", "layout":"normal", "type_line":"Creature",
                "power":"2", "toughness":"3", "oracle_text":text,
                "keywords":if prefix.is_empty() { vec![] } else { vec!["Lieutenant"] },
            })
            .to_string();
            let card = compile_oracle_fixture(&source, &default_ruleset().unwrap()).unwrap();
            if index < 3 {
                let trigger = card.abilities[0].spec.trigger.as_ref().expect("trigger");
                assert_eq!(
                    trigger.intervening_condition,
                    Some(TriggerConditionSpec::All(vec![
                        EffectCondition::SourceControllerControlsOwnCommander
                    ]))
                );
            } else if index == 3 {
                assert_eq!(card.abilities.len(), 2);
                for ability in &card.abilities {
                    assert_eq!(
                        ability.static_condition,
                        Some(EffectCondition::SourceControllerControlsOwnCommander)
                    );
                    assert!(ability.spec.effects.is_empty());
                }
                assert_ne!(
                    card.abilities[0].static_selector,
                    card.abilities[1].static_selector
                );
            } else if let Some(condition) = &card.abilities[0].static_condition {
                assert_eq!(
                    condition,
                    &EffectCondition::SourceControllerControlsOwnCommander
                );
            } else {
                let AbilityAst::StaticEffects { effects, .. } = &card.abilities[0].ast else {
                    panic!("static");
                };
                assert!(!effects.is_empty());
                assert!(effects.iter().all(|effect| matches!(
                    effect,
                    EffectSpec::Conditional {
                        condition: EffectCondition::SourceControllerControlsOwnCommander,
                        otherwise: None,
                        ..
                    }
                )));
            }
            let evidence = draft_evidence(std::slice::from_ref(&card)).unwrap_or_else(|error| {
                panic!("{text}: {error:?}; {:?}", card.abilities[0].program)
            });
            let bytes = compile_oracle_fixture_artifact(&source, &evidence).unwrap();
            let pack = load_cardpack(&bytes).unwrap();
            let report = RulesTextRenderer::new(&pack.catalog, ReminderPolicy::None)
                .render_card(pack.catalog.cards[0].id);
            assert!(report.is_complete(), "{text}: {:?}", report.errors);
            assert_eq!(report.plain_text(&pack.catalog).unwrap(), text);
        }
    }
}
