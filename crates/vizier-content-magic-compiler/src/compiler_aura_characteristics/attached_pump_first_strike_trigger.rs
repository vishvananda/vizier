#[cfg(test)]
pub(crate) mod tests {
    use crate::{AbilityAst, EffectSpec, GrantedKeyword};

    pub(crate) fn combined_granted_trigger_compiles_from_canonical_oracle() {
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-000000004103",
            "name": "Generic Combat Grant Aura",
            "layout": "normal",
            "type_line": "Enchantment — Aura",
            "oracle_text": "Enchant creature\nEnchanted creature gets +2/+2 and has first strike and \"Whenever this creature deals combat damage to a player, create a 1/1 white Human Soldier creature token.\"",
        }).to_string();
        let ruleset = crate::default_ruleset().unwrap();
        let compiled = crate::compile_json_line(&source, &ruleset).expect("combined Aura compiles");
        assert!(compiled.abilities.iter().any(|ability| matches!(
            ability.spec.effects.as_slice(),
            [EffectSpec::StaticPowerToughness {
                power: 2,
                toughness: 2,
                keyword: Some(GrantedKeyword::FirstStrike),
                ..
            }]
        )));
        assert!(compiled.abilities.iter().any(|ability| matches!(
            &ability.ast,
            AbilityAst::StaticGrantAbility { granted, .. } if matches!(
                granted.as_ref(),
                AbilityAst::TriggeredEffects { effects, .. } if matches!(
                    effects.as_slice(),
                    [EffectSpec::CreateToken { .. }]
                )
            )
        )));
        let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled)).unwrap();
        let catalog = crate::build_catalog(vec![compiled.clone()], &linked).unwrap();
        let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(
            report.is_complete(),
            "{:?}\nabilities: {:#?}",
            report.errors,
            catalog.abilities
        );
        let evidence = crate::draft_evidence(&[compiled]).unwrap();
        let artifact = crate::compile_cardpack_artifact(&source, &evidence).unwrap();
        let loaded = crate::load_cardpack(&artifact).unwrap();
        assert_eq!(crate::encode_cardpack(&loaded).unwrap(), artifact);
        let rendered = crate::RulesTextRenderer::new(&loaded.catalog, crate::ReminderPolicy::None)
            .render_card(loaded.catalog.cards[0].id);
        assert!(rendered.is_complete(), "{:?}", rendered.errors);
        assert_eq!(
            rendered.plain_text(&loaded.catalog).unwrap(),
            "Enchant creature\nEnchanted creature gets +2/+2 and has first strike and \"Whenever this creature deals combat damage to a player, create a 1/1 white Human Soldier creature token.\""
        );
    }
}
