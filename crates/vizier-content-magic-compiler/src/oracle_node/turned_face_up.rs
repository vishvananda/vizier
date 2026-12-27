//! "As this creature is turned face up, put five +1/+1 counters on it": a
//! static ability that applies as the face-down permanent turns face up
//! (rules 614.1e and 708.11). Its counters are on the permanent from the
//! moment it is face up, so no ability sees it face up without them.
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::{ir, mtg_types::CardType};
use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, Operation, Program, ProgramKind,
    Register, ValueType,
};

use super::context::{Lowered, Lowering, NodeCapability};
use super::frame::NodeAbility;
use super::group::{self, PartRole};
use super::replacement::NodeReplacement;

const TYPE: &str = "Ability";

pub(super) fn lower(lowering: &mut Lowering, ability: &ir::Ability) -> Lowered<NodeAbility> {
    if let ir::Ability::AsEvent {
        object: ir::ObjectRef::Source,
        event: ir::AsEvent::Escapes,
        actions,
    } = ability
    {
        return super::replacement::as_it_escapes(lowering, ability, actions);
    }
    let ir::Ability::AsEvent {
        object: ir::ObjectRef::Source,
        event,
        actions,
    } = ability
    else {
        return Err(refuse(
            lowering,
            ability,
            "replacement of an event other than entry",
        ));
    };
    if matches!(event, ir::AsEvent::EntersOrTurnsFaceUp)
        && let Some(amount) = entry_or_face_up_counters(actions)
    {
        return counted_both(lowering, amount);
    }
    if !matches!(event, ir::AsEvent::TurnsFaceUp) {
        return Err(refuse(
            lowering,
            ability,
            "replacement of an event other than entry",
        ));
    }
    if may_attach_to_a_creature(actions) {
        return Ok(replacement(attach_program()));
    }
    let Some(count) = plus_one_counters(actions) else {
        return Err(refuse(
            lowering,
            ability,
            "action other than fixed counters as a permanent turns face up",
        ));
    };
    Ok(replacement(program(
        crate::CounterKind::PlusOnePlusOne,
        count,
    )))
}

fn replacement(program: Program) -> NodeAbility {
    NodeAbility::Replacement(NodeReplacement {
        program,
        counter_keyword: None,
        entry_subtype: None,
        tokens: Vec::new(),
    })
}

/// "As this creature enters or is turned face up, put X +1/+1 counters on
/// it" (rules 614.1c and 614.1e): one program counts them at entry, and the
/// same program with the face-up action counts them as it turns face up.
fn counted_both(lowering: &mut Lowering, amount: &ir::Expr) -> Lowered<NodeAbility> {
    let entry = super::entry_counts::lower(lowering, crate::CounterKind::PlusOnePlusOne, amount)?;
    let mut face_up = entry.program.clone();
    face_up
        .required_capabilities
        .remove(&Capability::CoreAction(ActionKind::PutEntryCounters));
    face_up
        .required_capabilities
        .insert(Capability::CoreAction(ActionKind::PutTurnedFaceUpCounters));
    for operation in &mut face_up.operations {
        if let Operation::ApplyAction { kind, .. } = operation {
            *kind = ActionKind::PutTurnedFaceUpCounters;
        }
    }
    Ok(group::printed_parts(vec![
        group::part(NodeAbility::Replacement(entry), PartRole::Printed),
        group::part(replacement(face_up), PartRole::Printed),
    ]))
}

fn entry_or_face_up_counters(actions: &ir::Operand) -> Option<&ir::Expr> {
    let ir::Operand::List(actions) = actions else {
        return None;
    };
    let [action] = actions.as_slice() else {
        return None;
    };
    let [number, kind] = term(action, "EnterOrFaceUpAction", "EntersWithNumberCounters")? else {
        return None;
    };
    let ir::Operand::Number(amount) = number else {
        return None;
    };
    matches!(
        term(kind, "CounterType", "PTCounter")?,
        [ir::Operand::Integer(1), ir::Operand::Integer(1)]
    )
    .then_some(amount)
}

fn refuse(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    gap: &'static str,
) -> super::context::Refused {
    lowering.refuse(TYPE, ability, NodeCapability::Engine(gap))
}

/// The number of the one instruction "put N +1/+1 counters on it". The
/// grammar writes it as a term of a face-up action.
fn plus_one_counters(actions: &ir::Operand) -> Option<i64> {
    let ir::Operand::List(actions) = actions else {
        return None;
    };
    let [action] = actions.as_slice() else {
        return None;
    };
    let [placement] = term(action, "FaceUpAction", "PutCounters")? else {
        return None;
    };
    let [number, kind, object] = term(
        placement,
        "FaceUpActionPutCounters",
        "NumberCountersOfTypeOnPermanent",
    )?
    else {
        return None;
    };
    let ir::Operand::Number(ir::Expr::Constant(number)) = number else {
        return None;
    };
    let plus_one = matches!(
        term(kind, "CounterType", "PTCounter")?,
        [ir::Operand::Integer(1), ir::Operand::Integer(1)]
    );
    (plus_one && *number > 0 && matches!(object, ir::Operand::Object(ir::ObjectRef::Source)))
        .then_some(*number)
}

fn term<'a>(operand: &'a ir::Operand, family: &str, form: &str) -> Option<&'a [ir::Operand]> {
    let ir::Operand::Term {
        family: written,
        form: named,
        operands,
    } = operand
    else {
        return None;
    };
    (written == family && named == form).then_some(operands.as_slice())
}

/// "You may attach it to a creature": the one instruction, which may be
/// declined, over the creatures on the battlefield.
fn may_attach_to_a_creature(actions: &ir::Operand) -> bool {
    let ir::Operand::List(actions) = actions else {
        return false;
    };
    let [action] = actions.as_slice() else {
        return false;
    };
    let Some([attach]) = term(action, "FaceUpAction", "MayActions") else {
        return false;
    };
    let Some([source, hosts]) = term(attach, "FaceUpAction", "AttachPermanentToAPermanent") else {
        return false;
    };
    matches!(source, ir::Operand::Object(ir::ObjectRef::Source))
        && matches!(
            hosts,
            ir::Operand::Objects(ir::ObjectSet::Zone {
                filter: ir::ObjectFilter::CardType(CardType::Creature),
                kind: ir::ObjectKind::Permanent,
                scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
            })
        )
}

fn attach_program() -> Program {
    let incoming = Register::new(0, ValueType::Target);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Replacement,
        parameters: vec![incoming],
        captures: Vec::new(),
        required_capabilities: [Capability::CoreAction(ActionKind::AttachAsTurnedFaceUp)].into(),
        operations: vec![
            Operation::ApplyAction {
                kind: ActionKind::AttachAsTurnedFaceUp,
                inputs: vec![incoming],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    }
}

fn program(counter: crate::CounterKind, count: i64) -> Program {
    let incoming = Register::new(0, ValueType::Target);
    let kind = Register::new(1, ValueType::Int);
    let number = Register::new(2, ValueType::Int);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Replacement,
        parameters: vec![incoming],
        captures: Vec::new(),
        required_capabilities: [
            Capability::CoreAction(ActionKind::PutTurnedFaceUpCounters),
            Capability::CounterChangeProposal,
        ]
        .into(),
        operations: vec![
            Operation::ConstInt {
                out: kind,
                value: counter.runtime_tag(),
            },
            Operation::ConstInt {
                out: number,
                value: count,
            },
            Operation::ApplyAction {
                kind: ActionKind::PutTurnedFaceUpCounters,
                inputs: vec![incoming, kind, number],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    }
}
