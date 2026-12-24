use super::*;
use crate::oracle_node::bindings::EventBinding;
use crate::oracle_node::{operation, targets};
use vizier_rules::{ActionKind, ProgramKind};

#[test]
fn union_uses_one_ordered_domain_and_refuses_incompatible_domains() {
    use oracle_ir_grammar::model::mtg_types::CardType;
    let named = |name: &str| ir::ObjectSet::Zone {
        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
        kind: ir::ObjectKind::Permanent,
        filter: ir::ObjectFilter::AllOf(vec![
            ir::ObjectFilter::CardType(CardType::Creature),
            ir::ObjectFilter::Name(name.to_owned()),
        ]),
    };
    let left = named("First Witness");
    let right = named("Second Witness");
    let mut scope = Scope::default();
    let result = lower_objects(
        &mut Lowering::default(),
        &mut scope,
        &ir::ObjectSet::Union(vec![left.clone(), right.clone()]),
    )
    .unwrap();
    assert!(matches!(result, Objects::Set(_, MAXIMUM_BOUNDED_ITEMS)));
    let program = scope.emitter.finish(ProgramKind::Resolution);
    assert!(
        program
            .operations
            .iter()
            .any(|op| matches!(op, Operation::Select {
        selector: SelectorKind::UnionOfOrderedObjectSubsets, inputs, ..
    } if inputs.len() == 3))
    );
    crate::default_ruleset().unwrap().verify(&program).unwrap();

    let mut scope = Scope::default();
    assert!(
        lower_objects(
            &mut Lowering::default(),
            &mut scope,
            &ir::ObjectSet::Union(vec![left.clone()])
        )
        .is_ok()
    );
    for bad in [
        ir::ObjectSet::Union(vec![]),
        ir::ObjectSet::Union(vec![left, ir::ObjectSet::One(ir::ObjectRef::Source)]),
    ] {
        assert!(lower_objects(&mut Lowering::default(), &mut Scope::default(), &bad).is_err());
    }
}

#[test]
fn normal_compile_still_admits_battlefield_set_program() {
    use crate::oracle_node::{CompilePath, tests::probe_source};
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let source = probe_source("Sorcery", "Destroy all creatures.");
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node);
    let card = result.unwrap();
    assert!(
        card.abilities.iter().any(
            |ability| ability.program.operations.iter().any(|op| matches!(
                op,
                Operation::ApplyAction {
                    kind: ActionKind::DestroyObjects,
                    ..
                }
            ))
        )
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn shared_exile_card_count_preserves_owner_type_and_refuses_other_domains() {
    use oracle_ir_grammar::model::mtg_types::CardType;
    let cards = |zone, kind, filter| ir::ObjectSet::Zone {
        scope: zone,
        kind,
        filter,
    };
    let filter = ir::ObjectFilter::AllOf(vec![
        ir::ObjectFilter::AnyOf(vec![
            ir::ObjectFilter::CardType(CardType::Instant),
            ir::ObjectFilter::CardType(CardType::Sorcery),
        ]),
        ir::ObjectFilter::OwnedBy(ir::PlayerSet::One(ir::PlayerRef::AbilityController)),
    ]);
    let mut scope = Scope::default();
    let set = cards(
        ir::ZoneScope::Shared(ir::EventZone::Exile),
        ir::ObjectKind::Card,
        filter.clone(),
    );
    counted_set(&mut Lowering::default(), &mut scope, &set).unwrap();
    let program = scope.emitter.finish(ProgramKind::Resolution);
    assert!(program.operations.iter().any(|op| matches!(
        op,
        Operation::ResolveRegion {
            kind: RegionKind::Exile,
            owner: None,
            ..
        }
    )));
    assert!(program.operations.iter().any(|op| matches!(op, Operation::SelectMatching { predicate: ObjectPredicate::All(parts), inputs, .. }
        if parts.contains(&ObjectPredicate::Not(Box::new(ObjectPredicate::Token))) && !inputs.is_empty())));
    vizier_rules::verify(&program, &vizier_rules::NativeRegistry::default()).unwrap();
    for bad in [
        cards(
            ir::ZoneScope::Shared(ir::EventZone::Exile),
            ir::ObjectKind::Permanent,
            filter,
        ),
        cards(
            ir::ZoneScope::Shared(ir::EventZone::Exile),
            ir::ObjectKind::Card,
            ir::ObjectFilter::ExiledWith(ir::ObjectRef::Source),
        ),
        cards(
            ir::ZoneScope::Shared(ir::EventZone::Exile),
            ir::ObjectKind::Card,
            ir::ObjectFilter::Tapped,
        ),
    ] {
        assert!(
            counted_set(&mut Lowering::default(), &mut Scope::default(), &bad).is_err(),
            "{bad:?}"
        );
    }
}

#[test]
fn shared_exile_additive_count_normal_compile() {
    let source = super::super::tests::probe_source(
        "Sorcery",
        "Node Probe deals damage to target creature equal to the total number of instant and sorcery cards you own in exile and in your graveyard.",
    );
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, super::super::CompilePath::Node);
    let card = result.unwrap();
    let spell = card
        .abilities
        .iter()
        .find(|ability| ability.spec.kind == crate::AbilityKind::Spell)
        .unwrap();
    assert_eq!(spell.spec.targets.len(), 1);
    assert!(spell.spec.effects.is_empty());
    assert!(card.abilities.iter().any(|ability| {
        ability
            .program
            .operations
            .iter()
            .any(|op| matches!(op, Operation::CheckedAdd { .. }))
    }));
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn graveyard_successor_query_requires_the_exact_event_and_an_instruction() {
    let query = |zone, index| ir::ObjectRef::Query {
        objects: Box::new(ir::ObjectSet::InZone {
            objects: Box::new(ir::ObjectSet::One(ir::ObjectRef::EventDestination)),
            zone,
        }),
        index,
    };
    let returned = |object| ir::Operation::Move {
        objects: ir::ObjectSet::One(object),
        destination: ir::MovementDestination::OwnersHand(ir::CardArrival::default()),
        qualifiers: Vec::new(),
    };
    let lower = |available, object| {
        let mut scope = Scope {
            event_successor_zone: available,
            resolution: crate::oracle_node::bindings::Resolution::Triggered,
            ..Scope::default()
        };
        scope.emitter.begin_body();
        let lowered =
            operation::lower_operation(&mut Lowering::default(), &mut scope, &returned(object));
        (lowered.is_ok(), scope)
    };
    let reference = query(ir::EventZone::Graveyard, 0);
    for (zone, object) in [
        (crate::AbilityZone::Graveyard, reference.clone()),
        (crate::AbilityZone::Exile, query(ir::EventZone::Exile, 0)),
    ] {
        let (lowered, scope) = lower(Some(zone), object);
        assert!(lowered);
        assert!(matches!(
            scope.graveyard_successor,
            EventBinding::Read { .. }
        ));
    }
    for (available, object) in [
        (None, reference.clone()),
        (
            Some(crate::AbilityZone::Graveyard),
            query(ir::EventZone::Exile, 0),
        ),
        (Some(crate::AbilityZone::Exile), reference.clone()),
        (
            Some(crate::AbilityZone::Graveyard),
            query(ir::EventZone::Graveyard, 1),
        ),
    ] {
        assert!(!lower(available, object).0);
    }
    // No zone test can enclose a read that no instruction owns.
    let mut scope = Scope {
        event_successor_zone: Some(crate::AbilityZone::Graveyard),
        ..Scope::default()
    };
    scope.emitter.begin_body();
    assert!(lower_object(&mut Lowering::default(), &mut scope, &reference).is_err());
}

#[test]
fn aura_successor_reference_requires_both_bindings_and_capture() {
    let reference = |aura, host| ir::ObjectRef::AuraAfterEnchantedLeft {
        aura: Box::new(aura),
        host: Box::new(host),
    };
    let valid = reference(ir::ObjectRef::Source, ir::ObjectRef::EventSubject);
    let mut scope = Scope {
        graveyard_successor: EventBinding::Aura,
        ..Scope::default()
    };
    scope.emitter.begin_body();
    assert!(lower_object(&mut Lowering::default(), &mut scope, &valid).is_ok());
    assert!(matches!(
        scope.graveyard_successor,
        EventBinding::AuraRead { .. }
    ));
    for object in [
        reference(ir::ObjectRef::EventSubject, ir::ObjectRef::EventSubject),
        reference(ir::ObjectRef::Source, ir::ObjectRef::Source),
    ] {
        let mut scope = Scope {
            graveyard_successor: EventBinding::Aura,
            ..Scope::default()
        };
        scope.emitter.begin_body();
        assert!(lower_object(&mut Lowering::default(), &mut scope, &object).is_err());
    }
    assert!(lower_object(&mut Lowering::default(), &mut Scope::default(), &valid).is_err());
}

fn announcement(types: &[&str]) -> ir::Announcement {
    let targets: Vec<_> = types
        .iter()
        .enumerate()
        .map(|(slot, kind)| {
            serde_json::json!({
                "chooser": null, "constraints": [],
                "count": {"Exactly":{"kind":"Constant", "args":1}},
                "distribute": null, "filter": {"kind":"CardType", "args":kind},
                "kind": {"Object":{"kind":"Permanent", "zones":["Battlefield"]}},
                "players": null, "slot":slot
            })
        })
        .collect();
    serde_json::from_value(serde_json::json!({"modes":null,"targets":targets})).unwrap()
}

fn union(slots: &[(u16, u16)]) -> ir::ObjectSet {
    ir::ObjectSet::Zone {
        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
        kind: ir::ObjectKind::Permanent,
        filter: ir::ObjectFilter::AnyOf(
            slots
                .iter()
                .map(|&(slot, index)| {
                    ir::ObjectFilter::SameObject(ir::ObjectRef::Target {
                        slot: ir::TargetSlot(slot),
                        index,
                    })
                })
                .collect(),
        ),
    }
}

#[test]
fn grouped_target_identities_emit_one_deduplicating_destruction() {
    for types in [
        &["Creature", "Land"][..],
        &["Artifact", "Creature", "Enchantment", "Land"][..],
    ] {
        let mut lowering = Lowering::default();
        let mut scope = Scope::default();
        let specs = targets::lower_announcement_with_object_groups(
            &mut lowering,
            &mut scope,
            &announcement(types),
            false,
            true,
        )
        .unwrap();
        assert_eq!(specs.len(), types.len());
        assert_ne!(specs[0].predicate, specs[1].predicate);
        assert!(
            specs
                .iter()
                .all(|spec| spec.minimum == 1 && spec.maximum == 1)
        );
        let slots: Vec<_> = (0..types.len())
            .map(|i| (u16::try_from(i).unwrap(), 0))
            .collect();
        operation::lower_operation(
            &mut lowering,
            &mut scope,
            &ir::Operation::Destroy {
                objects: union(&slots),
                regeneration: false,
            },
        )
        .unwrap();
        let program = scope.emitter.finish(ProgramKind::Resolution);
        assert!(
            !program
                .operations
                .iter()
                .any(|op| matches!(op, Operation::ValidateTarget { .. }))
        );
        assert_eq!(
            program
                .operations
                .iter()
                .filter(|op| matches!(
                    op,
                    Operation::Select {
                        selector: SelectorKind::LegalTargetsInGroup,
                        ..
                    }
                ))
                .count(),
            types.len()
        );
        assert_eq!(program.operations.iter().filter(|op| matches!(op, Operation::Select {
            selector: SelectorKind::UnionOfOrderedObjectSubsets, inputs, .. } if inputs.len() == types.len() + 1
        )).count(), 1);
        assert_eq!(
            program
                .operations
                .iter()
                .filter(|op| matches!(
                    op,
                    Operation::ApplyAction {
                        kind: ActionKind::DestroyObjects,
                        ..
                    }
                ))
                .count(),
            1
        );
        assert!(
            program
                .operations
                .iter()
                .any(|op| matches!(op, Operation::ConstBool { value: false, .. }))
        );
        crate::default_ruleset().unwrap().verify(&program).unwrap();
    }
}

#[test]
fn target_identity_refuses_missing_and_non_singleton_bindings() {
    let mut lowering = Lowering::default();
    let mut scope = Scope::default();
    targets::lower_announcement_with_object_groups(
        &mut lowering,
        &mut scope,
        &announcement(&["Creature", "Land"]),
        false,
        true,
    )
    .unwrap();
    assert!(lower_objects(&mut lowering, &mut scope, &union(&[(0, 0), (2, 0)])).is_err());
    assert!(lower_objects(&mut lowering, &mut scope, &union(&[(0, 0), (1, 1)])).is_err());

    let mut two = announcement(&["Creature", "Land"]);
    two.targets[1].count = ir::Count::Exactly(ir::Expr::Constant(2));
    let mut lowering = Lowering::default();
    let mut scope = Scope::default();
    targets::lower_announcement_with_object_groups(&mut lowering, &mut scope, &two, false, true)
        .unwrap();
    assert!(lower_objects(&mut lowering, &mut scope, &union(&[(0, 0), (1, 0)])).is_err());
}

#[test]
fn normal_compile_preserves_both_distinct_targets() {
    let source =
        super::super::tests::probe_source("Sorcery", "Destroy target creature and target land.");
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &crate::default_ruleset().unwrap());
    assert!(matches!(path, super::super::CompilePath::Node));
    assert!(result.is_ok(), "{result:?}");
}
