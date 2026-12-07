use super::*;

pub(super) fn opponent_entry_reductions_compile_and_render_without_card_identity() {
    for (index, (modifier, power, toughness)) in [
        ("-1/-1", -1, -1),
        ("-2/-0", -2, 0),
        ("-1/-0", -1, 0),
        ("-0/-3", 0, -3),
        ("-4/-2", -4, -2),
    ]
    .into_iter()
    .enumerate()
    {
        let oracle = format!(
            "When this creature enters, target creature an opponent controls gets {modifier} until end of turn."
        );
        let source = serde_json::json!({
            "oracle_id": format!("00000000-0000-4000-8000-{:012}", 1800 + index),
            "name": format!("Generic Entry Reducer {index}"), "layout": "normal",
            "mana_cost": "{U}", "type_line": "Creature — Wizard",
            "oracle_text": oracle, "power": "2", "toughness": "3"
        });
        let ruleset = crate::default_ruleset().unwrap();
        let card = crate::compile_oracle_fixture(&source.to_string(), &ruleset).expect("compile");
        let ast = &card.abilities[0].ast;
        let AbilityAst::TriggeredEffects {
            targets,
            effects,
            duration,
            ..
        } = ast
        else {
            panic!("targeted entry trigger");
        };
        assert!(matches!(
            &targets[0].predicate,
            crate::TargetSpecPredicate::PermanentCharacteristics {
                controller: crate::TargetSpecControllerRelation::OpponentOfSourceController,
                owner: crate::TargetSpecOwnerRelation::Any,
                ..
            }
        ));
        assert_eq!(
            effects.as_slice(),
            [EffectSpec::Pump {
                power: crate::NumberExpr::Constant(power),
                toughness: crate::NumberExpr::Constant(toughness),
                recipient: EffectRecipient::Target,
            }]
        );
        assert_eq!(*duration, Some(EffectDuration::UntilEndOfTurn));
        let catalog = crate::compile_catalog(
            &ruleset,
            vec![card],
            None,
            crate::CatalogRulesTextPolicy::AllowSyntheticOverlay,
        )
        .unwrap()
        .catalog;
        let report = vizier_content_magic::RulesTextRenderer::new(
            &catalog,
            vizier_content_magic::ReminderPolicy::None,
        )
        .render_card(catalog.cards[0].id);
        assert!(report.errors.is_empty(), "{:?}", report.errors);
        // The unrestricted positive-pump class must not admit an opponent-only target.
        assert!(
            vizier_content_magic::decode_enters_pump_target(&catalog, &catalog.abilities[0])
                .is_none()
        );
        let rendered = report.plain_text(&catalog).unwrap();
        assert!(
            rendered.contains("target creature an opponent controls"),
            "{rendered}"
        );
        assert!(rendered.contains("until end of turn"), "{rendered}");
    }
}
