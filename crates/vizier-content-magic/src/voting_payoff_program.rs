//! Canonical typed programs for ordered completed-ballot payoffs.
//! Compiler lowering and recipient proof compare against this single owner.
#[path = "voting_payoff_program_decode.rs"]
mod decode;
#[cfg(test)]
#[path = "voting_payoff_program_tests.rs"]
pub(crate) mod tests;
pub use decode::decode;
use std::collections::BTreeSet;
use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, CaptureKind, CaptureSpec, DurationKind,
    IR_VERSION, IterationAuthority, MAXIMUM_BOUNDED_ITEMS, Operation, Program, ProgramKind,
    ProposalKind, QueryKind, RegionKind, Register, SELECTED_OBJECTS_CAPTURE, SelectorKind,
    VOTE_FIRST_COUNT_CAPTURE, VOTE_FIRST_VOTERS_CAPTURE, VOTE_SECOND_COUNT_CAPTURE,
    VOTE_SECOND_VOTERS_CAPTURE, ValueType,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PayoffKind {
    OpponentResources,
    VoterTurnsControl { exile_source: bool },
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PayoffProgram {
    pub domain: vizier_rules::VoteDomain,
    pub card_types: u8,
    pub kind: PayoffKind,
}
struct RegisterAllocator(u16);
impl RegisterAllocator {
    fn at(index: u16) -> Self {
        Self(index)
    }
    fn next(&mut self, kind: ValueType) -> Register {
        let out = Register::new(self.0, kind);
        self.0 += 1;
        out
    }
}
#[must_use]
pub fn build(spec: &PayoffProgram) -> Program {
    let source = Register::new(0, ValueType::Object);
    let controller = Register::new(1, ValueType::Player);
    let ability = Register::new(2, ValueType::Ability);
    let objects = Register::new(3, ValueType::ObjectSet);
    let domain = Register::new(4, ValueType::VoteDomain);
    let mut program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![source, controller, ability],
        captures: vec![CaptureSpec {
            tag: SELECTED_OBJECTS_CAPTURE,
            kind: CaptureKind::ChosenValue,
            value_type: ValueType::ObjectSet,
        }],
        required_capabilities: BTreeSet::from([
            Capability::CandidateSelection,
            Capability::PlayerDecision,
            Capability::RegionQuery,
            Capability::CoreAction(ActionKind::ConductVote),
            Capability::CoreAction(ActionKind::ObjectSelection),
        ]),
        operations: vec![
            Operation::AsObjectSet {
                out: objects,
                input: source,
            },
            Operation::ConstVoteDomain {
                out: domain,
                value: spec.domain.clone(),
            },
            Operation::ApplyAction {
                kind: ActionKind::ConductVote,
                inputs: vec![controller, objects, domain],
                continuation_slot: Some(0),
                item_bound: MAXIMUM_BOUNDED_ITEMS,
            },
        ],
    };
    let mut r = RegisterAllocator::at(5);
    match spec.kind {
        PayoffKind::OpponentResources => {
            opponent_resources(&mut program, spec.card_types, &mut r);
        }
        PayoffKind::VoterTurnsControl { exile_source } => {
            voter_control(&mut program, spec.card_types, exile_source, &mut r);
        }
    }
    program.operations.push(Operation::Return);
    program
}
fn capture(
    program: &mut Program,
    tag: u16,
    kind: ValueType,
    r: &mut RegisterAllocator,
) -> Register {
    let out = r.next(kind);
    program.captures.push(CaptureSpec {
        tag,
        kind: CaptureKind::ChosenValue,
        value_type: kind,
    });
    program.operations.push(Operation::LoadCapture {
        out,
        capture_tag: tag,
    });
    out
}
fn choose(player: Register, objects: Register, count: Register, slot: u16) -> Operation {
    Operation::ApplyAction {
        kind: ActionKind::ObjectSelection,
        inputs: vec![player, objects, count],
        continuation_slot: Some(slot),
        item_bound: MAXIMUM_BOUNDED_ITEMS,
    }
}
fn selected(r: &mut RegisterAllocator) -> (Register, Operation) {
    let out = r.next(ValueType::ObjectSet);
    (
        out,
        Operation::LoadCapture {
            out,
            capture_tag: SELECTED_OBJECTS_CAPTURE,
        },
    )
}
fn select(
    card_types: u8,
    player: Register,
    owner: bool,
    r: &mut RegisterAllocator,
) -> (Register, Vec<Operation>) {
    let region = r.next(ValueType::Region);
    let objects = r.next(ValueType::ObjectSet);
    let filtered = r.next(ValueType::ObjectSet);
    let mut ops = vec![
        Operation::ResolveRegion {
            out: region,
            kind: RegionKind::Battlefield,
            owner: None,
        },
        Operation::Select {
            out: objects,
            selector: SelectorKind::ObjectsInRegion,
            inputs: vec![region],
            maximum: MAXIMUM_BOUNDED_ITEMS,
        },
        Operation::Select {
            out: filtered,
            selector: if owner {
                SelectorKind::ObjectsInSetOwnedByPlayer
            } else {
                SelectorKind::ObjectsInSetControlledByPlayer
            },
            inputs: vec![objects, player],
            maximum: MAXIMUM_BOUNDED_ITEMS,
        },
    ];
    if card_types == 0 {
        return (filtered, ops);
    }
    let mask = r.next(ValueType::Int);
    let out = r.next(ValueType::ObjectSet);
    ops.extend([
        Operation::ConstInt {
            out: mask,
            value: i64::from(card_types),
        },
        Operation::Select {
            out,
            selector: SelectorKind::ObjectsInSetByCardType,
            inputs: vec![filtered, mask],
            maximum: MAXIMUM_BOUNDED_ITEMS,
        },
    ]);
    (out, ops)
}
fn opponent_resources(program: &mut Program, card_types: u8, r: &mut RegisterAllocator) {
    let controller = program.parameters[1];
    let deaths = capture(program, VOTE_FIRST_COUNT_CAPTURE, ValueType::Int, r);
    let taxes = capture(program, VOTE_SECOND_COUNT_CAPTURE, ValueType::Int, r);
    let players = r.next(ValueType::PlayerSet);
    let player = r.next(ValueType::Player);
    let opponent = r.next(ValueType::Bool);
    let (objects, mut body) = select(card_types, player, false, r);
    let (chosen, load) = selected(r);
    body.extend([
        choose(player, objects, deaths, 1),
        load,
        Operation::ApplyAction {
            kind: ActionKind::BatchSacrifice,
            inputs: vec![chosen],
            continuation_slot: None,
            item_bound: MAXIMUM_BOUNDED_ITEMS,
        },
        Operation::ApplyAction {
            kind: ActionKind::TargetHandDiscardByChooser,
            inputs: vec![player, player, taxes],
            continuation_slot: Some(2),
            item_bound: MAXIMUM_BOUNDED_ITEMS,
        },
    ]);
    program.operations.extend([
        Operation::Select {
            out: players,
            selector: SelectorKind::PlayersInTurnOrder,
            inputs: vec![],
            maximum: MAXIMUM_BOUNDED_ITEMS,
        },
        Operation::ForEach {
            collection: players,
            item: player,
            maximum: MAXIMUM_BOUNDED_ITEMS,
            authority: IterationAuthority::FiniteCollection,
            operations: vec![
                Operation::Query {
                    out: opponent,
                    kind: QueryKind::PlayersAreOpponents,
                    inputs: vec![controller, player],
                },
                Operation::If {
                    condition: opponent,
                    then_operations: body,
                    else_operations: vec![],
                },
            ],
        },
    ]);
    program.required_capabilities.extend([
        Capability::StateQuery,
        Capability::DiscardProposal,
        Capability::TargetValidation,
        Capability::ZoneMoveProposal,
        Capability::CoreAction(ActionKind::BatchSacrifice),
        Capability::CoreAction(ActionKind::TargetHandDiscardByChooser),
    ]);
}
fn voter_control(program: &mut Program, card_types: u8, exile: bool, r: &mut RegisterAllocator) {
    let source = program.parameters[0];
    let controller = program.parameters[1];
    let ability = program.parameters[2];
    let time = capture(program, VOTE_FIRST_VOTERS_CAPTURE, ValueType::PlayerSet, r);
    let money = capture(program, VOTE_SECOND_VOTERS_CAPTURE, ValueType::PlayerSet, r);
    let voter = r.next(ValueType::Player);
    let donor = r.next(ValueType::Player);
    program.operations.push(Operation::ForEach {
        collection: time,
        item: voter,
        maximum: MAXIMUM_BOUNDED_ITEMS,
        authority: IterationAuthority::FiniteCollection,
        operations: vec![Operation::ApplyAction {
            kind: ActionKind::GrantExtraTurn,
            inputs: vec![controller],
            continuation_slot: None,
            item_bound: 1,
        }],
    });
    let (objects, mut body) = select(card_types, donor, true, r);
    let count = r.next(ValueType::Int);
    let (chosen, load) = selected(r);
    let object = r.next(ValueType::Object);
    let target = r.next(ValueType::Target);
    let player_target = r.next(ValueType::Target);
    let duration = r.next(ValueType::Duration);
    body.extend([
        Operation::ConstInt {
            out: count,
            value: 1,
        },
        choose(controller, objects, count, 1),
        load,
        Operation::ForEach {
            collection: chosen,
            item: object,
            maximum: 1,
            authority: IterationAuthority::FiniteCollection,
            operations: vec![
                Operation::AsTarget {
                    out: target,
                    input: object,
                },
                Operation::AsTarget {
                    out: player_target,
                    input: controller,
                },
                Operation::Capture {
                    capture_tag: 0,
                    value: target,
                },
                Operation::Capture {
                    capture_tag: 1,
                    value: player_target,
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
            ],
        },
    ]);
    program.operations.push(Operation::ForEach {
        collection: money,
        item: donor,
        maximum: MAXIMUM_BOUNDED_ITEMS,
        authority: IterationAuthority::FiniteCollection,
        operations: body,
    });
    program.captures.extend([
        CaptureSpec {
            tag: 0,
            kind: CaptureKind::LockedTarget,
            value_type: ValueType::Target,
        },
        CaptureSpec {
            tag: 1,
            kind: CaptureKind::ChosenValue,
            value_type: ValueType::Target,
        },
    ]);
    program.required_capabilities.extend([
        Capability::CoreAction(ActionKind::GrantExtraTurn),
        Capability::CoreAction(ActionKind::CreateContinuousEffect),
    ]);
    if exile {
        let target = r.next(ValueType::Target);
        let region = r.next(ValueType::Region);
        program.operations.extend([
            Operation::AsTarget {
                out: target,
                input: source,
            },
            Operation::ResolveRegion {
                out: region,
                kind: RegionKind::Exile,
                owner: None,
            },
            Operation::ProposeEvent {
                kind: ProposalKind::ZoneMove,
                inputs: vec![target, region, controller],
            },
        ]);
        program
            .required_capabilities
            .insert(Capability::ZoneMoveProposal);
    }
}
