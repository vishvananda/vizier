use vizier_rules::{ActionKind, Operation, ProposalKind};

pub(crate) fn surveil_followed_by_draw_stays_in_one_ordered_spell() {
    let ruleset = crate::default_ruleset().expect("ruleset");

    for count in [1, 2] {
        let oracle_text = format!("Surveil {count}.\nDraw a card.");
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-00000000ca14",
            "name": "Generic Surveil Cantrip",
            "layout": "normal",
            "type_line": "Instant",
            "oracle_text": oracle_text,
        })
        .to_string();
        let compiled = crate::compile_oracle_fixture(&source, &ruleset).expect("compiled card");

        assert_eq!(compiled.abilities.len(), 1, "Surveil {count}");
        let ability = &compiled.abilities[0];
        assert!(matches!(
            ability.spec.effects.as_slice(),
            [
                crate::EffectSpec::ReorderRegionTop {
                    count: actual,
                    destination: Some(_),
                },
                crate::EffectSpec::Primitive(crate::EffectPrimitive::Draw {
                    count: crate::NumberExpr::Constant(1),
                    recipient: crate::EffectRecipient::AbilityController,
                }),
            ] if *actual == count
        ));

        let reorder = ability
            .program
            .operations
            .iter()
            .position(|operation| {
                matches!(
                    operation,
                    Operation::ApplyAction {
                        kind: ActionKind::ReorderRegionTop,
                        ..
                    }
                )
            })
            .expect("surveil operation");
        let draw = ability
            .program
            .operations
            .iter()
            .position(|operation| {
                matches!(
                    operation,
                    Operation::ProposeEvent {
                        kind: ProposalKind::Draw,
                        ..
                    }
                )
            })
            .expect("draw operation");
        assert!(reorder < draw, "surveil must resolve before drawing");

        let evidence = crate::draft_evidence(std::slice::from_ref(&compiled)).expect("evidence");
        let artifact =
            crate::compile_oracle_fixture_artifact(&source, &evidence).expect("artifact");
        let loaded = crate::load_cardpack(&artifact).expect("decode");
        assert_eq!(crate::encode_cardpack(&loaded).expect("encode"), artifact);
        crate::catalog_ability_shapes(&loaded.catalog).expect("typed shapes");
        let rendered = crate::RulesTextRenderer::new(&loaded.catalog, crate::ReminderPolicy::None)
            .render_card(loaded.catalog.cards[0].id);
        assert!(rendered.is_complete(), "{:?}", rendered.errors);
        let rendered = rendered.plain_text(&loaded.catalog).expect("text");
        assert_eq!(rendered, oracle_text);
    }
}
