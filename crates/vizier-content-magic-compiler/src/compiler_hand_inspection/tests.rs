use crate::{EffectRecipient, EffectSpec, NumberExpr};
use vizier_rules::{ActionKind, Operation, ProposalKind};

pub(crate) fn hand_inspection_compilation_contract() {
    crate::compiler_ice_tests::ice_vexing_arcanix_reaches_typed_card_name_compiler();
    inspection_then_counted_draw_preserves_targets_order_and_roundtrips();
}

fn inspection_then_counted_draw_preserves_targets_order_and_roundtrips() {
    let ruleset = crate::default_ruleset().expect("ruleset");
    for (draw_text, count) in [
        ("Draw a card.", 1),
        ("Draw two cards.", 2),
        ("Draw four cards.", 4),
    ] {
        let oracle = format!("Look at target player's hand.\n{draw_text}");
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-00000000d0f1",
            "name": "Generic Hand Inspection Cantrip",
            "layout": "normal",
            "mana_cost": "{U}",
            "type_line": "Instant",
            "oracle_text": oracle,
        })
        .to_string();
        let card = crate::compile_oracle_fixture(&source, &ruleset).expect("inspection cantrip");
        assert_eq!(card.abilities.len(), 1);
        let ability = &card.abilities[0];
        assert_eq!(ability.spec.targets.len(), 1);
        assert_eq!(
            ability.spec.effects,
            vec![
                EffectSpec::Inspect(crate::InspectionSubject::TargetHand { random_card: false }),
                EffectSpec::Primitive(crate::EffectPrimitive::Draw {
                    recipient: EffectRecipient::AbilityController,
                    count: NumberExpr::Constant(count)
                }),
            ]
        );
        let [subject, controller] = ability.program.parameters.as_slice() else {
            panic!("target player and controller parameters")
        };
        assert!(matches!(ability.program.operations.as_slice(), [
            Operation::ConstBool { value: false, .. },
            Operation::ApplyAction { kind: ActionKind::InspectHand, inputs: inspect, .. },
            Operation::ConstInt { out: amount, value },
            Operation::ProposeEvent { kind: ProposalKind::Draw, inputs: draw },
            Operation::Return,
        ] if inspect[0] == *controller && inspect[1] == *subject
            && *value == count && draw == &vec![*controller, *amount]));
        let evidence = crate::draft_evidence(std::slice::from_ref(&card)).expect("evidence");
        let bytes = crate::compile_oracle_fixture_artifact(&source, &evidence).expect("artifact");
        let loaded = crate::load_cardpack(&bytes).expect("load artifact");
        assert_eq!(crate::encode_cardpack(&loaded).expect("encode"), bytes);
        crate::catalog_ability_shapes(&loaded.catalog).expect("typed catalog decoding");
        let rendered = crate::RulesTextRenderer::new(&loaded.catalog, crate::ReminderPolicy::None)
            .render_card(loaded.catalog.cards[0].id);
        assert!(rendered.is_complete(), "{:?}", rendered.errors);
        let text = rendered.plain_text(&loaded.catalog).expect("text");
        assert_eq!(text, oracle);
        let mut renamed: serde_json::Value = serde_json::from_str(&source).expect("source");
        renamed["name"] = "Unrelated Archive".into();
        let renamed_card = crate::compile_oracle_fixture(&renamed.to_string(), &ruleset)
            .expect("compile renamed card");
        assert_eq!(renamed_card.abilities[0].program, ability.program);
    }
}
