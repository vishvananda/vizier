//! Life loss for every opponent uses the participating player ring and team relation.
use crate::NumberExpr;
use vizier_rules::{
    Capability, IterationAuthority, MAXIMUM_BOUNDED_ITEMS, Operation, Program, ProgramKind,
    ProposalKind, QueryKind, Register, SelectorKind, ValueType,
};

pub(super) fn lower(amount: &NumberExpr, all_players: bool) -> Option<Program> {
    let NumberExpr::Constant(amount) = amount else {
        return None;
    };
    let controller = Register::new(0, ValueType::Player);
    let loss = Register::new(1, ValueType::Int);
    let players = Register::new(2, ValueType::PlayerSet);
    let player = Register::new(3, ValueType::Player);
    let opponent = Register::new(4, ValueType::Bool);
    Some(Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![controller],
        captures: Vec::new(),
        required_capabilities: [
            Capability::CandidateSelection,
            Capability::StateQuery,
            Capability::LifeChangeProposal,
        ]
        .into_iter()
        .filter(|capability| !all_players || *capability != Capability::StateQuery)
        .collect(),
        operations: vec![
            Operation::ConstInt {
                out: loss,
                value: amount.checked_neg()?,
            },
            Operation::Select {
                out: players,
                selector: SelectorKind::PlayersInTurnOrder,
                inputs: Vec::new(),
                maximum: MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::ForEach {
                collection: players,
                item: player,
                maximum: MAXIMUM_BOUNDED_ITEMS,
                authority: IterationAuthority::FiniteCollection,
                operations: if all_players {
                    vec![Operation::ProposeEvent {
                        kind: ProposalKind::LifeChange,
                        inputs: vec![player, loss],
                    }]
                } else {
                    vec![
                        Operation::Query {
                            out: opponent,
                            kind: QueryKind::PlayersAreOpponents,
                            inputs: vec![controller, player],
                        },
                        Operation::If {
                            condition: opponent,
                            then_operations: vec![Operation::ProposeEvent {
                                kind: ProposalKind::LifeChange,
                                inputs: vec![player, loss],
                            }],
                            else_operations: Vec::new(),
                        },
                    ]
                },
            },
            Operation::Return,
        ],
    })
}

pub(super) fn lower_group(spec: &crate::AbilitySpec) -> Option<Program> {
    if !spec.targets.is_empty() || spec.duration.is_some() {
        return None;
    }
    let [
        crate::EffectSpec::LoseLife { amount, recipient },
        crate::EffectSpec::Primitive(crate::EffectPrimitive::LifeGain {
            amount: NumberExpr::Constant(gain),
            recipient: crate::EffectRecipient::AbilityController,
        }),
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    let all = match recipient {
        crate::EffectRecipient::AllPlayers => true,
        crate::EffectRecipient::OpponentsOfAbilityController => false,
        _ => return None,
    };
    let mut program = lower(amount, all)?;
    let controller = program.parameters[0];
    let value = Register::new(5, ValueType::Int);
    program.operations.pop();
    program.operations.extend([
        Operation::ConstInt {
            out: value,
            value: *gain,
        },
        Operation::ProposeEvent {
            kind: ProposalKind::LifeChange,
            inputs: vec![controller, value],
        },
        Operation::Return,
    ]);
    program.kind = if spec.kind == crate::AbilityKind::Triggered {
        ProgramKind::TriggerResolution
    } else {
        ProgramKind::Resolution
    };
    Some(program)
}
