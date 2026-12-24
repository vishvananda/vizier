#[cfg(test)]
pub(crate) mod tests {
    use vizier_rules::{Operation, ProposalKind};

    pub(crate) fn assert_damage_draw_contract() {
        targeted_damage_and_optional_controller_damage_resolve_before_draw();
        a_target_creature_is_not_misread_as_the_spells_damage_source();
    }

    fn a_target_creature_is_not_misread_as_the_spells_damage_source() {
        let ruleset = crate::default_ruleset().expect("ruleset");
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-00000000d005",
            "name": "Ordinary Spark",
            "layout": "normal",
            "mana_cost": "{R}",
            "type_line": "Instant",
            "oracle_text": "Target creature deals 1 damage to any target.\nDraw a card.",
        })
        .to_string();
        let node = crate::compile_oracle_fixture(&source, &ruleset).unwrap();
        let ability = &node.abilities[0];
        assert!(crate::catalog_builder::display::is_node_lowered(ability));
        let program = &ability.program;
        let target = program.parameters[0];
        assert!(program.operations.windows(2).any(|ops| matches!(ops,
            [Operation::Query { kind: vizier_rules::QueryKind::TargetObject, out, inputs },
             Operation::Capture { capture_tag: vizier_rules::DAMAGE_SOURCE_CAPTURE, value }]
            if inputs == &[target] && out == value)));
    }

    fn targeted_damage_and_optional_controller_damage_resolve_before_draw() {
        for (oracle, proposal_kinds) in [
            (
                "Ordinary Spark deals 1 damage to any target.\nDraw a card.",
                vec![ProposalKind::Damage, ProposalKind::Draw],
            ),
            (
                "Ordinary Spark deals 1 damage to any target.\nDraw two cards.",
                vec![ProposalKind::Damage, ProposalKind::Draw],
            ),
            (
                "Ordinary Spark deals 2 damage to any target and 3 damage to you.\nDraw a card.",
                vec![
                    ProposalKind::Damage,
                    ProposalKind::Damage,
                    ProposalKind::Draw,
                ],
            ),
        ] {
            let source = serde_json::json!({
                "oracle_id": "00000000-0000-4000-8000-00000000d004",
                "name": "Ordinary Spark",
                "layout": "normal",
                "mana_cost": "{R}",
                "type_line": "Instant",
                "oracle_text": oracle,
            })
            .to_string();
            let ruleset = crate::default_ruleset().expect("ruleset");
            let compiled = crate::compile_oracle_fixture(&source, &ruleset)
                .expect("composed damage and draw spell");
            assert_eq!(compiled.abilities.len(), 1);
            let proposals = compiled.abilities[0]
                .program
                .operations
                .iter()
                .flat_map(|operation| match operation {
                    Operation::Simultaneous {
                        maximum: 2,
                        operations,
                    } => operations.as_slice(),
                    other => std::slice::from_ref(other),
                })
                .filter_map(|operation| match operation {
                    Operation::ProposeEvent { kind, .. } => Some(*kind),
                    _ => None,
                })
                .collect::<Vec<_>>();
            assert_eq!(proposals, proposal_kinds);
            if proposals.len() == 3 {
                assert!(matches!(
                    compiled.abilities[0].program.operations[3],
                    Operation::Simultaneous { maximum: 2, .. }
                ));
            }
            let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled))
                .expect("linked ruleset");
            let catalog = crate::build_catalog(vec![compiled], &linked).expect("catalog");
            crate::catalog_ability_shapes(&catalog).expect("typed decoding");
            let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
                .render_card(catalog.cards[0].id);
            assert!(rendered.is_complete(), "{:?}", rendered.errors);
            assert_eq!(
                rendered.plain_text(&catalog).expect("rendered text"),
                oracle
            );
        }
    }
}
