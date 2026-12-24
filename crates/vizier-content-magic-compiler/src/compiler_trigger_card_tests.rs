use super::default_ruleset;

pub(super) fn assert_spell_cast_may_pay_untap_target_compiles_for_each_color() {
    let ruleset = default_ruleset().expect("ruleset");
    for (oracle_id, color, color_name) in [
        (
            "00000000-0000-0000-0000-000000000301",
            crate::ManaColor::Red,
            "red",
        ),
        (
            "00000000-0000-0000-0000-000000000302",
            crate::ManaColor::Blue,
            "blue",
        ),
        (
            "00000000-0000-0000-0000-000000000303",
            crate::ManaColor::Green,
            "green",
        ),
    ] {
        let source = format!(
            r#"{{"oracle_id":"{oracle_id}","name":"Any Talisman","layout":"normal","mana_cost":"{{2}}","type_line":"Artifact","oracle_text":"Whenever a player casts a {color_name} spell, you may pay {{3}}. If you do, untap target permanent."}}"#
        );
        let compiled =
            crate::compile_oracle_fixture(&source, &ruleset).expect("spell-cast untap trigger");
        let ability = &compiled.abilities[0];
        let trigger = ability.spec.trigger.as_ref().expect("spell-cast trigger");
        assert_eq!(
            trigger.object_filter,
            Some(crate::TargetSpecPredicate::spell_color(color))
        );
        assert_eq!(trigger.controller_scope, crate::TriggerControllerScope::Any);
        assert_eq!(
            ability.spec.targets[0].predicate,
            crate::TargetSpecPredicate::Permanent
        );
        let payment = trigger.resolution_payment.as_ref().expect("payment");
        assert_eq!(payment.effect_on, crate::ResolutionPaymentOutcome::Paid);
        assert!(matches!(
            &payment.cost,
            crate::ResolutionPaymentCostSpec::Fixed(cost)
                if cost.symbols == [crate::ManaSymbol::Generic(3)]
        ));
        assert!(ability.program.operations.iter().any(|operation| matches!(
            operation,
            vizier_rules::Operation::ApplyAction {
                kind: vizier_rules::ActionKind::SetObjectTapped,
                ..
            }
        )));
    }
}

pub(super) fn assert_upkeep_may_untap_target_and_source_compiles_as_typed_optional_action() {
    let ruleset = default_ruleset().expect("ruleset");
    let source = r#"{"oracle_id":"00000000-0000-0000-0000-000000000304","name":"Any Golem","layout":"normal","mana_cost":"{6}","type_line":"Artifact Creature — Golem","oracle_text":"This creature doesn't untap during your untap step.\nAt the beginning of your upkeep, you may untap target tapped creature an opponent controls. If you do, untap this creature.","power":"5","toughness":"3"}"#;
    let compiled = crate::compile_oracle_fixture(source, &ruleset).expect("upkeep untap trigger");
    assert_eq!(compiled.abilities.len(), 2);
    assert!(matches!(
        crate::decode_static_restriction(&compiled.abilities[0].program),
        Ok(
            crate::StaticRestriction::DoesNotUntapDuringControllersUntapStep {
                subject: crate::UntapRestrictionSubject::Source
            }
        )
    ));
    let ability = &compiled.abilities[1];
    assert!(
        matches!(ability.spec.targets.as_slice(), [crate::TargetSpec{predicate: crate::TargetSpecPredicate::ObjectMatching {
        domain:vizier_content_magic::TargetObjectDomain::Permanent,
        predicate:vizier_rules::ObjectPredicate::All(parts),inputs
    },..}] if inputs.as_slice()==[crate::TargetSpecPredicateInput::Controller]
        && parts.contains(&vizier_rules::ObjectPredicate::Tapped)
        && parts.contains(&vizier_rules::ObjectPredicate::CardTypes(crate::PermanentType::Creature.runtime_bit()))
        && parts.contains(&vizier_rules::ObjectPredicate::ControlledByOpponentOf(0)))
    );
    assert!(ability.trigger_optional);
    assert_eq!(
        ability
            .program
            .operations
            .iter()
            .filter(|operation| matches!(
                operation,
                vizier_rules::Operation::ApplyAction {
                    kind: vizier_rules::ActionKind::SetObjectTapped,
                    continuation_slot: None,
                    ..
                }
            ))
            .count(),
        2
    );
    assert_eq!(
        ability.program.parameters[2].value_type,
        vizier_rules::ValueType::Object,
        "the source must remain a non-target object so its departure does not counter the effect"
    );
    assert_eq!(
        ability
            .program
            .operations
            .iter()
            .filter(|operation| matches!(operation, vizier_rules::Operation::ValidateTarget { .. }))
            .count(),
        1,
        "only the chosen creature is revalidated at resolution"
    );
    assert!(ability.program.operations.iter().any(|operation| matches!(
        operation,
        vizier_rules::Operation::AsTarget { input, .. }
            if *input == ability.program.parameters[2]
    )));
}
