//! Exercise the shared interpreter on counts and permitted identities only.
use super::super::RuntimeRegionObjects;
use super::*;
use std::collections::BTreeMap;
#[path = "evaluator_partial_region_queries.rs"]
mod queries;
use queries::PartialRegions;
#[path = "evaluator_library_tops_tests.rs"]
mod library_tops;

fn object(index: u32) -> ObjectReference {
    ObjectReference::Live(ObjectId::from_parts(index, 1))
}

fn partial(count: u32, members: &[u32], positions: &[(u32, u32)]) -> RuntimeRegionObjects {
    RuntimeRegionObjects::partial(
        count,
        members.iter().copied().map(object).collect(),
        positions
            .iter()
            .map(|(depth, member)| (*depth, object(*member)))
            .collect(),
    )
    .unwrap()
}

fn run(
    knowledge: RuntimeRegionObjects,
    operations: Vec<Operation>,
) -> Result<Vec<ProgramEffect>, EvaluationError> {
    run_with_capabilities(
        knowledge,
        operations,
        &[
            Capability::CandidateSelection,
            Capability::LifeChangeProposal,
        ],
    )
}

fn run_with_capabilities(
    knowledge: RuntimeRegionObjects,
    operations: Vec<Operation>,
    capabilities: &[Capability],
) -> Result<Vec<ProgramEffect>, EvaluationError> {
    let program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![
            Register::new(0, ValueType::Player),
            Register::new(1, ValueType::Region),
        ],
        captures: Vec::new(),
        required_capabilities: capabilities.iter().copied().collect(),
        operations,
    };
    let mut builder = RulesetBuilder::default();
    for capability in &program.required_capabilities {
        builder.provide_capability(*capability);
    }
    let ruleset = builder.freeze().unwrap();
    ruleset.verify(&program).expect("query fixture must verify");
    evaluate(
        &PartialRegions(knowledge),
        &ruleset,
        &program,
        vec![
            RuntimeValue::Player(PlayerId(1)),
            RuntimeValue::Region(ObjectLocation {
                region: RegionId::from_index(1),
                container: None,
            }),
        ],
    )
}

fn count_selection(selector: SelectorKind, count: i64, maximum: u16) -> Vec<Operation> {
    let count_register = Register::new(2, ValueType::Int);
    let objects = Register::new(3, ValueType::ObjectSet);
    let size = Register::new(4, ValueType::Int);
    vec![
        Operation::ConstInt {
            out: count_register,
            value: count,
        },
        Operation::Select {
            out: objects,
            selector,
            maximum,
            inputs: if selector == SelectorKind::TopObjectsInRegion {
                vec![Register::new(1, ValueType::Region), count_register]
            } else {
                vec![Register::new(1, ValueType::Region)]
            },
        },
        Operation::Query {
            out: size,
            kind: QueryKind::ObjectSetSize,
            inputs: vec![objects],
        },
        life_change(Register::new(0, ValueType::Player), size),
        Operation::Return,
    ]
}

#[test]
fn public_region_counts_do_not_require_card_identities() {
    let player = Register::new(0, ValueType::Player);
    let region = Register::new(1, ValueType::Region);
    let size = Register::new(2, ValueType::Int);
    for (kind, input, capability) in [
        (QueryKind::PlayerHandSize, player, Capability::StateQuery),
        (
            QueryKind::RegionObjectCount,
            region,
            Capability::RegionQuery,
        ),
    ] {
        assert_eq!(
            run_with_capabilities(
                partial(40, &[], &[]),
                vec![
                    Operation::Query {
                        out: size,
                        kind,
                        inputs: vec![input]
                    },
                    life_change(player, size),
                    Operation::Return,
                ],
                &[capability, Capability::LifeChangeProposal],
            ),
            Ok(vec![ProgramEffect::LifeChange {
                player: PlayerId(1),
                amount: 40
            }])
        );
    }
}

#[test]
fn selecting_a_known_top_does_not_resolve_the_unknown_remainder() {
    library_tops::assert_library_top_contract();
    let knowledge = partial(40, &[9, 11], &[(0, 9)]);
    assert_eq!(knowledge.count(), Some(40));
    assert_eq!(knowledge.contains(&object(9)), Some(true));
    assert_eq!(knowledge.contains(&object(10)), None);
    assert_eq!(knowledge.clone().top(1), Some(vec![object(9)]));
    assert_eq!(
        run(
            knowledge.clone(),
            count_selection(SelectorKind::TopObjectsInRegion, 1, 2)
        ),
        Ok(vec![ProgramEffect::LifeChange {
            player: PlayerId(1),
            amount: 1
        }])
    );
    assert_eq!(
        run(
            knowledge.clone(),
            count_selection(SelectorKind::TopObjectsInRegion, 2, 2)
        ),
        Err(EvaluationError::UnavailableSelectorQuery(
            SelectorKind::TopObjectsInRegion
        ))
    );
    assert_eq!(
        run(
            knowledge,
            count_selection(SelectorKind::ObjectsInRegion, 0, 64)
        ),
        Err(EvaluationError::UnavailableSelectorQuery(
            SelectorKind::ObjectsInRegion
        ))
    );
}

#[test]
fn graveyard_membership_requires_complete_regions_and_an_aggregate_bound() {
    let players = Register::new(2, ValueType::PlayerSet);
    let members = Register::new(3, ValueType::ObjectSet);
    let selector = SelectorKind::ObjectsInGraveyardsOfPlayers;
    let capabilities = [Capability::CandidateSelection, Capability::RegionQuery];
    let operations = vec![
        Operation::Select {
            out: players,
            selector: SelectorKind::PlayersInTurnOrder,
            inputs: Vec::new(),
            maximum: 2,
        },
        Operation::Select {
            out: members,
            selector,
            inputs: vec![players],
            maximum: 1,
        },
        Operation::Return,
    ];
    assert_eq!(
        run_with_capabilities(partial(1, &[], &[]), operations.clone(), &capabilities,),
        Err(EvaluationError::UnavailableSelectorQuery(selector))
    );
    // Each player's region individually fits, but the two regions cannot
    // both be returned under this aggregate bound.
    assert_eq!(
        run_with_capabilities(
            RuntimeRegionObjects::complete(vec![object(9)]),
            operations,
            &capabilities,
        ),
        Err(EvaluationError::SelectionBoundExceeded {
            actual: 2,
            maximum: 1,
        })
    );
}

/// Rule 609.3. A number above the bound takes the whole library, if the
/// library itself is within the bound.
#[test]
fn a_number_above_the_bound_takes_the_whole_region() {
    let library = RuntimeRegionObjects::complete(vec![object(9), object(11)]);
    for (maximum, expected) in [
        (
            2,
            Ok(vec![ProgramEffect::LifeChange {
                player: PlayerId(1),
                amount: 2,
            }]),
        ),
        (
            1,
            Err(EvaluationError::SelectionBoundExceeded {
                actual: 2,
                maximum: 1,
            }),
        ),
    ] {
        let program = count_selection(SelectorKind::TopObjectsInRegion, 5_000, maximum);
        assert_eq!(run(library.clone(), program), expected);
    }
}

#[test]
fn complete_unordered_membership_does_not_grant_top_positions() {
    let knowledge = partial(2, &[9, 11], &[]);
    assert_eq!(knowledge.contains(&object(10)), Some(false));
    assert_eq!(knowledge.clone().into_members(), None);
    assert_eq!(knowledge.clone().top(1), None);
    assert_eq!(knowledge.clone().top(0), Some(vec![]));
    assert_eq!(
        run(
            partial(2, &[9, 11], &[(0, 11), (1, 9)]),
            count_selection(SelectorKind::ObjectsInRegion, 0, 1)
        ),
        Err(EvaluationError::SelectionBoundExceeded {
            actual: 2,
            maximum: 1
        })
    );
    assert_eq!(
        run(
            knowledge,
            count_selection(SelectorKind::TopObjectsInRegion, 0, 1)
        ),
        Ok(vec![ProgramEffect::LifeChange {
            player: PlayerId(1),
            amount: 0
        }])
    );
}

#[test]
fn known_top_selection_matches_every_complete_remainder() {
    let expected = run_damage(partial(3, &[9], &[(0, 9)]), 1);
    assert_eq!(
        expected,
        Ok(vec![ProgramEffect::Damage {
            target: TargetRef::Object(ObjectId::from_parts(9, 1)),
            amount: 1,
        }])
    );
    for bottom in [10, 11, 12] {
        for middle in [13, 14, 15] {
            assert_eq!(
                run_damage(
                    RuntimeRegionObjects::complete(vec![object(bottom), object(middle), object(9)]),
                    1
                ),
                expected
            );
        }
    }
    // Native order has its top at the end; partial positions are top-relative.
    let complete = RuntimeRegionObjects::complete(vec![object(9), object(11)]);
    assert_eq!(
        complete.clone().into_members(),
        Some(vec![object(9), object(11)])
    );
    assert_eq!(complete.top(8), Some(vec![object(11), object(9)]));
    assert_eq!(
        partial(2, &[9, 11], &[(0, 11), (1, 9)]).top(8),
        Some(vec![object(11), object(9)])
    );
}

fn damage_top(count: i64) -> Vec<Operation> {
    let requested = Register::new(2, ValueType::Int);
    let objects = Register::new(3, ValueType::ObjectSet);
    let amount = Register::new(4, ValueType::Int);
    let item = Register::new(5, ValueType::Object);
    vec![
        Operation::ConstInt {
            out: requested,
            value: count,
        },
        Operation::Select {
            out: objects,
            selector: SelectorKind::TopObjectsInRegion,
            inputs: vec![Register::new(1, ValueType::Region), requested],
            maximum: 2,
        },
        Operation::ConstInt {
            out: amount,
            value: 1,
        },
        Operation::ForEach {
            collection: objects,
            item,
            maximum: 2,
            authority: IterationAuthority::FiniteCollection,
            operations: vec![Operation::ProposeEvent {
                kind: ProposalKind::Damage,
                inputs: vec![item, amount],
            }],
        },
        Operation::Return,
    ]
}

fn run_damage(
    knowledge: RuntimeRegionObjects,
    count: i64,
) -> Result<Vec<ProgramEffect>, EvaluationError> {
    run_with_capabilities(
        knowledge,
        damage_top(count),
        &[Capability::CandidateSelection, Capability::DamageProposal],
    )
}

#[test]
fn known_positions_bind_effects_in_top_to_bottom_order() {
    assert_eq!(
        run_damage(partial(40, &[9, 11], &[(0, 9), (1, 11)]), 2),
        Ok(vec![
            ProgramEffect::Damage {
                target: TargetRef::Object(ObjectId::from_parts(9, 1)),
                amount: 1
            },
            ProgramEffect::Damage {
                target: TargetRef::Object(ObjectId::from_parts(11, 1)),
                amount: 1
            },
        ])
    );
    assert_eq!(
        run_damage(partial(40, &[9, 11], &[(0, 9), (2, 11)]), 2),
        Err(EvaluationError::UnavailableSelectorQuery(
            SelectorKind::TopObjectsInRegion
        ))
    );
}

#[test]
fn malformed_partial_identities_are_rejected() {
    for (count, members, positions) in [
        (1, vec![9, 11], vec![]),
        (2, vec![9, 9], vec![]),
        (2, vec![9], vec![(2, 9)]),
        (2, vec![9], vec![(0, 11)]),
        (2, vec![9], vec![(0, 9), (1, 9)]),
    ] {
        assert!(
            RuntimeRegionObjects::partial(
                count,
                members.into_iter().map(object).collect(),
                positions
                    .into_iter()
                    .map(|(depth, member)| (depth, object(member)))
                    .collect(),
            )
            .is_none()
        );
    }
    assert!(
        RuntimeRegionObjects::partial(
            1,
            vec![ObjectReference::LastKnown(
                crate::state::LastKnownId::from_index(1)
            )],
            BTreeMap::new(),
        )
        .is_none()
    );
}

#[test]
fn membership_queries_do_not_mistake_unobserved_objects_for_absence() {
    use crate::game::evaluator::RuntimeQueries;
    let partial = PartialRegions(partial(40, &[9], &[]));
    let location = ObjectLocation {
        region: RegionId::from_index(1),
        container: None,
    };
    assert_eq!(partial.object_in_region(&object(9), location), Some(true));
    assert_eq!(partial.object_in_region(&object(10), location), None);
    let complete =
        PartialRegions(RuntimeRegionObjects::partial(1, vec![object(9)], BTreeMap::new()).unwrap());
    assert_eq!(
        complete.object_in_region(&object(10), location),
        Some(false)
    );
}

#[test]
fn gaps_and_empty_requests_preserve_counts_without_allocating_opaque_cards() {
    let knowledge = partial(u32::MAX, &[9], &[(2, 9)]);
    assert_eq!(knowledge.count(), Some(u32::MAX));
    assert_eq!(knowledge.clone().top(0), Some(vec![]));
    assert_eq!(knowledge.top(1), None);
    let empty = partial(0, &[], &[]);
    assert_eq!(empty.count(), Some(0));
    assert_eq!(empty.clone().contains(&object(9)), Some(false));
    assert_eq!(empty.clone().into_members(), Some(vec![]));
    assert_eq!(empty.top(usize::MAX), Some(vec![]));
}

#[test]
fn a_scan_of_a_thousand_cards_stops_at_the_match_on_the_bottom() {
    let library = Register::new(1, ValueType::Region);
    let one = Register::new(2, ValueType::Int);
    let matches = Register::new(3, ValueType::ObjectSet);
    let scanned = Register::new(4, ValueType::ObjectSet);
    let size = Register::new(5, ValueType::Int);
    let player = Register::new(0, ValueType::Player);
    let knowledge = RuntimeRegionObjects::complete((1..=1_000).map(object).collect());
    assert_eq!(
        run(
            knowledge,
            vec![
                Operation::ConstInt { out: one, value: 1 },
                Operation::Select {
                    out: matches,
                    selector: SelectorKind::BottomObjectsInRegion,
                    inputs: vec![library, one],
                    maximum: 1,
                },
                Operation::Select {
                    out: scanned,
                    selector: SelectorKind::TopObjectsThroughMatch,
                    inputs: vec![library, matches, one],
                    maximum: 1_024,
                },
                Operation::Query {
                    out: size,
                    kind: QueryKind::ObjectSetSize,
                    inputs: vec![scanned],
                },
                life_change(player, size),
                Operation::Return,
            ],
        ),
        Ok(vec![ProgramEffect::LifeChange {
            player: PlayerId(1),
            amount: 1_000
        }])
    );
}

#[test]
fn filtered_walk_exhausts_a_miss_and_stops_at_the_first_of_two_matches() {
    let player = Register::new(0, ValueType::Player);
    let library = Register::new(1, ValueType::Region);
    let one = Register::new(2, ValueType::Int);
    let count = Register::new(3, ValueType::Int);
    let matches = Register::new(4, ValueType::ObjectSet);
    let scanned = Register::new(5, ValueType::ObjectSet);
    let size = Register::new(6, ValueType::Int);
    for (hits, expected) in [(0, 5), (2, 4)] {
        let knowledge = RuntimeRegionObjects::complete((1..=5).map(object).collect());
        assert_eq!(
            run(
                knowledge,
                vec![
                    Operation::ConstInt { out: one, value: 1 },
                    Operation::ConstInt {
                        out: count,
                        value: hits,
                    },
                    Operation::Select {
                        out: matches,
                        selector: SelectorKind::BottomObjectsInRegion,
                        inputs: vec![library, count],
                        maximum: 2,
                    },
                    Operation::Select {
                        out: scanned,
                        selector: SelectorKind::TopObjectsThroughMatch,
                        inputs: vec![library, matches, one],
                        maximum: 5,
                    },
                    Operation::Query {
                        out: size,
                        kind: QueryKind::ObjectSetSize,
                        inputs: vec![scanned],
                    },
                    life_change(player, size),
                    Operation::Return,
                ],
            ),
            Ok(vec![ProgramEffect::LifeChange {
                player: PlayerId(1),
                amount: expected,
            }])
        );
    }
}
