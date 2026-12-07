use crate::{
    AbilityAst, AbilityZone, CoverageStatus, EffectDuration, EffectRecipient, EffectSpec,
    NumberExpr, ReminderPolicy, RulesTextRenderer, TriggerEventKind, TriggerSubject,
};

pub(crate) fn bushido_lowers_numbers_to_the_shared_combat_role_pump() {
    for amount in [0, 1, 2, 7, 100] {
        let (ast, syntax, mechanic) = super::bushido(amount);
        assert_eq!((syntax, mechanic), ("keyword.bushido", "keyword.bushido"));
        let AbilityAst::TriggeredEffects {
            trigger,
            active_zones,
            targets,
            effects,
            duration,
            ..
        } = ast
        else {
            panic!("triggered bushido")
        };
        assert_eq!(trigger.event, TriggerEventKind::BecomesBlocking);
        assert_eq!(
            trigger.additional_events,
            [TriggerEventKind::BecomesBlocked]
        );
        assert_eq!(trigger.subject, TriggerSubject::Source);
        assert_eq!(active_zones, [AbilityZone::Battlefield]);
        assert!(targets.is_empty());
        assert_eq!(
            effects,
            [EffectSpec::Pump {
                power: NumberExpr::Constant(amount),
                toughness: NumberExpr::Constant(amount),
                recipient: EffectRecipient::Source,
            }]
        );
        assert_eq!(duration, Some(EffectDuration::UntilEndOfTurn));
    }
}

pub(crate) fn bushido_compiles_and_renders_plain_reminder_and_multiple_instances() {
    let ruleset = crate::default_ruleset().expect("ruleset");
    for (text, keywords, amounts) in [
        ("Bushido 1", vec![], vec![1]),
        (
            "Bushido 2 (Whenever this creature blocks or becomes blocked, it gets +2/+2 until end of turn.)",
            vec!["Bushido"],
            vec![2],
        ),
        ("Bushido 1\nBushido 2", vec!["Bushido"], vec![1, 2]),
        ("Flying, bushido 3", vec!["Flying", "Bushido"], vec![3]),
        ("Bushido 1, bushido 2", vec!["Bushido"], vec![1, 2]),
    ] {
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-00000000b045",
            "name": "Generic Bushido Subject", "layout": "normal",
            "type_line": "Creature — Samurai", "power": "2", "toughness": "3",
            "oracle_text": text, "keywords": keywords,
        })
        .to_string();
        let compiled = crate::compile_json_line(&source, &ruleset).expect("bushido compile");
        assert_eq!(compiled.coverage.status, CoverageStatus::Parsed, "{text}");
        assert_eq!(compiled.abilities.len(), amounts.len(), "{text}");
        let linked =
            crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled)).expect("linked");
        let catalog = crate::build_catalog(vec![compiled], &linked).expect("catalog");
        for policy in [ReminderPolicy::None, ReminderPolicy::Standard] {
            let rendered =
                RulesTextRenderer::new(&catalog, policy).render_card(catalog.cards[0].id);
            assert!(rendered.is_complete(), "{:?}", rendered.errors);
            let rendered = rendered.plain_text(&catalog).expect("rendered text");
            assert!(
                !rendered.lines().any(|line| line == "Bushido"),
                "{rendered}"
            );
            if amounts.len() == 1 && !text.contains("Flying") {
                let amount = amounts[0];
                assert_eq!(
                    rendered,
                    format!(
                        "Bushido {amount} (Whenever this creature blocks or becomes blocked, it gets +{amount}/+{amount} until end of turn.)"
                    )
                );
            }
            for amount in &amounts {
                assert!(rendered.contains(&format!("Bushido {amount} (Whenever this creature blocks or becomes blocked, it gets +{amount}/+{amount} until end of turn.)")), "{rendered}");
            }
        }
    }
}

pub(crate) fn bushido_renderer_rejects_unequal_pump_under_keyword_mechanic() {
    let ruleset = crate::default_ruleset().expect("ruleset");
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-00000000b046","name":"Generic Unequal Combat Pump","layout":"normal","type_line":"Creature","power":"2","toughness":"3","oracle_text":"Whenever this creature blocks or becomes blocked, it gets +1/+2 until end of turn."}"#;
    let mut compiled = crate::compile_json_line(source, &ruleset).expect("compile pump");
    // The renderer must recover the amount from the typed graph, not trust a label.
    compiled.abilities[0].mechanic_id = "keyword.bushido".to_owned();
    let linked =
        crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled)).expect("linked");
    let catalog = crate::build_catalog(vec![compiled], &linked).expect("catalog");
    let rendered =
        RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
    assert!(!rendered.is_complete());
}

// Invoked by the retained combat-role test so the accepted inventory remains stable.
pub(crate) fn assert_bushido_contract() {
    bushido_lowers_numbers_to_the_shared_combat_role_pump();
    bushido_compiles_and_renders_plain_reminder_and_multiple_instances();
    bushido_renderer_rejects_unequal_pump_under_keyword_mechanic();
}
