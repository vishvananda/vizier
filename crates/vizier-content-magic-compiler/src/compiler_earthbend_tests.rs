use super::*;

pub(crate) fn earthbend_oracle_forms_compile_render_and_artifact_round_trip() {
    let ruleset = crate::default_ruleset().unwrap();
    for (kind, oracle) in [
        (
            "Sorcery",
            "Earthbend 4. (Target land you control becomes a 0/0 creature with haste that's still a land. Put four +1/+1 counters on it. When it dies or is exiled, return it to the battlefield tapped.)",
        ),
        (
            "Sorcery",
            "Earthbend 3, then earthbend 3. You gain 3 life. (To earthbend 3, target land you control becomes a 0/0 creature with haste that's still a land. Put three +1/+1 counters on it. When it dies or is exiled, return it to the battlefield tapped.)",
        ),
        (
            "Creature — Human",
            "When this creature dies, earthbend 2. (Target land you control becomes a 0/0 creature with haste that's still a land. Put two +1/+1 counters on it. When it dies or is exiled, return it to the battlefield tapped.)",
        ),
        ("Enchantment", "When this enchantment enters, earthbend 2."),
        (
            "Creature — Human Ally",
            "Whenever another Ally you control enters, earthbend 1. (Target land you control becomes a 0/0 creature with haste that's still a land. Put a +1/+1 counter on it. When it dies or is exiled, return it to the battlefield tapped.)",
        ),
    ] {
        let source = serde_json::json!({ "oracle_id":"00000000-0000-4000-8000-00000000eb01",
            "name":"Generic Earthbender", "layout":"normal", "type_line":kind,
            "oracle_text":oracle, "power": if kind.starts_with("Creature") {Some("1")} else {None},
            "toughness": if kind.starts_with("Creature") {Some("1")} else {None}, "keywords":["Earthbend"] }).to_string();
        let card = crate::compile_oracle_fixture(&source, &ruleset).unwrap();
        let delayed = card
            .abilities
            .iter()
            .find(|ability| ability.mechanic_id == "internal.earthbend_return")
            .expect("earthbend return");
        assert!(!delayed.intrinsic);
        assert_eq!(
            delayed.trigger_captures.as_deref(),
            Some([crate::TriggerCapture::ZoneChangeSuccessor].as_slice())
        );
        if oracle.starts_with("Whenever another Ally") {
            let trigger = card.abilities[0]
                .spec
                .trigger
                .as_ref()
                .expect("Ally entry trigger");
            assert_eq!(
                trigger.object_filter,
                Some(TargetSpecPredicate::PermanentSubtype("Ally".to_owned()))
            );
            assert_eq!(
                trigger.controller_scope,
                TriggerControllerScope::SourceController
            );
            assert!(trigger.exclude_source);
        }
        let evidence = crate::draft_evidence(&[card]).unwrap();
        let bytes = crate::compile_oracle_fixture_artifact(&source, &evidence).unwrap();
        let loaded = crate::load_cardpack(&bytes).unwrap();
        let catalog = &loaded.catalog;
        let rendered = crate::RulesTextRenderer::new(catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(rendered.is_complete(), "{:?}", rendered.errors);
        let stripped = crate::compiler_reminder::strip(oracle).unwrap();
        assert_eq!(rendered.plain_text(catalog).unwrap(), stripped.trim_end());
    }
}
