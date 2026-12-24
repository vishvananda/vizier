#[cfg(test)]
pub(crate) mod tests {
    use crate::compiler_drk_capability_tests::{Step, steps};
    use vizier_rules::{ActionKind, DurationKind, Operation};

    pub(crate) fn assert_enters_pump_target_contract() {
        super::opponent_tests::opponent_entry_reductions_compile_and_render_without_card_identity();
        for (text, expected) in [
            ("+1/+1", (1, 1)),
            ("+2/+0", (2, 0)),
            ("+2/+2", (2, 2)),
            ("-1/-1", (-1, -1)),
        ] {
            let clause = format!(
                "When this creature enters, target creature gets {text} until end of turn."
            );
            let card = crate::compiler_activated_tests::compile_activation_fixture(
                &clause,
                "Creature — Spirit",
            );
            let ability = &card.abilities[0];
            assert_eq!(ability.spec.targets.len(), 1);
            assert_eq!(
                ability.spec.targets[0].predicate,
                crate::TargetSpecPredicate::PermanentTypes(vec![crate::PermanentType::Creature])
            );
            assert!(ability.program.operations.iter().any(|op| matches!(
                op,
                Operation::ConstDuration {
                    value: DurationKind::UntilEndOfTurn,
                    ..
                }
            )));
            assert_eq!(
                steps(ability),
                [
                    Step::Int(expected.0),
                    Step::Int(expected.1),
                    Step::Action(ActionKind::CreateContinuousEffect),
                ]
            );
        }
        let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000001731","name":"Generic Entering Guide","layout":"normal","mana_cost":"{1}{W}","type_line":"Creature — Spirit","oracle_text":"When this creature enters, target creature gets +1/+1 until end of turn.","power":"2","toughness":"2"}"#;
        let ruleset = crate::default_ruleset().expect("ruleset");
        let card =
            crate::compiler::compile_oracle_fixture(source, &ruleset).expect("entry pump compiles");
        let catalog = crate::compile_catalog(
            &ruleset,
            vec![card],
            None,
            crate::CatalogRulesTextPolicy::AllowSyntheticOverlay,
        )
        .expect("catalog")
        .catalog;
        let rendered = vizier_content_magic::RulesTextRenderer::new(
            &catalog,
            vizier_content_magic::ReminderPolicy::None,
        )
        .render_card(catalog.cards[0].id);
        assert!(rendered.errors.is_empty(), "{:?}", rendered.errors);
        assert_eq!(
            rendered.plain_text(&catalog).unwrap(),
            "When this creature enters, target creature gets +1/+1 until end of turn."
        );
    }
}

#[cfg(test)]
#[path = "enters_pump_opponent_tests.rs"]
mod opponent_tests;
