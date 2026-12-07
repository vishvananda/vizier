use vizier_rules::Program;

use crate::ability_spec::activated_effects;
use crate::{
    AbilityAst, CardTypeChangeMode, CounterKind, EffectDuration, EffectRecipient, EffectSpec,
    PermanentType,
};

#[cfg(test)]
#[path = "compiler_animation_tests.rs"]
mod retention_tests;

pub(crate) fn counter_and_artifact(
    activation: crate::ActivationSpec,
    target: crate::TargetSpecPredicate,
) -> (AbilityAst, &'static str, &'static str) {
    (
        activated_effects(
            activation,
            vec![crate::ability_spec::one(target)],
            vec![
                EffectSpec::Primitive(crate::EffectPrimitive::ChangeObjectCounters {
                    optional: false,
                    counter: Some(CounterKind::PlusOnePlusOne),
                    amount: crate::CounterChangeAmount::Fixed(1),
                    recipient: EffectRecipient::Target,
                }),
                EffectSpec::ChangeCardTypes {
                    recipient: EffectRecipient::Target,
                    card_types: vec![PermanentType::Artifact],
                    subtype: None,
                    type_change: CardTypeChangeMode::RetainExisting,
                },
            ],
            Some(EffectDuration::Permanent),
        ),
        "activated.change_counter_and_card_types",
        "continuous.change_card_types",
    )
}

pub(super) fn lower_spec(spec: &crate::AbilitySpec) -> Option<Program> {
    crate::compiler_continuous_effect::characteristic_resolution(spec)
}

#[cfg(test)]
mod tests {
    use crate::{
        AbilityAst, ActivationTiming, AdditionalCostSpec, BasePowerToughnessValue,
        CardTypeChangeMode, EffectDuration, EffectRecipient, EffectSpec, NumberExpr, PermanentType,
    };

    #[test]
    fn fixed_and_mana_value_animation_clauses_compose_without_card_identity() {
        super::retention_tests::artifact_creature_animation_retains_types_and_round_trips();
        let ruleset = crate::default_ruleset().expect("ruleset");
        let jade = r#"{"oracle_id":"00000000-0000-4000-8000-000000000170","name":"Any Statue","layout":"normal","mana_cost":"{4}","type_line":"Artifact","oracle_text":"{2}: This artifact becomes a 3/6 Golem artifact creature until end of combat. Activate only during combat."}"#;
        let jade = crate::compile_json_line(jade, &ruleset).expect("temporary animation");
        assert!(matches!(
            jade.abilities.as_slice(),
            [crate::compiler::CompiledAbility {
                ast: AbilityAst::ActivatedEffects { activation, effects, duration, .. },
                ..
            }] if activation.timing == ActivationTiming::Combat
                && *duration == Some(EffectDuration::UntilEndOfCombat)
                && matches!(effects.as_slice(), [
                    EffectSpec::ChangeCardTypes {
                        recipient: EffectRecipient::Source,
                        card_types,
                        subtype: Some(subtype),
                        type_change: CardTypeChangeMode::RetainCardTypesReplaceCreatureSubtypes,
                    },
                    EffectSpec::Primitive(crate::EffectPrimitive::SetBaseCharacteristics { value: BasePowerToughnessValue::Fixed {
                            power: NumberExpr::Constant(3),
                            toughness: Some(NumberExpr::Constant(6)),
                        }, recipient: EffectRecipient::Source }),
                ] if card_types == &[PermanentType::Artifact, PermanentType::Creature]
                    && subtype == "Golem")
        ));

        let factory = r#"{"oracle_id":"00000000-0000-4000-8000-000000000171","name":"Any Factory","layout":"normal","type_line":"Land","oracle_text":"{1}: This land becomes a 2/2 Assembly-Worker artifact creature until end of turn. It's still a land."}"#;
        let factory = crate::compile_json_line(factory, &ruleset).expect("land animation");
        assert!(matches!(
            &factory.abilities[0].ast,
            AbilityAst::ActivatedEffects { effects, duration, .. }
                if *duration == Some(EffectDuration::UntilEndOfTurn)
                    && matches!(effects.as_slice(), [
                        EffectSpec::ChangeCardTypes {
                            recipient: EffectRecipient::Source,
                            card_types,
                            subtype: Some(subtype),
                            type_change: CardTypeChangeMode::RetainExisting,
                        },
                        EffectSpec::Primitive(crate::EffectPrimitive::SetBaseCharacteristics { value: BasePowerToughnessValue::Fixed {
                                power: NumberExpr::Constant(2),
                                toughness: Some(NumberExpr::Constant(2)),
                            }, recipient: EffectRecipient::Source }),
                    ] if card_types == &[PermanentType::Artifact, PermanentType::Creature]
                        && subtype == "Assembly-Worker")
        ));

        let poltergeist = r#"{"oracle_id":"00000000-0000-4000-8000-000000000172","name":"Any Poltergeist","layout":"normal","mana_cost":"{1}{B}{B}","type_line":"Creature — Spirit","oracle_text":"{T}: Until your next upkeep, target noncreature artifact becomes an artifact creature with power and toughness each equal to its mana value.","power":"1","toughness":"1"}"#;
        let poltergeist =
            crate::compile_json_line(poltergeist, &ruleset).expect("mana-value animation");
        assert!(matches!(
            &poltergeist.abilities[0].ast,
            AbilityAst::ActivatedEffects { activation, targets, effects, duration, .. }
                if activation.taps_source
                    && targets.len() == 1
                    && *duration == Some(EffectDuration::UntilNextStep {
                        player: vizier_rules::DurationPlayer::EffectController,
                        step: vizier_rules::DurationStep::Upkeep,
                    })
                    && matches!(effects.as_slice(), [
                        EffectSpec::ChangeCardTypes {
                            recipient: EffectRecipient::Target,
                            card_types,
                            subtype: None,
                            type_change: CardTypeChangeMode::RetainExisting,
                        },
                        EffectSpec::Primitive(crate::EffectPrimitive::SetBaseCharacteristics { value: BasePowerToughnessValue::RecipientManaValue, recipient: EffectRecipient::Target }),
                    ] if card_types == &[PermanentType::Artifact, PermanentType::Creature])
        ));

        let spellshaper = r#"{"oracle_id":"00000000-0000-4000-8000-000000000249","name":"Generic Artifact Animator","layout":"normal","mana_cost":"{2}","type_line":"Artifact Creature — Spellshaper","oracle_text":"{1}, {T}, Discard a card: Target noncreature artifact becomes an artifact creature with power and toughness each equal to its mana value until end of turn. (It retains its abilities.)"}"#;
        let spellshaper =
            crate::compile_json_line(spellshaper, &ruleset).expect("additional-cost animation");
        assert!(matches!(
            &spellshaper.abilities[0].ast,
            AbilityAst::ActivatedEffects { activation, additional_costs, targets, effects, duration, .. }
                if activation.taps_source
                    && additional_costs == &[AdditionalCostSpec::Extension(crate::AdditionalCostExtension::DiscardChosenCard)]
                    && targets.len() == 1
                    && effects.len() == 2
                    && *duration == Some(EffectDuration::UntilEndOfTurn)
        ));

        let transmogrant = r#"{"oracle_id":"00000000-0000-4000-8000-000000000176","name":"Any Transmogrant","layout":"normal","mana_cost":"{1}","type_line":"Artifact","oracle_text":"{T}, Sacrifice this artifact: Put a +1/+1 counter on target nonartifact creature. That creature becomes an artifact in addition to its other types."}"#;
        let transmogrant = crate::compile_json_line(transmogrant, &ruleset)
            .expect("type-only characteristic change");
        assert!(matches!(
            &transmogrant.abilities[0].ast,
            AbilityAst::ActivatedEffects { activation, targets, effects, duration, .. }
                if activation.taps_source
                    && activation.source_disposition.is_sacrifice()
                    && targets.len() == 1
                    && *duration == Some(EffectDuration::Permanent)
                    && matches!(effects.as_slice(), [
                        EffectSpec::Primitive(crate::EffectPrimitive::ChangeObjectCounters{ optional: false,
                            counter: Some(crate::CounterKind::PlusOnePlusOne),
                            amount: crate::CounterChangeAmount::Fixed(1),
                            recipient: EffectRecipient::Target,
                        }),
                        EffectSpec::ChangeCardTypes {
                            recipient: EffectRecipient::Target,
                            card_types,
                            subtype: None,
                            type_change: CardTypeChangeMode::RetainExisting,
                        },
                    ] if card_types == &[PermanentType::Artifact])
        ));
    }

    #[test]
    fn printed_liquimetal_coating_retains_types_and_renders() {
        let source = r#"{"oracle_id":"f4bdc551-c2eb-4a34-a3e3-b4a017c925af","name":"Liquimetal Coating","layout":"normal","mana_cost":"{2}","type_line":"Artifact","oracle_text":"{T}: Target permanent becomes an artifact in addition to its other types until end of turn."}"#;
        let base = crate::default_ruleset().expect("ruleset");
        let compiled = crate::compile_oracle_fixture(source, &base).expect("printed card");
        assert!(matches!(
            &compiled.abilities[0].ast,
            AbilityAst::ActivatedEffects { activation, targets, effects, duration, .. }
                if activation.taps_source
                    && targets.len() == 1
                    && targets[0].predicate == crate::TargetSpecPredicate::Permanent
                    && *duration == Some(EffectDuration::UntilEndOfTurn)
                    && matches!(effects.as_slice(), [EffectSpec::ChangeCardTypes {
                        recipient: EffectRecipient::Target, card_types, subtype: None,
                        type_change: CardTypeChangeMode::RetainExisting,
                    }] if card_types == &[PermanentType::Artifact])
        ));
        let ruleset = crate::ruleset_for_cards(&base, std::slice::from_ref(&compiled)).unwrap();
        let catalog = crate::build_catalog(vec![compiled], &ruleset).unwrap();
        let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(rendered.is_complete(), "{:?}", rendered.errors);
        assert_eq!(
            rendered.plain_text(&catalog).unwrap(),
            "{T}: Target permanent becomes an artifact in addition to its other types until end of turn."
        );
    }

    #[test]
    fn animation_axes_render_back_to_canonical_rules_text() {
        let base_ruleset = crate::default_ruleset().expect("ruleset");
        for (source, expected) in [
            (
                r#"{"oracle_id":"00000000-0000-4000-8000-000000000173","name":"Any Statue","layout":"normal","mana_cost":"{4}","type_line":"Artifact","oracle_text":"{2}: This artifact becomes a 3/6 Golem artifact creature until end of combat. Activate only during combat."}"#,
                "{2}: This artifact becomes a 3/6 Golem artifact creature until end of combat. Activate only during combat.",
            ),
            (
                r#"{"oracle_id":"00000000-0000-4000-8000-000000000174","name":"Any Factory","layout":"normal","type_line":"Land","oracle_text":"{T}: Add {C}.\n{1}: This land becomes a 2/2 Assembly-Worker artifact creature until end of turn. It's still a land.\n{T}: Target Assembly-Worker creature gets +1/+1 until end of turn."}"#,
                "{T}: Add {C}.\n{1}: This land becomes a 2/2 Assembly-Worker artifact creature until end of turn. It's still a land.\n{T}: Target Assembly-Worker creature gets +1/+1 until end of turn.",
            ),
            (
                r#"{"oracle_id":"00000000-0000-4000-8000-000000000175","name":"Any Poltergeist","layout":"normal","mana_cost":"{1}{B}{B}","type_line":"Creature — Spirit","oracle_text":"{T}: Until your next upkeep, target noncreature artifact becomes an artifact creature with power and toughness each equal to its mana value.","power":"1","toughness":"1"}"#,
                "{T}: Until your next upkeep, target noncreature artifact becomes an artifact creature with power and toughness each equal to its mana value.",
            ),
            (
                r#"{"oracle_id":"00000000-0000-4000-8000-000000000249","name":"Generic Artifact Animator","layout":"normal","mana_cost":"{2}","type_line":"Artifact Creature — Spellshaper","oracle_text":"{1}, {T}, Discard a card: Target noncreature artifact becomes an artifact creature with power and toughness each equal to its mana value until end of turn. (It retains its abilities.)"}"#,
                "{1}, {T}, Discard a card: Target noncreature artifact becomes an artifact creature with power and toughness each equal to its mana value until end of turn.",
            ),
            (
                r#"{"oracle_id":"00000000-0000-4000-8000-000000000177","name":"Any Transmogrant","layout":"normal","mana_cost":"{1}","type_line":"Artifact","oracle_text":"{T}, Sacrifice this artifact: Put a +1/+1 counter on target nonartifact creature. That creature becomes an artifact in addition to its other types."}"#,
                "{T}, Sacrifice this artifact: Put a +1/+1 counter on target nonartifact creature. That creature becomes an artifact in addition to its other types.",
            ),
        ] {
            let compiled =
                crate::compile_oracle_fixture(source, &base_ruleset).expect("animation card");
            let ruleset = crate::ruleset_for_cards(&base_ruleset, std::slice::from_ref(&compiled))
                .expect("linked ruleset");
            let catalog = crate::build_catalog(vec![compiled], &ruleset).expect("catalog");
            let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
                .render_card(catalog.cards[0].id);
            assert!(rendered.is_complete(), "{:?}", rendered.errors);
            assert_eq!(rendered.plain_text(&catalog).expect("plain text"), expected);
        }
    }
}
