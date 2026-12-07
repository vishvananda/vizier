use super::*;

pub(crate) fn for_mirrodin_compiles_shared_action_renders_and_round_trips() {
    let ruleset = crate::default_ruleset().unwrap();
    for text in [
        "For Mirrodin!",
        "For Mirrodin! (When this Equipment enters, create a 2/2 red Rebel creature token, then attach this to it.)",
        "For Mirrodin!\nEquipped creature gets +1/-1.\nEquip {1}",
        "For Mirrodin!\nFor Mirrodin!",
    ] {
        let keywords: Vec<String> = if text.contains("\nEquip ") {
            vec!["For Mirrodin!".into(), "Equip".into()]
        } else {
            vec!["For Mirrodin!".into()]
        };
        let source = serde_json::json!({
            "oracle_id":"00000000-0000-4000-8000-000000007163",
            "name":"Generic Rebel Equipment", "layout":"normal",
            "mana_cost":"{1}", "type_line":"Artifact — Equipment",
            "oracle_text":text, "keywords":keywords
        })
        .to_string();
        let compiled = crate::compile_oracle_fixture(&source, &ruleset).expect(text);
        let mut triggers = compiled
            .abilities
            .iter()
            .filter(|ability| ability.mechanic_id == "keyword.for_mirrodin");
        let trigger_count = text
            .lines()
            .filter(|line| line.starts_with("For Mirrodin!"))
            .count();
        for _ in 0..trigger_count {
            let AbilityAst::TriggeredEffects {
                trigger,
                active_zones,
                targets,
                effects,
                ..
            } = &triggers.next().expect("For Mirrodin! trigger").ast
            else {
                panic!("entry trigger");
            };
            assert!(targets.is_empty());
            assert_eq!(active_zones, &[AbilityZone::Battlefield]);
            assert_eq!(trigger.event, crate::TriggerEventKind::ZoneChange);
            assert_eq!(trigger.subject, crate::TriggerSubject::Source);
            assert_eq!(trigger.from_zone, None);
            assert_eq!(trigger.to_zone, Some(AbilityZone::Battlefield));
            assert!(matches!(
                effects.as_slice(),
                [EffectSpec::Primitive(
                    EffectPrimitive::TokenCreationWithSourceAttachment { .. }
                )]
            ));
        }
        assert!(triggers.next().is_none());
        let token = &compiled.tokens[0].spec;
        assert_eq!(token.colors, [crate::ManaColor::Red]);
        assert_eq!(token.subtypes, ["Rebel"]);
        assert_eq!(token.permanent_types, [crate::PermanentType::Creature]);
        assert_eq!((token.power, token.toughness), (2, 2));
        let evidence = crate::draft_evidence(&[compiled]).unwrap();
        let bytes = crate::compile_oracle_fixture_artifact(&source, &evidence).unwrap();
        let mut pack = crate::load_cardpack(&bytes).unwrap();
        assert_eq!(crate::encode_cardpack(&pack).unwrap(), bytes);
        let report = crate::RulesTextRenderer::new(&pack.catalog, crate::ReminderPolicy::None)
            .render_card(pack.catalog.cards[0].id);
        assert!(report.errors.is_empty(), "{:?}", report.errors);
        let rendered = report.plain_text(&pack.catalog).unwrap();
        assert_eq!(
            crate::normalize_oracle_for_comparison(&rendered, &keywords).unwrap(),
            crate::normalize_oracle_for_comparison(text, &keywords).unwrap(),
            "source: {text}; rendered: {rendered}"
        );
        assert!(
            pack.catalog
                .programs
                .iter()
                .any(|program| program.operations.iter().any(|op| matches!(
                    op,
                    vizier_rules::Operation::ApplyAction {
                        kind: vizier_rules::ActionKind::TokenCreationWithSourceAttachment,
                        ..
                    }
                )))
        );
        // A similar token is not the keyword: the decoder must refuse the changed body.
        pack.catalog.tokens[0].toughness = Some(crate::NumberExpr::Constant(3));
        let report = crate::RulesTextRenderer::new(&pack.catalog, crate::ReminderPolicy::None)
            .render_card(pack.catalog.cards[0].id);
        assert!(!report.errors.is_empty());
    }
}
