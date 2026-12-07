use crate::{
    ReminderPolicy, RulesTextRenderer, compile_cardpack_artifact, compile_json_line,
    default_ruleset, draft_evidence, load_cardpack,
};

pub(crate) fn ferocious_variants_compile_roundtrip_and_render() {
    for (kind, text) in [
        (
            "Instant",
            "You gain 5 life.\nFerocious — You gain 10 life instead if you control a creature with power 4 or greater.",
        ),
        (
            "Creature",
            "{T}: Add {G}.\nFerocious — {T}: Add {G}{G}. Activate only if you control a creature with power 4 or greater.",
        ),
        (
            "Creature",
            "Ferocious — This creature enters with a +1/+1 counter on it if you control a creature with power 4 or greater.",
        ),
        (
            "Creature",
            "Deathtouch\nFerocious — Whenever this creature attacks while you control a creature with power 4 or greater, you gain 2 life.",
        ),
    ] {
        let source = serde_json::json!({"oracle_id":"00000000-0000-4000-8000-000000007401", "name":"Generic Ferocious", "layout":"normal", "type_line":kind, "oracle_text":text, "power":"3", "toughness":"3", "keywords": if text.contains("Deathtouch") { vec!["Deathtouch", "Ferocious"] } else { vec!["Ferocious"] }}).to_string();
        let compiled = compile_json_line(&source, &default_ruleset().unwrap()).expect(text);
        assert!(
            compiled.coverage.status != crate::CoverageStatus::Unsupported,
            "{:?}",
            compiled.coverage
        );
        let diagnostic = format!("{:?}", compiled.abilities);
        let evidence = draft_evidence(&[compiled]).unwrap();
        let bytes = compile_cardpack_artifact(&source, &evidence)
            .unwrap_or_else(|error| panic!("{error:?}: {diagnostic}"));
        let loaded = load_cardpack(&bytes).unwrap();
        let report = RulesTextRenderer::new(&loaded.catalog, ReminderPolicy::None)
            .render_card(loaded.catalog.cards[0].id);
        assert!(report.is_complete(), "{text}: {:?}", report.errors);
        assert_eq!(report.plain_text(&loaded.catalog).unwrap(), text);
    }
}

#[test]
fn merged_activation_and_observation_conditions_roundtrip_without_tag_aliasing() {
    use vizier_content_magic::{ActivationConditionValue, TriggerObservationCondition};
    crate::compiler_addendum::tests::assert_addendum_contract();
    let texts = [
        "{T}: Add {G}. Activate only if you control three or more creatures with different powers.",
        "Ferocious — {T}: Add {G}{G}. Activate only if you control a creature with power 4 or greater.",
        "Whenever this creature attacks while you control a creature with power 4 or greater, you gain 2 life.",
        "Whenever this creature attacks while saddled, create a Treasure token.",
    ];
    let source = texts.into_iter().enumerate().map(|(index, text)| {
        serde_json::json!({"oracle_id":format!("00000000-0000-4000-8000-{:012}", 7500 + index), "name":format!("Generic Condition {index}"), "layout":"normal", "type_line":"Creature", "oracle_text":text, "power":"3", "toughness":"3"}).to_string()
    }).collect::<Vec<_>>().join("\n");
    let ruleset = default_ruleset().unwrap();
    let cards = source
        .lines()
        .map(|line| crate::compile_oracle_fixture(line, &ruleset).unwrap())
        .collect::<Vec<_>>();
    let evidence = draft_evidence(&cards).unwrap();
    let artifact = crate::compile_oracle_fixture_artifact(&source, &evidence).unwrap();
    let pack = load_cardpack(&artifact).unwrap();
    let conditions = pack
        .catalog
        .abilities
        .iter()
        .filter_map(|a| a.activation.as_ref())
        .flat_map(|a| &a.conditions)
        .map(|c| c.value)
        .collect::<Vec<_>>();
    assert_eq!(
        conditions,
        [
            ActivationConditionValue::ActivatorDistinctCreaturePowerCount,
            ActivationConditionValue::ActivatorControlsCreaturePowerAtLeast(4)
        ]
    );
    let observations = pack
        .catalog
        .abilities
        .iter()
        .filter_map(|a| a.trigger.as_ref())
        .map(|t| t.observation_condition.clone())
        .collect::<Vec<_>>();
    assert_eq!(
        observations,
        [
            Some(TriggerObservationCondition::ControllerControlsCreaturePowerAtLeast(4)),
            Some(TriggerObservationCondition::SourceSaddled),
        ]
    );
    let bytes = crate::encode_cardpack(&pack).unwrap();
    let reloaded = load_cardpack(&bytes).unwrap();
    assert_eq!(reloaded.catalog, pack.catalog);
}
