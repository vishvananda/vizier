use crate::{AbilityAst, EffectSpec, StaticObjectRelation, StaticPermanentEffect};

pub(crate) fn honest_work_oracle_compiles_as_typed_aura_support() {
    let source = serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-000000000c91",
        "name": "Generic Counter Clearing Aura",
        "layout": "normal",
        "mana_cost": "{U}",
        "type_line": "Enchantment — Aura",
        "oracle_text": "Enchant creature an opponent controls\nWhen this Aura enters, tap enchanted creature and remove all counters from it.\nEnchanted creature loses all abilities and is a Citizen with base power and toughness 1/1 and \"{T}: Add {C}\" named Humble Merchant. (It loses all other creature types and names.)",
        "colors": ["U"],
        "keywords": ["Enchant"]
    })
    .to_string();
    let ruleset = crate::default_ruleset().expect("default ruleset");
    let card = crate::compile_oracle_fixture(&source, &ruleset)
        .unwrap_or_else(|failure| panic!("{:#?}", failure.diagnostics));
    assert_named_attached_creature_rewrite(&card);
    let catalog = crate::compile_catalog(
        &ruleset,
        vec![card.clone()],
        None,
        crate::CatalogRulesTextPolicy::RequireComplete,
    )
    .unwrap_or_else(|failure| panic!("{failure:#?}"));
    let definition_catalog = &catalog.catalog;
    let rendered = crate::RulesTextRenderer::new(definition_catalog, crate::ReminderPolicy::None)
        .render_card(definition_catalog.cards[0].id)
        .plain_text(definition_catalog)
        .expect("render canonical Oracle text");
    let expected = serde_json::from_str::<serde_json::Value>(&source).unwrap()["oracle_text"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_eq!(rendered, expected);
    let evidence = crate::draft_evidence(&[card]).unwrap();
    let bytes = crate::compile_oracle_fixture_artifact(&source, &evidence).unwrap();
    let loaded = crate::load_cardpack(&bytes).unwrap();
    assert_eq!(loaded.catalog.abilities, definition_catalog.abilities);
    assert_eq!(crate::encode_cardpack(&loaded).unwrap(), bytes);
}

fn assert_named_attached_creature_rewrite(card: &crate::CompiledCard) {
    let parts = card
        .abilities
        .iter()
        .filter(|ability| {
            matches!(
                ability.ast,
                AbilityAst::StaticEffects { .. } | AbilityAst::StaticGrantAbility { .. }
            )
        })
        .collect::<Vec<_>>();
    assert_eq!(parts.len(), 3);
    let AbilityAst::StaticEffects { effects, .. } = &parts[0].ast else {
        panic!("continuous characteristic effect");
    };
    assert!(matches!(
        &effects[0],
        EffectSpec::StaticSelectedPermanentEffects { effects, .. }
            if effects.contains(&StaticPermanentEffect::ChangeCardTypes {
                card_types: vec![crate::PermanentType::Creature],
                subtype: Some("Citizen".to_owned()),
                type_change: crate::CardTypeChangeMode::RetainCardTypesReplaceCreatureSubtypes,
            })
    ));
    assert!(matches!(
        &effects[0],
        EffectSpec::StaticSelectedPermanentEffects { effects, .. }
            if effects.contains(&StaticPermanentEffect::SetBasePowerToughness { power: 1, toughness: 1 })
                && effects.contains(&StaticPermanentEffect::SetCardName("Humble Merchant".to_owned()))
    ));

    assert!(matches!(
        &parts[1].ast,
        AbilityAst::StaticEffects { effects, .. }
            if matches!(effects.as_slice(), [EffectSpec::StaticRemoveAllAbilities { .. }])
    ));
    let AbilityAst::StaticGrantAbility {
        selector, granted, ..
    } = &parts[2].ast
    else {
        panic!("attached activated ability grant");
    };
    assert_eq!(
        selector.object_relation,
        StaticObjectRelation::AttachedToSource
    );
    let AbilityAst::ActivatedEffects {
        activation,
        effects,
        ..
    } = granted.as_ref()
    else {
        panic!("granted activated ability");
    };
    assert!(activation.taps_source);
    assert!(activation.mana_ability);
    assert!(!effects.is_empty());
}
