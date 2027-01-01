use std::collections::{BTreeMap, BTreeSet};

use prost::Message;
use vizier_content_magic::{AbilityDefId, TokenDefId};
use vizier_core::{CanonicalEncode, CanonicalHasher, Hash256, ObjectId, PlayerId};
use vizier_rules::{
    CONTINUATION_VERSION, Capability, CaptureKind, CaptureSpec, DurationCondition, DurationKind,
    DurationObject, DurationPlayer, DurationStep, IR_VERSION, IterationAuthority, Operation,
    Program, ProgramKind, ProposalKind, Register, RulesetBuilder, ValueType, VerificationReport,
};

use super::{decode_evaluation_continuation, encode_evaluation_continuation, private};
use crate::state::{
    EvaluatedProposal, EvaluationBlockStep, EvaluationBranch, EvaluationContinuation,
    EvaluationCursor, EvaluationFrame, EvaluationGroup, EvaluationIteration,
    EvaluationRegisterFile, EvaluationState, EvaluationValue, LastKnownId, ObjectLocation,
    ObjectReference, RegionId, TargetRef,
};

fn verified(program: &Program) -> VerificationReport {
    let mut builder = RulesetBuilder::default();
    for capability in &program.required_capabilities {
        builder.provide_capability(*capability);
    }
    builder.freeze().unwrap().verify(program).unwrap()
}

fn record(values: Vec<EvaluationValue>, report: VerificationReport) -> EvaluationContinuation {
    EvaluationContinuation {
        registers: EvaluationRegisterFile {
            values: values.into_iter().map(Some).collect(),
        },
        state: EvaluationState {
            validated_targets: BTreeSet::new(),
            invalid_registers: BTreeSet::new(),
            captures: BTreeMap::new(),
            invalid_captures: BTreeSet::new(),
            remaining_work: report.worst_case_work,
        },
        cursor: EvaluationCursor {
            root_next: 0,
            frames: Vec::new(),
            complete: false,
        },
        failed: false,
    }
}

fn hash(value: &impl CanonicalEncode) -> Hash256 {
    let mut hash = CanonicalHasher::new(b"evaluation-round-trip-test");
    hash.value(value);
    hash.finish()
}

pub(super) fn scalar_fixture() -> (Program, EvaluationContinuation) {
    let object = ObjectReference::Live(ObjectId::from_parts(7, 2));
    let target = TargetRef::Player(PlayerId(2));
    let location = ObjectLocation {
        region: RegionId::from_index(4),
        container: None,
    };
    let mut values = vec![
        (
            ValueType::CardName,
            EvaluationValue::CardName(vizier_content_magic::CardNameId::from_index(9)),
        ),
        (
            ValueType::Color,
            EvaluationValue::Color(crate::state::Color::Green),
        ),
        (
            ValueType::DecisionOptionSet,
            EvaluationValue::DecisionOptions(vizier_rules::ScalarChoiceKind::CardName),
        ),
        (
            ValueType::Color,
            EvaluationValue::PendingChoice(vizier_rules::ScalarChoiceKind::Color),
        ),
        (ValueType::Bool, EvaluationValue::Bool(false)),
        (ValueType::Int, EvaluationValue::Int(-123)),
        (ValueType::Player, EvaluationValue::Player(PlayerId(2))),
        (
            ValueType::Ability,
            EvaluationValue::Ability(AbilityDefId::from_index(7)),
        ),
        (ValueType::Object, EvaluationValue::Object(object.clone())),
        (
            ValueType::Object,
            EvaluationValue::Object(ObjectReference::LastKnown(LastKnownId::from_index(9))),
        ),
        (ValueType::Region, EvaluationValue::Region(location)),
        (
            ValueType::Definition,
            EvaluationValue::TokenDefinition(TokenDefId::from_index(3)),
        ),
        (
            ValueType::ScheduleBoundary,
            EvaluationValue::ScheduleBoundary(vizier_rules::ScheduleBoundaryKind::controller(
                vizier_rules::ScheduleStep::Draw,
            )),
        ),
        (
            ValueType::EntryValueDomain,
            EvaluationValue::EntryValueDomain(vizier_rules::EntryValueKind::Color),
        ),
        (
            ValueType::CapturedRule,
            EvaluationValue::CapturedRule(vizier_rules::CapturedRuleKind::CantBlock),
        ),
        (
            ValueType::CombatMembership,
            EvaluationValue::CombatMembership(vizier_rules::CombatMembershipKind::Remove),
        ),
        (ValueType::Target, EvaluationValue::Target(target.clone())),
        (
            ValueType::TargetSet,
            EvaluationValue::TargetSet(vec![target]),
        ),
        (
            ValueType::ObjectSet,
            EvaluationValue::ObjectSet(vec![object]),
        ),
        (
            ValueType::PlayerSet,
            EvaluationValue::PlayerSet(vec![PlayerId(2), PlayerId(1)]),
        ),
        (
            ValueType::Subtype,
            EvaluationValue::Subtype("Djinn".to_owned()),
        ),
        (
            ValueType::Subtype,
            EvaluationValue::CreatureType(vizier_content_magic::SubtypeId::from_index(3)),
        ),
        (
            ValueType::Subtype,
            EvaluationValue::CreatureTypes(vec![
                vizier_content_magic::SubtypeId::from_index(3),
                vizier_content_magic::SubtypeId::from_index(5),
                vizier_content_magic::SubtypeId::from_index(3),
            ]),
        ),
        (
            ValueType::Color,
            EvaluationValue::PlayerColors(vec![
                crate::state::Color::Green,
                crate::state::Color::Red,
                crate::state::Color::Green,
            ]),
        ),
        (ValueType::DamageResult, EvaluationValue::DamageResult(17)),
        (
            ValueType::DamageResult,
            EvaluationValue::ResolvedDamage(crate::state::DamageOutcome {
                total: 3,
                recipients: vec![crate::state::DamageRecipientOutcome {
                    target: TargetRef::Player(PlayerId(2)),
                    amount: 3,
                    bound: 20,
                    excess: 0,
                }],
            }),
        ),
    ];
    for duration in [
        DurationKind::UntilEndOfTurn,
        DurationKind::UntilEndOfCombat,
        DurationKind::WhileSource,
        DurationKind::WhileSourceRemainsTapped,
        DurationKind::WhileConditions(vec![DurationCondition::ObjectIsTapped {
            object: DurationObject::Source,
        }]),
        DurationKind::UntilNextStep {
            player: DurationPlayer::EffectController,
            step: DurationStep::Upkeep,
        },
        DurationKind::UntilNextTurn {
            player: vizier_rules::DurationPlayer::EffectController,
        },
        DurationKind::Permanent,
        DurationKind::DuringNextTurn { capture: 2 },
        DurationKind::UntilOccurrence(vizier_rules::DurationEvent::CreatureSpellCast),
    ] {
        values.push((ValueType::Duration, EvaluationValue::Duration(duration)));
    }
    let mut parameters = Vec::new();
    let mut operations = Vec::new();
    for (index, (kind, value)) in values.iter().enumerate() {
        let register = Register::new(u16::try_from(index).unwrap(), *kind);
        match value {
            EvaluationValue::EntryValueDomain(value) => {
                operations.push(Operation::ConstEntryValueDomain {
                    out: register,
                    value: *value,
                });
            }
            EvaluationValue::CapturedRule(value) => operations.push(Operation::ConstCapturedRule {
                out: register,
                value: *value,
            }),
            EvaluationValue::CombatMembership(value) => {
                operations.push(Operation::ConstCombatMembership {
                    out: register,
                    value: *value,
                });
            }
            EvaluationValue::Bool(_)
            | EvaluationValue::CardName(_)
            | EvaluationValue::Color(_)
            | EvaluationValue::BasicLandType(_)
            | EvaluationValue::CounterKindOptions(_)
            | EvaluationValue::CounterKind(_)
            | EvaluationValue::DecisionOptions(_)
            | EvaluationValue::PendingChoice(_)
            | EvaluationValue::Int(_)
            | EvaluationValue::Player(_)
            | EvaluationValue::Ability(_)
            | EvaluationValue::Object(_)
            | EvaluationValue::Region(_)
            | EvaluationValue::TokenDefinition(_)
            | EvaluationValue::Duration(_)
            | EvaluationValue::ScheduleBoundary(_)
            | EvaluationValue::VoteDomain(_)
            | EvaluationValue::Target(_)
            | EvaluationValue::TargetSet(_)
            | EvaluationValue::ObjectSet(_)
            | EvaluationValue::PlayerSet(_)
            | EvaluationValue::Subtype(_)
            | EvaluationValue::CreatureType(_)
            | EvaluationValue::CreatureTypes(_)
            | EvaluationValue::PlayerColors(_)
            | EvaluationValue::DamageResult(_)
            | EvaluationValue::ResolvedDamage(_) => parameters.push(register),
        }
    }
    let next = u32::try_from(operations.len()).unwrap();
    operations.push(Operation::Return);
    let program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters,
        captures: Vec::new(),
        required_capabilities: BTreeSet::new(),
        operations,
    };
    let report = verified(&program);
    let mut cursor = record(values.into_iter().map(|(_, value)| value).collect(), report);
    cursor.cursor.root_next = next;
    cursor.state.remaining_work -= u64::from(next);
    (program, cursor)
}

fn grouped_fixture(deferred: bool) -> (Program, EvaluationContinuation) {
    let targets = Register::new(0, ValueType::TargetSet);
    let destination = Register::new(1, ValueType::Region);
    let player = Register::new(2, ValueType::Player);
    let target = Register::new(3, ValueType::Target);
    let item = Register::new(4, ValueType::Target);
    let body = vec![Operation::ForEach {
        collection: targets,
        item,
        maximum: 2,
        authority: IterationAuthority::FiniteCollection,
        operations: vec![Operation::ProposeEvent {
            kind: ProposalKind::ZoneMove,
            inputs: vec![item, destination, player],
        }],
    }];
    let operation = if deferred {
        Operation::ProposeZoneMoveThen {
            inputs: vec![target, destination, player],
            operations: body,
        }
    } else {
        Operation::Simultaneous {
            maximum: 2,
            operations: body,
        }
    };
    let program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![targets, destination, player, target],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([Capability::ZoneMoveProposal]),
        operations: vec![operation, Operation::Return],
    };
    let targets = [31, 32].map(|id| TargetRef::Object(ObjectId::from_parts(id, 1)));
    let destination = ObjectLocation {
        region: RegionId::from_index(8),
        container: None,
    };
    let player = PlayerId(2);
    let mut cursor = record(
        vec![
            EvaluationValue::TargetSet(targets.to_vec()),
            EvaluationValue::Region(destination),
            EvaluationValue::Player(player),
            EvaluationValue::Target(targets[0].clone()),
            EvaluationValue::Target(targets[0].clone()),
        ],
        verified(&program),
    );
    let movement =
        crate::state::EvaluatedZoneMove::ordinary(targets[0].clone(), destination, player);
    let effects = vec![EvaluatedProposal::ZoneMove(movement.clone())];
    let group = if deferred {
        EvaluationGroup::ZoneMoveThen { movement, effects }
    } else {
        EvaluationGroup::Simultaneous {
            maximum: 2,
            effects,
        }
    };
    let path = vec![EvaluationBlockStep {
        instruction: 0,
        branch: if deferred {
            EvaluationBranch::ZoneMoveThen
        } else {
            EvaluationBranch::Simultaneous
        },
    }];
    cursor.cursor.root_next = 1;
    cursor.cursor.frames.push(EvaluationFrame {
        path: path.clone(),
        next: 1,
        iteration: None,
        group: Some(group),
    });
    let mut path = path;
    path.push(EvaluationBlockStep {
        instruction: 0,
        branch: EvaluationBranch::Iteration,
    });
    cursor.cursor.frames.push(EvaluationFrame {
        path,
        next: 1,
        iteration: Some(EvaluationIteration {
            item: item.index,
            values: targets.into_iter().map(EvaluationValue::Target).collect(),
            next: 1,
        }),
        group: None,
    });
    cursor.state.remaining_work -= 6;
    (program, cursor)
}

#[test]
fn all_evaluated_values_round_trip_without_changing_hash() {
    super::modal_tests::modal_search_cursor_round_trips();
    let (program, cursor) = scalar_fixture();
    let bytes = encode_evaluation_continuation(&cursor);
    let restored = decode_evaluation_continuation(&bytes, &program, verified(&program)).unwrap();
    assert_eq!(cursor, restored);
    assert_eq!(hash(&cursor), hash(&restored));
    assert_eq!(encode_evaluation_continuation(&restored), bytes);
}

#[test]
fn sparse_registers_captures_and_invalid_values_survive_round_trip() {
    let target = Register::new(3, ValueType::Target);
    let amount = Register::new(9, ValueType::Int);
    let program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![target, amount],
        captures: vec![
            CaptureSpec {
                tag: 7,
                kind: CaptureKind::ChosenValue,
                value_type: ValueType::Int,
            },
            CaptureSpec {
                tag: 8,
                kind: CaptureKind::LockedTarget,
                value_type: ValueType::Target,
            },
        ],
        required_capabilities: BTreeSet::from([Capability::TargetValidation]),
        operations: vec![
            Operation::ValidateTarget {
                target,
                target_spec: 1,
            },
            Operation::Capture {
                capture_tag: 7,
                value: amount,
            },
            Operation::Capture {
                capture_tag: 8,
                value: target,
            },
            Operation::Return,
        ],
    };
    let report = verified(&program);
    let mut cursor = record(Vec::new(), report);
    cursor.registers.values.resize(10, None);
    cursor.registers.values[3] = Some(EvaluationValue::Target(TargetRef::Player(PlayerId(2))));
    cursor.registers.values[9] = Some(EvaluationValue::Int(-42));
    cursor.state.validated_targets.insert(3);
    cursor.state.invalid_registers.insert(3);
    cursor.state.captures.insert(7, EvaluationValue::Int(-42));
    cursor.state.invalid_captures.insert(8);
    cursor.state.remaining_work -= vizier_rules::work_price::TARGET_VALIDATION + 2;
    cursor.cursor.root_next = 3;
    for failed in [false, true] {
        cursor.failed = failed;
        let bytes = encode_evaluation_continuation(&cursor);
        let restored = decode_evaluation_continuation(&bytes, &program, report).unwrap();
        assert_eq!(cursor, restored);
        assert_eq!(hash(&cursor), hash(&restored));
        assert_eq!(encode_evaluation_continuation(&restored), bytes);
    }
    for field in 0..8 {
        let mut changed = cursor.clone();
        match field {
            0 => {
                changed.registers.values[0] = Some(EvaluationValue::Bool(false));
            }
            1 => changed.state.validated_targets.clear(),
            2 => changed.state.invalid_registers.clear(),
            3 => changed.state.captures.clear(),
            4 => changed.state.invalid_captures.clear(),
            5 => {
                changed.cursor.root_next += 1;
            }
            6 => {
                changed.cursor.complete = true;
            }
            7 => {
                changed.failed = !changed.failed;
            }
            _ => unreachable!(),
        }
        assert_ne!(
            hash(&cursor),
            hash(&changed),
            "unhashed cursor field {field}"
        );
    }
}

#[test]
fn partial_groups_round_trip_with_owned_loop_positions() {
    for deferred in [false, true] {
        let (program, cursor) = grouped_fixture(deferred);
        let bytes = encode_evaluation_continuation(&cursor);
        let restored =
            decode_evaluation_continuation(&bytes, &program, verified(&program)).unwrap();
        assert_eq!(cursor, restored);
        assert_eq!(hash(&cursor), hash(&restored));
        assert_eq!(encode_evaluation_continuation(&restored), bytes);
        let mut changed = restored;
        changed.cursor.frames[1].next = 0;
        assert_ne!(hash(&cursor), hash(&changed));
        changed = cursor.clone();
        changed.state.remaining_work -= 1;
        assert_ne!(hash(&cursor), hash(&changed));
    }
}

fn rejected(program: &Program, value: &private::EvaluationContinuation) {
    assert!(
        decode_evaluation_continuation(&value.encode_to_vec(), program, verified(program)).is_err()
    );
}

#[test]
fn decoder_rejects_unknown_tags_oversized_values_and_duplicate_keys() {
    let (program, cursor) = scalar_fixture();
    let original =
        private::EvaluationContinuation::decode(encode_evaluation_continuation(&cursor).as_slice())
            .unwrap();
    let mut value = original.clone();
    value.registers[8].value.as_mut().unwrap().kind =
        Some(private::evaluation_value::Kind::ScheduleBoundary(256));
    rejected(&program, &value);
    value = original.clone();
    value.invalid_registers = vec![2, 2];
    rejected(&program, &value);
    value = original.clone();
    value.captures = vec![
        private::EvaluationCapture {
            tag: 1,
            value: original.registers[0].value.clone()
        };
        2
    ];
    rejected(&program, &value);
    value = original.clone();
    value.registers[0].value.as_mut().unwrap().kind = None;
    rejected(&program, &value);
    value = original;
    value.registers[15].value.as_mut().unwrap().kind = Some(
        private::evaluation_value::Kind::PlayerSet(private::EvaluationPlayers {
            values: vec![
                vizier_protocol::vizier::core::v1::PlayerId { value: 1 };
                usize::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS) + 1
            ],
        }),
    );
    rejected(&program, &value);
}

#[test]
fn decoder_rejects_impossible_frames_parameters_and_work_balances() {
    let (program, cursor) = grouped_fixture(false);
    let original =
        private::EvaluationContinuation::decode(encode_evaluation_continuation(&cursor).as_slice())
            .unwrap();
    let mut value = original.clone();
    value.frames[1].iteration.as_mut().unwrap().next = 0;
    rejected(&program, &value);
    value = original.clone();
    value.frames[0].path[0].branch = 99;
    rejected(&program, &value);
    value = original.clone();
    value.root_next = 0;
    rejected(&program, &value);
    value = original.clone();
    value.frames[1].next = 2;
    rejected(&program, &value);
    value = original.clone();
    value.complete = true;
    rejected(&program, &value);
    value = original.clone();
    value.remaining_work = verified(&program).worst_case_work + 1;
    rejected(&program, &value);
    value = original;
    value.registers[2].value.as_mut().unwrap().kind =
        Some(private::evaluation_value::Kind::Boolean(true));
    rejected(&program, &value);
}

#[test]
fn private_evaluation_flash_rule_round_trips_and_rejects_unknown_tag() {
    use vizier_rules::CapturedRuleKind;
    let value = EvaluationValue::CapturedRule(CapturedRuleKind::CastSpellsAsThoughFlash);
    let encoded = super::value::encode(&value);
    assert!(matches!(
        &encoded.kind,
        Some(private::evaluation_value::Kind::CapturedRule(17))
    ));
    assert_eq!(super::value::decode(encoded).unwrap(), value);
    let unknown = private::EvaluationValue {
        kind: Some(private::evaluation_value::Kind::CapturedRule(u32::from(
            u8::MAX,
        ))),
    };
    assert!(super::value::decode(unknown).is_err());
}
