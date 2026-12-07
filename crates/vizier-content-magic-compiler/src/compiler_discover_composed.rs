//! Bind a preceding targeted instruction and a discover action in one program.
use crate::{AbilityKind, AbilitySpec, EffectSpec, NumberExpr, NumberVariable};
use std::collections::BTreeSet;
use vizier_rules::{
    ActionKind, Capability, IterationAuthority, Operation, Program, ProgramKind, ProposalKind,
    QueryKind, RegionKind, Register, SelectorKind, ValueType,
};

pub(super) fn lower(spec: &AbilitySpec) -> Option<Program> {
    if spec.kind != AbilityKind::Spell || spec.targets.len() != 1 {
        return None;
    }
    let [primary, EffectSpec::Discover { limit }] = spec.effects.as_slice() else {
        return None;
    };
    let player = Register::new(20, ValueType::Player);
    let quantity = Register::new(21, ValueType::Int);
    let mut program = if spec.targets[0].minimum == 0 {
        optional_return(primary, player)?
    } else {
        let mut first = spec.clone();
        first.effects.truncate(1);
        let mut first = crate::compiler::lower_spec(&first);
        first.parameters.push(player);
        first.operations.pop();
        first
    };
    let binding = match limit {
        NumberExpr::Constant(value) if *value >= 0 => Operation::ConstInt {
            out: quantity,
            value: *value,
        },
        NumberExpr::Variable(NumberVariable::TargetManaValue)
            if *primary == EffectSpec::CounterTarget(crate::EffectRecipient::Target) =>
        {
            Operation::Query {
                out: quantity,
                kind: QueryKind::TargetManaValue,
                inputs: vec![program.parameters[0]],
            }
        }
        _ => return None,
    };
    // Capture before the counter/return changes the target's incarnation.
    let offset = usize::from(matches!(
        program.operations.first(),
        Some(Operation::ValidateTarget { .. })
    ));
    program.operations.insert(offset, binding);
    program.required_capabilities.extend([
        Capability::ZoneMoveProposal,
        Capability::PlayerDecision,
        Capability::CandidateSelection,
        Capability::RevealProposal,
        Capability::CoreAction(ActionKind::Discover),
    ]);
    if matches!(limit, NumberExpr::Variable(NumberVariable::TargetManaValue)) {
        program.required_capabilities.insert(Capability::StateQuery);
    }
    program.operations.extend([
        Operation::ApplyAction {
            kind: ActionKind::Discover,
            inputs: vec![player, quantity],
            continuation_slot: Some(0),
            item_bound: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
        },
        Operation::Return,
    ]);
    Some(program)
}

fn optional_return(effect: &EffectSpec, player: Register) -> Option<Program> {
    if *effect
        != EffectSpec::Primitive(crate::EffectPrimitive::MoveTarget(
            crate::ZoneMoveDestination::OwnerHand.into(),
        ))
    {
        return None;
    }
    let ability = Register::new(0, ValueType::Ability);
    let targets = Register::new(1, ValueType::TargetSet);
    let target = Register::new(2, ValueType::Target);
    let owner = Register::new(3, ValueType::Player);
    let hand = Register::new(4, ValueType::Region);
    Some(Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![ability, player],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::CandidateSelection,
            Capability::OwnerQuery,
            Capability::RegionQuery,
            Capability::ZoneMoveProposal,
        ]),
        operations: vec![
            Operation::Select {
                out: targets,
                selector: SelectorKind::LegalTargets,
                inputs: vec![ability],
                maximum: 1,
            },
            Operation::ForEach {
                collection: targets,
                item: target,
                maximum: 1,
                authority: IterationAuthority::FiniteCollection,
                operations: vec![
                    Operation::Query {
                        out: owner,
                        kind: QueryKind::Owner,
                        inputs: vec![target],
                    },
                    Operation::ResolveRegion {
                        out: hand,
                        kind: RegionKind::Hand,
                        owner: Some(owner),
                    },
                    Operation::ProposeEvent {
                        kind: ProposalKind::ZoneMove,
                        inputs: vec![target, hand, player],
                    },
                ],
            },
        ],
    })
}
