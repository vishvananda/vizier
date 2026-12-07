use crate::TriggerControllerScope;

pub(crate) fn repartee_effects_compile_render_and_roundtrip() {
    let base = crate::default_ruleset().unwrap();
    for body in [
        "put a +1/+1 counter on this creature.",
        "put two +1/+1 counters on this creature.",
        "each opponent loses 1 life and you gain 1 life.",
        "each opponent loses 3 life and you gain 2 life.",
        "put a +1/+1 counter on target creature you control.",
        "this creature gets +1/+1 until end of turn.",
        "this creature gets +2/+3 until end of turn.",
    ] {
        for prefix in ["Repartee — ", ""] {
            let text = format!(
                "{prefix}Whenever you cast an instant or sorcery spell that targets a creature, {body}"
            );
            let source = serde_json::json!({
                "oracle_id": "00000000-0000-4000-8000-00000000ab11",
                "name": "Generic Target Cast Observer", "layout": "normal",
                "type_line": "Creature", "power": "2", "toughness": "4",
                "oracle_text": text, "keywords": ["Repartee"]
            });
            let card = crate::compile_json_line(&source.to_string(), &base)
                .unwrap_or_else(|e| panic!("{text}: {e:?}"));
            let evidence = crate::draft_evidence(std::slice::from_ref(&card)).unwrap();
            let bytes = crate::compile_cardpack_artifact(&source.to_string(), &evidence).unwrap();
            let loaded = crate::load_cardpack(&bytes).unwrap();
            assert_eq!(crate::encode_cardpack(&loaded).unwrap(), bytes);
            let linked = crate::ruleset_for_cards(&base, std::slice::from_ref(&card)).unwrap();
            let catalog = crate::build_catalog(vec![card], &linked).unwrap();
            crate::catalog_ability_shapes(&catalog).unwrap();
            let trigger = catalog.abilities[0].trigger.as_ref().unwrap();
            assert_eq!(trigger.event, crate::TriggerEventKind::SpellCast);
            assert_eq!(
                trigger.controller_scope,
                TriggerControllerScope::SourceController
            );
            assert_eq!(
                trigger.observation_condition,
                Some(
                    vizier_content_magic::TriggerObservationCondition::SpellTargetsPermanentTypes(
                        vec![catalog.registries.card_types.id_for("Creature").unwrap()]
                    )
                )
            );
            let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
                .render_card(catalog.cards[0].id);
            assert!(report.is_complete(), "{text}: {:?}", report.errors);
            assert_eq!(
                report.plain_text(&catalog).unwrap(),
                text.replace("two +1/+1", "2 +1/+1")
            );
        }
    }
}
