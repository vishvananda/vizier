//! Voting returns captures consumed by ordinary zone, draw and layer programs.
use super::{
    AbilitySpec, EffectPrimitive, EffectSpec, RegionKind, VotingOutcome, VotingSelection,
    VotingSpec,
};
use crate::compiler_object_set::RegisterAllocator;
use std::collections::BTreeSet;
use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, CaptureKind, CaptureSpec, ContributionKind,
    DurationKind, IR_VERSION, IntegerComparison, IterationAuthority, MAXIMUM_BOUNDED_ITEMS,
    Operation, Program, ProgramKind, ProposalKind, Register, SelectorKind, VOTE_OBJECTS_CAPTURE,
    VOTE_OPTIONS_CAPTURE, ValueType,
};

pub(crate) fn lower(spec: &AbilitySpec) -> Option<Program> {
    if let Some(program) = crate::compiler_voting_per_ballot::lower(spec) {
        return Some(program);
    }
    let [EffectSpec::Primitive(EffectPrimitive::ConductVote(vote))] = spec.effects.as_slice()
    else {
        return None;
    };
    let source = Register::new(0, ValueType::Object);
    let player = Register::new(1, ValueType::Player);
    let ability = Register::new(2, ValueType::Ability);
    let mut registers = RegisterAllocator::at(3);
    let mut operations = Vec::new();
    let objects = if let Some(selection) = &vote.selection {
        select(selection, player, &mut registers, &mut operations)
    } else {
        let objects = registers.next(ValueType::ObjectSet);
        operations.push(Operation::AsObjectSet {
            out: objects,
            input: source,
        });
        objects
    };
    let domain = registers.next(ValueType::VoteDomain);
    operations.extend([
        Operation::ConstVoteDomain {
            out: domain,
            value: vote.domain.clone(),
        },
        Operation::ApplyAction {
            kind: ActionKind::ConductVote,
            inputs: vec![player, objects, domain],
            continuation_slot: Some(0),
            item_bound: MAXIMUM_BOUNDED_ITEMS,
        },
    ]);
    let captures = match &vote.outcome {
        VotingOutcome::PerVote { .. }
        | VotingOutcome::OpponentResources { .. }
        | VotingOutcome::VoterTurnsControl { .. } => return None,
        VotingOutcome::Move(destination) => {
            let winners = registers.next(ValueType::ObjectSet);
            let region = registers.next(ValueType::Region);
            let object = registers.next(ValueType::Object);
            let target = registers.next(ValueType::Target);
            operations.extend([
                Operation::LoadCapture {
                    out: winners,
                    capture_tag: VOTE_OBJECTS_CAPTURE,
                },
                Operation::ResolveRegion {
                    out: region,
                    kind: *destination,
                    owner: (*destination == RegionKind::Hand).then_some(player),
                },
                Operation::ForEach {
                    collection: winners,
                    item: object,
                    maximum: MAXIMUM_BOUNDED_ITEMS,
                    authority: IterationAuthority::FiniteCollection,
                    operations: vec![
                        Operation::AsTarget {
                            out: target,
                            input: object,
                        },
                        Operation::ProposeEvent {
                            kind: ProposalKind::ZoneMove,
                            inputs: vec![target, region, player],
                        },
                    ],
                },
            ]);
            Vec::new()
        }
        VotingOutcome::Branches { first, second } => {
            let winners = registers.next(ValueType::Int);
            let one = registers.next(ValueType::Int);
            let won = registers.next(ValueType::Bool);
            operations.extend([
                Operation::LoadCapture {
                    out: winners,
                    capture_tag: VOTE_OPTIONS_CAPTURE,
                },
                Operation::ConstInt { out: one, value: 1 },
                Operation::CompareInt {
                    out: won,
                    left: winners,
                    right: one,
                    comparison: IntegerComparison::Equal,
                },
                Operation::If {
                    condition: won,
                    then_operations: branch(first, player, &mut registers)?,
                    else_operations: branch(second, player, &mut registers)?,
                },
            ]);
            Vec::new()
        }
        VotingOutcome::Protection => {
            let duration = registers.next(ValueType::Duration);
            operations.extend([
                Operation::Capture {
                    capture_tag: 0,
                    value: source,
                },
                Operation::ConstDuration {
                    out: duration,
                    value: DurationKind::Permanent,
                },
                Operation::ApplyAction {
                    kind: ActionKind::CreateContinuousEffect,
                    inputs: vec![ability, duration],
                    continuation_slot: None,
                    item_bound: 1,
                },
            ]);
            vec![CaptureSpec {
                tag: 0,
                kind: CaptureKind::SourceAtCreation,
                value_type: ValueType::Object,
            }]
        }
    };
    operations.push(Operation::Return);
    let mut program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: if spec.kind == crate::AbilityKind::Triggered {
            ProgramKind::TriggerResolution
        } else {
            ProgramKind::Resolution
        },
        parameters: vec![source, player, ability],
        captures,
        required_capabilities: BTreeSet::from([
            Capability::CandidateSelection,
            Capability::PlayerDecision,
            Capability::CoreAction(ActionKind::ConductVote),
        ]),
        operations,
    };
    if vote.selection.is_some() {
        program
            .required_capabilities
            .insert(Capability::RegionQuery);
    }
    program.captures.extend([
        CaptureSpec {
            tag: VOTE_OBJECTS_CAPTURE,
            kind: CaptureKind::ChosenValue,
            value_type: ValueType::ObjectSet,
        },
        CaptureSpec {
            tag: VOTE_OPTIONS_CAPTURE,
            kind: CaptureKind::ChosenValue,
            value_type: ValueType::Int,
        },
    ]);
    match vote.outcome {
        VotingOutcome::PerVote { .. }
        | VotingOutcome::OpponentResources { .. }
        | VotingOutcome::VoterTurnsControl { .. } => return None,
        VotingOutcome::Move(_) => {
            program
                .required_capabilities
                .insert(Capability::ZoneMoveProposal);
        }
        VotingOutcome::Protection => {
            program
                .required_capabilities
                .insert(Capability::CoreAction(ActionKind::CreateContinuousEffect));
        }
        VotingOutcome::Branches { .. } => {
            program.required_capabilities.extend([
                Capability::DrawProposal,
                Capability::CoreAction(ActionKind::GrantExtraTurn),
            ]);
        }
    }
    Some(program)
}
fn select(
    selection: &VotingSelection,
    player: Register,
    r: &mut RegisterAllocator,
    ops: &mut Vec<Operation>,
) -> Register {
    let region = r.next(ValueType::Region);
    let mut objects = r.next(ValueType::ObjectSet);
    ops.extend([
        Operation::ResolveRegion {
            out: region,
            kind: selection.region,
            owner: (selection.region == RegionKind::Graveyard).then_some(player),
        },
        Operation::Select {
            out: objects,
            selector: SelectorKind::ObjectsInRegion,
            inputs: vec![region],
            maximum: MAXIMUM_BOUNDED_ITEMS,
        },
    ]);
    for (types, selector) in [
        (&selection.types, SelectorKind::ObjectsInSetByCardType),
        (
            &selection.excluded,
            SelectorKind::ObjectsInSetWithoutCardType,
        ),
    ] {
        if types.is_empty() {
            continue;
        }
        let mask = r.next(ValueType::Int);
        let out = r.next(ValueType::ObjectSet);
        ops.extend([
            Operation::ConstInt {
                out: mask,
                value: types
                    .iter()
                    .fold(0, |mask, kind| mask | (1 << (*kind as u8))),
            },
            Operation::Select {
                out,
                selector,
                inputs: vec![objects, mask],
                maximum: MAXIMUM_BOUNDED_ITEMS,
            },
        ]);
        objects = out;
    }
    if selection.not_controller {
        let out = r.next(ValueType::ObjectSet);
        ops.push(Operation::Select {
            out,
            selector: SelectorKind::ObjectsInSetNotControlledByPlayer,
            inputs: vec![objects, player],
            maximum: MAXIMUM_BOUNDED_ITEMS,
        });
        objects = out;
    }
    objects
}
fn branch(
    effects: &[EffectSpec],
    player: Register,
    r: &mut RegisterAllocator,
) -> Option<Vec<Operation>> {
    let mut operations = Vec::new();
    for effect in effects {
        match effect {
            EffectSpec::GrantExtraTurn => operations.push(Operation::ApplyAction {
                kind: ActionKind::GrantExtraTurn,
                inputs: vec![player],
                continuation_slot: None,
                item_bound: 1,
            }),
            EffectSpec::Primitive(EffectPrimitive::Draw {
                count: crate::NumberExpr::Constant(count),
                recipient: crate::EffectRecipient::AbilityController,
            }) => {
                let amount = r.next(ValueType::Int);
                operations.extend([
                    Operation::ConstInt {
                        out: amount,
                        value: *count,
                    },
                    Operation::ProposeEvent {
                        kind: ProposalKind::Draw,
                        inputs: vec![player, amount],
                    },
                ]);
            }
            _ => return None,
        }
    }
    Some(operations)
}
pub(crate) fn contributions(spec: &AbilitySpec) -> Option<Vec<Program>> {
    if matches!(
        spec.effects.as_slice(),
        [EffectSpec::Primitive(EffectPrimitive::ConductVote(
            VotingSpec {
                outcome: VotingOutcome::VoterTurnsControl { .. },
                ..
            }
        ))]
    ) {
        return Some(vec![
            crate::compiler_continuous_effect::captured_controller_contribution(
                crate::compiler_continuous_captures::target_controller_effect_captures(),
            ),
        ]);
    }
    let [
        EffectSpec::Primitive(EffectPrimitive::ConductVote(VotingSpec {
            outcome: VotingOutcome::Protection,
            ..
        })),
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    let source = Register::new(0, ValueType::Object);
    let mask = Register::new(1, ValueType::Int);
    let operations = vec![
        Operation::LoadCapture {
            out: source,
            capture_tag: 0,
        },
        Operation::LoadCapture {
            out: mask,
            capture_tag: VOTE_OPTIONS_CAPTURE,
        },
        Operation::EmitContribution {
            kind: ContributionKind::ProtectionFromCapturedColors,
            inputs: vec![source, mask],
        },
        Operation::Return,
    ];
    Some(vec![Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::ContinuousContribution,
        parameters: Vec::new(),
        captures: vec![
            CaptureSpec {
                tag: 0,
                kind: CaptureKind::SourceAtCreation,
                value_type: ValueType::Object,
            },
            CaptureSpec {
                tag: VOTE_OPTIONS_CAPTURE,
                kind: CaptureKind::ChosenValue,
                value_type: ValueType::Int,
            },
        ],
        required_capabilities: BTreeSet::new(),
        operations,
    }])
}
