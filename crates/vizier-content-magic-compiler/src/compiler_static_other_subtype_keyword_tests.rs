use crate::{GrantedKeyword, StaticControllerScope, StaticObjectRelation};

pub(super) fn other_subtype_keyword_grant_uses_the_controlled_other_selector() {
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-00000000e571","name":"Generic Giant Lord","layout":"normal","mana_cost":"{3}{R}{R}","type_line":"Creature — Giant Warrior","oracle_text":"Other Giants you control have double strike.","power":"2","toughness":"5"}"#;
    let ruleset = crate::default_ruleset().expect("default ruleset");
    let compiled = crate::compile_json_line(source, &ruleset).expect("giant keyword grant");

    let evidence = crate::draft_evidence(std::slice::from_ref(&compiled)).expect("evidence");
    let bytes = crate::compile_cardpack_artifact(source, &evidence).expect("artifact");
    let loaded = crate::load_cardpack(&bytes).expect("loaded artifact");
    let rendered = crate::RulesTextRenderer::new(&loaded.catalog, crate::ReminderPolicy::None)
        .render_card(loaded.catalog.cards[0].id)
        .plain_text(&loaded.catalog)
        .expect("rendered keyword grant");
    assert_eq!(rendered, "Other Giants you control have double strike.");
    assert_eq!(compiled.abilities.len(), 1);
    let ability = &compiled.abilities[0];
    let selector = ability.static_selector.as_ref().expect("typed selector");
    assert_eq!(selector.subtypes, ["Giant"]);
    assert_eq!(selector.controller, StaticControllerScope::SourceController);
    assert_eq!(
        selector.object_relation,
        StaticObjectRelation::OtherThanSource
    );
    assert!(ability.keywords.contains(&GrantedKeyword::DoubleStrike));
}

pub(super) fn explicit_creature_subject_preserves_the_subtype() {
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000a47","name":"Generic Static Fixture","layout":"normal","type_line":"Enchantment","mana_cost":"{2}","oracle_text":"Other Minotaur creatures you control have deathtouch."}"#;
    let ruleset = crate::default_ruleset().expect("ruleset");
    let card = crate::compile_oracle_fixture(source, &ruleset).expect("keyword grant");
    let compiled = &card.abilities[0];
    let selector = compiled.static_selector.as_ref().expect("typed selector");
    assert_eq!(selector.subtypes, ["Minotaur"]);
    assert_eq!(selector.permanent_types, [crate::PermanentType::Creature]);
    assert_eq!(selector.controller, StaticControllerScope::SourceController);
    assert_eq!(
        selector.object_relation,
        StaticObjectRelation::OtherThanSource
    );
    assert!(compiled.keywords.contains(&GrantedKeyword::Deathtouch));
}
