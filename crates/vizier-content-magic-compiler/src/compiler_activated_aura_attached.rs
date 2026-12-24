#[cfg(test)]
pub(super) fn compiles_and_renders_the_full_attached_aura_oracle_text() {
    let ruleset = crate::default_ruleset().expect("default ruleset");
    for (oracle_id, name, mana_cost, oracle_text) in [
        (
            "e649614a-ff23-4234-92f4-6f564cbfe648",
            "Ocular Halo",
            "{3}{U}",
            "Enchant creature\nEnchanted creature has \"{T}: Draw a card.\"\n{W}: Enchanted creature gains vigilance until end of turn.",
        ),
        (
            "3a869ec0-c3ea-49a8-8586-d7e54e62a734",
            "Daily Regimen",
            "{W}",
            "Enchant creature\n{1}{W}: Put a +1/+1 counter on enchanted creature.",
        ),
        (
            "389b6d77-47ab-43a3-99d1-dcc762939cc4",
            "Torture",
            "{B}",
            "Enchant creature\n{1}{B}: Put a -1/-1 counter on enchanted creature.",
        ),
        (
            "988aaf54-2e46-4afc-ae37-b0a01191a1f1",
            "Dream Coat",
            "{U}",
            "Enchant creature\n{0}: Enchanted creature becomes the color or colors of your choice. Activate only once each turn.",
        ),
    ] {
        let source = serde_json::json!({
            "oracle_id": oracle_id,
            "name": name,
            "layout": "normal",
            "type_line": "Enchantment — Aura",
            "mana_cost": mana_cost,
            "oracle_text": oracle_text,
            "keywords": ["Enchant"],
        })
        .to_string();
        crate::compiler::assert_packet_artifact_round_trip(&source);
        let compiled = crate::compile_json_line(&source, &ruleset)
            .unwrap_or_else(|error| panic!("{name} failed to compile: {error:?}"));
        let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled))
            .unwrap_or_else(|error| panic!("{name} failed to link: {error:?}"));
        let catalog = crate::build_catalog(vec![compiled], &linked)
            .unwrap_or_else(|error| panic!("{name} failed to build catalog: {error:?}"));
        if name == "Dream Coat" {
            let ability = &catalog.abilities[1];
            assert!(
                ability
                    .traits
                    .contains(&crate::AbilityTrait::UsesAttachedObject)
            );
            assert!(ability.targets.is_empty());
        }
        let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(rendered.is_complete(), "{name}: {:?}", rendered.errors);
        assert_eq!(
            rendered.plain_text(&catalog).expect("rules text"),
            oracle_text
        );
    }
}
