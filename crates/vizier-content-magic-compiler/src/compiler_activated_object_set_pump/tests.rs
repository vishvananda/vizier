use crate::{AbilityAst, EffectDuration, EffectPrimitive, EffectRecipient, EffectSpec, NumberExpr};

pub(crate) fn controlled_team_boost_preserves_typed_effect_and_round_trips() {
    let ruleset = crate::default_ruleset().unwrap();
    for (cost, power, toughness, type_line) in [
        ("{1}{W}", 1, 1, "Creature"),
        ("{2}{G}", 0, 1, "Enchantment"),
        ("{2}{R}", 1, 0, "Enchantment"),
        ("{4}{R}", 2, 0, "Enchantment"),
        ("{U}{B}", -2, 3, "Creature"),
    ] {
        let oracle =
            format!("{cost}: Creatures you control get {power:+}/{toughness:+} until end of turn.");
        let creature = type_line == "Creature";
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-00000000f789",
            "name": "Generic Team Booster",
            "layout": "normal",
            "mana_cost": "{1}",
            "type_line": type_line,
            "power": creature.then_some("2"),
            "toughness": creature.then_some("3"),
            "oracle_text": oracle,
        })
        .to_string();
        let compiled = crate::compile_oracle_fixture(&source, &ruleset).unwrap();
        let AbilityAst::ActivatedEffects {
            activation,
            targets,
            effects,
            duration,
            ..
        } = &compiled.abilities[0].ast
        else {
            panic!("expected activation");
        };
        let symbols = crate::source::parse_mana_cost(cost).unwrap();
        assert_eq!(
            activation.mana_cost.as_ref(),
            Some(&crate::catalog_builder::parse_mana_cost(&symbols).unwrap())
        );
        assert!(!activation.taps_source);
        assert!(targets.is_empty());
        assert_eq!(*duration, Some(EffectDuration::UntilEndOfTurn));
        let [
            EffectSpec::Primitive(EffectPrimitive::ModifyCharacteristicsOfSet {
                changes,
                selection,
                scale_by_count,
                rider,
            }),
        ] = effects.as_slice()
        else {
            panic!("shared characteristic-set primitive");
        };
        assert_eq!(
            changes.values,
            [NumberExpr::Constant(power), NumberExpr::Constant(toughness)]
        );
        assert!(!*scale_by_count);
        assert!(rider.is_none());
        let selector = selection.selector.as_ref().unwrap();
        assert_eq!(
            selector.controller,
            Some(EffectRecipient::AbilityController)
        );
        assert_eq!(selector.permanent_types, [crate::PermanentType::Creature]);
        assert!(!selector.exclude_source);
        assert!(!selection.attacking && !selection.blocking);

        let evidence = crate::draft_evidence(&[compiled]).unwrap();
        let bytes = crate::compile_oracle_fixture_artifact(&source, &evidence).unwrap();
        let pack = crate::load_cardpack(&bytes).unwrap();
        crate::catalog_ability_shapes(&pack.catalog).unwrap();
        let rendered = crate::RulesTextRenderer::new(&pack.catalog, crate::ReminderPolicy::None)
            .render_card(pack.catalog.cards[0].id);
        assert!(rendered.is_complete(), "{:?}", rendered.errors);
        assert_eq!(rendered.plain_text(&pack.catalog).unwrap(), oracle);
    }
}
