#[cfg(test)]
fn assert_full_composite_roundtrips() {
    let rules = crate::default_ruleset().unwrap();
    for (index, clause) in [
        "Enchanted creature gets +2/+2 and has \"{U}: This creature gains flying until end of turn.\"",
        "Enchanted creature gets +2/+2 and has \"{2}{R}: Target creature can't block this creature this turn.\"",
        "Enchanted creature gets -1/-1 and has \"{T}: Target creature gets -1/-1 until end of turn.\"",
    ].iter().enumerate() {
        let row = serde_json::json!({"oracle_id": format!("00000000-0000-4000-8000-{:012}", 10400 + index),
            "name": "Generic Combined Aura", "layout": "normal", "mana_cost": "{2}",
            "type_line": "Enchantment — Aura", "oracle_text": format!("Enchant creature\n{clause}")});
        let source = row.to_string();
        let card = crate::compile_oracle_fixture(&source, &rules).unwrap();
        assert!(card.abilities.iter().any(|ability| matches!(
            ability.spec.effects.as_slice(),
            [crate::EffectSpec::StaticPowerToughness { .. }]
        )));
        assert!(card.abilities.iter().any(|ability| matches!(
            &ability.ast,
            crate::AbilityAst::StaticGrantAbility { granted, .. }
                if matches!(granted.as_ref(), crate::AbilityAst::ActivatedEffects { .. })
        )));
        let evidence = crate::draft_evidence(&[card]).unwrap();
        let bytes = crate::compile_oracle_fixture_artifact(&source, &evidence).unwrap();
        let loaded = crate::load_cardpack(&bytes).unwrap();
        assert_eq!(crate::encode_cardpack(&loaded).unwrap(), bytes);
        let report = crate::RulesTextRenderer::new(&loaded.catalog, crate::ReminderPolicy::None)
            .render_card(loaded.catalog.cards[0].id);
        assert!(report.is_complete(), "{:?}", report.errors);
        let rendered = report.plain_text(&loaded.catalog).unwrap();
        assert_eq!(rendered, format!("Enchant creature\n{clause}"));
    }
}

#[cfg(test)]
pub(crate) mod tests {
    pub(crate) fn parses_attached_power_toughness_and_activated_ability_together() {
        super::assert_full_composite_roundtrips();
    }

    pub(crate) fn rejects_a_clause_with_an_unsupported_embedded_ability() {
        let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000010403","name":"Generic Combined Aura","layout":"normal","type_line":"Enchantment — Aura","oracle_text":"Enchant creature\nEnchanted creature gets +2/+2 and has \"{U}: An unsupported sentence.\""}"#;
        assert!(crate::compile_oracle_fixture(source, &crate::default_ruleset().unwrap()).is_err());
    }
}
