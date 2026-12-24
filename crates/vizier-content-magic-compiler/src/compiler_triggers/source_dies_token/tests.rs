use crate::CoverageStatus;

pub(crate) fn source_death_treasure_compiles_renders_and_roundtrips_without_identity() {
    let text = "When this creature dies, create a Treasure token.";
    for (name, types, prefix, reminder) in [
        ("Generic Hoarder", "Creature — Human", "", ""),
        (
            "Unrelated Toy",
            "Artifact Creature — Boar",
            "",
            " (It's an artifact with \"{T}, Sacrifice this token: Add one mana of any color.\")",
        ),
        (
            "Generic Barrier",
            "Artifact Creature — Wall",
            "Defender\n",
            "",
        ),
    ] {
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-00000000f301",
            "name": name, "layout": "normal", "mana_cost": "{2}",
            "type_line": types, "power": "1", "toughness": "3",
            "oracle_text": format!("{prefix}{text}{reminder}"),
        })
        .to_string();
        let compiled =
            crate::compile_oracle_fixture(&source, &crate::default_ruleset().unwrap()).unwrap();
        assert_eq!(compiled.coverage.status, CoverageStatus::Parsed);
        let ability = compiled
            .abilities
            .iter()
            .find(|ability| ability.spec.trigger.is_some())
            .expect("death trigger");
        let trigger = ability.spec.trigger.as_ref().unwrap();
        assert_eq!(trigger.subject, crate::TriggerSubject::Source);
        assert_eq!(trigger.from_zone, Some(crate::AbilityZone::Battlefield));
        assert_eq!(trigger.to_zone, Some(crate::AbilityZone::Graveyard));
        let node_lowered = crate::catalog_builder::display::is_node_lowered(ability);
        if node_lowered {
            assert!(
                crate::compiler_drk_capability_tests::steps(ability).contains(
                    &crate::compiler_drk_capability_tests::Step::Event(
                        vizier_rules::ProposalKind::CreateToken
                    )
                ),
                "{text}"
            );
        } else {
            assert!(matches!(
                ability.spec.effects.as_slice(),
                [crate::EffectSpec::CreateToken {
                    count: crate::ResolutionNumberExpression::Constant(1),
                    token,
                }] if token.name == "Treasure Token" && token.abilities.len() == 1
            ));
        }
        let evidence = crate::draft_evidence(&[compiled]).unwrap();
        let bytes = crate::compile_oracle_fixture_artifact(&source, &evidence).unwrap();
        let loaded = crate::load_cardpack(&bytes).unwrap();
        assert_eq!(crate::encode_cardpack(&loaded).unwrap(), bytes);
        crate::catalog_ability_shapes(&loaded.catalog).unwrap();
        let report = crate::RulesTextRenderer::new(&loaded.catalog, crate::ReminderPolicy::None)
            .render_card(loaded.catalog.cards[0].id);
        assert!(report.is_complete(), "{:?}", report.errors);
        // A node-lowered ability prints its text without reminder text.
        let reminder = if node_lowered { "" } else { reminder };
        assert_eq!(
            report.plain_text(&loaded.catalog).unwrap(),
            format!("{prefix}{text}{reminder}")
        );
    }
}
