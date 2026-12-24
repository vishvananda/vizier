pub(crate) mod tests {
    use vizier_rules::{Operation, RestrictionKind};

    pub(crate) fn coalition_flag_installs_a_typed_flagbearer_target_choice_rule() {
        let source = r#"{"oracle_id":"b45a0a2f-39fd-47b9-bc9d-3d4321b377d3","name":"Coalition Flag","layout":"normal","mana_cost":"{W}","type_line":"Enchantment — Aura","oracle_text":"Enchant creature you control\nEnchanted creature is a Flagbearer.\nWhile an opponent is choosing targets as part of casting a spell they control or activating an ability they control, that player must choose at least one Flagbearer on the battlefield if able.","keywords":["Enchant"]}"#;
        let compiled =
            crate::compile_json_line(source, &crate::default_ruleset().expect("ruleset"))
                .expect("Coalition Flag");
        let ability = compiled
            .abilities
            .iter()
            .find(|ability| {
                matches!(
                    ability.program.operations.first(),
                    Some(Operation::EmitRestriction {
                        kind: RestrictionKind::OpponentsMustChooseFlagbearer,
                        ..
                    })
                )
            })
            .expect("target choice ability");
        assert!(matches!(
            ability.program.operations.as_slice(),
            [
                Operation::EmitRestriction {
                    kind: RestrictionKind::OpponentsMustChooseFlagbearer,
                    inputs,
                },
                Operation::Return,
            ] if inputs.is_empty()
        ));
        assert_eq!(
            crate::decode_static_restriction(&ability.program),
            Ok(vizier_content_magic::StaticRestriction::OpponentsMustChooseFlagbearer)
        );
    }
    pub(crate) fn flagbearer_rule_registers_its_subtype_without_a_printed_flagbearer() {
        let clause = "While an opponent is choosing targets as part of casting a spell they control or activating an ability they control, that player must choose at least one Flagbearer on the battlefield if able.";
        let ruleset = crate::default_ruleset().unwrap();
        let source = serde_json::json!({
            "oracle_id":"00000000-0000-4000-8000-000000009389", "name":"Generic Global Target Requirement",
            "layout":"normal", "type_line":"Enchantment", "oracle_text":clause,
        }).to_string();
        let compiled = crate::compile_json_line(&source, &ruleset).unwrap();
        let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled)).unwrap();
        let catalog = crate::build_catalog(vec![compiled], &linked).unwrap();
        assert!(catalog.registries.subtypes.id_for("Flagbearer").is_some());
        let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(report.is_complete(), "{:?}", report.errors);
    }
}
