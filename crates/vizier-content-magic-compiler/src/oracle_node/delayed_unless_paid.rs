//! "At the beginning of their next upkeep, ... unless they pay {2} before that
//! step": a delayed trigger that one player can cancel with a special action
//! (rules 116.2c and 603.7).
//!
//! The player of the creator's event pays, has the step, and is the only
//! player that the body names. The registration keeps that player. So the
//! body cannot name "you": the kept player takes that place.
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;
use oracle_ir_grammar::model::visit::{Visitor, Walk};
use vizier_rules::{
    ActionKind, Capability, Operation, ProgramKind, ScheduleBoundaryKind, ScheduleStep, ValueType,
};

use crate::oracle_node::bindings::{EventPlayer, Extent, Resolution, Scope};
use crate::oracle_node::context::{Lowered, Lowering, NodeCapability};
use crate::oracle_node::{body, group, players};

/// The next step of the player of the event.
fn step(event: &ir::Operand) -> Option<ScheduleStep> {
    let ir::Operand::Term {
        family,
        form,
        operands,
    } = event
    else {
        return None;
    };
    if family != "FutureTrigger"
        || !matches!(
            operands.as_slice(),
            [ir::Operand::Player(ir::PlayerRef::EventSubject)]
        )
    {
        return None;
    }
    match form.as_str() {
        "AtTheBeginningOfPlayersNextDrawStep" => Some(ScheduleStep::Draw),
        "AtTheBeginningOfPlayersNextUpkeep" => Some(ScheduleStep::Upkeep),
        _ => None,
    }
}

/// An amount of generic mana. The registration keeps no colored cost.
fn generic(mana: &ir::Operand) -> Option<i64> {
    let ir::Operand::List(symbols) = mana else {
        return None;
    };
    let [
        ir::Operand::Term {
            family,
            form,
            operands,
        },
    ] = symbols.as_slice()
    else {
        return None;
    };
    let [ir::Operand::Integer(cost)] = operands.as_slice() else {
        return None;
    };
    (family == "ManaSymbol"
        && form == "ManaCostGeneric"
        && (1..=i64::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS)).contains(cost))
    .then_some(*cost)
}

/// Whether the body names a player or an object that the registration does
/// not keep.
#[derive(Default)]
struct Foreign(bool);

impl Visitor for Foreign {
    fn player_ref(&mut self, player: &ir::PlayerRef) -> bool {
        self.0 |= !matches!(player, ir::PlayerRef::EventSubject);
        false
    }

    fn object_ref(&mut self, _: &ir::ObjectRef) -> bool {
        self.0 = true;
        false
    }
}

pub(in crate::oracle_node) fn lower(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
) -> Lowered<()> {
    let invalid = |lowering: &mut Lowering| {
        lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Engine("payable delayed trigger with these operands"),
        )
    };
    let ir::Operation::DelayedUnlessPaid {
        event,
        body: payload,
        payer: asked @ ir::PlayerRef::EventSubject,
        mana,
    } = operation
    else {
        return Err(invalid(lowering));
    };
    let (Some(step), Some(cost), ir::Operand::Program(payload)) =
        (step(event), generic(mana), payload.as_ref())
    else {
        return Err(invalid(lowering));
    };
    let mut foreign = Foreign::default();
    payload.walk(&mut foreign);
    let last = match scope.extent {
        Extent::Whole => true,
        Extent::Step => scope.final_step,
        Extent::Branch => false,
    };
    if foreign.0
        || !last
        || scope.resolution != Resolution::Triggered
        || scope.scheduled.is_some()
        || scope.bindings.announces()
        || !scope.emitter.has_no_captures()
        || !matches!(
            scope.event_player,
            EventPlayer::Available | EventPlayer::Read(_)
        )
    {
        return Err(invalid(lowering));
    }
    let mut later = Scope {
        resolution: Resolution::Triggered,
        ..Scope::default()
    };
    let player = later.controller();
    later.event_player = EventPlayer::Read(player);
    later.emitter.begin_body();
    lowering.field("body", |lowering| {
        body::lower_program(lowering, &mut later, payload)
    })?;
    if later.optional_resolution
        || later.payment.is_some()
        || later.scheduled.is_some()
        || !later.continuous.is_empty()
        || !later.tokens.is_empty()
        || later.emitter.awaits_cursor()
    {
        return Err(invalid(lowering));
    }
    let program = later.emitter.finish(ProgramKind::TriggerResolution);
    if program.parameters.as_slice() != [player] || !program.captures.is_empty() {
        return Err(invalid(lowering));
    }
    let boundary = ScheduleBoundaryKind::controller(step);
    scope.scheduled = Some(Box::new(group::scheduled_part(
        crate::TriggerStep::from(step),
        program,
    )));
    let ability = scope.ability();
    let player = players::lower_player(lowering, scope, asked)?;
    scope.cancellable_payer = Some(player);
    let when = scope.emitter.register(ValueType::ScheduleBoundary);
    scope.emitter.push(Operation::ConstScheduleBoundary {
        out: when,
        value: boundary,
    });
    let cost = scope.emitter.constant(cost);
    scope.emitter.require(Capability::CoreAction(
        ActionKind::ScheduleCancellableProgram,
    ));
    scope.emitter.push(Operation::ApplyAction {
        kind: ActionKind::ScheduleCancellableProgram,
        inputs: vec![ability, when, player, cost],
        continuation_slot: None,
        item_bound: 1,
    });
    Ok(())
}

#[test]
fn cancellable_draw_step_uses_one_observed_player() {
    use crate::oracle_node::bindings::{EventPlayer, Resolution, Scope};
    let operation: ir::Operation = serde_json::from_value(serde_json::json!({
        "kind": "DelayedUnlessPaid",
        "args": {
            "event": {"kind":"Term","args":{"family":"FutureTrigger","form":"AtTheBeginningOfPlayersNextDrawStep","operands":[{"kind":"Player","args":{"kind":"EventSubject"}}]}},
            "payer": {"kind":"EventSubject"},
            "mana": {"kind":"List","args":[{"kind":"Term","args":{"family":"ManaSymbol","form":"ManaCostGeneric","operands":[{"kind":"Integer","args":1}]}}]},
            "body": {"kind":"Program","args":{"instructions":[{"kind":"Effect","args":{"result":u32::MAX,"operation":{"kind":"LoseLife","args":{"players":{"kind":"One","args":{"kind":"EventSubject"}},"amount":{"kind":"Constant","args":1}}}}}]}}
        }
    })).unwrap();
    let make_scope = || Scope {
        resolution: Resolution::Triggered,
        event_player: EventPlayer::Available,
        ..Scope::default()
    };
    let mut scope = make_scope();
    scope.emitter.begin_body();
    lower(&mut Lowering::default(), &mut scope, &operation).unwrap();
    let EventPlayer::Read(player) = scope.event_player else {
        panic!("event player")
    };
    let child = scope.scheduled.take().unwrap();
    let crate::oracle_node::frame::NodeAbility::Triggered(child) = child.ability else {
        panic!("delayed trigger")
    };
    assert_eq!(child.trigger.spec.step, Some(crate::TriggerStep::Draw));
    assert_eq!(child.body.program.parameters.len(), 1);
    assert!(child.body.program.operations.iter().any(|op| matches!(op,
        Operation::ProposeEvent { kind: vizier_rules::ProposalKind::LifeChange, inputs }
        if inputs.first() == child.body.program.parameters.first())));
    let program = scope.emitter.finish(ProgramKind::TriggerResolution);
    assert!(program.operations.iter().any(|op| matches!(op,
        Operation::ConstScheduleBoundary { value, .. }
        if *value == ScheduleBoundaryKind::controller(ScheduleStep::Draw))));
    assert!(program.operations.iter().any(|op| matches!(op,
        Operation::ApplyAction { kind: ActionKind::ScheduleCancellableProgram, inputs, .. }
        if inputs.len() == 4 && inputs[2] == player)));

    let mut wrong = operation.clone();
    if let ir::Operation::DelayedUnlessPaid { payer, .. } = &mut wrong {
        *payer = ir::PlayerRef::AbilityController;
    } else {
        panic!("delayed operation")
    }
    assert!(lower(&mut Lowering::default(), &mut make_scope(), &wrong).is_err());
    let mut wrong = operation.clone();
    if let ir::Operation::DelayedUnlessPaid { event, .. } = &mut wrong {
        **event = ir::Operand::Player(ir::PlayerRef::EventSubject);
    } else {
        panic!("delayed operation")
    }
    assert!(lower(&mut Lowering::default(), &mut make_scope(), &wrong).is_err());
    // The registration keeps neither a colored cost nor another player, and a
    // later instruction would stand behind the schedule.
    let text = serde_json::to_string(&operation).unwrap();
    for (from, to) in [
        ("ManaCostGeneric", "ManaCostBlue"),
        (
            r#""players":{"kind":"One","args":{"kind":"EventSubject"}}"#,
            r#""players":{"kind":"One","args":{"kind":"AbilityController"}}"#,
        ),
        ("PlayersNextDrawStep", "PlayersNextEndStep"),
    ] {
        assert!(text.contains(from), "{text}");
        let wrong = serde_json::from_str(&text.replace(from, to)).unwrap();
        assert!(lower(&mut Lowering::default(), &mut make_scope(), &wrong).is_err());
    }
    let mut earlier = make_scope();
    earlier.extent = Extent::Step;
    assert!(lower(&mut Lowering::default(), &mut earlier, &operation).is_err());
    let mut unavailable = make_scope();
    unavailable.event_player = EventPlayer::Unavailable;
    assert!(lower(&mut Lowering::default(), &mut unavailable, &operation).is_err());
}
