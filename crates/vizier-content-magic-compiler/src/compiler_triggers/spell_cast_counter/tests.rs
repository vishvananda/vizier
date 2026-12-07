use super::*;

pub(crate) fn subtype_cast_counter_compiles_without_card_identity() {
    let rules = crate::default_ruleset().unwrap();
    for (types, subject) in [
        ("Creature — Spirit", "this creature"),
        ("Artifact", "this artifact"),
    ] {
        let text = format!(
            "Whenever you cast a Spirit or Arcane spell, you may put a ki counter on {subject}."
        );
        let source = serde_json::json!({"oracle_id":"00000000-0000-4000-8000-00000000b471", "name":"Generic Ki Observer", "layout":"normal", "type_line":types, "oracle_text":text, "power":"2", "toughness":"2"}).to_string();
        let compiled = crate::compile_oracle_fixture(&source, &rules).unwrap();
        let evidence = crate::draft_evidence(std::slice::from_ref(&compiled)).unwrap();
        let bytes = crate::compile_oracle_fixture_artifact(&source, &evidence).unwrap();
        let pack = crate::load_cardpack(&bytes).unwrap();
        let report = crate::RulesTextRenderer::new(&pack.catalog, crate::ReminderPolicy::None)
            .render_card(pack.catalog.cards[0].id);
        assert!(report.is_complete(), "{:?}", report.errors);
        assert_eq!(report.plain_text(&pack.catalog).unwrap(), text);
        assert_eq!(
            compiled.abilities[0]
                .spec
                .trigger
                .as_ref()
                .unwrap()
                .object_filter,
            Some(crate::TargetSpecPredicate::SpellSubtypes(vec![
                "Spirit".into(),
                "Arcane".into()
            ]))
        );
        assert!(matches!(
            compiled.abilities[0].spec.effects.as_slice(),
            [EffectSpec::Primitive(
                EffectPrimitive::ChangeObjectCounters {
                    optional: true,
                    counter: Some(crate::CounterKind::Ki),
                    amount: CounterChangeAmount::Fixed(1),
                    recipient: EffectRecipient::Source
                }
            )]
        ));
    }
}
