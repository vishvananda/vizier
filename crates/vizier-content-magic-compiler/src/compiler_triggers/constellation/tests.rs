use crate::{
    AbilityZone, PermanentType, TargetSpecPredicate, TriggerControllerScope, TriggerSubject,
};

fn constellation_effects_compile_render_and_round_trip_without_identity() {
    let ruleset = crate::default_ruleset().expect("ruleset");
    for (types, text) in [
        (
            "Creature",
            "Reach\nConstellation — Whenever an enchantment you control enters, you gain 2 life.",
        ),
        (
            "Creature",
            "Constellation — Whenever an enchantment you control enters, target player mills two cards.",
        ),
        (
            "Enchantment Creature",
            "Constellation — Whenever this creature or another enchantment you control enters, draw a card.",
        ),
        (
            "Creature",
            "Constellation — Whenever this creature or another enchantment you control enters, draw a card.",
        ),
        (
            "Creature",
            "Constellation — Whenever an enchantment you control enters, tap target creature an opponent controls.",
        ),
        (
            "Creature",
            "Whenever an enchantment you control enters, you gain 3 life.",
        ),
    ] {
        let source = serde_json::json!({"oracle_id":"00000000-0000-4000-8000-000000009001", "name":"Generic Entry Observer", "layout":"normal", "type_line":types, "oracle_text":text, "power":"1", "toughness":"4", "keywords": if text.starts_with("Reach") { vec!["Reach", "Constellation"] } else { vec!["Constellation"] }});
        let card = crate::compile_json_line(&source.to_string(), &ruleset)
            .unwrap_or_else(|e| panic!("{text}: {e:?}"));
        let trigger = card
            .abilities
            .iter()
            .find_map(|ability| ability.spec.trigger.as_ref())
            .expect("enchantment entry trigger");
        assert_eq!(trigger.to_zone, Some(AbilityZone::Battlefield));
        assert_eq!(
            trigger.controller_scope,
            TriggerControllerScope::SourceController
        );
        assert_eq!(
            trigger.object_filter,
            Some(TargetSpecPredicate::PermanentTypes(vec![
                PermanentType::Enchantment,
            ]))
        );
        let subject = if text.contains(" or another enchantment") {
            TriggerSubject::SourceOrMatching
        } else {
            TriggerSubject::Any
        };
        assert_eq!(trigger.subject, subject);
        let linked =
            crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&card)).expect("linked");
        let catalog = crate::build_catalog(vec![card], &linked).expect("catalog");
        let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(report.is_complete(), "{text}: {:?}", report.errors);
        assert_eq!(report.plain_text(&catalog).expect("text"), text);
        crate::catalog_ability_shapes(&catalog).expect("typed shapes");
        let compiled = crate::compile_json_line(&source.to_string(), &ruleset).expect("source");
        let evidence = crate::draft_evidence(&[compiled]).expect("evidence");
        let bytes =
            crate::compile_cardpack_artifact(&source.to_string(), &evidence).expect("artifact");
        let loaded = crate::load_cardpack(&bytes).expect("load");
        assert_eq!(loaded.catalog.abilities, catalog.abilities);
        assert_eq!(crate::encode_cardpack(&loaded).expect("re-encode"), bytes);
    }
}

pub(crate) fn assert_constellation_contract() {
    constellation_effects_compile_render_and_round_trip_without_identity();
}
