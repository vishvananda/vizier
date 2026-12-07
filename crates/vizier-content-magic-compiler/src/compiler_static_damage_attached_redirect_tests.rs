use crate::{
    StaticDamageCondition, StaticDamageOutcome, StaticDamageRecipient, StaticDamageSource,
    StaticRestriction,
};

pub(super) fn generic_aura_damage_redirect_and_attached_scaling_compile_and_render() {
    let text = "Enchant creature you control\nEnchanted creature gets +2/+2 for each Aura and Equipment attached to it.\nAll damage that would be dealt to you is dealt to enchanted creature instead.";
    let source = serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-000000000931",
        "name": "Generic Attached Damage Ward",
        "layout": "normal",
        "mana_cost": "{3}{W}",
        "type_line": "Enchantment — Aura",
        "oracle_text": text,
    })
    .to_string();
    let ruleset = crate::default_ruleset().expect("ruleset");
    let card = crate::compile_oracle_fixture(&source, &ruleset)
        .unwrap_or_else(|error| panic!("{error:#?}"));
    let linked =
        crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&card)).expect("linked ruleset");
    let catalog = crate::build_catalog(vec![card.clone()], &linked).expect("catalog");
    let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
        .render_card(catalog.cards[0].id);
    assert!(report.is_complete(), "{:#?}", report.errors);
    let evidence = crate::draft_evidence(&[card]).expect("evidence");
    let artifact = crate::compile_oracle_fixture_artifact(&source, &evidence)
        .unwrap_or_else(|error| panic!("{error:#?}"));
    let loaded = crate::load_cardpack(&artifact).expect("cardpack");
    let report = crate::RulesTextRenderer::new(&loaded.catalog, crate::ReminderPolicy::None)
        .render_card(loaded.catalog.cards[0].id);
    assert!(report.is_complete(), "{:?}", report.errors);
    assert_eq!(report.plain_text(&loaded.catalog).unwrap(), text);
}

pub(super) fn attached_damage_shapes_round_trip() {
    for (text, redirect) in [
        (
            "Enchant creature\nAll damage that would be dealt to you is dealt to enchanted creature instead.",
            Some((
                StaticDamageRecipient::Controller,
                StaticDamageOutcome::RedirectToAttachedObject,
            )),
        ),
        (
            "Enchant creature\nAll damage that would be dealt to enchanted creature is dealt to its controller instead.",
            Some((
                StaticDamageRecipient::AttachedObject,
                StaticDamageOutcome::RedirectToAttachedObjectController,
            )),
        ),
        (
            "Enchant creature\nYou control enchanted creature.\nAt the beginning of your upkeep, enchanted creature deals 1 damage to its owner.",
            None,
        ),
        (
            "Enchant creature\nWhenever enchanted creature is dealt damage, this Aura deals that much damage to that creature's controller.",
            None,
        ),
    ] {
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-000000000937",
            "name": "Generic Damage Aura", "layout": "normal",
            "type_line": "Enchantment — Aura", "oracle_text": text,
        })
        .to_string();
        let compiled =
            crate::compile_oracle_fixture(&source, &crate::default_ruleset().unwrap()).unwrap();
        if let Some((recipient, outcome)) = redirect {
            assert_eq!(
                crate::decode_static_restriction(&compiled.abilities[1].program),
                Ok(StaticRestriction::DamageInterception {
                    source: StaticDamageSource::Any,
                    recipient,
                    condition: StaticDamageCondition::Always,
                    outcome,
                })
            );
        }
        let evidence = crate::draft_evidence(&[compiled]).unwrap();
        let artifact = crate::compile_oracle_fixture_artifact(&source, &evidence).unwrap();
        let catalog = crate::load_cardpack(&artifact).unwrap().catalog;
        let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(report.is_complete(), "{:?}", report.errors);
        assert_eq!(report.plain_text(&catalog).unwrap(), text);
    }
}
