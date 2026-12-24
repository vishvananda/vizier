use crate::state::EvaluatedProposal;
use std::collections::BTreeSet;

use vizier_content_magic::{AbilityDefId, BasicLandType, GrantedKeyword, PermanentType};
use vizier_core::{ObjectId, PlayerId};
use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, IntegerComparison,
    IntegerDivisionRounding, IterationAuthority, Operation, Program, ProgramKind, ProposalKind,
    QueryKind, Register, RulesetBuilder, SelectorKind, ValueType,
};

use super::tests::NoQueries;
use super::{DestroySelection, EvaluationError, ProgramEffect, RuntimeValue, evaluate};
use crate::state::{ObjectLocation, ObjectReference, RegionId, TargetRef};

#[test]
fn related_object_selection_decodes_tags_before_queries_and_enforces_bounds() {
    use vizier_rules::ObjectRelationKind;
    super::evaluator_radiance::tests::shared_color_is_nontransitive_colorless_is_not_a_color_and_bounds_are_enforced();

    let source = Register::new(0, ValueType::Object);
    let relation = Register::new(1, ValueType::Int);
    let objects = Register::new(2, ValueType::ObjectSet);
    let regeneration = Register::new(3, ValueType::Bool);
    let mut program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![source, relation],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::CandidateSelection,
            Capability::CoreAction(ActionKind::DestroyObjects),
        ]),
        operations: vec![
            Operation::Select {
                out: objects,
                selector: SelectorKind::RelatedObjectsOfObject,
                inputs: vec![source, relation],
                maximum: 2,
            },
            Operation::ConstBool {
                out: regeneration,
                value: false,
            },
            Operation::ApplyAction {
                kind: ActionKind::DestroyObjects,
                inputs: vec![objects, regeneration],
                continuation_slot: None,
                item_bound: 2,
            },
            Operation::Return,
        ],
    };
    let mut builder = RulesetBuilder::default();
    for capability in &program.required_capabilities {
        builder.provide_capability(*capability);
    }
    let ruleset = builder.freeze().expect("relation selection ruleset");
    let object = ObjectReference::Live(ObjectId::from_parts(31, 1));
    let run = |program: &Program, tag| {
        evaluate(
            &super::tests::FixedStateQueries,
            &ruleset,
            program,
            vec![RuntimeValue::Object(object.clone()), RuntimeValue::Int(tag)],
        )
    };
    assert_eq!(ObjectRelationKind::CombatOpponent.runtime_tag(), 1);
    assert_eq!(ObjectRelationKind::CombatBandmate.runtime_tag(), 2);
    assert_eq!(
        run(&program, 1),
        Ok(vec![ProgramEffect::Destroy {
            selection: DestroySelection::Objects(vec![
                object.clone(),
                ObjectReference::Live(ObjectId::from_parts(32, 1)),
            ]),
            regeneration_allowed: false,
        }]),
    );
    for tag in [i64::MIN, -1, 0, i64::MAX] {
        assert_eq!(ObjectRelationKind::from_runtime_tag(tag), None);
        assert_eq!(
            run(&program, tag),
            Err(EvaluationError::MissingSelectorQuery(
                SelectorKind::RelatedObjectsOfObject
            )),
            "the fixture returns a set for every typed relation, so invalid tags must fail before querying",
        );
    }
    let Operation::Select { maximum, .. } = &mut program.operations[0] else {
        panic!("selection operation");
    };
    *maximum = 1;
    assert_eq!(
        run(&program, 1),
        Err(EvaluationError::SelectionBoundExceeded {
            actual: 2,
            maximum: 1
        }),
    );
}

#[test]
fn object_set_size_counts_and_branches_without_state_queries() {
    let objects = Register::new(0, ValueType::ObjectSet);
    let player = Register::new(1, ValueType::Player);
    let count = Register::new(2, ValueType::Int);
    let zero = Register::new(3, ValueType::Int);
    let present = Register::new(4, ValueType::Bool);
    let missing = Register::new(5, ValueType::Int);
    let program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![objects, player],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([Capability::LifeChangeProposal]),
        operations: vec![
            Operation::Query {
                out: count,
                kind: QueryKind::ObjectSetSize,
                inputs: vec![objects],
            },
            Operation::ConstInt {
                out: zero,
                value: 0,
            },
            Operation::ConstInt {
                out: missing,
                value: -1,
            },
            Operation::CompareInt {
                out: present,
                left: count,
                right: zero,
                comparison: IntegerComparison::GreaterThan,
            },
            Operation::If {
                condition: present,
                then_operations: vec![Operation::ProposeEvent {
                    kind: ProposalKind::LifeChange,
                    inputs: vec![player, count],
                }],
                else_operations: vec![Operation::ProposeEvent {
                    kind: ProposalKind::LifeChange,
                    inputs: vec![player, missing],
                }],
            },
            Operation::Return,
        ],
    };
    let mut builder = RulesetBuilder::default();
    builder.provide_capability(Capability::LifeChangeProposal);
    let ruleset = builder
        .freeze()
        .expect("size query needs no state capability");
    for count in [0_u32, 1, 17, u32::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS)] {
        let objects = (0..count)
            .map(|index| ObjectReference::Live(ObjectId::from_parts(index, 1)))
            .collect();
        assert_eq!(
            evaluate(
                &NoQueries,
                &ruleset,
                &program,
                vec![
                    RuntimeValue::ObjectSet(objects),
                    RuntimeValue::Player(PlayerId(1))
                ],
            ),
            Ok(vec![ProgramEffect::LifeChange {
                player: PlayerId(1),
                amount: if count == 0 { -1 } else { i64::from(count) },
            }])
        );
    }
}

#[test]
fn least_power_selection_preserves_all_tied_creatures() {
    let objects = Register::new(0, ValueType::ObjectSet);
    let least = Register::new(1, ValueType::ObjectSet);
    let object = Register::new(2, ValueType::Object);
    let amount = Register::new(3, ValueType::Int);
    let program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![objects],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::CandidateSelection,
            Capability::DamageProposal,
        ]),
        operations: vec![
            Operation::Select {
                out: least,
                selector: SelectorKind::ObjectsInSetWithLeastPower,
                inputs: vec![objects],
                maximum: 3,
            },
            Operation::ConstInt {
                out: amount,
                value: 1,
            },
            Operation::ForEach {
                collection: least,
                item: object,
                maximum: 3,
                authority: IterationAuthority::FiniteCollection,
                operations: vec![Operation::ProposeEvent {
                    kind: ProposalKind::Damage,
                    inputs: vec![object, amount],
                }],
            },
            Operation::Return,
        ],
    };
    let mut builder = RulesetBuilder::default();
    for capability in &program.required_capabilities {
        builder.provide_capability(*capability);
    }
    let ruleset = builder.freeze().expect("ruleset");
    let object = |index| ObjectReference::Live(ObjectId::from_parts(index, 1));

    assert_eq!(
        evaluate(
            &NoQueries,
            &ruleset,
            &program,
            vec![RuntimeValue::ObjectSet(vec![
                object(31),
                object(32),
                object(33),
            ])],
        ),
        Ok(vec![
            ProgramEffect::Damage {
                target: TargetRef::Object(ObjectId::from_parts(32, 1)),
                amount: 1,
            },
            ProgramEffect::Damage {
                target: TargetRef::Object(ObjectId::from_parts(33, 1)),
                amount: 1,
            },
        ])
    );
}

#[test]
fn unique_greatest_life_selection_returns_one_player_or_empty_on_tie() {
    let players = Register::new(0, ValueType::PlayerSet);
    let leaders = Register::new(1, ValueType::PlayerSet);
    let leader = Register::new(2, ValueType::Player);
    let amount = Register::new(3, ValueType::Int);
    let program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![players],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::CandidateSelection,
            Capability::LifeChangeProposal,
        ]),
        operations: vec![
            Operation::Select {
                out: leaders,
                selector: SelectorKind::PlayersInSetWithUniqueGreatestLifeTotal,
                inputs: vec![players],
                maximum: 1,
            },
            Operation::ConstInt {
                out: amount,
                value: 1,
            },
            Operation::ForEach {
                collection: leaders,
                item: leader,
                maximum: 1,
                authority: IterationAuthority::FiniteCollection,
                operations: vec![Operation::ProposeEvent {
                    kind: ProposalKind::LifeChange,
                    inputs: vec![leader, amount],
                }],
            },
            Operation::Return,
        ],
    };
    let mut builder = RulesetBuilder::default();
    for capability in &program.required_capabilities {
        builder.provide_capability(*capability);
    }
    let ruleset = builder.freeze().expect("ruleset");

    assert_eq!(
        evaluate(
            &NoQueries,
            &ruleset,
            &program,
            vec![RuntimeValue::PlayerSet(vec![
                PlayerId(1),
                PlayerId(2),
                PlayerId(3),
            ])],
        ),
        Ok(vec![ProgramEffect::LifeChange {
            player: PlayerId(2),
            amount: 1,
        }])
    );
    assert_eq!(
        evaluate(
            &NoQueries,
            &ruleset,
            &program,
            vec![RuntimeValue::PlayerSet(vec![
                PlayerId(1),
                PlayerId(2),
                PlayerId(4),
            ])],
        ),
        Ok(Vec::new())
    );
}

#[test]
fn selected_legal_targets_can_be_counted_divided_and_iterated() {
    let ability = Register::new(0, ValueType::Ability);
    let amount = Register::new(1, ValueType::Int);
    let targets = Register::new(2, ValueType::TargetSet);
    let count = Register::new(3, ValueType::Int);
    let zero = Register::new(4, ValueType::Int);
    let has_targets = Register::new(5, ValueType::Bool);
    let share = Register::new(6, ValueType::Int);
    let target = Register::new(7, ValueType::Target);
    let program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![ability, amount],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::CandidateSelection,
            Capability::DamageProposal,
        ]),
        operations: vec![
            Operation::Select {
                out: targets,
                selector: SelectorKind::LegalTargets,
                inputs: vec![ability],
                maximum: 4,
            },
            Operation::Query {
                out: count,
                kind: QueryKind::TargetSetSize,
                inputs: vec![targets],
            },
            Operation::ConstInt {
                out: zero,
                value: 0,
            },
            Operation::CompareInt {
                out: has_targets,
                left: count,
                right: zero,
                comparison: IntegerComparison::GreaterThan,
            },
            Operation::If {
                condition: has_targets,
                then_operations: vec![
                    Operation::CheckedDivide {
                        out: share,
                        dividend: amount,
                        divisor: count,
                        rounding: IntegerDivisionRounding::Floor,
                    },
                    Operation::ForEach {
                        collection: targets,
                        item: target,
                        maximum: 4,
                        authority: IterationAuthority::FiniteCollection,
                        operations: vec![Operation::ProposeEvent {
                            kind: ProposalKind::Damage,
                            inputs: vec![target, share],
                        }],
                    },
                ],
                else_operations: Vec::new(),
            },
            Operation::Return,
        ],
    };
    let mut builder = RulesetBuilder::default();
    for capability in &program.required_capabilities {
        builder.provide_capability(*capability);
    }
    let ruleset = builder.freeze().expect("ruleset");

    assert_eq!(
        evaluate(
            &NoQueries,
            &ruleset,
            &program,
            vec![
                RuntimeValue::Ability(AbilityDefId::from_index(7)),
                RuntimeValue::Int(9),
            ],
        ),
        Ok(vec![
            ProgramEffect::Damage {
                target: TargetRef::Object(ObjectId::from_parts(31, 1)),
                amount: 4,
            },
            ProgramEffect::Damage {
                target: TargetRef::Player(vizier_core::PlayerId(2)),
                amount: 4,
            },
        ])
    );
}

#[test]
fn top_objects_selection_preserves_top_to_bottom_order() {
    let region = Register::new(0, ValueType::Region);
    let count = Register::new(1, ValueType::Int);
    let objects = Register::new(2, ValueType::ObjectSet);
    let object = Register::new(3, ValueType::Object);
    let amount = Register::new(4, ValueType::Int);
    let program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![region],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::CandidateSelection,
            Capability::DamageProposal,
        ]),
        operations: vec![
            Operation::ConstInt {
                out: count,
                value: 2,
            },
            Operation::Select {
                out: objects,
                selector: SelectorKind::TopObjectsInRegion,
                inputs: vec![region, count],
                maximum: 2,
            },
            Operation::ConstInt {
                out: amount,
                value: 1,
            },
            Operation::ForEach {
                collection: objects,
                item: object,
                maximum: 2,
                authority: IterationAuthority::FiniteCollection,
                operations: vec![Operation::ProposeEvent {
                    kind: ProposalKind::Damage,
                    inputs: vec![object, amount],
                }],
            },
            Operation::Return,
        ],
    };
    let mut builder = RulesetBuilder::default();
    for capability in &program.required_capabilities {
        builder.provide_capability(*capability);
    }
    let ruleset = builder.freeze().expect("ruleset");
    let location = ObjectLocation {
        region: RegionId::from_index(7),
        container: None,
    };

    assert_eq!(
        evaluate(
            &NoQueries,
            &ruleset,
            &program,
            vec![RuntimeValue::Region(location)],
        ),
        Ok(vec![
            ProgramEffect::Damage {
                target: TargetRef::Object(ObjectId::from_parts(32, 1)),
                amount: 1,
            },
            ProgramEffect::Damage {
                target: TargetRef::Object(ObjectId::from_parts(31, 1)),
                amount: 1,
            },
        ])
    );

    // A number above the size of the region takes all of it (rule 609.3).
    let mut over_bound = program;
    let Operation::ConstInt { value, .. } = &mut over_bound.operations[0] else {
        unreachable!("count constant")
    };
    *value = 3;
    let inputs = || vec![RuntimeValue::Region(location)];
    assert_eq!(
        evaluate(&NoQueries, &ruleset, &over_bound, inputs()).map(|effects| effects.len()),
        Ok(2)
    );
    // The bound limits the cards that are taken.
    let Operation::Select { maximum, .. } = &mut over_bound.operations[1] else {
        unreachable!("selection")
    };
    *maximum = 1;
    assert_eq!(
        evaluate(&NoQueries, &ruleset, &over_bound, inputs()),
        Err(EvaluationError::SelectionBoundExceeded {
            actual: 2,
            maximum: 1
        })
    );
}

#[test]
fn simultaneous_block_groups_zone_moves_and_enforces_its_bound() {
    let source = Register::new(0, ValueType::Region);
    let destination = Register::new(1, ValueType::Region);
    let controller = Register::new(2, ValueType::Player);
    let count = Register::new(3, ValueType::Int);
    let objects = Register::new(4, ValueType::ObjectSet);
    let object = Register::new(5, ValueType::Object);
    let target = Register::new(6, ValueType::Target);
    let program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![source, destination, controller],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::CandidateSelection,
            Capability::ZoneMoveProposal,
        ]),
        operations: vec![
            Operation::ConstInt {
                out: count,
                value: 2,
            },
            Operation::Simultaneous {
                maximum: 2,
                operations: vec![
                    Operation::Select {
                        out: objects,
                        selector: SelectorKind::TopObjectsInRegion,
                        inputs: vec![source, count],
                        maximum: 2,
                    },
                    Operation::ForEach {
                        collection: objects,
                        item: object,
                        maximum: 2,
                        authority: IterationAuthority::FiniteCollection,
                        operations: vec![
                            Operation::AsTarget {
                                out: target,
                                input: object,
                            },
                            Operation::ProposeEvent {
                                kind: ProposalKind::ZoneMove,
                                inputs: vec![target, destination, controller],
                            },
                        ],
                    },
                ],
            },
            Operation::Return,
        ],
    };
    let mut builder = RulesetBuilder::default();
    for capability in &program.required_capabilities {
        builder.provide_capability(*capability);
    }
    let ruleset = builder.freeze().expect("ruleset");
    let source_location = ObjectLocation {
        region: RegionId::from_index(7),
        container: None,
    };
    let destination_location = ObjectLocation {
        region: RegionId::from_index(8),
        container: None,
    };
    let player = vizier_core::PlayerId(1);

    assert_eq!(
        evaluate(
            &NoQueries,
            &ruleset,
            &program,
            vec![
                RuntimeValue::Region(source_location),
                RuntimeValue::Region(destination_location),
                RuntimeValue::Player(player),
            ],
        ),
        Ok(vec![ProgramEffect::Proposal(
            EvaluatedProposal::ZoneMoveBatch {
                moves: vec![
                    crate::state::EvaluatedZoneMove::ordinary(
                        TargetRef::Object(ObjectId::from_parts(32, 1)),
                        destination_location,
                        player,
                    ),
                    crate::state::EvaluatedZoneMove::ordinary(
                        TargetRef::Object(ObjectId::from_parts(31, 1)),
                        destination_location,
                        player,
                    ),
                ],
            }
        )])
    );

    let mut over_bound = program;
    let Operation::Simultaneous { maximum, .. } = &mut over_bound.operations[1] else {
        unreachable!("simultaneous block")
    };
    *maximum = 1;
    assert_eq!(
        evaluate(
            &NoQueries,
            &ruleset,
            &over_bound,
            vec![
                RuntimeValue::Region(source_location),
                RuntimeValue::Region(destination_location),
                RuntimeValue::Player(player),
            ],
        ),
        Err(EvaluationError::SelectionBoundExceeded {
            actual: 2,
            maximum: 1,
        })
    );
}

#[test]
fn keyword_filtered_object_iteration_emits_typed_damage() {
    let region = Register::new(0, ValueType::Region);
    let objects = Register::new(1, ValueType::ObjectSet);
    let keyword = Register::new(2, ValueType::Int);
    let with_keyword = Register::new(3, ValueType::ObjectSet);
    let without_keyword = Register::new(4, ValueType::ObjectSet);
    let with_object = Register::new(5, ValueType::Object);
    let without_object = Register::new(6, ValueType::Object);
    let amount = Register::new(7, ValueType::Int);
    let damage = |object| Operation::ProposeEvent {
        kind: ProposalKind::Damage,
        inputs: vec![object, amount],
    };
    let program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![region],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::CandidateSelection,
            Capability::DamageProposal,
        ]),
        operations: vec![
            Operation::Select {
                out: objects,
                selector: SelectorKind::ObjectsInRegion,
                inputs: vec![region],
                maximum: 2,
            },
            Operation::ConstInt {
                out: keyword,
                value: GrantedKeyword::Flying.runtime_tag(),
            },
            Operation::Select {
                out: with_keyword,
                selector: SelectorKind::ObjectsInSetWithKeyword,
                inputs: vec![objects, keyword],
                maximum: 2,
            },
            Operation::Select {
                out: without_keyword,
                selector: SelectorKind::ObjectsInSetWithoutKeyword,
                inputs: vec![objects, keyword],
                maximum: 2,
            },
            Operation::ConstInt {
                out: amount,
                value: 3,
            },
            Operation::ForEach {
                collection: with_keyword,
                item: with_object,
                maximum: 2,
                authority: IterationAuthority::FiniteCollection,
                operations: vec![damage(with_object)],
            },
            Operation::ForEach {
                collection: without_keyword,
                item: without_object,
                maximum: 2,
                authority: IterationAuthority::FiniteCollection,
                operations: vec![damage(without_object)],
            },
            Operation::Return,
        ],
    };
    let mut builder = RulesetBuilder::default();
    for capability in &program.required_capabilities {
        builder.provide_capability(*capability);
    }
    let ruleset = builder.freeze().expect("ruleset");
    let location = ObjectLocation {
        region: RegionId::from_index(7),
        container: None,
    };

    assert_eq!(
        evaluate(
            &NoQueries,
            &ruleset,
            &program,
            vec![RuntimeValue::Region(location)],
        ),
        Ok(vec![
            ProgramEffect::Damage {
                target: TargetRef::Object(ObjectId::from_parts(31, 1)),
                amount: 3,
            },
            ProgramEffect::Damage {
                target: TargetRef::Object(ObjectId::from_parts(32, 1)),
                amount: 3,
            },
        ])
    );
}

#[test]
fn controller_filtered_selection_keeps_only_matching_objects() {
    let objects = Register::new(0, ValueType::ObjectSet);
    let player = Register::new(1, ValueType::Player);
    let selected = Register::new(2, ValueType::ObjectSet);
    let object = Register::new(3, ValueType::Object);
    let amount = Register::new(4, ValueType::Int);
    let program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![objects, player],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::CandidateSelection,
            Capability::DamageProposal,
        ]),
        operations: vec![
            Operation::Select {
                out: selected,
                selector: SelectorKind::ObjectsInSetControlledByPlayer,
                inputs: vec![objects, player],
                maximum: 2,
            },
            Operation::ConstInt {
                out: amount,
                value: 2,
            },
            Operation::ForEach {
                collection: selected,
                item: object,
                maximum: 2,
                authority: IterationAuthority::FiniteCollection,
                operations: vec![Operation::ProposeEvent {
                    kind: ProposalKind::Damage,
                    inputs: vec![object, amount],
                }],
            },
            Operation::Return,
        ],
    };
    let mut builder = RulesetBuilder::default();
    for capability in &program.required_capabilities {
        builder.provide_capability(*capability);
    }
    let ruleset = builder.freeze().expect("ruleset");

    assert_eq!(
        evaluate(
            &NoQueries,
            &ruleset,
            &program,
            vec![
                RuntimeValue::ObjectSet(vec![
                    crate::state::ObjectReference::Live(ObjectId::from_parts(31, 1)),
                    crate::state::ObjectReference::Live(ObjectId::from_parts(32, 1)),
                ]),
                RuntimeValue::Player(vizier_core::PlayerId(2)),
            ],
        ),
        Ok(vec![ProgramEffect::Damage {
            target: TargetRef::Object(ObjectId::from_parts(32, 1)),
            amount: 2,
        }])
    );

    let mut owned_program = program;
    let Operation::Select { selector, .. } = &mut owned_program.operations[0] else {
        panic!("object-set selector");
    };
    *selector = SelectorKind::ObjectsInSetOwnedByPlayer;
    assert_eq!(
        evaluate(
            &NoQueries,
            &ruleset,
            &owned_program,
            vec![
                RuntimeValue::ObjectSet(vec![
                    crate::state::ObjectReference::Live(ObjectId::from_parts(31, 1)),
                    crate::state::ObjectReference::Live(ObjectId::from_parts(32, 1)),
                ]),
                RuntimeValue::Player(vizier_core::PlayerId(2)),
            ],
        ),
        Ok(vec![ProgramEffect::Damage {
            target: TargetRef::Object(ObjectId::from_parts(31, 1)),
            amount: 2,
        }])
    );
}

#[test]
fn object_selection_filters_types_and_bulk_destruction_preserves_sets() {
    let region = Register::new(0, ValueType::Region);
    let creature_mask = Register::new(1, ValueType::Int);
    let creatures = Register::new(2, ValueType::ObjectSet);
    let swamp_mask = Register::new(3, ValueType::Int);
    let swamps = Register::new(4, ValueType::ObjectSet);
    let regeneration_allowed = Register::new(5, ValueType::Bool);
    let regeneration_disallowed = Register::new(6, ValueType::Bool);
    let program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![region],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::CandidateSelection,
            Capability::CoreAction(ActionKind::DestroyObjects),
        ]),
        operations: vec![
            Operation::ConstInt {
                out: creature_mask,
                value: i64::from(PermanentType::Creature.runtime_bit()),
            },
            Operation::Select {
                out: creatures,
                selector: SelectorKind::ObjectsInRegionByCardType,
                inputs: vec![region, creature_mask],
                maximum: 2,
            },
            Operation::ConstBool {
                out: regeneration_allowed,
                value: true,
            },
            Operation::ApplyAction {
                kind: ActionKind::DestroyObjects,
                inputs: vec![creatures, regeneration_allowed],
                continuation_slot: None,
                item_bound: 2,
            },
            Operation::ConstInt {
                out: swamp_mask,
                value: i64::from(BasicLandType::Swamp.runtime_bit()),
            },
            Operation::Select {
                out: swamps,
                selector: SelectorKind::ObjectsInRegionByBasicLandType,
                inputs: vec![region, swamp_mask],
                maximum: 2,
            },
            Operation::ConstBool {
                out: regeneration_disallowed,
                value: false,
            },
            Operation::ApplyAction {
                kind: ActionKind::DestroyObjects,
                inputs: vec![swamps, regeneration_disallowed],
                continuation_slot: None,
                item_bound: 2,
            },
            Operation::Return,
        ],
    };
    let mut builder = RulesetBuilder::default();
    for capability in &program.required_capabilities {
        builder.provide_capability(*capability);
    }
    let ruleset = builder.freeze().expect("ruleset");
    ruleset
        .verify(&program)
        .expect("typed object selection program");
    let location = ObjectLocation {
        region: RegionId::from_index(7),
        container: None,
    };

    assert_eq!(
        evaluate(
            &NoQueries,
            &ruleset,
            &program,
            vec![RuntimeValue::Region(location)],
        ),
        Ok(vec![
            ProgramEffect::Destroy {
                selection: DestroySelection::Objects(vec![ObjectReference::Live(
                    ObjectId::from_parts(31, 1),
                )]),
                regeneration_allowed: true,
            },
            ProgramEffect::Destroy {
                selection: DestroySelection::Objects(vec![ObjectReference::Live(
                    ObjectId::from_parts(32, 1),
                )]),
                regeneration_allowed: false,
            },
        ])
    );
}

#[test]
fn subtype_filtered_selection_supports_positive_and_negative_sets() {
    let objects = Register::new(0, ValueType::ObjectSet);
    let subtype = Register::new(1, ValueType::Subtype);
    let walls = Register::new(2, ValueType::ObjectSet);
    let nonwalls = Register::new(3, ValueType::ObjectSet);
    let wall = Register::new(4, ValueType::Object);
    let nonwall = Register::new(5, ValueType::Object);
    let wall_damage = Register::new(6, ValueType::Int);
    let nonwall_damage = Register::new(7, ValueType::Int);
    let program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![objects],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::CandidateSelection,
            Capability::DamageProposal,
        ]),
        operations: vec![
            Operation::ConstSubtype {
                out: subtype,
                value: "Wall".to_owned(),
            },
            Operation::Select {
                out: walls,
                selector: SelectorKind::ObjectsInSetWithSubtype,
                inputs: vec![objects, subtype],
                maximum: 2,
            },
            Operation::Select {
                out: nonwalls,
                selector: SelectorKind::ObjectsInSetWithoutSubtype,
                inputs: vec![objects, subtype],
                maximum: 2,
            },
            Operation::ConstInt {
                out: wall_damage,
                value: 1,
            },
            Operation::ConstInt {
                out: nonwall_damage,
                value: 2,
            },
            Operation::ForEach {
                collection: walls,
                item: wall,
                maximum: 2,
                authority: IterationAuthority::FiniteCollection,
                operations: vec![Operation::ProposeEvent {
                    kind: ProposalKind::Damage,
                    inputs: vec![wall, wall_damage],
                }],
            },
            Operation::ForEach {
                collection: nonwalls,
                item: nonwall,
                maximum: 2,
                authority: IterationAuthority::FiniteCollection,
                operations: vec![Operation::ProposeEvent {
                    kind: ProposalKind::Damage,
                    inputs: vec![nonwall, nonwall_damage],
                }],
            },
            Operation::Return,
        ],
    };
    let mut builder = RulesetBuilder::default();
    for capability in &program.required_capabilities {
        builder.provide_capability(*capability);
    }
    let ruleset = builder.freeze().expect("ruleset");
    let object = |index| crate::state::ObjectReference::Live(ObjectId::from_parts(index, 1));

    assert_eq!(
        evaluate(
            &NoQueries,
            &ruleset,
            &program,
            vec![RuntimeValue::ObjectSet(vec![object(31), object(32)])],
        ),
        Ok(vec![
            ProgramEffect::Damage {
                target: TargetRef::Object(ObjectId::from_parts(31, 1)),
                amount: 1,
            },
            ProgramEffect::Damage {
                target: TargetRef::Object(ObjectId::from_parts(32, 1)),
                amount: 2,
            },
        ])
    );
}

#[test]
fn ordered_subset_union_preserves_domain_order_and_checks_membership() {
    use super::RegisterFile;
    use super::selection::evaluate;
    use vizier_rules::ValueType::ObjectSet;

    let object = |index, generation| ObjectReference::Live(ObjectId::from_parts(index, generation));
    let first = object(42, 1);
    let overlap = object(18, 1);
    let last = object(42, 2);
    let omitted = object(5, 1);
    let inputs = [0, 1, 2].map(|index| Register::new(index, ObjectSet));
    let mut registers = RegisterFile::new(inputs.len());
    registers.insert(
        0,
        RuntimeValue::ObjectSet(vec![
            first.clone(),
            overlap.clone(),
            omitted.clone(),
            last.clone(),
        ]),
    );
    registers.insert(
        1,
        RuntimeValue::ObjectSet(vec![overlap.clone(), last.clone()]),
    );
    registers.insert(
        2,
        RuntimeValue::ObjectSet(vec![first.clone(), overlap.clone()]),
    );
    let run = |registers: &RegisterFile, bound| {
        evaluate(
            &NoQueries,
            SelectorKind::UnionOfOrderedObjectSubsets,
            &inputs,
            bound,
            registers,
        )
    };
    assert_eq!(
        run(&registers, 4),
        Ok(RuntimeValue::ObjectSet(vec![
            first,
            overlap.clone(),
            last.clone()
        ]))
    );
    assert_eq!(
        run(&registers, 3),
        Err(EvaluationError::SelectionBoundExceeded {
            actual: 4,
            maximum: 3
        })
    );
    registers.insert(1, RuntimeValue::ObjectSet(vec![last, overlap]));
    assert_eq!(
        run(&registers, 4),
        Err(EvaluationError::InvalidObjectReference)
    );
    registers.insert(1, RuntimeValue::ObjectSet(vec![object(42, 3)]));
    assert_eq!(
        run(&registers, 4),
        Err(EvaluationError::InvalidObjectReference)
    );
}
