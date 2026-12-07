use std::collections::BTreeSet;

use crate::{
    CONTINUATION_VERSION, Capability, IR_VERSION, MAXIMUM_BOUNDED_ITEMS, NativeRegistry, Operation,
    Program, ProgramKind, Register, SelectorKind, ValueType, verify,
};

fn assert_merged_ice_selectors_keep_distinct_stable_tags() {
    let selectors = [
        (27, SelectorKind::ObjectsInSetUntapped),
        (28, SelectorKind::ObjectsInSetWithColor),
        (29, SelectorKind::ObjectsInRegionByCardTypeWithoutColor),
        (30, SelectorKind::BasicLandTypeOptions),
        (31, SelectorKind::TargetsDamagedBySource),
    ];
    let tags = selectors.map(|(tag, selector)| {
        assert_eq!(selector.tag(), tag);
        assert_eq!(SelectorKind::from_tag(tag), Some(selector));
        tag
    });
    assert_eq!(tags.into_iter().collect::<BTreeSet<_>>().len(), tags.len());
}

#[test]
fn object_targets_selector_has_a_stable_tag_and_typed_output() {
    assert_eq!(SelectorKind::TargetsFromObjects.tag(), 34);
    assert_eq!(
        SelectorKind::from_tag(34),
        Some(SelectorKind::TargetsFromObjects)
    );
    assert_eq!(SelectorKind::ObjectsFromTargets.tag(), 49);
    assert_eq!(
        SelectorKind::from_tag(49),
        Some(SelectorKind::ObjectsFromTargets)
    );
    let objects = Register::new(0, ValueType::ObjectSet);
    let targets = Register::new(1, ValueType::TargetSet);
    let program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![objects],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([Capability::CandidateSelection]),
        operations: vec![
            Operation::Select {
                out: targets,
                selector: SelectorKind::TargetsFromObjects,
                inputs: vec![objects],
                maximum: MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::Select {
                out: Register::new(2, ValueType::ObjectSet),
                selector: SelectorKind::ObjectsFromTargets,
                inputs: vec![targets],
                maximum: MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::Return,
        ],
    };
    verify(&program, &NativeRegistry::default()).expect("typed bounded object targets");
}

#[test]
fn creator_provenance_selector_verifies_exact_operands_and_bounds() {
    assert_merged_ice_selectors_keep_distinct_stable_tags();
    for (tag, selector) in [
        (22, SelectorKind::ObjectsInSetCreatedByObject),
        (23, SelectorKind::ObjectsInSetBlockedOnlyByObjectThisCombat),
    ] {
        assert_eq!(selector.tag(), tag);
        assert_eq!(SelectorKind::from_tag(tag), Some(selector));
        verify_object_relationship_selector(selector);
    }
}

fn verify_object_relationship_selector(selector: SelectorKind) {
    let objects = Register::new(0, ValueType::ObjectSet);
    let creator = Register::new(1, ValueType::Object);
    let mut program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![objects, creator],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([Capability::CandidateSelection]),
        operations: vec![
            Operation::Select {
                out: Register::new(2, ValueType::ObjectSet),
                selector,
                inputs: vec![objects, creator],
                maximum: MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::Return,
        ],
    };
    verify(&program, &NativeRegistry::default()).expect("typed bounded provenance filter");
    for bound in [0, MAXIMUM_BOUNDED_ITEMS + 1] {
        let mut invalid = program.clone();
        let Operation::Select { maximum, .. } = &mut invalid.operations[0] else {
            unreachable!()
        };
        *maximum = bound;
        assert!(verify(&invalid, &NativeRegistry::default()).is_err());
    }
    for inputs in [
        vec![creator, objects],
        vec![objects],
        vec![creator, creator],
    ] {
        let mut invalid = program.clone();
        let Operation::Select {
            inputs: operands, ..
        } = &mut invalid.operations[0]
        else {
            unreachable!()
        };
        *operands = inputs;
        assert!(verify(&invalid, &NativeRegistry::default()).is_err());
    }
    program.required_capabilities.clear();
    assert!(verify(&program, &NativeRegistry::default()).is_err());
}

#[test]
fn blocking_object_selector_verifies_object_set_operands() {
    assert_eq!(SelectorKind::ObjectsInSetBlocking.tag(), 18);
    assert_eq!(
        SelectorKind::from_tag(18),
        Some(SelectorKind::ObjectsInSetBlocking)
    );
    let objects = Register::new(0, ValueType::ObjectSet);
    let blocking = Register::new(1, ValueType::ObjectSet);
    let program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![objects],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([Capability::CandidateSelection]),
        operations: vec![
            Operation::Select {
                out: blocking,
                selector: SelectorKind::ObjectsInSetBlocking,
                inputs: vec![objects],
                maximum: MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::Return,
        ],
    };

    verify(&program, &NativeRegistry::default()).expect("blocking object selector");
}

#[test]
fn unique_greatest_life_selector_verifies_player_sets() {
    let players = Register::new(0, ValueType::PlayerSet);
    let leader = Register::new(1, ValueType::PlayerSet);
    let program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![players],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([Capability::CandidateSelection]),
        operations: vec![
            Operation::Select {
                out: leader,
                selector: SelectorKind::PlayersInSetWithUniqueGreatestLifeTotal,
                inputs: vec![players],
                maximum: 1,
            },
            Operation::Return,
        ],
    };

    verify(&program, &NativeRegistry::default()).expect("unique greatest-life selector");
}

#[test]
fn original_expansion_and_source_exclusion_selectors_have_fixed_typed_operands() {
    assert_eq!(SelectorKind::ObjectsInSetWithOriginalExpansion.tag(), 20);
    assert_eq!(SelectorKind::ObjectsInSetOtherThanObject.tag(), 21);
    assert_eq!(
        SelectorKind::from_tag(20),
        Some(SelectorKind::ObjectsInSetWithOriginalExpansion)
    );
    assert_eq!(
        SelectorKind::from_tag(21),
        Some(SelectorKind::ObjectsInSetOtherThanObject)
    );
    let objects = Register::new(0, ValueType::ObjectSet);
    let source = Register::new(1, ValueType::Object);
    let expansion = Register::new(2, ValueType::Int);
    let matching = Register::new(3, ValueType::ObjectSet);
    let others = Register::new(4, ValueType::ObjectSet);
    let program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![objects, source, expansion],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([Capability::CandidateSelection]),
        operations: vec![
            Operation::Select {
                out: matching,
                selector: SelectorKind::ObjectsInSetWithOriginalExpansion,
                inputs: vec![objects, expansion],
                maximum: MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::Select {
                out: others,
                selector: SelectorKind::ObjectsInSetOtherThanObject,
                inputs: vec![matching, source],
                maximum: MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::Return,
        ],
    };

    verify(&program, &NativeRegistry::default()).expect("typed expansion selectors");
}

#[test]
fn subtype_alternatives_check_operand_types_count_and_work() {
    let objects = Register::new(0, ValueType::ObjectSet);
    let first = Register::new(1, ValueType::Subtype);
    let second = Register::new(2, ValueType::Subtype);
    let selector = SelectorKind::ObjectsInSetWithAnySubtype;
    let registry = NativeRegistry::default();
    let program = |inputs| Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![objects, first, second],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([Capability::CandidateSelection]),
        operations: vec![
            Operation::Select {
                out: Register::new(3, ValueType::ObjectSet),
                selector,
                inputs,
                maximum: 10,
            },
            Operation::Return,
        ],
    };
    let valid = program(vec![objects, first, second]);
    let report = verify(&valid, &registry).expect("two subtype alternatives");
    assert_eq!(report.worst_case_work, 23);
    assert_eq!(
        crate::work_price::operation(&registry, &valid.operations[0]).unwrap(),
        22
    );
    for inputs in [
        vec![objects, first],
        vec![objects, first, objects],
        [
            vec![objects],
            vec![first; crate::MAXIMUM_SUBTYPE_ALTERNATIVES + 1],
        ]
        .concat(),
    ] {
        assert!(verify(&program(inputs), &registry).is_err());
    }
}

#[test]
fn name_alternatives_require_complete_hashes_and_charge_per_candidate() {
    let candidates = Register::new(0, ValueType::ObjectSet);
    let exclude = Register::new(1, ValueType::Bool);
    let word = Register::new(2, ValueType::Int);
    let registry = NativeRegistry::default();
    let program = |head, word_count| Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![candidates, exclude, word],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([Capability::CandidateSelection]),
        operations: vec![
            Operation::Select {
                out: Register::new(3, ValueType::ObjectSet),
                selector: SelectorKind::ObjectsInSetByCardNames,
                inputs: [head, vec![word; word_count]].concat(),
                maximum: 10,
            },
            Operation::Return,
        ],
    };
    let two_names = 2 * crate::CARD_NAME_HASH_WORDS;
    let valid = program(vec![candidates, exclude], two_names);
    let report = verify(&valid, &registry).expect("two complete name hashes");
    assert_eq!(report.worst_case_work, 25);
    assert_eq!(
        crate::work_price::operation(&registry, &valid.operations[0]).unwrap(),
        24
    );
    for word_count in [
        0,
        two_names - 1,
        (crate::MAXIMUM_NAME_ALTERNATIVES + 1) * crate::CARD_NAME_HASH_WORDS,
    ] {
        assert!(verify(&program(vec![candidates, exclude], word_count), &registry).is_err());
    }
    assert!(verify(&program(vec![candidates, word], two_names), &registry).is_err());
}

#[test]
fn mana_value_filter_prices_a_lookup_and_each_comparison() {
    let candidates = Register::new(0, ValueType::ObjectSet);
    let any = Register::new(1, ValueType::Bool);
    let operand = Register::new(2, ValueType::Int);
    let registry = NativeRegistry::default();
    let program = |flag, count| Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![candidates, any, operand],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([Capability::CandidateSelection]),
        operations: vec![
            Operation::Select {
                out: Register::new(3, ValueType::ObjectSet),
                selector: SelectorKind::ObjectsInSetByManaValue,
                inputs: [vec![candidates, flag], vec![operand; count]].concat(),
                maximum: 10,
            },
            Operation::Return,
        ],
    };
    let valid = program(any, 4);
    let report = verify(&valid, &registry).expect("two typed comparisons");
    assert_eq!(report.worst_case_work, 35);
    assert_eq!(
        crate::work_price::operation(&registry, &valid.operations[0]).unwrap(),
        34
    );
    for count in [0, 3, 2 * (crate::MAXIMUM_MANA_VALUE_COMPARISONS + 1)] {
        assert!(verify(&program(any, count), &registry).is_err());
    }
    assert!(verify(&program(operand, 4), &registry).is_err());
}
