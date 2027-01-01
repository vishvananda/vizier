//! A predicate selection admits a bounded predicate whose atoms read typed
//! inputs, and whose every input is read.
use super::{NativeRegistry, VerificationErrorKind, verify};
use crate::{
    CONTINUATION_VERSION, Capability, IR_VERSION, MAXIMUM_PREDICATE_DEPTH, ObjectPredicate,
    Operation, Program, ProgramKind, RegionKind, Register, SelectorKind, ValueType,
};
use std::collections::BTreeSet;

const CREATURE: u8 = 2;

fn program(predicate: ObjectPredicate, inputs: Vec<Register>) -> Program {
    let player = Register::new(0, ValueType::Player);
    let region = Register::new(1, ValueType::Region);
    let all = Register::new(2, ValueType::ObjectSet);
    let out = Register::new(3, ValueType::ObjectSet);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![player],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::RegionQuery,
            Capability::CandidateSelection,
        ]),
        operations: vec![
            Operation::ResolveRegion {
                out: region,
                kind: RegionKind::Battlefield,
                owner: None,
            },
            Operation::Select {
                out: all,
                selector: SelectorKind::ObjectsInRegion,
                inputs: vec![region],
                maximum: 1024,
            },
            Operation::SelectMatching {
                out,
                objects: all,
                predicate,
                inputs,
                maximum: 1024,
            },
            Operation::Return,
        ],
    }
}

fn refusal(program: &Program) -> VerificationErrorKind {
    verify(program, &NativeRegistry::default())
        .expect_err("refused predicate")
        .kind
}

/// "Creatures you don't control": a conjunction with a negated input atom.
#[test]
fn a_typed_predicate_whose_inputs_are_read_verifies() {
    let player = Register::new(0, ValueType::Player);
    let predicate = ObjectPredicate::All(vec![
        ObjectPredicate::CardTypes(CREATURE),
        ObjectPredicate::Not(Box::new(ObjectPredicate::ControlledBy(0))),
    ]);
    verify(
        &program(predicate, vec![player]),
        &NativeRegistry::default(),
    )
    .expect("typed predicate");
}

#[test]
fn malformed_predicates_are_refused() {
    let player = Register::new(0, ValueType::Player);
    let cases = [
        (
            ObjectPredicate::CardTypes(CREATURE),
            vec![player],
            VerificationErrorKind::ArityMismatch,
        ),
        (
            ObjectPredicate::ControlledBy(1),
            vec![player],
            VerificationErrorKind::ArityMismatch,
        ),
        (
            ObjectPredicate::Subtype(0),
            vec![player],
            VerificationErrorKind::RegisterTypeMismatch,
        ),
        (
            ObjectPredicate::CardTypes(0),
            Vec::new(),
            VerificationErrorKind::InvalidSemanticValue,
        ),
        (
            ObjectPredicate::Any(Vec::new()),
            Vec::new(),
            VerificationErrorKind::InvalidSemanticValue,
        ),
        (
            (0..=MAXIMUM_PREDICATE_DEPTH).fold(ObjectPredicate::Token, |inner, _| {
                ObjectPredicate::Not(Box::new(inner))
            }),
            Vec::new(),
            VerificationErrorKind::InvalidSemanticValue,
        ),
        (
            ObjectPredicate::All(vec![ObjectPredicate::Tapped; 64]),
            Vec::new(),
            VerificationErrorKind::InvalidSemanticValue,
        ),
    ];
    for (predicate, inputs, expected) in cases {
        let program = program(predicate.clone(), inputs);
        assert_eq!(refusal(&program), expected, "{predicate:?}");
    }
}

/// The predicate is part of the program's identity, and a program of the
/// previous IR version is refused.
#[test]
fn predicate_programs_hash_by_predicate_and_require_the_current_version() {
    let tapped = program(ObjectPredicate::Tapped, Vec::new());
    let token = program(ObjectPredicate::Token, Vec::new());
    let hash = |program: &Program| {
        let mut hash = vizier_core::CanonicalHasher::new(b"predicate-test");
        crate::program_hash::hash_programs(&mut hash, std::slice::from_ref(program));
        hash.finish()
    };
    assert_ne!(hash(&tapped), hash(&token));
    let mut previous = tapped;
    previous.version = IR_VERSION - 1;
    assert_eq!(
        refusal(&previous),
        VerificationErrorKind::UnsupportedIrVersion
    );
}

/// A target predicate's inputs are typed values the admission names; the
/// same rules hold: each read matches its input's type, nothing reads past
/// the inputs and every input is read.
#[test]
fn predicate_inputs_are_typed_bounded_and_read() {
    use super::verify_predicate_inputs as inputs;
    let same = ObjectPredicate::SameObject(0);
    assert!(inputs(&same, &[ValueType::Object]).is_ok());
    assert!(inputs(&same, &[ValueType::Player]).is_err());
    let controlled = ObjectPredicate::All(vec![
        ObjectPredicate::CardTypes(CREATURE),
        ObjectPredicate::ControlledBy(0),
    ]);
    assert!(inputs(&controlled, &[ValueType::Player]).is_ok());
    let kind = |result: Result<(), super::VerificationError>| result.unwrap_err().kind;
    assert_eq!(
        kind(inputs(&controlled, &[ValueType::Int])),
        VerificationErrorKind::RegisterTypeMismatch
    );
    assert_eq!(
        kind(inputs(&controlled, &[])),
        VerificationErrorKind::ArityMismatch
    );
    assert_eq!(
        kind(inputs(&ObjectPredicate::Tapped, &[ValueType::Player])),
        VerificationErrorKind::ArityMismatch
    );
    assert_eq!(
        kind(inputs(&ObjectPredicate::All(Vec::new()), &[])),
        VerificationErrorKind::InvalidSemanticValue
    );
}

#[test]
fn aggregate_objects_requires_a_bounded_set_and_charges_each_read() {
    use crate::{IterationAuthority, ObjectMeasure, ObjectNumber, ObjectReduction, work_price};

    let objects = Register::new(3, ValueType::ObjectSet);
    let aggregate = |objects, maximum| Operation::AggregateObjects {
        objects,
        maximum,
        out: Register::new(4, ValueType::Int),
        measure: ObjectMeasure::Number(ObjectNumber::Power),
        reduction: ObjectReduction::Maximum,
    };
    let base = program(ObjectPredicate::CardTypes(CREATURE), vec![]);
    let work = |program: &Program| {
        verify(program, &NativeRegistry::default())
            .unwrap()
            .worst_case_work
    };
    let with = |op| {
        let mut p = base.clone();
        p.required_capabilities.insert(Capability::StateQuery);
        p.operations.insert(3, op);
        p
    };
    for n in [50, 200, 800] {
        assert_eq!(
            work(&with(aggregate(objects, n))) - work(&base),
            work_price::QUERY + u64::from(n) * (work_price::QUERY + work_price::INTEGER)
        );
    }
    let quality = |reduction| Operation::AggregateObjects {
        objects,
        maximum: 4,
        out: Register::new(4, ValueType::Int),
        measure: ObjectMeasure::Quality(crate::ObjectQuality::Name),
        reduction,
    };
    let _ = work(&with(quality(ObjectReduction::CountDistinct)));
    assert_eq!(
        refusal(&with(quality(ObjectReduction::Sum))),
        VerificationErrorKind::InvalidSemanticValue
    );
    for tag in 1..=9 {
        assert_eq!(
            ObjectMeasure::from_tag(tag).map(ObjectMeasure::tag),
            Some(tag)
        );
    }
    assert_eq!(ObjectMeasure::from_tag(10), None);
    assert_eq!(
        refusal(&with(aggregate(objects, 0))),
        VerificationErrorKind::InvalidCollectionBound
    );
    assert_eq!(
        refusal(&with(aggregate(Register::new(0, ValueType::Player), 4))),
        VerificationErrorKind::RegisterTypeMismatch
    );
    let nested = with(Operation::ForEach {
        collection: objects,
        item: Register::new(5, ValueType::Object),
        maximum: 2,
        authority: IterationAuthority::FiniteCollection,
        operations: vec![aggregate(objects, 4)],
    });
    assert_eq!(
        refusal(&nested),
        VerificationErrorKind::InvalidIterationAuthority
    );
    // A visit can aggregate a set that it made itself.
    let own = Register::new(6, ValueType::ObjectSet);
    let visit = with(Operation::ForEach {
        collection: objects,
        item: Register::new(5, ValueType::Object),
        maximum: 2,
        authority: IterationAuthority::FiniteCollection,
        operations: vec![
            Operation::AsObjectSet {
                out: own,
                input: Register::new(5, ValueType::Object),
            },
            aggregate(own, 1),
        ],
    });
    let _ = work(&visit);
}

#[test]
fn controller_count_tags_preserve_the_number_and_measure_spaces() {
    use crate::{ObjectMeasure, ObjectNumber, ObjectQuality};
    let numbers = [
        (1, ObjectNumber::Power),
        (2, ObjectNumber::Toughness),
        (3, ObjectNumber::ManaValue),
        (4, ObjectNumber::ColorCount),
        (27, ObjectNumber::PowerPlusToughness),
        (107, ObjectNumber::BasePower),
        (108, ObjectNumber::BaseToughness),
        (109, ObjectNumber::CommandZoneCasts),
        (110, ObjectNumber::ToxicValue),
        (112, ObjectNumber::ControllerGraveyardCardCount),
        (114, ObjectNumber::CastPositionThisTurn),
    ];
    for tag in u8::MIN..=u8::MAX {
        let expected = numbers.iter().find(|(n, _)| *n == tag).map(|(_, n)| *n);
        assert_eq!(ObjectNumber::from_tag(tag), expected, "number tag {tag}");
        if let Some(number) = expected {
            assert_eq!(number.tag(), tag);
            let expected_measure = if number.requires_literal_comparison() {
                None
            } else {
                Some(ObjectMeasure::Number(number))
            };
            assert_eq!(ObjectMeasure::from_tag(tag), expected_measure);
        }
    }
    for (tag, quality) in [
        (5, ObjectQuality::Name),
        (6, ObjectQuality::CardType),
        (7, ObjectQuality::CreatureType),
        (8, ObjectQuality::Color),
        (9, ObjectQuality::CounterKind),
        (12, ObjectQuality::CardTypeSet),
        (13, ObjectQuality::ColorSet),
    ] {
        assert_eq!(
            ObjectMeasure::from_tag(tag),
            Some(ObjectMeasure::Quality(quality))
        );
    }
    // These tags have separate operand-bearing decoders, not a plain measure.
    assert_eq!(ObjectMeasure::from_tag(10), None);
    assert_eq!(ObjectMeasure::from_tag(11), None);
    assert_eq!(ObjectNumber::from_tag(111), None);
    assert_eq!(ObjectMeasure::from_tag(111), None);
    assert_eq!(ObjectMeasure::from_tag(113), None);
}

#[test]
fn controller_counts_are_admitted_only_in_literal_live_comparisons() {
    use crate::{IntegerComparison, ObjectMeasure, ObjectNumber, ObjectReduction};
    let registry = NativeRegistry::default();
    for number in [
        ObjectNumber::ControllerGraveyardCardCount,
        ObjectNumber::CastPositionThisTurn,
    ] {
        for comparison in IntegerComparison::ALL {
            let predicate = ObjectPredicate::Compare {
                number,
                comparison,
                value: 3,
            };
            if number == ObjectNumber::CastPositionThisTurn
                && comparison != IntegerComparison::Equal
            {
                assert_eq!(
                    refusal(&program(predicate, vec![])),
                    VerificationErrorKind::InvalidSemanticValue
                );
                continue;
            }
            verify(&program(predicate.clone(), vec![]), &registry).expect("literal comparison");
            assert!(!crate::history_predicate(&predicate));
            let query = crate::HistoryMoveQuery::moves(None, None);
            assert!(!query.answers(&predicate));
            assert!(!crate::history_predicate(&ObjectPredicate::Not(Box::new(
                predicate
            ))));
        }
        let input_predicates = [
            ObjectPredicate::CompareInput {
                number,
                comparison: IntegerComparison::Equal,
                input: 0,
            },
            ObjectPredicate::ParityInput { number, input: 0 },
        ];
        for predicate in input_predicates {
            assert_eq!(
                super::verify_predicate_inputs(&predicate, &[ValueType::Int])
                    .unwrap_err()
                    .kind,
                VerificationErrorKind::InvalidSemanticValue
            );
        }
        let extreme = ObjectPredicate::ExtremeAmongPresent {
            number,
            highest: true,
            member: Box::new(ObjectPredicate::Token),
        };
        assert_eq!(
            refusal(&program(extreme, vec![])),
            VerificationErrorKind::InvalidSemanticValue
        );
        let mut aggregate = program(ObjectPredicate::Token, vec![]);
        aggregate
            .required_capabilities
            .insert(Capability::StateQuery);
        aggregate.operations.insert(
            3,
            Operation::AggregateObjects {
                objects: Register::new(3, ValueType::ObjectSet),
                maximum: 4,
                out: Register::new(4, ValueType::Int),
                measure: ObjectMeasure::Number(number),
                reduction: ObjectReduction::Sum,
            },
        );
        assert_eq!(
            refusal(&aggregate),
            VerificationErrorKind::InvalidSemanticValue
        );
        for reduction in [
            crate::HistoryReduction::Total(number),
            crate::HistoryReduction::Greatest(number),
        ] {
            let query = crate::HistoryMoveQuery {
                event: crate::HistoryEvent::Creation,
                reduction,
            };
            assert!(!query.pairs());
            assert_eq!(crate::HistoryMoveQuery::from_tags(query.tags()), None);
        }
    }
    // Previously admitted history characteristics remain admitted.
    let historical = crate::HistoryMoveQuery {
        event: crate::HistoryEvent::Creation,
        reduction: crate::HistoryReduction::Total(ObjectNumber::Power),
    };
    assert!(historical.pairs());
    assert_eq!(
        crate::HistoryMoveQuery::from_tags(historical.tags()),
        Some(historical)
    );
}

#[test]
fn controller_counts_are_not_selection_test_codes() {
    use crate::{ObjectNumber, SelectionSetTest};
    for number in [
        ObjectNumber::ControllerGraveyardCardCount,
        ObjectNumber::CastPositionThisTurn,
    ] {
        for test in [
            SelectionSetTest::DifferentNumber(number),
            SelectionSetTest::TotalAtMost(number),
            SelectionSetTest::EmptyOrTotalAtLeast(number),
        ] {
            assert_eq!(SelectionSetTest::from_code(test.code()), None);
        }
    }
    for number in [
        ObjectNumber::Power,
        ObjectNumber::Toughness,
        ObjectNumber::ManaValue,
        ObjectNumber::ColorCount,
    ] {
        for test in [
            SelectionSetTest::DifferentNumber(number),
            SelectionSetTest::TotalAtMost(number),
            SelectionSetTest::EmptyOrTotalAtLeast(number),
        ] {
            assert_eq!(SelectionSetTest::from_code(test.code()), Some(test));
        }
    }
}

#[test]
fn controller_count_measure_space_and_ir_version_are_closed() {
    use crate::{IntegerComparison, ObjectMeasure, ObjectNumber, ObjectQuality};

    let qualities = [
        (5, ObjectQuality::Name),
        (6, ObjectQuality::CardType),
        (7, ObjectQuality::CreatureType),
        (8, ObjectQuality::Color),
        (9, ObjectQuality::CounterKind),
        (12, ObjectQuality::CardTypeSet),
        (13, ObjectQuality::ColorSet),
    ];
    for tag in u8::MIN..=u8::MAX {
        let expected = qualities
            .iter()
            .find(|(code, _)| *code == tag)
            .map(|(_, quality)| ObjectMeasure::Quality(*quality))
            .or_else(|| {
                ObjectNumber::from_tag(tag)
                    .filter(|number| !number.requires_literal_comparison())
                    .map(ObjectMeasure::Number)
            });
        assert_eq!(ObjectMeasure::from_tag(tag), expected, "measure tag {tag}");
    }

    let predicate = ObjectPredicate::Compare {
        number: ObjectNumber::ControllerGraveyardCardCount,
        comparison: IntegerComparison::Equal,
        value: 3,
    };
    let current = program(predicate, vec![]);
    verify(&current, &NativeRegistry::default()).expect("current IR version");
    let mut previous = current.clone();
    previous.version = IR_VERSION - 1;
    assert_eq!(
        refusal(&previous),
        VerificationErrorKind::UnsupportedIrVersion
    );
    let mut future = current;
    future.version = IR_VERSION + 1;
    assert_eq!(
        refusal(&future),
        VerificationErrorKind::UnsupportedIrVersion
    );
}

#[test]
fn empty_or_total_at_least_codes_reject_unknown_numbers() {
    use crate::{ObjectNumber, SelectionSetTest};
    let test = SelectionSetTest::EmptyOrTotalAtLeast(ObjectNumber::Power);
    assert_eq!(test.code(), 40 + i64::from(ObjectNumber::Power.tag()));
    assert_eq!(SelectionSetTest::from_code(test.code()), Some(test));
    assert_eq!(SelectionSetTest::from_code(40), None);
    assert_eq!(SelectionSetTest::from_code(49), None);
    assert_eq!(SelectionSetTest::from_code(50), None);
}
