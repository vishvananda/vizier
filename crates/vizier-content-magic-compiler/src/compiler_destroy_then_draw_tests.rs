use crate::*;

pub(crate) fn destruction_cantrips_compile_as_one_ordered_spell() {
    let ruleset = default_ruleset().expect("ruleset");
    let cards = [
        (
            "Destroy target white creature. It can't be regenerated.\nDraw a card.",
            false,
        ),
        (
            "Destroy target green creature. It can't be regenerated.\nDraw a card.",
            false,
        ),
        (
            "Destroy target artifact or enchantment.\nDraw a card.",
            true,
        ),
        ("Destroy target artifact.\nDraw a card.", true),
        ("Destroy target attacking creature.\nDraw a card.", true),
        ("Destroy target enchantment.\nDraw a card.", true),
        ("Destroy target land.\nDraw a card.", true),
        (
            "Destroy target nonblack creature. It can't be regenerated.\nDraw a card.",
            false,
        ),
    ];

    for (oracle_text, regeneration_allowed) in cards {
        let json = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-000000000d84",
            "name": "Generic Destruction Cantrip",
            "layout": "normal",
            "mana_cost": "{2}{B}",
            "type_line": "Instant",
            "oracle_text": oracle_text,
        })
        .to_string();
        let card = crate::compile_oracle_fixture(&json, &ruleset).expect("cantrip compiles");

        assert_eq!(
            card.coverage.status,
            CoverageStatus::Parsed,
            "{oracle_text}"
        );
        assert_eq!(card.abilities.len(), 1, "{oracle_text}");
        let spec = &card.abilities[0].spec;
        assert_eq!(spec.targets.len(), 1, "{oracle_text}");
        let destruction_json = json.replace("\\nDraw a card.", "");
        let destruction = crate::compile_oracle_fixture(&destruction_json, &ruleset)
            .expect("standalone destruction compiles");
        assert_eq!(spec.targets, destruction.abilities[0].spec.targets);
        assert_eq!(spec.effects.len(), 2, "{oracle_text}");
        assert!(
            matches!(
                &spec.effects[0],
                EffectSpec::DestroyObject {
                    recipient: EffectRecipient::Target,
                    regeneration_allowed: actual,
                } if *actual == regeneration_allowed
            ),
            "{oracle_text}"
        );
        assert!(
            matches!(
                &spec.effects[1],
                EffectSpec::Primitive(crate::EffectPrimitive::Draw {
                    count: NumberExpr::Constant(1),
                    recipient: EffectRecipient::AbilityController,
                })
            ),
            "{oracle_text}"
        );
        assert!(matches!(
            card.abilities[0].program.operations.as_slice(),
            [
                vizier_rules::Operation::ValidateTarget { target_spec: 1, .. },
                vizier_rules::Operation::ConstBool { value, .. },
                vizier_rules::Operation::ApplyAction {
                    kind: vizier_rules::ActionKind::DestroyObject, ..
                },
                vizier_rules::Operation::ConstInt { value: 1, .. },
                vizier_rules::Operation::ProposeEvent {
                    kind: vizier_rules::ProposalKind::Draw, ..
                },
                vizier_rules::Operation::Return,
            ] if *value == regeneration_allowed
        ));

        let evidence = draft_evidence(std::slice::from_ref(&card)).expect("evidence");
        let bytes = crate::compile_oracle_fixture_artifact(&json, &evidence).expect("artifact");
        let loaded = load_cardpack(&bytes).expect("decode");
        let catalog = &loaded.catalog;
        let rendered =
            RulesTextRenderer::new(catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
        assert!(rendered.is_complete(), "{:?}", rendered.errors);
        assert_eq!(
            rendered.plain_text(catalog).expect("rendered text"),
            oracle_text
        );
    }
}
