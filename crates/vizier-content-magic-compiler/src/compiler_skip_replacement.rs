use crate::{AbilityAst, EffectSpec};

pub(crate) fn skip_turn_while_tapped() -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::static_effect_ast(EffectSpec::StaticOptionalSkipTurnWhileTapped),
        "replacement.optional_skip_turn_while_tapped",
        "turn.optional_skip_and_untap",
    )
}

pub(crate) fn optional_draw_step_attack_restriction() -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::static_effect_ast(EffectSpec::OmitDrawStep {
            optional: true,
            life_gain: None,
        }),
        "replacement.optional_skip_draw_during_draw_step",
        "draw.optional_skip_attack_restriction",
    )
}

#[cfg(test)]
mod tests {
    use vizier_rules::{Operation, RestrictionKind};

    #[test]
    fn skip_replacement_clauses_compile_without_card_identity_dispatch() {
        let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000183","name":"Generic Skip Rule","layout":"normal","mana_cost":"{2}","type_line":"Artifact","oracle_text":"If you would begin your turn while this artifact is tapped, you may skip that turn instead. If you do, untap this artifact.\nIf you would draw a card during your draw step, instead you may skip that draw. If you do, until your next turn, you can't be attacked except by creatures with flying and/or islandwalk.","keywords":[]}"#;
        let compiled =
            crate::compile_oracle_fixture(source, &crate::default_ruleset().expect("ruleset"))
                .expect("generic skip rules");

        assert_eq!(compiled.abilities.len(), 2);
        assert!(matches!(
            &compiled.abilities[0].ast,
            crate::AbilityAst::StaticEffects { effects, .. }
                if effects == &[crate::EffectSpec::StaticOptionalSkipTurnWhileTapped]
        ));
        assert!(matches!(
            &compiled.abilities[1].ast,
            crate::AbilityAst::StaticEffects { effects, .. }
                if effects == &[crate::EffectSpec::OmitDrawStep { optional: true, life_gain: None }]
        ));
        let mandatory = crate::compile_oracle_fixture(
            r#"{"oracle_id":"00000000-0000-4000-8000-000000000332","name":"Generic Mandatory Draw Rule","layout":"normal","mana_cost":"{3}","type_line":"Enchantment","oracle_text":"Skip your draw step.","keywords":[]}"#,
            &crate::default_ruleset().expect("ruleset"),
        )
        .expect("mandatory skip draw");
        assert!(matches!(
            &mandatory.abilities[0].ast,
            crate::AbilityAst::StaticEffects { effects, .. }
                if effects == &[crate::EffectSpec::OmitDrawStep { optional: false, life_gain: None }]
        ));
        assert!(
            mandatory.abilities[0]
                .program
                .operations
                .iter()
                .any(|operation| matches!(
                    operation,
                    Operation::EmitRestriction {
                        kind: RestrictionKind::OptionalSkipDrawDuringDrawStep,
                        ..
                    }
                ))
        );
    }

    #[test]
    fn time_vault_exact_oracle_compiles_to_typed_operations() {
        let source = r#"{"oracle_id":"99d4d99d-cf56-45aa-aa39-a250695612f2","name":"Time Vault","layout":"normal","mana_cost":"{2}","type_line":"Artifact","oracle_text":"This artifact enters tapped.\nThis artifact doesn't untap during your untap step.\nIf you would begin your turn while this artifact is tapped, you may skip that turn instead. If you do, untap this artifact.\n{T}: Take an extra turn after this one.","keywords":[]}"#;
        let compiled =
            crate::compile_oracle_fixture(source, &crate::default_ruleset().expect("ruleset"))
                .expect("Time Vault");
        assert_eq!(compiled.abilities.len(), 4);
        assert!(matches!(
            &compiled.abilities[2].ast,
            crate::AbilityAst::StaticEffects { effects, .. }
                if effects == &[crate::EffectSpec::StaticOptionalSkipTurnWhileTapped]
        ));
        assert!(
            compiled.abilities[2]
                .program
                .operations
                .iter()
                .any(|operation| {
                    matches!(
                        operation,
                        Operation::EmitRestriction {
                            kind: RestrictionKind::OptionalSkipTurnWhileTapped,
                            ..
                        }
                    )
                })
        );
        assert!(matches!(
            &compiled.abilities[3].ast,
            crate::AbilityAst::ActivatedEffects { activation, effects, .. }
                if activation.taps_source && effects == &[crate::EffectSpec::GrantExtraTurn]
        ));
    }

    #[test]
    fn island_sanctuary_exact_oracle_compiles_to_a_typed_draw_replacement() {
        let source = r#"{"oracle_id":"7d1769d0-d942-45b3-a31c-2bbe45e68661","name":"Island Sanctuary","layout":"normal","mana_cost":"{1}{W}","type_line":"Enchantment","oracle_text":"If you would draw a card during your draw step, instead you may skip that draw. If you do, until your next turn, you can't be attacked except by creatures with flying and/or islandwalk.","keywords":[]}"#;
        let compiled =
            crate::compile_oracle_fixture(source, &crate::default_ruleset().expect("ruleset"))
                .expect("Island Sanctuary");
        assert!(matches!(
            &compiled.abilities[0].ast,
            crate::AbilityAst::StaticEffects { effects, .. }
                if effects == &[crate::EffectSpec::OmitDrawStep { optional: true, life_gain: None }]
        ));
        assert!(
            compiled.abilities[0]
                .program
                .operations
                .iter()
                .any(|operation| {
                    matches!(
                        operation,
                        Operation::EmitRestriction {
                            kind: RestrictionKind::OptionalSkipDrawDuringDrawStep,
                            ..
                        }
                    )
                })
        );
    }
}
