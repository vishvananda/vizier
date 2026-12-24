#[cfg(test)]
mod tests {
    use crate::{GrantedKeyword, PermanentType, TargetSpec, TargetSpecPredicate};

    #[test]
    fn winter_s_chill_clause_compiles_and_renders() {
        let ruleset = crate::default_ruleset().expect("ruleset");
        let source = r#"{"oracle_id":"00000000-0000-4000-8000-0000000005e1","name":"Rules Winter's Chill","layout":"normal","mana_cost":"{X}{U}","type_line":"Instant","oracle_text":"Cast this spell only during combat before blockers are declared.\nX can't be greater than the number of snow lands you control.\nChoose X target attacking creatures. For each of those creatures, its controller may pay {1} or {2}. If that player doesn't, destroy that creature at end of combat. If that player pays only {1}, prevent all combat damage that would be dealt to and dealt by that creature this combat."}"#;
        let compiled = crate::compile_oracle_fixture(source, &ruleset).expect("Winter's Chill");
        let [condition, ability, ..] = compiled.abilities.as_slice() else {
            panic!("expected casting condition and spell definitions");
        };
        assert_eq!(condition.mechanic_id, "casting.condition");
        assert_eq!(ability.spec.targets[0].minimum, 0);
        assert_eq!(
            ability.spec.targets[0].maximum,
            vizier_rules::MAXIMUM_BOUNDED_ITEMS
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
        let [condition, primary, linked] = compiled.abilities.as_slice() else {
            panic!("expected casting condition, primary and linked definitions");
        };
        assert_eq!(condition.mechanic_id, "casting.condition");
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
        assert!(primary.continuous_programs.iter().any(|program| matches!(
            crate::decode_static_operation(program),
            Ok(crate::StaticOperation::ModifyCapturedPowerToughness {
                target_capture: 0,
                power_capture: 1,
                toughness_capture: 2,
            })
        )));
        assert!(primary.continuous_programs.iter().any(|program| matches!(
            crate::decode_static_operation(program),
            Ok(crate::StaticOperation::GrantKeyword {
                target_capture: 0,
                keyword: GrantedKeyword::Trample,
            })
        )));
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
    }
}
