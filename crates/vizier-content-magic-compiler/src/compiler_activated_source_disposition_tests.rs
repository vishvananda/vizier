#[test]
fn source_disposition_near_misses_do_not_change_additional_costs() {
    use crate::ActivationSourceDisposition::{Exile, None as NoDisposition, Sacrifice};
    let ruleset = default_ruleset().expect("ruleset");
    let effect = "Target creature gets +2/+2 until end of turn.";
    for (additional, expected) in [
        (
            "Sacrifice an artifact",
            AdditionalCostSpec::Sacrifice(TargetSpecPredicate::PermanentTypes(vec![
                PermanentType::Artifact,
            ])),
        ),
        (
            "Discard a card at random",
            AdditionalCostSpec::Extension(crate::AdditionalCostExtension::DiscardRandomCards(1)),
        ),
    ] {
        let control = compile_json_line(
            &activation_cost_source(&format!("{{1}}, {{T}}, {additional}"), effect, 865),
            &ruleset,
        )
        .expect("additional-cost control");
        for (suffix, disposition) in [
            ("", NoDisposition),
            (", Sacrifice this artifact", Sacrifice),
            (", Exile this artifact", Exile),
        ] {
            let source =
                activation_cost_source(&format!("{{1}}, {{T}}{suffix}, {additional}"), effect, 866);
            let card =
                compile_json_line(&source, &ruleset).expect("separate source and additional costs");
            assert_eq!(
                card.abilities[0].spec.additional_costs,
                vec![expected.clone()]
            );
            let mut expected_spec = control.abilities[0].spec.clone();
            expected_spec
                .activation
                .as_mut()
                .unwrap()
                .source_disposition = disposition;
            assert_eq!(card.abilities[0].spec, expected_spec);
            assert_eq!(card.abilities[0].program, control.abilities[0].program);
        }
    }
    for cost in [
        "{1}, {T}, {T}",
        "{1}, Sacrifice this artifact, Sacrifice this artifact",
        "{1}, Exile this artifact, Exile this artifact",
        "{1}, Sacrifice this artifact, Exile this artifact",
        "{1}, Exile an artifact",
        "{1}, {Q}, {Q}",
    ] {
        assert!(
            compile_json_line(&activation_cost_source(cost, effect, 867), &ruleset).is_err(),
            "{cost}"
        );
    }
    let combined = activation_cost_source(
        "{1}, Sacrifice this artifact and a creature",
        effect,
        869,
    );
    let card = compile_json_line(&combined, &ruleset).expect("combined sacrifice");
    let spec = &card.abilities[0].spec;
    assert_eq!(spec.activation.as_ref().unwrap().source_disposition, Sacrifice);
    assert_eq!(
        spec.additional_costs,
        [AdditionalCostSpec::Sacrifice(TargetSpecPredicate::PermanentTypes(vec![
            PermanentType::Creature,
        ]))]
    );
    // Node lowering composes a pump and a draw; the cost stays the source.
    let sequence = compile_json_line(
        &activation_cost_source(
            "{1}, {T}, Sacrifice this artifact",
            "Target creature gets +2/+2 until end of turn. Draw a card.",
            868,
        ),
        &ruleset,
    )
    .expect("pump then draw");
    assert_eq!(
        sequence.abilities[0].spec.activation.as_ref().unwrap().source_disposition,
        Sacrifice
    );
    assert!(sequence.abilities[0].spec.additional_costs.is_empty());
    assert_eq!(
        crate::compiler_drk_capability_tests::steps(&sequence.abilities[0]),
        [
            crate::compiler_drk_capability_tests::Step::Int(2),
            crate::compiler_drk_capability_tests::Step::Int(2),
            crate::compiler_drk_capability_tests::Step::Action(
                vizier_rules::ActionKind::CreateContinuousEffect
            ),
            crate::compiler_drk_capability_tests::Step::Int(1),
            crate::compiler_drk_capability_tests::Step::Event(vizier_rules::ProposalKind::Draw),
        ]
    );
    let cost = "{1}, {T}, Sacrifice this artifact";
    let next = activation_cost_source(cost, "Target creature gets +2/+2 until next turn.", 868);
    assert!(compile_json_line(&next, &ruleset).is_err(), "{next}");
    let permanent = activation_cost_source(cost, "Target creature gets +2/+2.", 868);
    let card = compile_json_line(&permanent, &ruleset).unwrap();
    let activation = card.abilities[0].spec.activation.as_ref().unwrap();
    assert_eq!(activation.source_disposition, Sacrifice);
    assert!(activation.taps_source);
    assert!(
        card.abilities[0]
            .program
            .operations
            .iter()
            .any(|op| matches!(
                op,
                vizier_rules::Operation::ConstDuration {
                    value: vizier_rules::DurationKind::Permanent,
                    ..
                }
            ))
    );
    // Node lowering reads the source as the live source object, so a
    // regeneration of a sacrificed source does nothing (rule 400.7).
    let source = activation_cost_source(
        "{1}, {T}, Sacrifice this artifact",
        "Regenerate this creature.",
        868,
    );
    let card = compile_json_line(&source, &ruleset).expect("node lowering");
    assert!(crate::catalog_builder::display::is_node_lowered(
        &card.abilities[0]
    ));
    assert_eq!(
        card.abilities[0]
            .spec
            .activation
            .as_ref()
            .unwrap()
            .source_disposition,
        Sacrifice
    );
}

#[test]
fn source_sacrificing_targeted_damage_preserves_costs() {
    cost_assertions::source_sacrificing_targeted_damage_preserves_costs();
    tinder::assert_tinder_wall();
}
