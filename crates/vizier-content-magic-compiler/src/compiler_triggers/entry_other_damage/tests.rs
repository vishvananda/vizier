use super::*;

pub(crate) fn fixed_entry_other_damage_preserves_amount_selection_and_roundtrip() {
    let ruleset = crate::default_ruleset().unwrap();
    for amount in [1, 3, 4, 7] {
        let text =
            format!("When this creature enters, it deals {amount} damage to each other creature.");
        let source = serde_json::json!({
            "oracle_id":"00000000-0000-4000-8000-000000008231", "name":"Generic Entry Pulse",
            "layout":"normal", "type_line":"Creature", "mana_cost":"{R}",
            "power":"2", "toughness":"2", "oracle_text":text,
        })
        .to_string();
        let compiled = crate::compile_oracle_fixture(&source, &ruleset).unwrap();
        let ability = &compiled.abilities[0];
        assert!(ability.spec.targets.is_empty());
        assert_eq!(
            ability.spec.effects,
            [EffectSpec::Primitive(crate::EffectPrimitive::DealDamage {
                kind: (),
                amount: crate::NumberExpr::Constant(amount),
                recipient: EffectRecipient::OtherCreatures,
            })]
        );
        let evidence = crate::draft_evidence(std::slice::from_ref(&compiled)).unwrap();
        let bytes = crate::compile_oracle_fixture_artifact(&source, &evidence).unwrap();
        let pack = crate::load_cardpack(&bytes).unwrap();
        crate::catalog_ability_shapes(&pack.catalog).unwrap();
        assert_eq!(crate::encode_cardpack(&pack).unwrap(), bytes);
        let rendered = crate::RulesTextRenderer::new(&pack.catalog, crate::ReminderPolicy::None)
            .render_card(pack.catalog.cards[0].id);
        assert!(rendered.is_complete(), "{:?}", rendered.errors);
        assert_eq!(
            rendered.plain_text(&pack.catalog).unwrap().to_lowercase(),
            text.to_lowercase()
        );
    }
}

pub(crate) fn energy_payment_lowers_gain_cost_and_bound_reflexive_without_card_identity() {
    let rules = crate::default_ruleset().unwrap();
    for amount in [1, 2, 5] {
        let text = format!(
            "Flying, haste\nWhen this creature enters, you get {}. Then you may pay one or more {{E}}. When you do, this creature deals that much damage to each other creature.",
            "{E}".repeat(amount)
        );
        let source = serde_json::json!({
            "oracle_id":"00000000-0000-4000-8000-000000008240", "name":"Generic Energy Pulse",
            "layout":"normal", "mana_cost":"{0}", "type_line":"Creature", "power":"6", "toughness":"5",
            "keywords":["Flying","Haste"], "oracle_text":text,
        }).to_string();
        let card = crate::compile_oracle_fixture(&source, &rules).unwrap();
        let evidence = crate::draft_evidence(std::slice::from_ref(&card)).unwrap();
        let bytes = crate::compile_oracle_fixture_artifact(&source, &evidence).unwrap();
        let pack = crate::load_cardpack(&bytes).unwrap();
        assert_eq!(crate::encode_cardpack(&pack).unwrap(), bytes);
        let parent = pack
            .catalog
            .abilities
            .iter()
            .find(|ability| ability.resolution_payment.is_some())
            .unwrap();
        assert!(vizier_content_magic::player_counter_payment::valid_parent(
            parent,
            &pack.catalog
        ));
        let rendered = crate::RulesTextRenderer::new(&pack.catalog, crate::ReminderPolicy::None)
            .render_card(pack.catalog.cards[0].id);
        assert!(rendered.is_complete(), "{:?}", rendered.errors);
        assert_eq!(
            rendered.plain_text(&pack.catalog).unwrap().to_lowercase(),
            text.to_lowercase()
        );
    }
}
