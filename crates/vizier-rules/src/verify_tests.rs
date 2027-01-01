use std::collections::BTreeSet;

use super::MAXIMUM_OPERATION_DEPTH;
use crate::{
    ActionKind, ActionSuspension, ActionVisibility, CONTINUATION_VERSION, Capability, CaptureKind,
    CaptureSpec, DecisionKind, DurationKind, IR_VERSION, IntegerComparison,
    IntegerDivisionRounding, IterationAuthority, MAXIMUM_BOUNDED_ITEMS, NativeRegistry, Operation,
    Program, ProgramKind, ProposalKind, QueryKind, RegionKind, Register, RestrictionKind,
    SelectorKind, ValueType, VerificationErrorKind, verify,
};

#[path = "verify_action_tests.rs"]
mod action_tests;
#[path = "verify_duration_tests.rs"]
mod duration_tests;
#[path = "verify_merged_tag_tests.rs"]
mod merged_tag_tests;
#[path = "model_action_contract_scry_tests.rs"]
mod scry_tests;
#[path = "verify_selector_tests.rs"]
mod selector_tests;

#[test]
fn explicit_counter_actor_requires_player_and_resolution_receipt() {
    let target = Register::new(0, ValueType::Target);
    let counter = Register::new(1, ValueType::Int);
    let amount = Register::new(2, ValueType::Int);
    let actor = Register::new(3, ValueType::Player);
    let out = Register::new(4, ValueType::Int);
    let registry = NativeRegistry::default();
    let kind = ProposalKind::CounterChange;
    let mut program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![target, counter, amount, actor],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([Capability::CounterChangeProposal]),
        operations: vec![Operation::Return, Operation::Return],
    };
    for (suffix, valid) in [
        (vec![], true),
        (vec![actor], true),
        (vec![amount], false),
        (vec![actor, actor], false),
    ] {
        let mut inputs = vec![target, counter, amount];
        inputs.extend(suffix);
        program.operations[0] = Operation::ProposeEventWithResult { out, kind, inputs };
        assert_eq!(verify(&program, &registry).is_ok(), valid);
    }
    let inputs = vec![target, counter, amount, actor];
    program.operations[0] = Operation::ProposeEvent {
        kind,
        inputs: inputs.clone(),
    };
    assert!(verify(&program, &registry).is_err());
    program.kind = ProgramKind::ActivatedCost;
    program.operations[0] = Operation::ProposeEventWithResult { out, kind, inputs };
    assert!(verify(&program, &registry).is_err());
}

#[test]
fn zone_move_proposals_verify_optional_tapped_arrival() {
    let target = Register::new(0, ValueType::Target);
    let region = Register::new(1, ValueType::Region);
    let player = Register::new(2, ValueType::Player);
    let tapped = Register::new(3, ValueType::Bool);
    let registry = NativeRegistry::default();
    for deferred in [false, true] {
        let mut program = Program {
            version: IR_VERSION,
            continuation_version: CONTINUATION_VERSION,
            kind: ProgramKind::Resolution,
            parameters: vec![target, region, player, tapped],
            captures: Vec::new(),
            required_capabilities: BTreeSet::from([Capability::ZoneMoveProposal]),
            operations: vec![Operation::Return],
        };
        for (suffix, valid) in [
            (vec![], true),
            (vec![tapped], true),
            (vec![player], false),
            (vec![tapped, tapped], false),
        ] {
            let mut inputs = vec![target, region, player];
            inputs.extend(suffix);
            let proposal = if deferred {
                Operation::ProposeZoneMoveThen {
                    inputs: inputs.clone(),
                    operations: vec![Operation::ProposeEvent {
                        kind: ProposalKind::ZoneMove,
                        inputs,
                    }],
                }
            } else {
                Operation::ProposeEvent {
                    kind: ProposalKind::ZoneMove,
                    inputs,
                }
            };
            program.operations = vec![proposal, Operation::Return];
            assert_eq!(verify(&program, &registry).is_ok(), valid, "{program:?}");
        }
    }
}

#[test]
fn destruction_proposal_requires_a_bounded_object_set_result() {
    let objects = Register::new(0, ValueType::ObjectSet);
    let regeneration = Register::new(1, ValueType::Bool);
    let result = Register::new(2, ValueType::ObjectSet);
    let registry = NativeRegistry::default();
    let inputs = vec![objects, regeneration];
    let mut program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: inputs.clone(),
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([Capability::ZoneMoveProposal]),
        operations: vec![
            Operation::ProposeEventWithResult {
                out: result,
                kind: ProposalKind::DestroyObjects,
                inputs: inputs.clone(),
            },
            Operation::Return,
        ],
    };
    let verified = verify(&program, &registry).expect("typed destruction proposal");
    let work = crate::work_price::PROPOSAL_WITH_RESULT + 2 * u64::from(MAXIMUM_BOUNDED_ITEMS);
    assert_eq!(
        verified.worst_case_work,
        work + crate::work_price::TERMINATOR
    );
    assert_eq!(
        crate::work_price::operation(&registry, &program.operations[0]),
        Ok(work)
    );

    program.operations[0] = Operation::ProposeEventWithResult {
        out: Register::new(result.index, ValueType::DamageResult),
        kind: ProposalKind::DestroyObjects,
        inputs: inputs.clone(),
    };
    assert_eq!(
        verify(&program, &registry)
            .expect_err("wrong result type")
            .kind,
        VerificationErrorKind::OutputTypeMismatch,
    );

    program.operations[0] = Operation::ProposeEvent {
        kind: ProposalKind::DestroyObjects,
        inputs,
    };
    assert_eq!(
        verify(&program, &registry)
            .expect_err("missing result")
            .kind,
        VerificationErrorKind::ProposalNotAllowed,
    );
}

#[test]
fn zone_move_result_binds_departures_and_arrivals() {
    let objects = Register::new(0, ValueType::ObjectSet);
    let region = Register::new(1, ValueType::Region);
    let controller = Register::new(2, ValueType::Player);
    let owner_control = Register::new(3, ValueType::Bool);
    let tapped = Register::new(4, ValueType::Bool);
    let before = Register::new(5, ValueType::ObjectSet);
    let after = Register::new(6, ValueType::ObjectSet);
    let arrivals = crate::zone_move_arrivals_capture(before).unwrap();
    let mut program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![objects, region, controller, owner_control, tapped],
        captures: vec![arrivals],
        required_capabilities: BTreeSet::from([Capability::ZoneMoveProposal]),
        operations: vec![
            Operation::ProposeEventWithResult {
                out: before,
                kind: ProposalKind::ZoneMove,
                inputs: vec![objects, region, controller, owner_control, tapped],
            },
            Operation::LoadCapture {
                out: after,
                capture_tag: arrivals.tag,
            },
            Operation::Return,
        ],
    };
    let registry = NativeRegistry::default();
    verify(&program, &registry).expect("a move can bind its before-incarnations");
    program.captures.clear();
    assert_eq!(
        verify(&program, &registry)
            .expect_err("missing arrival capture")
            .kind,
        VerificationErrorKind::UnknownCapture,
    );
    program.captures.push(arrivals);
    program.kind = ProgramKind::StateBasedAction;
    assert_eq!(
        verify(&program, &registry)
            .expect_err("result outside resolution")
            .kind,
        VerificationErrorKind::ProposalNotAllowed,
    );
}

#[test]
fn continuous_contribution_kinds_verify_exact_operands_and_scope() {
    super::contribution_tests::continuous_contribution_kinds_verify_exact_operands_and_scope();
}

#[test]
fn static_restriction_kinds_verify_exact_operands_and_scope() {
    assert_eq!(RestrictionKind::CantAttack.tag(), 57);
    assert_eq!(RestrictionKind::SpellCostReduction.tag(), 63);
    assert_eq!(RestrictionKind::OptionalSkipDrawStepGainLife.tag(), 64);
    assert_eq!(
        RestrictionKind::DoesNotUntapIfAttackedDuringControllersLastTurn.tag(),
        65
    );
    let additional = Register::new(0, ValueType::Int);
    let mut program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::ContinuousContribution,
        parameters: Vec::new(),
        captures: Vec::new(),
        required_capabilities: BTreeSet::new(),
        operations: vec![
            Operation::ConstInt {
                out: additional,
                value: 1,
            },
            Operation::EmitRestriction {
                kind: RestrictionKind::AdditionalBlockCapacity,
                inputs: vec![additional],
            },
            Operation::Return,
        ],
    };

    assert!(verify(&program, &NativeRegistry::default()).is_ok());
    let tags = RestrictionKind::ALL.map(RestrictionKind::tag);
    assert_eq!(tags.into_iter().collect::<BTreeSet<_>>().len(), tags.len());
    assert!(
        RestrictionKind::ALL
            .into_iter()
            .all(|kind| RestrictionKind::from_tag(kind.tag()) == Some(kind))
    );
    assert!(
        [
            RestrictionKind::BlockableOnlyByWalls,
            RestrictionKind::MustBeBlockedByAllAble,
            RestrictionKind::CanAttackAsThoughNoDefender,
            RestrictionKind::CanAttackAsThoughHaste,
            RestrictionKind::RedirectUnblockedCombatDamageToSource,
            RestrictionKind::UnlimitedLandPlays,
        ]
        .into_iter()
        .all(|kind| kind.inputs().is_empty())
    );
    assert_eq!(
        RestrictionKind::ManaSpendAs.inputs(),
        &[ValueType::Int, ValueType::Int]
    );
    assert_eq!(
        RestrictionKind::SpellCostIncrease.inputs(),
        &[ValueType::Int, ValueType::Int]
    );
    assert_eq!(
        RestrictionKind::SpellCostReduction.inputs(),
        &[ValueType::Int]
    );
    assert_eq!(
        RestrictionKind::ActivatedAbilityCostIncrease.inputs(),
        &[ValueType::Int, ValueType::Int, ValueType::Int]
    );
    assert_eq!(
        RestrictionKind::CounterBackedSelfPrevention.inputs(),
        &[ValueType::Int]
    );
    assert_eq!(
        RestrictionKind::CantBeTargetedByPermanentTypes.inputs(),
        &[ValueType::Int, ValueType::Int]
    );
    assert_eq!(
        RestrictionKind::CantBeBlockedByColors.inputs(),
        &[ValueType::Int]
    );
    assert_eq!(RestrictionKind::CantBeBlockedByColors.tag(), 55);
    assert_eq!(
        RestrictionKind::from_tag(55),
        Some(RestrictionKind::CantBeBlockedByColors)
    );
    assert_eq!(
        RestrictionKind::SpellCostIncrease.required_capability(),
        Some(Capability::CostCalculation)
    );
    assert_eq!(
        RestrictionKind::ActivatedAbilityCostIncrease.required_capability(),
        Some(Capability::CostCalculation)
    );

    let color = Register::new(0, ValueType::Int);
    let generic = Register::new(1, ValueType::Int);
    let cost_program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::ContinuousContribution,
        parameters: Vec::new(),
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([Capability::CostCalculation]),
        operations: vec![
            Operation::ConstInt {
                out: color,
                value: 1,
            },
            Operation::ConstInt {
                out: generic,
                value: 3,
            },
            Operation::EmitRestriction {
                kind: RestrictionKind::SpellCostIncrease,
                inputs: vec![color, generic],
            },
            Operation::Return,
        ],
    };
    assert!(verify(&cost_program, &NativeRegistry::default()).is_ok());
    let mut missing_capability = cost_program;
    missing_capability.required_capabilities.clear();
    assert_eq!(
        verify(&missing_capability, &NativeRegistry::default())
            .expect_err("cost restriction must declare cost calculation")
            .kind,
        VerificationErrorKind::CapabilityMismatch
    );

    program.kind = ProgramKind::Resolution;
    assert_eq!(
        verify(&program, &NativeRegistry::default())
            .expect_err("restriction outside continuous program")
            .kind,
        VerificationErrorKind::RestrictionProgramKindMismatch
    );
    program.kind = ProgramKind::ContinuousContribution;
    let Operation::EmitRestriction { inputs, .. } = &mut program.operations[1] else {
        unreachable!()
    };
    inputs.pop();
    assert_eq!(
        verify(&program, &NativeRegistry::default())
            .expect_err("incomplete restriction operands")
            .kind,
        VerificationErrorKind::ArityMismatch
    );
}

fn targeted_program() -> Program {
    let target = Register::new(0, ValueType::Target);
    let amount = Register::new(1, ValueType::Int);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![target],
        captures: vec![CaptureSpec {
            tag: 1,
            kind: CaptureKind::LockedTarget,
            value_type: ValueType::Target,
        }],
        required_capabilities: BTreeSet::from([
            Capability::TargetValidation,
            Capability::DamageProposal,
        ]),
        operations: vec![
            Operation::ValidateTarget {
                target,
                target_spec: 1,
            },
            Operation::ConstInt {
                out: amount,
                value: 2,
            },
            Operation::ProposeEvent {
                kind: ProposalKind::Damage,
                inputs: vec![target, amount],
            },
            Operation::Return,
        ],
    }
}

fn trigger_program() -> Program {
    let controller = Register::new(0, ValueType::Player);
    let amount = Register::new(1, ValueType::Int);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![controller],
        captures: vec![CaptureSpec {
            tag: 1,
            kind: CaptureKind::ControllerAtCreation,
            value_type: ValueType::Player,
        }],
        required_capabilities: BTreeSet::from([Capability::LifeChangeProposal]),
        operations: vec![
            Operation::ConstInt {
                out: amount,
                value: 1,
            },
            Operation::ProposeEvent {
                kind: ProposalKind::LifeChange,
                inputs: vec![controller, amount],
            },
            Operation::Return,
        ],
    }
}

fn replacement_program() -> Program {
    let proposal = Register::new(0, ValueType::EventProposal);
    let source = Register::new(1, ValueType::Object);
    let applies = Register::new(2, ValueType::Bool);
    let amount = Register::new(3, ValueType::Int);
    let one = Register::new(4, ValueType::Int);
    let reduced = Register::new(5, ValueType::Int);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Replacement,
        parameters: vec![proposal, source],
        captures: vec![CaptureSpec {
            tag: 1,
            kind: CaptureKind::SourceAtCreation,
            value_type: ValueType::Object,
        }],
        required_capabilities: BTreeSet::from([Capability::DamagePrevention]),
        operations: vec![
            Operation::Query {
                out: applies,
                kind: QueryKind::ProposalAffectedIsSource,
                inputs: vec![proposal, source],
            },
            Operation::Query {
                out: amount,
                kind: QueryKind::ProposalDamageAmount,
                inputs: vec![proposal],
            },
            Operation::ConstInt { out: one, value: 1 },
            Operation::CheckedSubtractFloorZero {
                out: reduced,
                left: amount,
                right: one,
            },
            Operation::If {
                condition: applies,
                then_operations: vec![Operation::ReplaceDamage {
                    proposal,
                    new_amount: reduced,
                }],
                else_operations: Vec::new(),
            },
            Operation::Return,
        ],
    }
}

#[test]
fn supported_program_kinds_verify_with_stable_work() {
    let registry = NativeRegistry::default();
    let targeted = verify(&targeted_program(), &registry).expect("targeted spell");
    let trigger = verify(&trigger_program(), &registry).expect("enter trigger");
    let replacement = verify(&replacement_program(), &registry).expect("damage replacement");

    assert_eq!(targeted.worst_case_work, 7);
    assert_eq!(trigger.worst_case_work, 4);
    assert_eq!(replacement.worst_case_work, 10);
    assert!(targeted_program().inspect().contains("DamageProposal"));
    assert!(trigger_program().inspect().contains("LifeChange"));
    assert!(replacement_program().inspect().contains("ReplaceDamage"));
}

#[test]
fn unknown_capability_and_uninitialized_register_fail_closed() {
    let mut program = targeted_program();
    program
        .required_capabilities
        .remove(&Capability::DamageProposal);
    assert_eq!(
        verify(&program, &NativeRegistry::default())
            .expect_err("capability mismatch")
            .kind,
        VerificationErrorKind::CapabilityMismatch
    );

    let mut program = trigger_program();
    if let Operation::ProposeEvent { inputs, .. } = &mut program.operations[1] {
        inputs[0] = crate::Register::new(99, ValueType::Player);
    }
    assert_eq!(
        verify(&program, &NativeRegistry::default())
            .expect_err("uninitialized register")
            .kind,
        VerificationErrorKind::UninitializedRegister
    );
}

#[test]
fn structured_control_flow_and_versions_fail_closed() {
    let mut trailing = targeted_program();
    trailing.operations.push(Operation::ConstInt {
        out: Register::new(9, ValueType::Int),
        value: 1,
    });
    assert_eq!(
        verify(&trailing, &NativeRegistry::default())
            .expect_err("operation after return")
            .kind,
        VerificationErrorKind::OperationAfterTerminator
    );

    let mut unterminated = targeted_program();
    unterminated.operations.pop();
    assert_eq!(
        verify(&unterminated, &NativeRegistry::default())
            .expect_err("missing return")
            .kind,
        VerificationErrorKind::MissingTerminator
    );

    let mut unsupported = targeted_program();
    unsupported.continuation_version = CONTINUATION_VERSION + 1;
    assert_eq!(
        verify(&unsupported, &NativeRegistry::default())
            .expect_err("unsupported continuation")
            .kind,
        VerificationErrorKind::UnsupportedContinuationVersion
    );
    unsupported.continuation_version = CONTINUATION_VERSION - 1;
    assert_eq!(
        verify(&unsupported, &NativeRegistry::default())
            .expect_err("previous continuation contract")
            .kind,
        VerificationErrorKind::UnsupportedContinuationVersion
    );
    unsupported = targeted_program();
    unsupported.version = IR_VERSION - 1;
    assert_eq!(
        verify(&unsupported, &NativeRegistry::default())
            .expect_err("previous IR program")
            .kind,
        VerificationErrorKind::UnsupportedIrVersion
    );

    let condition = Register::new(0, ValueType::Bool);
    let mut operations = vec![Operation::Return];
    for _ in 0..=MAXIMUM_OPERATION_DEPTH {
        operations = vec![Operation::If {
            condition,
            then_operations: operations,
            else_operations: vec![Operation::Return],
        }];
    }
    let nested = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![condition],
        captures: Vec::new(),
        required_capabilities: BTreeSet::new(),
        operations,
    };
    assert_eq!(
        verify(&nested, &NativeRegistry::default())
            .expect_err("operation nesting")
            .kind,
        VerificationErrorKind::OperationDepthExceeded
    );
}

#[test]
fn selectors_and_decisions_have_fixed_types() {
    let target = Register::new(0, ValueType::Target);
    let selected = Register::new(1, ValueType::ObjectSet);
    let selector = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![target],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([Capability::CandidateSelection]),
        operations: vec![
            Operation::Select {
                out: selected,
                selector: SelectorKind::ObjectsInRegion,
                inputs: vec![target],
                maximum: 1,
            },
            Operation::Return,
        ],
    };
    assert_eq!(
        verify(&selector, &NativeRegistry::default())
            .expect_err("selector input type")
            .kind,
        VerificationErrorKind::RegisterTypeMismatch
    );

    let player = Register::new(0, ValueType::Player);
    let options = Register::new(1, ValueType::DecisionOptionSet);
    let wrong_result = Register::new(2, ValueType::Int);
    let decision = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![player, options],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([Capability::PlayerDecision]),
        operations: vec![
            Operation::Choose {
                out: wrong_result,
                player,
                options,
                kind: DecisionKind::ChooseOne,
                continuation_slot: 1,
                maximum: 1,
            },
            Operation::Return,
        ],
    };
    assert_eq!(
        verify(&decision, &NativeRegistry::default())
            .expect_err("decision output type")
            .kind,
        VerificationErrorKind::OutputTypeMismatch
    );
}

#[test]
fn typed_object_selection_and_bulk_destruction_verify_exact_signatures() {
    let region = Register::new(0, ValueType::Region);
    let mask = Register::new(1, ValueType::Int);
    let selected = Register::new(2, ValueType::ObjectSet);
    let regeneration_allowed = Register::new(3, ValueType::Bool);
    let player = Register::new(4, ValueType::Player);
    let owned = Register::new(5, ValueType::ObjectSet);
    let target = Register::new(6, ValueType::Target);
    let target_mana_value = Register::new(7, ValueType::Int);
    let program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![region, player, target],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::CandidateSelection,
            Capability::StateQuery,
            Capability::CoreAction(ActionKind::DestroyObjects),
        ]),
        operations: vec![
            Operation::ConstInt {
                out: mask,
                value: 1,
            },
            Operation::Select {
                out: selected,
                selector: SelectorKind::ObjectsInRegionByCardType,
                inputs: vec![region, mask],
                maximum: MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::Select {
                out: owned,
                selector: SelectorKind::ObjectsInSetOwnedByPlayer,
                inputs: vec![selected, player],
                maximum: MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::Query {
                out: target_mana_value,
                kind: QueryKind::TargetManaValue,
                inputs: vec![target],
            },
            Operation::ConstBool {
                out: regeneration_allowed,
                value: false,
            },
            Operation::ApplyAction {
                kind: ActionKind::DestroyObjects,
                inputs: vec![owned, regeneration_allowed],
                continuation_slot: None,
                item_bound: MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::Return,
        ],
    };

    verify(&program, &NativeRegistry::default()).expect("typed bulk destruction program");
    assert_eq!(
        ActionKind::DestroyObjects.contract().inputs,
        &[ValueType::ObjectSet, ValueType::Bool]
    );
}

#[test]
fn prevention_shield_addresses_verify_exact_types_and_contract() {
    let player = Register::new(0, ValueType::Player);
    let object = Register::new(1, ValueType::Object);
    let player_target = Register::new(2, ValueType::Target);
    let object_target = Register::new(3, ValueType::Target);
    let amount = Register::new(4, ValueType::Int);
    let program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![player, object],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([Capability::CoreAction(
            ActionKind::CreatePreventionShield,
        )]),
        operations: vec![
            Operation::AsTarget {
                out: player_target,
                input: player,
            },
            Operation::AsTarget {
                out: object_target,
                input: object,
            },
            Operation::ConstInt {
                out: amount,
                value: 3,
            },
            Operation::ApplyAction {
                kind: ActionKind::CreatePreventionShield,
                inputs: vec![player_target, amount],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::ApplyAction {
                kind: ActionKind::CreatePreventionShield,
                inputs: vec![object_target, amount],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    };

    verify(&program, &NativeRegistry::default()).expect("typed prevention shield program");
    assert_eq!(
        ActionKind::CreatePreventionShield.contract().inputs,
        &[ValueType::Target, ValueType::Int]
    );
    assert_eq!(
        ActionKind::CreatePreventionShield.contract().visibility,
        ActionVisibility::RulesAuthority
    );

    let mut invalid = program;
    invalid.operations[0] = Operation::AsTarget {
        out: player_target,
        input: Register::new(player.index, ValueType::Int),
    };
    assert_eq!(
        verify(&invalid, &NativeRegistry::default())
            .expect_err("integer cannot become a target reference")
            .kind,
        VerificationErrorKind::RegisterTypeMismatch
    );
}

#[test]
fn keyword_filtered_object_iteration_and_damage_verify_exact_signatures() {
    let region = Register::new(0, ValueType::Region);
    let objects = Register::new(1, ValueType::ObjectSet);
    let keyword = Register::new(2, ValueType::Int);
    let filtered = Register::new(3, ValueType::ObjectSet);
    let attacking = Register::new(4, ValueType::ObjectSet);
    let object = Register::new(5, ValueType::Object);
    let amount = Register::new(6, ValueType::Int);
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
                maximum: MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::ConstInt {
                out: keyword,
                value: 1,
            },
            Operation::Select {
                out: filtered,
                selector: SelectorKind::ObjectsInSetWithoutKeyword,
                inputs: vec![objects, keyword],
                maximum: MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::ConstInt {
                out: amount,
                value: 3,
            },
            Operation::Select {
                out: attacking,
                selector: SelectorKind::ObjectsInSetAttacking,
                inputs: vec![filtered],
                maximum: MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::ForEach {
                collection: attacking,
                item: object,
                maximum: MAXIMUM_BOUNDED_ITEMS,
                authority: IterationAuthority::FiniteCollection,
                operations: vec![Operation::ProposeEvent {
                    kind: ProposalKind::Damage,
                    inputs: vec![object, amount],
                }],
            },
            Operation::Return,
        ],
    };

    verify(&program, &NativeRegistry::default()).expect("keyword-filtered object damage");
    assert_eq!(SelectorKind::ObjectsInSetWithKeyword.tag(), 6);
    assert_eq!(SelectorKind::ObjectsInSetWithoutKeyword.tag(), 7);
    assert_eq!(SelectorKind::ObjectsInSetAttacking.tag(), 14);
    assert_eq!(SelectorKind::RelatedObjectsOfObject.tag(), 15);
    assert_eq!(SelectorKind::ObjectsInSetWithLeastPower.tag(), 16);
    assert_eq!(
        SelectorKind::PlayersInSetWithUniqueGreatestLifeTotal.tag(),
        17
    );
    assert_eq!(
        SelectorKind::from_tag(15),
        Some(SelectorKind::RelatedObjectsOfObject)
    );
    assert_eq!(
        SelectorKind::from_tag(16),
        Some(SelectorKind::ObjectsInSetWithLeastPower)
    );
    assert_eq!(
        SelectorKind::from_tag(17),
        Some(SelectorKind::PlayersInSetWithUniqueGreatestLifeTotal)
    );
}

#[test]
fn related_object_selector_verifies_typed_operands() {
    let object = Register::new(0, ValueType::Object);
    let relation = Register::new(1, ValueType::Int);
    let related = Register::new(2, ValueType::ObjectSet);
    let program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![object],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([Capability::CandidateSelection]),
        operations: vec![
            Operation::ConstInt {
                out: relation,
                value: 1,
            },
            Operation::Select {
                out: related,
                selector: SelectorKind::RelatedObjectsOfObject,
                inputs: vec![object, relation],
                maximum: MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::Return,
        ],
    };

    verify(&program, &NativeRegistry::default()).expect("related object selector");
}

#[test]
fn program_kinds_constrain_proposals_captures_and_loops() {
    let mut entry_event = trigger_program();
    entry_event.kind = ProgramKind::Replacement;
    entry_event.captures.clear();
    verify(&entry_event, &NativeRegistry::default()).expect("replacement life proposal");

    let mut replacement = targeted_program();
    replacement.kind = ProgramKind::Replacement;
    assert_eq!(
        verify(&replacement, &NativeRegistry::default())
            .expect_err("replacement proposal")
            .kind,
        VerificationErrorKind::ProposalNotAllowed
    );

    let mut condition = targeted_program();
    condition.kind = ProgramKind::TriggerCondition;
    assert_eq!(
        verify(&condition, &NativeRegistry::default())
            .expect_err("late capture")
            .kind,
        VerificationErrorKind::CaptureTimeMismatch
    );

    let collection = Register::new(0, ValueType::ObjectSet);
    let loop_program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![collection],
        captures: Vec::new(),
        required_capabilities: BTreeSet::new(),
        operations: vec![
            Operation::ForEach {
                collection,
                item: Register::new(1, ValueType::Object),
                maximum: 2,
                authority: IterationAuthority::PlayerShortcut,
                operations: Vec::new(),
            },
            Operation::Return,
        ],
    };
    assert_eq!(
        verify(&loop_program, &NativeRegistry::default())
            .expect_err("loop authority")
            .kind,
        VerificationErrorKind::InvalidIterationAuthority
    );
}

#[test]
fn core_action_tags_and_contracts_are_complete() {
    action_contract_tests::assert_core_action_contracts();
    crate::waterbend_action_contract::tests::waterbend_action_has_one_stable_tag_and_a_payment_continuation();
    assert_eq!(ActionKind::from_tag(67), None, "retired tags stay reserved");
    for tag in [33, 34, 44, 71, 84, 85, 86] {
        assert_eq!(ActionKind::from_tag(tag), None, "retired entry action");
    }
    assert_eq!(
        ActionKind::DiscardChosen.contract().visibility,
        ActionVisibility::ControllerPrivate
    );
    assert_eq!(
        ActionKind::DiscardChosen.contract().suspension,
        ActionSuspension::TypedContinuation
    );
    assert_eq!(
        ActionKind::InspectHand.contract().inputs,
        &[ValueType::Player, ValueType::Player, ValueType::Bool]
    );
    assert_eq!(
        ActionKind::PutEntryCounters.contract().inputs,
        &[ValueType::Target, ValueType::Int, ValueType::Int]
    );
    assert_eq!(
        ActionKind::PutEntryCounters
            .contract()
            .allowed_program_kinds,
        &[ProgramKind::Replacement]
    );
    assert_eq!(
        ActionKind::InspectHand.contract().visibility,
        ActionVisibility::ControllerPrivate
    );
    assert_eq!(
        ActionKind::SearchRegion.contract().inputs,
        &[
            ValueType::Player,
            ValueType::Player,
            ValueType::Region,
            ValueType::Region,
            ValueType::Int,
        ]
    );
    assert_eq!(
        ActionKind::SearchRegion.contract().suspension,
        ActionSuspension::TypedContinuation
    );
    assert_eq!(
        ActionKind::ShuffleLibrary.contract().inputs,
        &[ValueType::Player]
    );
    assert_eq!(
        ActionKind::SacrificeObject.contract().inputs,
        &[ValueType::Target]
    );
    assert_eq!(
        ActionKind::ReorderRegionTop.contract().inputs,
        &[ValueType::Player, ValueType::Region, ValueType::Int]
    );
    assert_eq!(
        ActionKind::MoveTargetsToRegionInChosenOrder
            .contract()
            .inputs,
        &[ValueType::Player, ValueType::TargetSet, ValueType::Region]
    );
    assert_eq!(
        ActionKind::MayShuffleLibrary.contract().inputs,
        &[ValueType::Player, ValueType::Player]
    );
    assert_eq!(
        ActionKind::MayDrawCards.contract().inputs,
        &[ValueType::Player, ValueType::Int]
    );
    assert_eq!(
        ActionKind::MayDrawCards.contract().allowed_program_kinds,
        &[ProgramKind::TriggerResolution]
    );
    assert_eq!(
        ActionKind::DiscardHands.contract().inputs,
        &[ValueType::PlayerSet]
    );
    assert_eq!(
        ActionKind::DiscardHands.contract().visibility,
        ActionVisibility::Public
    );
    assert_eq!(
        ActionKind::DiscardHands.contract().allowed_program_kinds,
        &[ProgramKind::Resolution, ProgramKind::TriggerResolution]
    );
    assert_eq!(
        ActionKind::MoveHandsToLibraries.contract().inputs,
        &[ValueType::PlayerSet, ValueType::Int]
    );
    assert_eq!(
        ActionKind::MoveHandsToLibraries.contract().visibility,
        ActionVisibility::RulesAuthority
    );
    assert_eq!(
        ActionKind::LoseGame.contract().allowed_program_kinds,
        &[ProgramKind::Resolution, ProgramKind::TriggerResolution]
    );
}
#[test]
fn state_queries_verify_exact_typed_signatures_under_one_capability() {
    super::chosen_color_tests::chosen_color_query_requires_an_object_integer_and_state_capability();
    super::coven_tests::distinct_power_query_has_a_stable_typed_capability_contract();
    super::draw_life_tests::count_queries_require_player_filter_integer_and_state_capability();
    super::ferocious_tests::power_threshold_query_requires_player_threshold_and_state_capability();
    super::raid_tests::player_attack_history_requires_a_player_bool_and_state_query_capability();
    super::infusion_tests::life_gain_history_requires_a_player_bool_and_state_query_capability();
    super::revolt_tests::departure_history_requires_a_player_bool_and_state_query_capability();
    let object = Register::new(0, ValueType::Object);
    let player = Register::new(1, ValueType::Player);
    let target = Register::new(2, ValueType::Target);
    let counter_kind = Register::new(3, ValueType::Int);
    let mana_value = Register::new(4, ValueType::Int);
    let toughness = Register::new(5, ValueType::Int);
    let hand_size = Register::new(6, ValueType::Int);
    let land_count = Register::new(7, ValueType::Int);
    let damage = Register::new(8, ValueType::Int);
    let counter_count = Register::new(9, ValueType::Int);
    let death_count = Register::new(10, ValueType::Int);
    let target_controller = Register::new(11, ValueType::Player);
    let target_power = Register::new(12, ValueType::Int);
    let chosen_land_type = Register::new(13, ValueType::Int);
    let characteristic_count = Register::new(14, ValueType::Int);
    let life_total = Register::new(15, ValueType::Int);
    let target_mana_value = Register::new(16, ValueType::Int);
    let filtered_damage = Register::new(17, ValueType::Int);
    let doubled_damage = Register::new(18, ValueType::Int);
    let mut program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![object, player, target],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([Capability::StateQuery]),
        operations: vec![
            Operation::ConstInt {
                out: counter_kind,
                value: 1,
            },
            Operation::Query {
                out: mana_value,
                kind: QueryKind::ObjectManaValue,
                inputs: vec![object],
            },
            Operation::Query {
                out: toughness,
                kind: QueryKind::ObjectToughness,
                inputs: vec![object],
            },
            Operation::Query {
                out: hand_size,
                kind: QueryKind::PlayerHandSize,
                inputs: vec![player],
            },
            Operation::Query {
                out: land_count,
                kind: QueryKind::ControlledBasicLandCount,
                inputs: vec![player, counter_kind],
            },
            Operation::Query {
                out: damage,
                kind: QueryKind::PlayerDamageThisTurn,
                inputs: vec![player],
            },
            Operation::Query {
                out: filtered_damage,
                kind: QueryKind::PlayerDamageByPermanentTypeThisTurn,
                inputs: vec![player, counter_kind],
            },
            Operation::CheckedMultiply {
                out: doubled_damage,
                left: filtered_damage,
                right: counter_kind,
            },
            Operation::Query {
                out: counter_count,
                kind: QueryKind::ObjectCounterCount,
                inputs: vec![target, counter_kind],
            },
            Operation::Query {
                out: death_count,
                kind: QueryKind::CreaturesDiedThisTurn,
                inputs: Vec::new(),
            },
            Operation::Query {
                out: target_controller,
                kind: QueryKind::TargetController,
                inputs: vec![target],
            },
            Operation::Query {
                out: target_power,
                kind: QueryKind::TargetPower,
                inputs: vec![target],
            },
            Operation::Query {
                out: target_mana_value,
                kind: QueryKind::TargetManaValue,
                inputs: vec![target],
            },
            Operation::Query {
                out: chosen_land_type,
                kind: QueryKind::ObjectChosenBasicLandType,
                inputs: vec![object],
            },
            Operation::Query {
                out: characteristic_count,
                kind: QueryKind::ObjectCharacteristicCount,
                inputs: vec![object, counter_kind],
            },
            Operation::Query {
                out: life_total,
                kind: QueryKind::PlayerLifeTotal,
                inputs: vec![player],
            },
            Operation::Return,
        ],
    };

    verify(&program, &NativeRegistry::default()).expect("state-query signatures");
    program
        .required_capabilities
        .remove(&Capability::StateQuery);
    assert_eq!(
        verify(&program, &NativeRegistry::default())
            .expect_err("state queries require their public capability")
            .kind,
        VerificationErrorKind::CapabilityMismatch
    );
}

#[test]
fn player_selection_and_iteration_verify_as_a_bounded_typed_sequence() {
    let players = Register::new(0, ValueType::PlayerSet);
    let player = Register::new(1, ValueType::Player);
    let count = Register::new(2, ValueType::Int);
    let mut program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: Vec::new(),
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::CandidateSelection,
            Capability::DrawProposal,
            Capability::CoreAction(ActionKind::DiscardHands),
        ]),
        operations: vec![
            Operation::Select {
                out: players,
                selector: SelectorKind::PlayersInTurnOrder,
                inputs: Vec::new(),
                maximum: MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::ConstInt {
                out: count,
                value: 7,
            },
            Operation::ApplyAction {
                kind: ActionKind::DiscardHands,
                inputs: vec![players],
                continuation_slot: None,
                item_bound: MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::ForEach {
                collection: players,
                item: player,
                maximum: MAXIMUM_BOUNDED_ITEMS,
                authority: IterationAuthority::FiniteCollection,
                operations: vec![Operation::ProposeEvent {
                    kind: ProposalKind::Draw,
                    inputs: vec![player, count],
                }],
            },
            Operation::Return,
        ],
    };

    verify(&program, &NativeRegistry::default()).expect("bounded player iteration");
    let Operation::ForEach { item, .. } = &mut program.operations[3] else {
        unreachable!()
    };
    item.value_type = ValueType::Target;
    assert_eq!(
        verify(&program, &NativeRegistry::default())
            .expect_err("player-set loop item type")
            .kind,
        VerificationErrorKind::IterationItemType
    );
}

#[test]
fn optional_draw_action_verifies_typed_trigger_continuation() {
    let player = Register::new(0, ValueType::Player);
    let count = Register::new(1, ValueType::Int);
    let mut program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![player],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::PlayerDecision,
            Capability::CoreAction(ActionKind::MayDrawCards),
        ]),
        operations: vec![
            Operation::ConstInt {
                out: count,
                value: 3,
            },
            Operation::ApplyAction {
                kind: ActionKind::MayDrawCards,
                inputs: vec![player, count],
                continuation_slot: Some(0),
                item_bound: 3,
            },
            Operation::Return,
        ],
    };

    let report = verify(&program, &NativeRegistry::default()).expect("optional draw action");
    assert_eq!(report.continuation_count, 1);
    program.kind = ProgramKind::Resolution;
    assert_eq!(
        verify(&program, &NativeRegistry::default())
            .expect_err("optional draw is currently a trigger-resolution action")
            .kind,
        VerificationErrorKind::ActionProgramKindMismatch
    );
}

#[test]
fn region_reorder_and_optional_shuffle_actions_verify_exact_sequence_contracts() {
    scry_tests::scry_verifies_in_trigger_resolution_with_private_continuation();
    let controller = Register::new(0, ValueType::Player);
    let owner = Register::new(1, ValueType::Player);
    let region = Register::new(2, ValueType::Region);
    let count = Register::new(3, ValueType::Int);
    let mut program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![controller, owner, region],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::CandidateSelection,
            Capability::PlayerDecision,
            Capability::RegionQuery,
            Capability::CoreAction(ActionKind::ReorderRegionTop),
            Capability::CoreAction(ActionKind::MayShuffleLibrary),
        ]),
        operations: vec![
            Operation::ConstInt {
                out: count,
                value: 3,
            },
            Operation::ApplyAction {
                kind: ActionKind::ReorderRegionTop,
                inputs: vec![controller, region, count],
                continuation_slot: Some(0),
                item_bound: 3,
            },
            Operation::ApplyAction {
                kind: ActionKind::MayShuffleLibrary,
                inputs: vec![controller, owner],
                continuation_slot: Some(1),
                item_bound: 1,
            },
            Operation::Return,
        ],
    };

    let report =
        verify(&program, &NativeRegistry::default()).expect("reorder then optional shuffle");
    assert_eq!(report.continuation_count, 2);
    program
        .required_capabilities
        .remove(&Capability::RegionQuery);
    assert_eq!(
        verify(&program, &NativeRegistry::default())
            .expect_err("region reorder needs region queries")
            .kind,
        VerificationErrorKind::CapabilityMismatch
    );
}

#[test]
fn region_search_and_library_shuffle_actions_verify_exact_sequence_contracts() {
    let player = Register::new(0, ValueType::Player);
    let source = Register::new(1, ValueType::Region);
    let destination = Register::new(2, ValueType::Region);
    let count = Register::new(3, ValueType::Int);
    let mut program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![player, source, destination, count],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::CandidateSelection,
            Capability::PlayerDecision,
            Capability::CoreAction(ActionKind::SearchRegion),
            Capability::CoreAction(ActionKind::ShuffleLibrary),
        ]),
        operations: vec![
            Operation::ApplyAction {
                kind: ActionKind::SearchRegion,
                inputs: vec![player, player, source, destination, count],
                continuation_slot: Some(0),
                item_bound: MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::ApplyAction {
                kind: ActionKind::ShuffleLibrary,
                inputs: vec![player],
                continuation_slot: None,
                item_bound: MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::Return,
        ],
    };

    let report = verify(&program, &NativeRegistry::default()).expect("search then shuffle");
    assert_eq!(report.continuation_count, 1);
    if let Operation::ApplyAction { inputs, .. } = &mut program.operations[0] {
        inputs.pop();
    }
    assert_eq!(
        verify(&program, &NativeRegistry::default())
            .expect_err("search needs source and destination regions")
            .kind,
        VerificationErrorKind::ArityMismatch
    );
}

#[test]
fn rule_level_actions_verify_exact_operands_and_scope() {
    let player = Register::new(0, ValueType::Player);
    let viewer = Register::new(1, ValueType::Player);
    let random = Register::new(2, ValueType::Bool);
    let mut program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![player, viewer, random],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::CoreAction(ActionKind::GrantExtraTurn),
            Capability::CoreAction(ActionKind::InspectHand),
        ]),
        operations: vec![
            Operation::ApplyAction {
                kind: ActionKind::GrantExtraTurn,
                inputs: vec![player],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::ApplyAction {
                kind: ActionKind::InspectHand,
                inputs: vec![viewer, player, random],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    };

    verify(&program, &NativeRegistry::default()).expect("turn and knowledge actions");
    if let Operation::ApplyAction { inputs, .. } = &mut program.operations[1] {
        inputs.pop();
    }
    assert_eq!(
        verify(&program, &NativeRegistry::default())
            .expect_err("inspect hand needs viewer and subject")
            .kind,
        VerificationErrorKind::ArityMismatch
    );

    let loss = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![player],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([Capability::CoreAction(ActionKind::LoseGame)]),
        operations: vec![
            Operation::ApplyAction {
                kind: ActionKind::LoseGame,
                inputs: vec![player],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    };
    // An activated ability or a chosen mode can make a player lose.
    verify(&loss, &NativeRegistry::default()).expect("a resolution can make a player lose");
}

#[test]
fn core_actions_verify_types_bounds_and_suspension() {
    let player = Register::new(0, ValueType::Player);
    let mut program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![player],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::CandidateSelection,
            Capability::PlayerDecision,
            Capability::CoreAction(ActionKind::DiscardChosen),
        ]),
        operations: vec![
            Operation::ApplyAction {
                kind: ActionKind::DiscardChosen,
                inputs: vec![player, player],
                continuation_slot: Some(7),
                item_bound: MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::Return,
        ],
    };

    let report = verify(&program, &NativeRegistry::default()).expect("chosen discard action");
    assert_eq!(report.continuation_count, 1);
    assert_eq!(report.worst_case_work, 3 + u64::from(MAXIMUM_BOUNDED_ITEMS));

    if let Operation::ApplyAction {
        continuation_slot, ..
    } = &mut program.operations[0]
    {
        *continuation_slot = None;
    }
    assert_eq!(
        verify(&program, &NativeRegistry::default())
            .expect_err("missing continuation")
            .kind,
        VerificationErrorKind::ActionContinuationMismatch
    );
    if let Operation::ApplyAction {
        continuation_slot, ..
    } = &mut program.operations[0]
    {
        *continuation_slot = Some(7);
    }
    program.kind = ProgramKind::TriggerCondition;
    assert_eq!(
        verify(&program, &NativeRegistry::default())
            .expect_err("condition action")
            .kind,
        VerificationErrorKind::ActionProgramKindMismatch
    );
    program.kind = ProgramKind::Resolution;
    program
        .required_capabilities
        .remove(&Capability::PlayerDecision);
    assert_eq!(
        verify(&program, &NativeRegistry::default())
            .expect_err("missing action dependency")
            .kind,
        VerificationErrorKind::CapabilityMismatch
    );
}

#[test]
fn semantic_operands_verify_types_and_scope() {
    let target = Register::new(0, ValueType::Target);
    let controller = Register::new(1, ValueType::Player);
    let owner = Register::new(2, ValueType::Player);
    let region = Register::new(3, ValueType::Region);
    let duration = Register::new(4, ValueType::Duration);
    let object = Register::new(5, ValueType::Object);
    let object_owner = Register::new(6, ValueType::Player);
    let mut zone_move = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![target, controller, object],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::OwnerQuery,
            Capability::RegionQuery,
            Capability::ZoneMoveProposal,
        ]),
        operations: vec![
            Operation::Query {
                out: owner,
                kind: QueryKind::Owner,
                inputs: vec![target],
            },
            Operation::Query {
                out: object_owner,
                kind: QueryKind::ObjectOwner,
                inputs: vec![object],
            },
            Operation::ResolveRegion {
                out: region,
                kind: RegionKind::Hand,
                owner: Some(owner),
            },
            Operation::ConstDuration {
                out: duration,
                value: DurationKind::UntilEndOfTurn,
            },
            Operation::ProposeEvent {
                kind: ProposalKind::ZoneMove,
                inputs: vec![target, region, controller],
            },
            Operation::Return,
        ],
    };
    assert!(verify(&zone_move, &NativeRegistry::default()).is_ok());

    if let Operation::ResolveRegion { owner, .. } = &mut zone_move.operations[2] {
        *owner = None;
    }
    assert_eq!(
        verify(&zone_move, &NativeRegistry::default())
            .expect_err("player region requires owner")
            .kind,
        VerificationErrorKind::RegionOwnerMismatch
    );

    let counter_kind = Register::new(1, ValueType::Int);
    let amount = Register::new(2, ValueType::Int);
    let counter_change = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![target],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([Capability::CounterChangeProposal]),
        operations: vec![
            Operation::ConstInt {
                out: counter_kind,
                value: 1,
            },
            Operation::ConstInt {
                out: amount,
                value: 1,
            },
            Operation::ProposeEvent {
                kind: ProposalKind::CounterChange,
                inputs: vec![target, counter_kind, amount],
            },
            Operation::Return,
        ],
    };
    assert!(verify(&counter_change, &NativeRegistry::default()).is_ok());

    let definition = Register::new(0, ValueType::Definition);
    let player = Register::new(1, ValueType::Player);
    let count = Register::new(2, ValueType::Int);
    let create_token = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![definition, player],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([Capability::CreateTokenProposal]),
        operations: vec![
            Operation::ConstInt {
                out: count,
                value: 2,
            },
            Operation::ProposeEvent {
                kind: ProposalKind::CreateToken,
                inputs: vec![definition, player, count],
            },
            Operation::Return,
        ],
    };
    assert!(verify(&create_token, &NativeRegistry::default()).is_ok());

    let left = Register::new(0, ValueType::Int);
    let right = Register::new(1, ValueType::Int);
    let compared = Register::new(2, ValueType::Bool);
    let quotient = Register::new(3, ValueType::Int);
    let negated = Register::new(4, ValueType::Int);
    let arithmetic = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![left, right],
        captures: Vec::new(),
        required_capabilities: BTreeSet::new(),
        operations: vec![
            Operation::CompareInt {
                out: compared,
                left,
                right,
                comparison: IntegerComparison::GreaterThan,
            },
            Operation::CheckedDivide {
                out: quotient,
                dividend: left,
                divisor: right,
                rounding: IntegerDivisionRounding::Ceiling,
            },
            Operation::CheckedNegate {
                out: negated,
                input: quotient,
            },
            Operation::Return,
        ],
    };
    assert!(verify(&arithmetic, &NativeRegistry::default()).is_ok());
    assert!(
        IntegerComparison::ALL
            .into_iter()
            .all(|value| IntegerComparison::from_tag(value.tag()) == Some(value))
    );
    assert!(
        IntegerDivisionRounding::ALL
            .into_iter()
            .all(|value| IntegerDivisionRounding::from_tag(value.tag()) == Some(value))
    );
}

#[path = "verify_action_contract_tests.rs"]
mod action_contract_tests;

#[test]
fn counter_receipts_are_integer_results_of_individual_resolution_steps() {
    let target = Register::new(0, ValueType::Target);
    let kind = Register::new(1, ValueType::Int);
    let delta = Register::new(2, ValueType::Int);
    let flag = Register::new(3, ValueType::Bool);
    let out = Register::new(4, ValueType::Int);
    let propose = |out| Operation::ProposeEventWithResult {
        kind: ProposalKind::CounterChange,
        out,
        inputs: vec![target, kind, delta],
    };
    let registry = NativeRegistry::default();
    let mut program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![target, kind, delta, flag],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([Capability::CounterChangeProposal]),
        operations: vec![propose(out), Operation::Return],
    };
    let work = crate::work_price::PROPOSAL_WITH_RESULT;
    assert_eq!(
        crate::work_price::operation(&registry, &program.operations[0]),
        Ok(work)
    );
    for kind in [ProgramKind::Resolution, ProgramKind::TriggerResolution] {
        program.kind = kind;
        assert_eq!(
            verify(&program, &registry).unwrap().worst_case_work,
            work + crate::work_price::TERMINATOR
        );
    }
    program.kind = ProgramKind::ActivatedCost;
    assert_eq!(
        verify(&program, &registry).unwrap_err().kind,
        VerificationErrorKind::ProposalNotAllowed
    );
    program.kind = ProgramKind::Resolution;
    program.operations[0] = propose(Register::new(out.index, ValueType::DamageResult));
    assert_eq!(
        verify(&program, &registry).unwrap_err().kind,
        VerificationErrorKind::OutputTypeMismatch
    );
    program.operations[0] = propose(delta);
    assert!(verify(&program, &registry).is_err());
    program.operations[0] = Operation::If {
        condition: flag,
        then_operations: vec![propose(out)],
        else_operations: Vec::new(),
    };
    verify(&program, &registry).expect("a receipt in a branch is its own step");
    program.operations[0] = Operation::Simultaneous {
        maximum: 1,
        operations: vec![propose(out)],
    };
    assert_eq!(
        verify(&program, &registry).unwrap_err().kind,
        VerificationErrorKind::InvalidSimultaneousOperation
    );
}

#[test]
fn block_capacity_per_equipment_has_no_operands_and_refuses_unknown_tags() {
    let kind = RestrictionKind::BlockCapacityPerEquipment;
    assert_eq!(kind.tag(), 250);
    assert_eq!(RestrictionKind::from_tag(250), Some(kind));
    assert_eq!(RestrictionKind::from_tag(255), None);
    assert!(kind.inputs().is_empty());

    let input = Register::new(0, ValueType::Int);
    let mut program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::ContinuousContribution,
        parameters: vec![],
        captures: Vec::new(),
        required_capabilities: BTreeSet::new(),
        operations: vec![
            Operation::EmitRestriction {
                kind,
                inputs: vec![],
            },
            Operation::Return,
        ],
    };
    let registry = NativeRegistry::default();
    assert!(verify(&program, &registry).is_ok());
    program.parameters.push(input);
    program.operations[0] = Operation::EmitRestriction {
        kind,
        inputs: vec![input],
    };
    assert_eq!(
        verify(&program, &registry).expect_err("extra operand").kind,
        VerificationErrorKind::ArityMismatch,
    );
    program.operations[0] = Operation::EmitRestriction {
        kind,
        inputs: vec![],
    };
    program.kind = ProgramKind::Resolution;
    assert_eq!(
        verify(&program, &registry)
            .expect_err("wrong program kind")
            .kind,
        VerificationErrorKind::RestrictionProgramKindMismatch,
    );
}

#[test]
fn lethal_damage_uses_power_has_no_operands_and_refuses_unknown_tags() {
    let kind = RestrictionKind::LethalDamageUsesPower;
    assert_eq!(kind.tag(), 234);
    assert_eq!(RestrictionKind::from_tag(234), Some(kind));
    assert_eq!(RestrictionKind::from_tag(255), None);
    assert!(kind.inputs().is_empty());

    let input = Register::new(0, ValueType::Int);
    let mut program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::ContinuousContribution,
        parameters: vec![],
        captures: vec![],
        required_capabilities: BTreeSet::new(),
        operations: vec![
            Operation::EmitRestriction {
                kind,
                inputs: vec![],
            },
            Operation::Return,
        ],
    };
    let registry = NativeRegistry::default();
    assert!(verify(&program, &registry).is_ok());
    program.parameters.push(input);
    program.operations[0] = Operation::EmitRestriction {
        kind,
        inputs: vec![input],
    };
    assert_eq!(
        verify(&program, &registry).unwrap_err().kind,
        VerificationErrorKind::ArityMismatch
    );
    program.parameters.clear();
    program.kind = ProgramKind::Resolution;
    program.operations[0] = Operation::EmitRestriction {
        kind,
        inputs: vec![],
    };
    assert_eq!(
        verify(&program, &registry).unwrap_err().kind,
        VerificationErrorKind::RestrictionProgramKindMismatch
    );
}
