pub(super) fn compiles_tap_untapped_creature_cost_for_attached_untap() {
    let source = serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000c904",
        "name": "Generic Dominion Aura",
        "layout": "normal",
        "type_line": "Enchantment — Aura",
        "mana_cost": "{U}{U}",
        "keywords": ["Enchant"],
        "oracle_text": "Enchant creature\n{1}, Tap an untapped creature you control: Untap enchanted creature."
    })
    .to_string();
    crate::compiler::assert_packet_artifact_round_trip(&source);
    let rules = crate::default_ruleset().expect("ruleset");
    let compiled = crate::compile_json_line(&source, &rules).expect("attached untap ability");
    let ability = compiled
        .abilities
        .iter()
        .find(|ability| ability.spec.kind == crate::AbilityKind::Activated)
        .expect("attached untap ability");
    assert!(matches!(
        ability.spec.additional_costs.as_slice(),
        [crate::AdditionalCostSpec::Exhaust(
            crate::TargetSpecPredicate::PermanentCharacteristics {
                required_types,
                required_subtypes,
                controller: crate::TargetSpecControllerRelation::SourceController,
                ..
            }
        )] if required_types == &[crate::PermanentType::Creature]
            && required_subtypes.is_empty()
    ));
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&compiled)).unwrap();
    let catalog = crate::build_catalog(vec![compiled], &linked).expect("catalog");
    let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
        .render_card(catalog.cards[0].id);
    assert!(rendered.is_complete(), "{:?}", rendered.errors);
    assert_eq!(
        rendered.plain_text(&catalog).unwrap(),
        "Enchant creature\n{1}, Tap an untapped creature you control: Untap enchanted creature."
    );
}
