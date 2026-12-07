use crate::{
    ReminderPolicy, RulesTextRenderer, StaticOperation, compile_oracle_fixture, default_ruleset,
};

pub(crate) fn tribute_compiles_renders_and_round_trips() {
    let rules = default_ruleset().unwrap();
    for text in [
        "Tribute 0",
        "Tribute 12",
        "Flying\nTribute 3",
        "Tribute 3 (As this creature enters, an opponent of your choice may put three +1/+1 counters on it.)\nWhen this creature enters, if tribute wasn't paid, you gain 4 life.",
        "Tribute 3\nWhen this creature enters, if tribute wasn't paid, destroy target noncreature permanent.",
        "Flying\nTribute 3\nWhen this creature enters, if tribute wasn't paid, gain control of target creature.",
        "Trample\nTribute 3\nWhen this creature enters, if tribute wasn't paid, it gains haste until end of turn.",
    ] {
        let source = serde_json::json!({"oracle_id":"00000000-0000-4000-8000-000000000804", "name":"Generic Tribute Subject", "layout":"normal", "mana_cost":"{0}", "type_line":"Creature", "power":"2", "toughness":"3", "oracle_text":text}).to_string();
        let card = compile_oracle_fixture(&source, &rules).unwrap();
        assert!(
            card.abilities.iter().any(|a| matches!(
                crate::decode_static_operation(&a.program),
                Ok(StaticOperation::Tribute { .. })
            )),
            "{text}"
        );
        let evidence = crate::draft_evidence(&[card]).unwrap_or_else(|e| panic!("{text}: {e:?}"));
        let bytes = crate::compile_oracle_fixture_artifact(&source, &evidence).unwrap();
        let loaded = crate::load_cardpack(&bytes).unwrap();
        assert_eq!(crate::encode_cardpack(&loaded).unwrap(), bytes);
        let rendered = RulesTextRenderer::new(&loaded.catalog, ReminderPolicy::None)
            .render_card(loaded.catalog.cards[0].id);
        assert!(rendered.is_complete(), "{text}: {:?}", rendered.errors);
        let plain = rendered.plain_text(&loaded.catalog).unwrap();
        assert_eq!(
            crate::normalize_oracle_for_comparison(&plain, &[]).unwrap(),
            crate::normalize_oracle_for_comparison(text, &[]).unwrap()
        );
    }
    let mut malformed = vizier_content_magic::tribute::program(3);
    malformed.kind = vizier_rules::ProgramKind::Resolution;
    assert!(vizier_content_magic::tribute::decode(&malformed).is_none());
}
