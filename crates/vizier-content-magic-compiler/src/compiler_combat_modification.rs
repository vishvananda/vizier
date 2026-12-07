use vizier_rules::ScheduleBoundaryKind;

use crate::{
    AbilityAst, CardCastingRestriction, EffectCondition, EffectDuration, EffectRecipient,
    EffectSpec, GrantedKeyword, PermanentType, SpellEffectSpec, TargetSpec, TargetSpecPredicate,
};

pub(crate) fn attacking_creature_payment_spell(
    full_payment: i64,
    partial_payment: i64,
) -> (AbilityAst, &'static str, &'static str) {
    let ast = AbilityAst::SpellEffects(crate::SpellEffectSpec {
        additional_costs: Vec::new(),
        targets: vec![TargetSpec {
            count_binding: crate::TargetCountBinding::ExactlyChosenX,
            minimum: 0,
            maximum: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
            predicate: TargetSpecPredicate::PermanentCharacteristics {
                required_types: vec![PermanentType::Creature],
                required_supertypes: Vec::new(),
                required_subtypes: Vec::new(),
                required_keywords: Vec::new(),
                required_colors: Vec::new(),
                excluded_types: Vec::new(),
                excluded_colors: Vec::new(),
                excluded_supertypes: Vec::new(),
                excluded_subtypes: Vec::new(),
                excluded_keywords: Vec::new(),
                controller: crate::TargetSpecControllerRelation::Any,
                owner: crate::TargetSpecOwnerRelation::Any,
                nontoken: false,
                attacking: Some(true),
                exclude_source: false,
                comparisons: Vec::new(),
            },
            distinct: true,
            chooser: crate::TargetChooser::AbilityController,
        }],
        target_count_cost_increase: None,
        mode_choice: None,
        effects: vec![EffectSpec::CombatTargetPayment {
            full_payment,
            partial_payment,
            unpaid_blockers_gain_first_strike: false,
        }],
        duration: None,
        casting_restriction: None,
        variable_mana_requirement: None,
        variable_maximum: None,
        variable_definition: None,
        resolution_payment: None,
        resolution_sacrifice: None,
        resolution_object_choice: None,
    });
    (
        ast,
        "spell.combat_target_payment",
        "damage.combat_target_payment",
    )
}

pub(crate) fn berserk_effects() -> AbilityAst {
    AbilityAst::SpellEffects(SpellEffectSpec {
        additional_costs: Vec::new(),
        targets: vec![TargetSpec {
            count_binding: crate::TargetCountBinding::Fixed,
            minimum: 1,
            maximum: 1,
            predicate: TargetSpecPredicate::PermanentTypes(vec![PermanentType::Creature]),
            distinct: true,
            chooser: crate::TargetChooser::AbilityController,
        }],
        target_count_cost_increase: None,
        mode_choice: None,
        effects: vec![
            EffectSpec::PumpPowerByTargetPower {
                recipient: EffectRecipient::Target,
            },
            EffectSpec::GrantKeyword {
                keyword: GrantedKeyword::Trample,
                recipient: EffectRecipient::Target,
            },
            EffectSpec::ScheduleEffect {
                boundary: ScheduleBoundaryKind::any(vizier_rules::ScheduleStep::End),
                unless_paid: None,
                effect: crate::ScheduledPayload::CapturedObject {
                    subject: crate::EffectRecipient::Target,
                    action: crate::ScheduledObjectAction::Destroy {
                        condition: Some(EffectCondition::ObjectAttackedThisTurn),
                    },
                },
            },
        ],
        duration: Some(EffectDuration::UntilEndOfTurn),
        casting_restriction: Some(CardCastingRestriction::BeforeCombatDamage),
        variable_mana_requirement: None,
        variable_maximum: None,
        variable_definition: None,
        resolution_payment: None,
        resolution_sacrifice: None,
        resolution_object_choice: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn winter_s_chill_clause_compiles_and_renders() {
        let ruleset = crate::default_ruleset().expect("ruleset");
        let source = r#"{"oracle_id":"00000000-0000-4000-8000-0000000005e1","name":"Rules Winter's Chill","layout":"normal","mana_cost":"{X}{U}","type_line":"Instant","oracle_text":"Cast this spell only during combat before blockers are declared.\nX can't be greater than the number of snow lands you control.\nChoose X target attacking creatures. For each of those creatures, its controller may pay {1} or {2}. If that player doesn't, destroy that creature at end of combat. If that player pays only {1}, prevent all combat damage that would be dealt to and dealt by that creature this combat."}"#;
        let compiled = crate::compile_oracle_fixture(source, &ruleset).expect("Winter's Chill");
        let ability = &compiled.abilities[0];
        assert_eq!(ability.syntax_form, "spell.combat_target_payment");
        assert_eq!(ability.mechanic_id, "damage.combat_target_payment");
        assert_eq!(ability.spec.targets[0].minimum, 0);
        assert_eq!(
            ability.spec.targets[0].maximum,
            vizier_rules::MAXIMUM_BOUNDED_ITEMS
        );
        assert_eq!(
            ability.spec.effects,
            [EffectSpec::CombatTargetPayment {
                full_payment: 2,
                partial_payment: 1,
                unpaid_blockers_gain_first_strike: false,
            }]
        );
        assert!(
            compiled
                .card
                .casting_restrictions
                .contains(&CardCastingRestriction::CombatBeforeBlockers)
        );
        assert_eq!(ability.spec.variable_mana_requirement, None);
        assert_eq!(
            ability.spec.variable_maximum,
            Some(crate::VariableMaximum::ControlledSnowLands)
        );
        let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled))
            .expect("linked ruleset");
        let catalog = crate::build_catalog(vec![compiled], &linked).expect("catalog");
        let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(report.is_complete(), "{:?}", report.errors);
        assert_eq!(
            report.plain_text(&catalog).expect("rendered rules text"),
            "Cast this spell only during combat before blockers are declared.\nX can't be greater than the number of snow lands you control.\nChoose X target attacking creatures. For each of those creatures, its controller may pay {1} or {2}. If that player doesn't, destroy that creature at end of combat. If that player pays only {1}, prevent all combat damage that would be dealt to and dealt by that creature this combat."
        );
    }

    #[test]
    fn berserk_lowers_to_typed_continuous_and_scheduled_programs() {
        let ruleset = crate::default_ruleset().expect("ruleset");
        let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000186","name":"Rules Berserk","layout":"normal","mana_cost":"{G}","type_line":"Instant","oracle_text":"Cast this spell only before the combat damage step.\nTarget creature gains trample and gets +X/+0 until end of turn, where X is its power. At the beginning of the next end step, destroy that creature if it attacked this turn."}"#;
        let compiled = crate::compile_oracle_fixture(source, &ruleset).expect("Berserk");
        let [primary, linked] = compiled.abilities.as_slice() else {
            panic!("expected primary and linked definitions");
        };
        assert!(matches!(
            primary.spec.targets.as_slice(),
            [TargetSpec {
                predicate: TargetSpecPredicate::PermanentTypes(types),
                ..
            }] if types == &[PermanentType::Creature]
        ));
        assert!(primary.program.operations.iter().any(|operation| matches!(
            operation,
            vizier_rules::Operation::Query {
                kind: vizier_rules::QueryKind::TargetPower,
                ..
            }
        )));
        assert!(
            primary
                .program
                .operations
                .iter()
                .all(|operation| !matches!(operation, vizier_rules::Operation::NativeCall { .. }))
        );
        assert_eq!(
            primary
                .continuous_programs
                .iter()
                .map(crate::decode_static_operation)
                .collect::<Vec<_>>(),
            [
                Ok(crate::StaticOperation::ModifyCapturedPowerToughness {
                    target_capture: 0,
                    power_capture: 1,
                    toughness_capture: 2,
                }),
                Ok(crate::StaticOperation::GrantKeyword {
                    target_capture: 0,
                    keyword: GrantedKeyword::Trample,
                }),
            ]
        );
        assert!(matches!(
            linked.spec.effects.as_slice(),
            [EffectSpec::Conditional {
                condition: EffectCondition::ObjectAttackedThisTurn,
                effect,
                otherwise: None,
            }] if matches!(
                effect.as_ref(),
                EffectSpec::DestroyObject {
                    recipient: EffectRecipient::Target,
                    regeneration_allowed: true,
                }
            )
        ));
        assert!(linked.program.operations.iter().any(|operation| matches!(
            operation,
            vizier_rules::Operation::Query {
                kind: vizier_rules::QueryKind::ObjectAttackedThisTurn,
                ..
            }
        )));
        assert!(
            linked
                .program
                .operations
                .iter()
                .any(|operation| matches!(operation, vizier_rules::Operation::If { .. }))
        );
        assert!(
            compiled
                .card
                .casting_restrictions
                .contains(&CardCastingRestriction::BeforeCombatDamage)
        );
    }
}
