//! Optional private hand selection when an Aura enters.

#[cfg(test)]
pub(crate) mod tests {
    pub(crate) fn aura_entry_optional_nonland_discard_is_typed_and_targeted() {
        let source = r#"{"oracle_id":"00000000-0000-4000-8000-00000000fa31","name":"Generic Private Choice Aura","layout":"normal","type_line":"Enchantment — Aura","oracle_text":"Enchant creature\nWhen this Aura enters, look at target player's hand. You may choose a nonland card from it. That player discards that card.","keywords":["Enchant"]}"#;
        let card = crate::compile_oracle_fixture(source, &crate::default_ruleset().unwrap())
            .expect("optional hand choice");
        let ability = card
            .abilities
            .iter()
            .find(|ability| ability.spec.trigger.is_some())
            .expect("entry trigger");
        let trigger = ability.spec.trigger.as_ref().unwrap();
        assert_eq!(trigger.event, crate::TriggerEventKind::ZoneChange);
        assert_eq!(trigger.subject, crate::TriggerSubject::Source);
        assert_eq!(trigger.to_zone, Some(crate::AbilityZone::Battlefield));
        assert_eq!(ability.spec.targets.len(), 1);
        assert_eq!(
            ability.spec.targets[0].predicate,
            crate::TargetSpecPredicate::Player
        );
    }

    pub(crate) fn private_optional_discard_artifact_and_rules_text_roundtrip() {
        let oracle = "Enchant creature\nWhen this Aura enters, look at target player's hand. You may choose a nonland card from it. That player discards that card.";
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-00000000fa31",
            "name": "Generic Private Choice Aura", "layout": "normal",
            "type_line": "Enchantment — Aura", "oracle_text": oracle, "keywords": ["Enchant"],
        })
        .to_string();
        let card =
            crate::compile_oracle_fixture(&source, &crate::default_ruleset().unwrap()).unwrap();
        let evidence = crate::draft_evidence(&[card]).unwrap();
        let bytes = crate::compile_oracle_fixture_artifact(&source, &evidence).unwrap();
        let loaded = crate::load_cardpack(&bytes).unwrap();
        assert_eq!(crate::encode_cardpack(&loaded).unwrap(), bytes);
        let report = crate::RulesTextRenderer::new(&loaded.catalog, crate::ReminderPolicy::None)
            .render_card(loaded.catalog.cards[0].id);
        assert!(report.is_complete(), "{:?}", report.errors);
        assert_eq!(report.plain_text(&loaded.catalog).unwrap(), oracle);
    }
}
