use super::*;

#[test]
fn scheduled_consumers_share_primary_companion_and_contribution_analysis() {
    let ruleset = crate::default_ruleset().expect("ruleset");
    let expected = BTreeSet::from([
        "Stone Giant",
        "Rocket Launcher",
        "Rakalite",
        "Siren's Call",
        "Dragon Whelp",
        "Berserk",
        "Rukh Egg",
        "Cockatrice",
        "Thicket Basilisk",
        "Nettling Imp",
        "Battering Ram",
        "Nafs Asp",
        "Sandals of Abdallah",
    ]);
    let mut observed = BTreeSet::new();
    let source = include_str!("../../../fixtures/cards/supported-playtest.jsonl");
    for line in source.lines() {
        let record: serde_json::Value = serde_json::from_str(line).unwrap();
        let name = record["name"].as_str().unwrap();
        if !expected.contains(name) {
            continue;
        }
        let compiled = crate::compile_oracle_fixture(line, &ruleset).expect("scheduled consumer");
        for primary in compiled
            .abilities
            .iter()
            .filter(|ability| ability.intrinsic)
        {
            let Some(plan) = analyze(&primary.spec) else {
                continue;
            };
            assert!(
                observed.insert(name.to_owned()),
                "one scheduled primary for {name}"
            );
            assert_eq!(plan.primary, primary.program, "primary: {name}");
            assert_eq!(
                plan.continuous_programs, primary.continuous_programs,
                "contributions: {name}"
            );
            let companion = compiled
                .abilities
                .iter()
                .find(|ability| {
                    !ability.intrinsic
                        && ability.link.is_some_and(|link| {
                            link.role == AbilityLinkRole::Pair
                                && primary
                                    .link
                                    .is_some_and(|primary| primary.group == link.group)
                        })
                })
                .expect("matching scheduled companion");
            assert_eq!(
                linked_spec(&plan.linked),
                companion.spec,
                "companion spec: {name}"
            );
            assert_eq!(
                linked_program(&plan.linked).expect("supported companion"),
                companion.program,
                "companion program: {name}"
            );
            let captures = primary
                .program
                .captures
                .iter()
                .map(|capture| (capture.tag, capture.kind, capture.value_type))
                .collect::<Vec<_>>();
            assert_eq!(
                captures,
                expected_schedule_captures(name),
                "bindings: {name}"
            );
        }
    }
    assert_eq!(observed, expected.into_iter().map(str::to_owned).collect());
    crate::compiler_ice_tests::assert_ice_behavior_support();
}

fn expected_schedule_captures(name: &str) -> Vec<(u16, CaptureKind, ValueType)> {
    match name {
        "Rukh Egg" | "Nafs Asp" => Vec::new(),
        "Rocket Launcher" | "Rakalite" => {
            vec![(0, CaptureKind::SourceAtCreation, ValueType::Target)]
        }
        "Dragon Whelp" => vec![(0, CaptureKind::SourceAtCreation, ValueType::Object)],
        "Cockatrice" | "Thicket Basilisk" | "Battering Ram" => {
            vec![(0, CaptureKind::LockedTarget, ValueType::Object)]
        }
        "Sandals of Abdallah" => vec![
            (0, CaptureKind::SourceAtCreation, ValueType::Object),
            (1, CaptureKind::LockedTarget, ValueType::Target),
        ],
        "Berserk" => vec![
            (0, CaptureKind::LockedTarget, ValueType::Target),
            (1, CaptureKind::ChosenValue, ValueType::Int),
            (2, CaptureKind::ChosenValue, ValueType::Int),
        ],
        "Stone Giant" | "Siren's Call" | "Nettling Imp" => {
            vec![(0, CaptureKind::LockedTarget, ValueType::Target)]
        }
        _ => panic!("unreviewed scheduled capture contract: {name}"),
    }
}

#[test]
fn scheduling_analysis_does_not_publish_partial_or_multiple_companions() {
    let ruleset = crate::default_ruleset().expect("ruleset");
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000326","name":"Generic Temporary Engine","layout":"normal","mana_cost":"{4}","type_line":"Artifact","oracle_text":"{2}: This artifact deals 1 damage to any target. Destroy this artifact at the beginning of the next end step. Activate only if you've controlled this artifact continuously since the beginning of your most recent turn."}"#;
    let compiled = crate::compile_oracle_fixture(source, &ruleset).expect("source-bound schedule");
    let mut spec = compiled.abilities[0].spec.clone();
    assert!(analyze(&spec).is_some());
    spec.effects.push(EffectSpec::ScheduleEffect {
        boundary: ScheduleBoundaryKind::any(vizier_rules::ScheduleStep::End),
        unless_paid: None,
        effect: crate::ScheduledPayload::CapturedObject {
            subject: crate::EffectRecipient::Source,
            action: crate::ScheduledObjectAction::Move(ZoneMoveDestination::OwnerHand),
        },
    });
    assert!(analyze(&spec).is_none());
    assert!(scheduled_link(&spec).is_none());
    assert!(lower_effects(&spec).is_none());
    assert!(crate::compiler_continuous_effect::contributions(&spec).is_empty());
    let targeted_counter_payload =
        EffectSpec::Primitive(crate::EffectPrimitive::ChangeObjectCounters {
            optional: false,
            counter: Some(crate::CounterKind::PlusOnePlusOne),
            amount: crate::CounterChangeAmount::Fixed(1),
            recipient: EffectRecipient::Target,
        });
    assert!(capture_free_payload(std::slice::from_ref(&targeted_counter_payload)).is_none());
    spec.effects.remove(1);
    spec.effects.remove(0);
    assert!(
        analyze(&spec).is_none(),
        "do not register a companion without a supported primary binding"
    );
}

#[test]
fn targeted_prevention_composes_with_a_scheduled_source_return() {
    let ruleset = crate::default_ruleset().expect("ruleset");
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000325","name":"Generic Returning Ward","layout":"normal","mana_cost":"{6}","type_line":"Artifact","oracle_text":"{2}: Prevent the next 1 damage that would be dealt to any target this turn. Return this artifact to its owner's hand at the beginning of the next end step."}"#;
    let compiled = crate::compile_oracle_fixture(source, &ruleset).expect("scheduled source return");
    let [primary, linked] = compiled.abilities.as_slice() else {
        panic!("expected primary and linked definitions");
    };
    assert!(primary.program.operations.iter().any(|operation| matches!(
        operation,
        Operation::ApplyAction {
            kind: ActionKind::CreatePreventionShield,
            ..
        }
    )));
    assert!(primary.program.operations.iter().any(|operation| matches!(
        operation,
        Operation::ApplyAction {
            kind: ActionKind::ScheduleProgram,
            ..
        }
    )));
    assert!(linked.program.operations.iter().any(|operation| matches!(
        operation,
        Operation::Query {
            kind: QueryKind::Owner,
            ..
        }
    )));
    assert!(linked.program.operations.iter().any(|operation| matches!(
        operation,
        Operation::ResolveRegion {
            kind: vizier_rules::RegionKind::Hand,
            ..
        }
    )));
    assert!(linked.program.operations.iter().any(|operation| matches!(
        operation,
        Operation::ProposeEvent {
            kind: vizier_rules::ProposalKind::ZoneMove,
            ..
        }
    )));
    assert_eq!(
        linked.spec.effects,
        [EffectSpec::Primitive(crate::EffectPrimitive::MoveTarget(
            crate::TargetMoveSpec {
                destination: ZoneMoveDestination::OwnerHand,
                granted: None,
                optional: false,
                exile_on_departure: false
            }
        ))]
    );
}

#[test]
fn delayed_destroy_uses_schedule_and_linked_typed_destruction() {
    let ruleset = crate::default_ruleset().expect("ruleset");
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000038","name":"Rules Basilisk","layout":"normal","mana_cost":"{2}{G}","type_line":"Creature — Basilisk","oracle_text":"Whenever this creature blocks or becomes blocked by a non-Wall creature, destroy that creature at end of combat.","power":"0","toughness":"1"}"#;
    let compiled = crate::compile_oracle_fixture(source, &ruleset).expect("scheduled destroy");
    let [primary, linked] = compiled.abilities.as_slice() else {
        panic!("expected primary and linked definitions");
    };
    assert!(primary.intrinsic);
    assert!(!linked.intrinsic);
    assert_eq!(
        linked
            .spec
            .trigger
            .as_ref()
            .and_then(|trigger| trigger.step),
        Some(TriggerStep::EndOfCombat)
    );
    assert_eq!(
        primary.link,
        Some(AbilityLink {
            group: 0,
            role: AbilityLinkRole::LinkedReference,
        })
    );
    assert_eq!(
        linked.link,
        Some(AbilityLink {
            group: 0,
            role: AbilityLinkRole::Pair,
        })
    );
    assert!(primary.program.operations.iter().any(|operation| matches!(
        operation,
        Operation::ApplyAction {
            kind: ActionKind::ScheduleProgram,
            ..
        }
    )));
    assert!(linked.program.operations.iter().any(|operation| matches!(
        operation,
        Operation::ApplyAction {
            kind: ActionKind::DestroyObject,
            ..
        }
    )));
    assert!(
        primary
            .program
            .operations
            .iter()
            .all(|operation| !matches!(operation, Operation::NativeCall { .. }))
    );
    assert!(
        linked
            .program
            .operations
            .iter()
            .all(|operation| !matches!(operation, Operation::NativeCall { .. }))
    );

    let linked_ruleset = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled))
        .expect("linked ruleset");
    let mut catalog =
        crate::build_catalog(vec![compiled.clone()], &linked_ruleset).expect("linked catalog");
    crate::validate::catalog_ability_shapes(&catalog).expect("complete link pair");
    let pair = catalog
        .abilities
        .iter()
        .position(|ability| {
            ability
                .link
                .is_some_and(|link| link.role == AbilityLinkRole::Pair)
        })
        .expect("pair definition");
    catalog.abilities[pair].link = None;
    assert!(crate::validate::catalog_ability_shapes(&catalog).is_err());

    let later_source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000039","name":"Rules Druid","layout":"normal","mana_cost":"{1}{G}","type_line":"Creature — Druid","oracle_text":"{T}: Add {G}.","power":"1","toughness":"1"}"#;
    let later = crate::compile_oracle_fixture(later_source, &ruleset).expect("later ability");
    let mut without_companion = compiled.clone();
    without_companion.abilities.retain(|ability| {
        !ability
            .link
            .is_some_and(|link| link.role == AbilityLinkRole::Pair)
    });
    let linked_ruleset = crate::ruleset_for_cards(&ruleset, &[compiled.clone(), later.clone()])
        .expect("linked ruleset");
    let catalog_without_companion =
        crate::build_catalog(vec![without_companion, later.clone()], &linked_ruleset)
            .expect("catalog without companion");
    let catalog_with_companion = crate::build_catalog(vec![compiled, later], &linked_ruleset)
        .expect("catalog with companion");
    let later_ability = |catalog: &crate::DefinitionCatalog| {
        catalog
            .id_for_oracle("00000000-0000-4000-8000-000000000039")
            .and_then(|id| catalog.card(id))
            .and_then(|card| catalog.face(card.default_face))
            .and_then(|face| face.abilities.first())
            .copied()
            .expect("later intrinsic ability")
    };
    let without_id = later_ability(&catalog_without_companion);
    let with_id = later_ability(&catalog_with_companion);
    assert_eq!(with_id, without_id);
    assert!(
        catalog_with_companion
            .abilities
            .iter()
            .find(|ability| {
                ability
                    .link
                    .is_some_and(|link| link.role == AbilityLinkRole::Pair)
            })
            .is_some_and(|ability| ability.id.index() > with_id.index())
    );
}
