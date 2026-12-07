use crate::{EffectCondition, EffectSpec, GrantedKeyword};

pub(crate) fn delirium_compiles_and_renders_from_oracle_without_intrinsic_keyword() {
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000990","name":"Generic Delirium Bird","layout":"normal","mana_cost":"{1}{U}","type_line":"Creature — Bird","oracle_text":"Delirium — This creature has flying as long as there are four or more card types among cards in your graveyard.","keywords":["Delirium"],"power":"2","toughness":"2"}"#;
    let ruleset = crate::default_ruleset().expect("ruleset");
    let compiled = crate::compile_json_line(source, &ruleset).expect("delirium compiler");
    assert_eq!(compiled.abilities.len(), 1);
    let ability = &compiled.abilities[0];
    assert!(matches!(
        ability.spec.effects.as_slice(),
        [EffectSpec::Conditional {
            condition: EffectCondition::SourceControllerGraveyardCardTypesAtLeast(4),
            effect,
            otherwise: None,
        }] if matches!(effect.as_ref(), EffectSpec::StaticPowerToughness {
            keyword: Some(GrantedKeyword::Flying), ..
        })
    ));
    let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled))
        .expect("linked ruleset");
    let catalog = crate::build_catalog(vec![compiled], &linked).expect("catalog");
    let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
        .render_card(catalog.cards[0].id)
        .plain_text(&catalog)
        .expect("rules text");
    assert_eq!(
        rendered,
        "Delirium — This creature has flying as long as there are four or more card types among cards in your graveyard."
    );
}
