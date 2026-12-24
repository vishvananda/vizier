use crate::{AbilityLink, AbilityLinkRole, TriggerStep};
use vizier_rules::{ActionKind, Operation, QueryKind};

#[test]
fn ice_behavior_support() {
    crate::compiler_ice_tests::assert_ice_behavior_support();
}

#[test]
fn source_bound_schedule_emits_a_schedule_operation() {
    let ruleset = crate::default_ruleset().expect("ruleset");
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000326","name":"Generic Temporary Engine","layout":"normal","mana_cost":"{4}","type_line":"Artifact","oracle_text":"{2}: This artifact deals 1 damage to any target. Destroy this artifact at the beginning of the next end step. Activate only if you've controlled this artifact continuously since the beginning of your most recent turn."}"#;
    let compiled = crate::compile_oracle_fixture(source, &ruleset).expect("source-bound schedule");
    let primary = &compiled.abilities[0];
    assert!(primary.program.operations.iter().any(|op| matches!(
        op,
        Operation::ApplyAction {
            kind: ActionKind::ScheduleProgram,
            ..
        }
    )));
}

#[test]
fn targeted_prevention_composes_with_a_scheduled_source_return() {
    let ruleset = crate::default_ruleset().expect("ruleset");
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000325","name":"Generic Returning Ward","layout":"normal","mana_cost":"{6}","type_line":"Artifact","oracle_text":"{2}: Prevent the next 1 damage that would be dealt to any target this turn. Return this artifact to its owner's hand at the beginning of the next end step."}"#;
    let compiled =
        crate::compile_oracle_fixture(source, &ruleset).expect("scheduled source return");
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
        primary.link.as_ref().unwrap().group,
        linked.link.as_ref().unwrap().group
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
