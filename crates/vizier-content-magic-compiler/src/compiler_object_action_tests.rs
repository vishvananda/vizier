#[test]
fn activated_target_tap_compiles_from_reusable_primitives() {
    use crate::TargetSpecPredicate::{ObjectMatching, PermanentTypes};
    use crate::compiler_drk_capability_tests::{Step, steps};
    use vizier_rules::{ActionKind, ObjectPredicate, ProposalKind};
    let ruleset = default_ruleset().expect("ruleset");
    let wall = || ObjectMatching {
        domain: vizier_content_magic::TargetObjectDomain::Permanent,
        predicate: ObjectPredicate::Subtype(0),
        inputs: vec![crate::TargetSpecPredicateInput::Subtype("Wall".to_owned())],
    };
    let tap = |tapped| [Step::Bool(tapped), Step::Event(ProposalKind::TapState)];
    let destroy = [Step::Bool(true), Step::Action(ActionKind::DestroyObject)];
    // Node lowering: the cost, the target's object predicate and the program.
    for (id, oracle, taps_source, mana, predicate, expected) in [
        (
            "109",
            "{1}, {T}: Tap target artifact, creature, or land.",
            true,
            vec![crate::ManaSymbol::Generic(1)],
            PermanentTypes(vec![
                PermanentType::Artifact,
                PermanentType::Creature,
                PermanentType::Land,
            ]),
            tap(true).to_vec(),
        ),
        (
            "10a",
            "{R}: Tap target Wall.",
            false,
            vec![crate::ManaSymbol::Kind(crate::ManaKind::Red)],
            wall(),
            tap(true).to_vec(),
        ),
        (
            "110",
            "{T}: Untap target land.",
            true,
            vec![],
            PermanentTypes(vec![PermanentType::Land]),
            tap(false).to_vec(),
        ),
        (
            "11b",
            "{3}, {T}: Untap target creature.",
            true,
            vec![crate::ManaSymbol::Generic(3)],
            PermanentTypes(vec![PermanentType::Creature]),
            tap(false).to_vec(),
        ),
        (
            "111",
            "{T}: Destroy target tapped creature.",
            true,
            vec![],
            ObjectMatching {
                domain: vizier_content_magic::TargetObjectDomain::Permanent,
                predicate: ObjectPredicate::All(vec![
                    ObjectPredicate::CardTypes(PermanentType::Creature.runtime_bit()),
                    ObjectPredicate::Tapped,
                ]),
                inputs: vec![],
            },
            destroy.to_vec(),
        ),
        (
            "112",
            "{W}{W}, {T}: Destroy target black permanent.",
            true,
            vec![crate::ManaSymbol::Kind(crate::ManaKind::White); 2],
            ObjectMatching {
                domain: vizier_content_magic::TargetObjectDomain::Permanent,
                predicate: ObjectPredicate::Colors(ManaColor::Black.runtime_bit()),
                inputs: vec![],
            },
            destroy.to_vec(),
        ),
        (
            "113",
            "{T}: Destroy target Wall.",
            true,
            vec![],
            wall(),
            destroy.to_vec(),
        ),
    ] {
        let source = serde_json::json!({
            "oracle_id": format!("00000000-0000-0000-0000-000000000{id}"),
            "name": "Any Activator", "layout": "normal",
            "type_line": "Creature — Human", "power": "1", "toughness": "1",
            "oracle_text": oracle,
        })
        .to_string();
        let compiled = crate::compile_oracle_fixture(&source, &ruleset).expect(oracle);
        let ability = &compiled.abilities[0];
        let activation = ability.spec.activation.as_ref().expect("activation");
        assert_eq!(activation.taps_source, taps_source, "{oracle}");
        assert_eq!(
            activation.mana_cost,
            Some(crate::ManaCostExpr { symbols: mana }),
            "{oracle}"
        );
        assert_eq!(ability.spec.targets[0].predicate, predicate, "{oracle}");
        assert_eq!(steps(ability), expected, "{oracle}");
        assert!(
            ability
                .program
                .operations
                .iter()
                .all(|operation| !matches!(operation, vizier_rules::Operation::NativeCall { .. }))
        );
    }
    for near_miss in [
        r#"{"oracle_id":"00000000-0000-0000-0000-00000000010a","name":"Any Door Opener","layout":"normal","mana_cost":"{R}","type_line":"Creature — Human Rogue","oracle_text":"{R}: Tap target Wall card.","power":"1","toughness":"1"}"#,
        r#"{"oracle_id":"00000000-0000-0000-0000-00000000011b","name":"Any Saddlebags","layout":"normal","type_line":"Artifact","oracle_text":"{3}, {T}: Untap target creature or player."}"#,
    ] {
        assert_eq!(
            audit_oracle_fixtures(near_miss, &ruleset).cards[0].status,
            CoverageStatus::Unsupported
        );
    }
}

#[test]
fn tapped_entry_and_activated_mass_destruction_compile_as_typed_operations() {
    crate::compiler_entry_tapped_life_tests::conditional_tapped_entry_lowers_and_renders_for_arbitrary_thresholds();
    crate::compiler_entry_tapped_life_tests::conditional_tapped_land_with_dual_mana_clause_compiles(
    );
    let ruleset = default_ruleset().expect("ruleset");
    let card = r#"{"oracle_id":"00000000-0000-0000-0000-000000000237","name":"Any Disk","layout":"normal","mana_cost":"{4}","type_line":"Artifact","oracle_text":"This artifact enters tapped.\n{1}, {T}: Destroy all artifacts, creatures, and enchantments."}"#;
    let compiled = crate::compiler::compile_oracle_fixture(card, &ruleset)
        .expect("Disk family");
    assert_eq!(compiled.abilities.len(), 2);
    let activation = compiled.abilities[1]
        .spec
        .activation
        .as_ref()
        .expect("activation");
    assert!(activation.taps_source);
    assert_eq!(
        activation.mana_cost,
        Some(crate::ManaCostExpr {
            symbols: vec![crate::ManaSymbol::Generic(1)],
        })
    );
    assert_eq!(
        crate::decode_static_operation(&compiled.abilities[0].program),
        Ok(crate::StaticOperation::EntersTapped)
    );
    assert!(
        compiled.abilities[0]
            .program
            .operations
            .iter()
            .any(|operation| {
                matches!(
                    operation,
                    vizier_rules::Operation::ApplyAction {
                        kind: vizier_rules::ActionKind::SetObjectTapped,
                        ..
                    }
                )
            })
    );
    assert!(
        compiled.abilities[0]
            .program
            .operations
            .iter()
            .all(|operation| !matches!(operation, vizier_rules::Operation::NativeCall { .. }))
    );
    let types = PermanentType::Artifact.runtime_bit()
        | PermanentType::Creature.runtime_bit()
        | PermanentType::Enchantment.runtime_bit();
    assert!(compiled.abilities[1].program.operations.iter().any(|operation| {
        matches!(operation, vizier_rules::Operation::SelectMatching {
            predicate: vizier_rules::ObjectPredicate::CardTypes(mask), ..
        } if *mask == types)
    }));
    assert!(
        compiled.abilities[1]
            .program
            .operations
            .iter()
            .any(|operation| {
                matches!(
                    operation,
                    vizier_rules::Operation::ApplyAction {
                        kind: vizier_rules::ActionKind::DestroyObjects,
                        ..
                    }
                )
            })
    );
    assert!(
        compiled.abilities[1]
            .program
            .operations
            .iter()
            .all(|operation| !matches!(operation, vizier_rules::Operation::NativeCall { .. }))
    );
}
