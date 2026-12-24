//! An enchanted creature's combat damage makes the damaged player sacrifice.

#[cfg(test)]
pub(crate) mod tests {
    pub(crate) fn destructive_urge_compiles_and_renders_without_card_dispatch() {
        let ruleset = crate::default_ruleset().expect("default ruleset");
        let source = r#"{"oracle_id":"5ab62b09-1135-4d22-866b-3a0d64228bf9","name":"Destructive Urge","layout":"normal","mana_cost":"{1}{R}{R}","type_line":"Enchantment — Aura","oracle_text":"Enchant creature\nWhenever enchanted creature deals combat damage to a player, that player sacrifices a land of their choice.","keywords":["Enchant"]}"#;
        let compiled = crate::compile_oracle_fixture(source, &ruleset)
            .unwrap_or_else(|error| panic!("Destructive Urge should compile: {error:?}"));
        assert_eq!(compiled.abilities.len(), 2);
        let linked_ruleset = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled))
            .expect("Destructive Urge linked ruleset");
        let catalog = crate::build_catalog(vec![compiled.clone()], &linked_ruleset)
            .expect("Destructive Urge catalog");
        if let Err(error) = crate::catalog_ability_shapes(&catalog) {
            let ability = match error {
                vizier_content_magic::ArtifactError::InvalidAbilityShape(index) => {
                    &catalog.abilities[index as usize]
                }
                _ => panic!("unexpected catalog validation error: {error:?}"),
            };
            let program = ability
                .programs
                .resolution
                .and_then(|id| catalog.program(id));
            panic!("Destructive Urge ability shape: {error:?}; {ability:#?}; {program:#?}");
        }
        let compiled = vec![compiled];
        let evidence = crate::draft_evidence(&compiled).expect("Destructive Urge evidence");
        let artifact = crate::compile_oracle_fixture_artifact(source, &evidence)
            .expect("Destructive Urge artifact");
        let pack = crate::load_cardpack(&artifact).expect("Destructive Urge cardpack");
        if let Err(error) = crate::catalog_ability_shapes(&pack.catalog) {
            let ability = match error {
                vizier_content_magic::ArtifactError::InvalidAbilityShape(index) => {
                    &pack.catalog.abilities[index as usize]
                }
                _ => panic!("unexpected catalog validation error: {error:?}"),
            };
            panic!("Destructive Urge ability shape: {error:?}; {ability:#?}");
        }
        let card = &pack.catalog.cards[0];
        for face in &card.faces {
            let report = crate::RulesTextRenderer::new(&pack.catalog, crate::ReminderPolicy::None)
                .render_face(card.id, *face);
            assert!(report.is_complete(), "{:?}", report.errors);
            assert!(
                report
                    .plain_text(&pack.catalog)
                    .expect("plain rules text")
                    .contains("Whenever enchanted creature deals combat damage to a player, that player sacrifices a land of their choice.")
            );
        }
    }
}
