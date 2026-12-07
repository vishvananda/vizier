use crate::{
    ReminderPolicy, RulesTextRenderer, build_catalog, compile_oracle_fixture, default_ruleset,
    ruleset_for_cards,
};

#[test]
pub(crate) fn spell_mastery_composes_typed_effects_and_renders_without_card_dispatch() {
    let ruleset = default_ruleset().unwrap();
    for (index, text) in [
        "Destroy target creature.\nSpell mastery — If there are two or more instant and/or sorcery cards in your graveyard, you gain 2 life.",
        "Counter target spell unless its controller pays {3}.\nSpell mastery — If there are two or more instant and/or sorcery cards in your graveyard, scry 2.",
        "Generic Mastery deals 2 damage to target creature.\nSpell mastery — If there are two or more instant and/or sorcery cards in your graveyard, Generic Mastery deals 3 damage instead.",
        "Generic Mastery deals 4 damage to any target.\nSpell mastery — If there are two or more instant and/or sorcery cards in your graveyard, this spell can't be countered.",
        "You gain 6 life.\nSpell mastery — If there are two or more instant and/or sorcery cards in your graveyard, draw two cards.",
    ].into_iter().enumerate() {
        let source = serde_json::json!({"oracle_id": format!("00000000-0000-4000-8000-{:012x}", 2300+index),
            "name":"Generic Mastery", "layout":"normal", "type_line":"Instant", "mana_cost":"{0}", "oracle_text":text, "keywords": if text.contains("scry") { vec!["Spell mastery", "Scry"] } else { vec!["Spell mastery"] }}).to_string();
        let compiled = compile_oracle_fixture(&source, &ruleset).expect(text);
        assert!(compiled.abilities.iter().any(|a| vizier_content_magic::source_count_condition::decode_source_count_branch(&a.program).is_some()), "{text}");
        let linked = ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled)).unwrap();
        let catalog = build_catalog(vec![compiled], &linked).expect("catalog");
        let report = RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
        assert!(report.is_complete(), "{text}: {:?}", report.errors);
        assert_eq!(report.plain_text(&catalog).unwrap(), text);
    }
}

pub(crate) fn spell_mastery_near_miss_and_metadata_do_not_grant_the_condition() {
    let ruleset = default_ruleset().unwrap();
    let mut source = serde_json::json!({"oracle_id":"00000000-0000-4000-8000-000000000990", "name":"Generic Life", "layout":"normal", "type_line":"Instant", "oracle_text":"You gain 2 life.", "keywords":["Spell mastery"]});
    let card = compile_oracle_fixture(&source.to_string(), &ruleset).unwrap();
    assert!(card.abilities.iter().all(|ability| {
        vizier_content_magic::source_count_condition::decode_source_count_branch(&ability.program)
            .is_none()
    }));
    for condition in [
        "there is one instant and/or sorcery card in your graveyard",
        "there are two or more instant and/or sorcery cards in an opponent's graveyard",
        "there are two or more instant cards in your graveyard",
    ] {
        source["oracle_text"] =
            format!("You gain 6 life.\nSpell mastery — If {condition}, draw two cards.").into();
        assert!(
            compile_oracle_fixture(&source.to_string(), &ruleset).is_err(),
            "{condition}"
        );
    }
}
