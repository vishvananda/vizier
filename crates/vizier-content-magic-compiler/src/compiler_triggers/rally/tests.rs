use crate::{AbilityZone, TargetSpecPredicate, TriggerControllerScope, TriggerSubject};

pub(crate) fn assert_rally_contract() {
    super::counter_tests::subtype_entry_counters_compile_render_and_roundtrip();
    oracle_effects_compile_render_decode_and_roundtrip();
    renderer_refuses_mutated_entry_contracts();
}

fn source(text: &str) -> String {
    serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000a711", "name": "Generic Observer",
        "layout": "normal", "type_line": "Creature — Human", "power": "2", "toughness": "4",
        "oracle_text": text, "keywords": ["Rally"]
    })
    .to_string()
}

fn oracle_effects_compile_render_decode_and_roundtrip() {
    let ruleset = crate::default_ruleset().unwrap();
    for effect in [
        "tap target creature an opponent controls.",
        "each opponent loses 1 life and you gain 1 life.",
        "creatures you control get +1/+1 until end of turn.",
        "creatures you control get +2/+2 until end of turn.",
    ] {
        for (reference, rendered) in [
            ("this creature", "this creature"),
            ("Generic Observer", "Generic Observer"),
        ] {
            for label in ["Rally — ", ""] {
                let text = format!(
                    "{label}Whenever {reference} or another Ally you control enters, {effect}"
                );
                let input = source(&text);
                let card = crate::compile_json_line(&input, &ruleset)
                    .unwrap_or_else(|e| panic!("{text}: {e:?}"));
                assert!(
                    card.card.keywords.is_empty(),
                    "ability word is not intrinsic"
                );
                assert_eq!(card.abilities.len(), 1);
                let trigger = card.abilities[0]
                    .spec
                    .trigger
                    .as_ref()
                    .expect("entry trigger");
                assert_eq!(trigger.to_zone, Some(AbilityZone::Battlefield));
                assert_eq!(
                    trigger.controller_scope,
                    TriggerControllerScope::SourceController
                );
                assert_eq!(trigger.subject, TriggerSubject::SourceOrMatching);
                assert!(!trigger.exclude_source);
                assert_eq!(
                    trigger.object_filter,
                    Some(TargetSpecPredicate::PermanentSubtype("Ally".to_owned()))
                );
                let linked =
                    crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&card)).unwrap();
                let catalog = crate::build_catalog(vec![card.clone()], &linked).unwrap();
                let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
                    .render_card(catalog.cards[0].id);
                assert!(report.is_complete(), "{text}: {:?}", report.errors);
                assert_eq!(
                    report.plain_text(&catalog).unwrap(),
                    format!(
                        "{label}Whenever {rendered} or another Ally you control enters, {effect}"
                    )
                );
                crate::catalog_ability_shapes(&catalog).expect("typed ability shapes");
                let evidence = crate::draft_evidence(&[card]).unwrap();
                let bytes = crate::compile_cardpack_artifact(&input, &evidence).unwrap();
                let loaded = crate::load_cardpack(&bytes).unwrap();
                assert_eq!(loaded.catalog.abilities, catalog.abilities);
                assert_eq!(crate::encode_cardpack(&loaded).unwrap(), bytes);
            }
        }
    }
}

fn renderer_refuses_mutated_entry_contracts() {
    let ruleset = crate::default_ruleset().unwrap();
    let input = source(
        "Rally — Whenever this creature or another Ally you control enters, tap target creature an opponent controls.",
    );
    let card = crate::compile_json_line(&input, &ruleset).unwrap();
    let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    for mutation in 0..5 {
        let mut mutant = catalog.clone();
        let trigger = mutant.abilities[0].trigger.as_mut().unwrap();
        match mutation {
            0 => trigger.subject = TriggerSubject::Any,
            1 => trigger.controller_scope = TriggerControllerScope::Any,
            2 => trigger.exclude_source = true,
            3 => trigger.to_zone = Some(AbilityZone::Graveyard),
            _ => trigger.object_filter = None,
        }
        let report = crate::RulesTextRenderer::new(&mutant, crate::ReminderPolicy::None)
            .render_card(mutant.cards[0].id);
        assert!(!report.is_complete(), "mutant {mutation}");
    }
}
