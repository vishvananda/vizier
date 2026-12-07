use crate::{CoverageStatus, ReminderPolicy, RulesTextRenderer};

fn source(text: &str) -> String {
    serde_json::json!({"oracle_id":"00000000-0000-4000-8000-00000000f156",
        "name":"Generic Hungry Subject", "layout":"normal", "mana_cost":"{X}{G}",
        "type_line":"Creature — Beast", "power":"0", "toughness":"1",
        "oracle_text":text, "keywords":["Ravenous"]})
    .to_string()
}

pub(crate) fn ravenous_compiles_renders_and_roundtrips_the_casting_threshold() {
    for text in [
        "Ravenous",
        "Ravenous (This creature enters with X +1/+1 counters on it. If X is 5 or more, draw a card when it enters.)",
    ] {
        let ruleset = crate::default_ruleset().unwrap();
        let card = crate::compile_json_line(&source(text), &ruleset).unwrap();
        assert_eq!(card.coverage.status, CoverageStatus::Parsed);
        assert!(card.abilities.iter().any(|ability| {
            ability.spec.trigger.as_ref().is_some_and(|trigger| {
                trigger.intervening_condition
                    == Some(crate::TriggerConditionSpec::SourceChosenXAtLeast { minimum: 5 })
            })
        }));
        let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card.clone()], &linked).unwrap();
        assert!(!catalog.cards.is_empty());
        let evidence = crate::draft_evidence(&[card]).unwrap();
        let bytes = crate::compile_cardpack_artifact(&source(text), &evidence).unwrap();
        let loaded = crate::load_cardpack(&bytes).unwrap();
        assert_eq!(crate::encode_cardpack(&loaded).unwrap(), bytes);
        let mut catalog = loaded.catalog;
        let render = |catalog: &crate::DefinitionCatalog| {
            RulesTextRenderer::new(catalog, ReminderPolicy::None).render_card(catalog.cards[0].id)
        };
        let report = render(&catalog);
        assert!(report.is_complete(), "{:?}", report.errors);
        assert_eq!(report.plain_text(&catalog).unwrap(), "Ravenous");
        let draw = catalog
            .abilities
            .iter_mut()
            .find(|a| a.kind == crate::AbilityKind::Triggered)
            .unwrap();
        draw.trigger.as_mut().unwrap().intervening_condition =
            Some(crate::TriggerConditionDefinition::SourceChosenXAtLeast { minimum: 4 });
        assert!(!render(&catalog).is_complete());
    }
}

pub(crate) fn malformed_and_metadata_only_ravenous_are_refused() {
    for text in ["", "Ravenous 5", "Ravenous extra"] {
        assert!(
            crate::compile_json_line(&source(text), &crate::default_ruleset().unwrap()).is_err()
        );
    }
}
