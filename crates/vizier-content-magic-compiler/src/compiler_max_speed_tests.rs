use crate::{
    ReminderPolicy, RulesTextRenderer, build_catalog, compile_json_line, default_ruleset,
    ruleset_for_cards,
};

pub(crate) fn max_speed_compiles_and_renders_typed_conditional_abilities() {
    let ruleset = default_ruleset().unwrap();
    for (index, body) in [
        "{T}: Add {R}{R}.",
        "{T}: Add {C}{C}.",
        "{1}: Draw a card.",
        "{3}, Exile this card from your graveyard: Draw a card.",
        "This creature gets +1/+2.",
        "This creature gets +3/+5.",
        "This creature has lifelink.",
        "This creature has flying.",
        "When this creature enters, draw a card.",
    ]
    .into_iter()
    .enumerate()
    {
        let text = format!("Start your engines!\nMax speed — {body}");
        let source = serde_json::json!({
            "oracle_id": format!("00000000-0000-4000-8000-{:012x}", 12000 + index),
            "name": "Generic Max Speed Subject", "layout": "normal", "mana_cost": "{2}",
            "type_line": "Artifact Creature", "power": "2", "toughness": "3",
            "oracle_text": text, "keywords": ["Start your engines!", "Max speed"]
        });
        let card = compile_json_line(&source.to_string(), &ruleset).unwrap();
        assert!(
            !card
                .card
                .keywords
                .iter()
                .any(|keyword| keyword == "Max speed")
        );
        let evidence = crate::draft_evidence(std::slice::from_ref(&card)).unwrap();
        let artifact = crate::compile_cardpack_artifact(&source.to_string(), &evidence).unwrap();
        let loaded = crate::load_cardpack(&artifact).unwrap();
        assert_eq!(crate::encode_cardpack(&loaded).unwrap(), artifact);
        let linked = ruleset_for_cards(&ruleset, std::slice::from_ref(&card)).unwrap();
        let catalog = build_catalog(vec![card], &linked).unwrap();
        assert!(
            catalog
                .abilities
                .iter()
                .any(
                    |ability| ability
                        .static_contributions
                        .iter()
                        .any(|contribution| contribution
                            .condition
                            .as_ref()
                            .is_some_and(|condition| condition.quantifier
                                == crate::PermanentSetQuantifier::SourceControllerMaxSpeed))
                )
        );
        let report =
            RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
        assert!(report.is_complete(), "{:?}", report.errors);
        assert_eq!(report.plain_text(&catalog).unwrap(), text);
    }
}

#[test]
fn max_speed_self_grant_preserves_graveyard_scope_and_roundtrips() {
    let text =
        "Start your engines!\nMax speed — {3}, Exile this card from your graveyard: Draw a card.";
    let source = serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-000000012198",
        "name": "Generic Graveyard Speed Subject", "layout": "normal",
        "mana_cost": "{2}", "type_line": "Creature", "power": "2", "toughness": "2",
        "oracle_text": text, "keywords": ["Start your engines!", "Max speed"]
    })
    .to_string();
    let ruleset = default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, card) =
        compiler.compile_with_path(&serde_json::from_str(&source).unwrap(), &ruleset);
    assert_eq!(path, crate::oracle_node::CompilePath::Node);
    let card = card.unwrap();
    let grant = card
        .abilities
        .iter()
        .find(|a| a.static_condition == Some(crate::EffectCondition::SourceControllerMaxSpeed))
        .expect("speed condition");
    assert!(grant.spec.effects.is_empty());
    assert!(
        grant
            .static_selector
            .as_ref()
            .is_some_and(|s| s.object_relation == crate::StaticObjectRelation::Source)
    );
    let companion = card
        .abilities
        .iter()
        .find(|a| !a.intrinsic && a.spec.activation.is_some())
        .expect("max speed grants an activated ability");
    assert_eq!(companion.ordinal, u32::MAX - grant.ordinal);
    assert_eq!(
        companion.spec.activation.as_ref().unwrap().active_zones,
        Some(vec![crate::AbilityZone::Graveyard])
    );
    let linked = ruleset_for_cards(&ruleset, std::slice::from_ref(&card)).unwrap();
    let catalog = build_catalog(vec![card.clone()], &linked).unwrap();
    for ability in &catalog.abilities {
        if !ability.static_contributions.is_empty() || ability.activation.is_some() {
            assert_eq!(
                ability.active_zones.zones,
                vec![crate::AbilityZone::Graveyard]
            );
        }
    }
    let evidence = crate::draft_evidence(&[card]).unwrap();
    let artifact = crate::compile_cardpack_artifact(&source, &evidence).unwrap();
    let loaded = crate::load_cardpack(&artifact).unwrap();
    assert_eq!(crate::encode_cardpack(&loaded).unwrap(), artifact);
    let report =
        RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
    assert!(report.is_complete(), "{:?}", report.errors);
    assert_eq!(report.plain_text(&catalog).unwrap(), text);
}
