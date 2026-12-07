pub(crate) mod tests {
    use crate::{
        AbilityAst, EffectCondition, EffectRecipient, EffectSpec, GrantedKeyword, ManaColor,
        PermanentSetColor, StaticObjectRelation, StaticPermanentEffect,
    };

    const CLAUSE: &str =
        "Enchanted creature has vigilance as long as you control a black or green permanent.";

    pub(crate) fn attached_vigilance_preserves_its_selector_and_condition() {
        let compiled = crate::compiler_aura::compile_attached_fixture("creature", CLAUSE);
        assert_eq!(compiled.syntax_form, "static.conditional_permanent_set");
        assert_eq!(
            compiled.mechanic_id,
            "continuous.conditional_static_modifier"
        );
        let AbilityAst::StaticEffects { effects, .. } = &compiled.ast else {
            panic!("static effect");
        };
        let [
            EffectSpec::Conditional {
                condition,
                effect,
                otherwise: None,
            },
        ] = effects.as_slice()
        else {
            panic!("conditional modifier");
        };
        assert!(matches!(
            condition,
            EffectCondition::ObjectSetNonEmpty(selector)
                if selector.color == Some(PermanentSetColor::AnyOfTwo(ManaColor::Black, ManaColor::Green))
                    && selector.controller == Some(EffectRecipient::AbilityController)
        ));
        assert!(matches!(
            effect.as_ref(),
            EffectSpec::StaticSelectedPermanentEffects { selector, effects }
                if selector.object_relation == StaticObjectRelation::AttachedToSource
                    && effects == &[StaticPermanentEffect::GrantKeyword(GrantedKeyword::Vigilance)]
        ));
    }

    pub(crate) fn assigned_abzan_runemark_compiles_and_renders_its_full_oracle_text() {
        let source = serde_json::json!({
            "oracle_id": "0a9276fc-387c-4bde-a6d6-b0dd7abee94b",
            "name": "Abzan Runemark",
            "layout": "normal",
            "mana_cost": "{2}{W}",
            "type_line": "Enchantment — Aura",
            "keywords": ["Enchant"],
            "oracle_text": "Enchant creature\nEnchanted creature gets +2/+2.\nEnchanted creature has vigilance as long as you control a black or green permanent.",
            "set": "FRF",
            "collector_number": "3",
        })
        .to_string();
        let base_rules = crate::default_ruleset().expect("base rules");
        let compiled = crate::compile_oracle_fixture(&source, &base_rules)
            .unwrap_or_else(|failure| panic!("assigned card coverage: {failure:#?}"));
        let linked_rules = crate::ruleset_for_cards(&base_rules, std::slice::from_ref(&compiled))
            .expect("linked card rules");
        let catalog = crate::build_catalog(vec![compiled], &linked_rules).expect("card catalog");
        let coverage = crate::validate_rules_text_coverage(&catalog);
        assert!(
            coverage.is_ok(),
            "assigned card renderer coverage: {coverage:#?}"
        );
    }

    #[test]
    fn any_player_controls_colored_permanent_compiles_and_renders_printed_knights() {
        let base = crate::default_ruleset().unwrap();
        for (id, name, mana, creature_color, forbidden, expected) in [
            (
                "7b51a979-47e0-4b98-8ec5-8064c83422e1",
                "Knight of Grace",
                "{1}{W}",
                "W",
                "black",
                ManaColor::Black,
            ),
            (
                "b89d912a-65a0-4bc9-9e1d-ff8317458a72",
                "Knight of Malice",
                "{1}{B}",
                "B",
                "white",
                ManaColor::White,
            ),
        ] {
            let text = format!(
                "First strike\nHexproof from {forbidden}\nThis creature gets +1/+0 as long as any player controls a {forbidden} permanent."
            );
            let oracle_text = format!(
                "First strike (This creature deals combat damage before creatures without first strike.)\nHexproof from {forbidden} (This creature can't be the target of {forbidden} spells or abilities your opponents control.)\nThis creature gets +1/+0 as long as any player controls a {forbidden} permanent."
            );
            let source = serde_json::json!({
                "oracle_id": id, "name": name, "layout": "normal", "mana_cost": mana,
                "type_line": "Creature — Human Knight", "oracle_text": oracle_text,
                "power": "2", "toughness": "2", "colors": [creature_color],
                "keywords": ["Hexproof from", "Hexproof", "First strike"],
            })
            .to_string();
            let card = crate::compile_oracle_fixture(&source, &base)
                .unwrap_or_else(|err| panic!("{name}: {err:?}"));
            assert!(card.coverage.diagnostics.is_empty());
            assert!(card.abilities.iter().any(|ability| matches!(ability.spec.effects.as_slice(),
                [EffectSpec::Conditional { condition: EffectCondition::ObjectSetNonEmpty(selector), effect, otherwise: None }]
                    if selector.controller.is_none()
                        && !selector.nontoken
                        && selector.color == Some(PermanentSetColor::Constant(expected))
                        && matches!(effect.as_ref(), EffectSpec::StaticPowerToughness { power: 1, toughness: 0, .. })
            )));
            let rules = crate::ruleset_for_cards(&base, std::slice::from_ref(&card)).unwrap();
            let catalog = crate::build_catalog(vec![card], &rules).unwrap();
            let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
                .render_card(catalog.cards[0].id);
            assert!(report.is_complete(), "{name}: {:?}", report.errors);
            assert_eq!(report.plain_text(&catalog).unwrap(), text);
        }
    }
}
