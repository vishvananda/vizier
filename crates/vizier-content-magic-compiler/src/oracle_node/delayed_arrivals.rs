//! A delayed trigger over the cards that an earlier move of its creator put
//! into exile or onto the battlefield, such as "return those cards at the
//! beginning of the next end step" (rules 603.7 and 603.7c).
//!
//! The creator captures the set that the move reports. The body is lowered by
//! the ordinary operation owners, with that set as the result of the move; a
//! card that left its zone before the trigger resolves is dropped first (rule
//! 400.7). Work: one walk of the body and of its program.
//!
//! "That creature" of a group of targets, such as of "up to one target
//! creature", is held the same way: the creator captures the targets that are
//! still legal, which can be none (rule 608.2b).
#![forbid(clippy::wildcard_enum_match_arm)]

use std::collections::BTreeSet;

use oracle_ir_grammar::model::ir;
use oracle_ir_grammar::model::visit::{Visitor, Walk};
use vizier_rules::{
    Capability, CaptureKind, CaptureSpec, MAXIMUM_BOUNDED_ITEMS, Operation, ProgramKind,
    RegionKind, Register, SCHEDULED_SET_CAPTURE, SCHEDULED_TURN_PLAYER_CAPTURE,
    ScheduleBoundaryKind, ScheduleStep, SelectorKind, ValueType,
};

use super::super::bindings::{Extent, Resolution, Scope, TargetGroup};
use super::super::context::{Lowered, Lowering, NodeCapability};
use super::super::objects::Objects;

/// The results and the target slots whose objects a body names as a set.
#[derive(Default)]
struct Moved(BTreeSet<u32>, BTreeSet<u16>);

/// The set that the creator captures for its body.
#[derive(Clone, Copy)]
enum Held {
    /// The objects that one earlier move put somewhere.
    Arrivals(u32),
    /// The permanents of one group of targets.
    Targets(u16),
}

impl Visitor for Moved {
    fn object_set(&mut self, set: &ir::ObjectSet) -> bool {
        if let ir::ObjectSet::Transition {
            result,
            phase: ir::ObjectPhase::After,
            ..
        } = set
        {
            self.0.insert(result.0);
        }
        if let ir::ObjectSet::Targets(slot) = set {
            self.1.insert(slot.0);
        }
        true
    }
}

/// An explicit next turn and its step must name the same player. Only a
/// resolved player target can supply this additional public operand.
fn turn_player(operation: &ir::Operation) -> Option<&ir::PlayerRef> {
    let ir::Operation::CreateDelayedTrigger {
        start: ir::DelayedStart::PlayersNextTurn(player @ ir::PlayerRef::Target { slot, index }),
        event,
        expires: None,
        intervening_if: None,
        ..
    } = operation
    else {
        return None;
    };
    let ir::EventSpec::Turn {
        players:
            ir::PlayerSet::One(ir::PlayerRef::Target {
                slot: subject,
                index: subject_index,
            }),
        point: ir::TurnPoint::EndStepBegins,
    } = event.as_ref()
    else {
        return None;
    };
    (slot.0 == subject.0 && index == subject_index).then_some(player)
}

/// `None` when the body does not read the set of one move of its creator.
pub(super) fn register(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    body: &ir::Program,
) -> Option<Lowered<()>> {
    let boundary = if turn_player(operation).is_some() {
        ScheduleBoundaryKind::any(ScheduleStep::CapturedPlayerNextTurnEnd)
    } else {
        super::general::boundary(operation)?
    };
    let mut moved = Moved::default();
    body.walk(&mut moved);
    moved.0.retain(|result| {
        scope.receipts.contains_key(result)
            || scope.transition_producers.contains(result)
            || scope.transitions_after.contains_key(result)
            || scope.battlefield_transition_producers.contains_key(result)
            || scope.batch_moves.contains_key(result)
    });
    moved.1.retain(|slot| {
        scope
            .bindings
            .group(*slot)
            .is_some_and(|group| group.permanent)
    });
    let sets = moved.0.len() + moved.1.len();
    let held = match moved.0.pop_first() {
        Some(result) => Held::Arrivals(result),
        None => Held::Targets(moved.1.pop_first()?),
    };
    // A move of the creator can leave a target as another object (rule
    // 400.7j), which the group does not name.
    let moved_target = matches!(held, Held::Targets(_))
        && super::super::delayed_captures::moves_objects(scope.emitter.effects());
    let refusal = if sets > 1 {
        Some("delayed trigger of the cards of two moves")
    } else if moved_target {
        Some("delayed trigger of an object after a move")
    } else if scope.scheduled.is_some() {
        Some("second linked payload")
    } else if scope.loop_player.is_some() {
        Some("delayed trigger for each player")
    } else if scope.resolution == Resolution::Other && !(scope.spell_mode || scope.triggered_mode) {
        Some("delayed trigger of a mode")
    } else if !matches!(
        boundary.step,
        ScheduleStep::End
            | ScheduleStep::Upkeep
            | ScheduleStep::EndOfCombat
            | ScheduleStep::CapturedPlayerNextTurnEnd
    ) {
        Some("delayed trigger of arrivals at this step")
    } else if scope.extent == Extent::Branch {
        Some("delayed trigger of arrivals in a branch")
    } else {
        None
    };
    if let Some(gap) = refusal {
        return Some(Err(lowering.refuse(
            "Program",
            body,
            NodeCapability::Engine(gap),
        )));
    }
    Some(schedule(lowering, scope, operation, body, boundary, held))
}

fn schedule(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    body: &ir::Program,
    boundary: ScheduleBoundaryKind,
    held: Held,
) -> Lowered<()> {
    let (set, region) = match held {
        Held::Arrivals(result) => arrivals(lowering, scope, operation, result)?,
        Held::Targets(slot) => {
            let group = scope.bindings.group(slot).ok_or_else(|| {
                lowering.refuse(
                    "Operation",
                    operation,
                    NodeCapability::Engine("delayed trigger of this target"),
                )
            })?;
            (group.objects, RegionKind::Battlefield)
        }
    };
    let invalid = |lowering: &mut Lowering, gap: &'static str| {
        lowering.refuse("Operation", operation, NodeCapability::Engine(gap))
    };
    let mut later = Scope {
        resolution: Resolution::Triggered,
        ..Scope::default()
    };
    let captured = later.emitter.parameter(ValueType::ObjectSet);
    later.emitter.begin_body();
    let zone = super::super::movement::resolve_region(&mut later, region, None);
    let present = later.emitter.register(ValueType::ObjectSet);
    later.emitter.require(Capability::CandidateSelection);
    later.emitter.push(Operation::Select {
        out: present,
        selector: SelectorKind::ObjectsInSetInRegion,
        inputs: vec![captured, zone],
        maximum: MAXIMUM_BOUNDED_ITEMS,
    });
    match held {
        Held::Arrivals(result) => {
            later
                .transitions_after
                .insert(result, (present, MAXIMUM_BOUNDED_ITEMS));
        }
        Held::Targets(slot) => {
            let maximum = scope.bindings.group(slot).map_or(1, |group| group.maximum);
            // The payload holds the objects and announces no target.
            later.bindings.bind_group(
                slot,
                TargetGroup {
                    targets: present,
                    objects: present,
                    maximum,
                    permanent: true,
                },
            );
        }
    }
    lowering.field("body", |lowering| {
        super::super::body::lower_program(lowering, &mut later, body)?;
        super::super::event_successor::check_order(lowering, &later, body)
    })?;
    let unbound = later.optional_resolution
        || later.payment.is_some()
        || later.object_choice.is_some()
        || later.number_choice.is_some()
        || later.choice.is_some()
        || later.vote.is_some()
        || later.scheduled.is_some()
        || !later.continuous_grants.is_empty()
        || !later.continuous.is_empty()
        || later.controller_sacrifice.is_some()
        || later.instruction_library.is_some()
        || later.mana_restriction.is_some()
        || later.cast_spell.is_some()
        || later.spell_payment.is_some()
        || later.resolution_keyword.is_some()
        || !later.keywords.is_empty()
        || !later.keyword_actions.is_empty();
    let tokens = std::mem::take(&mut later.tokens);
    let program = later.emitter.finish(ProgramKind::TriggerResolution);
    let asks = program
        .required_capabilities
        .contains(&Capability::PlayerDecision)
        || program
            .required_capabilities
            .contains(&Capability::CostPayment);
    let refusal = if unbound {
        Some("delayed trigger body with a whole-ability decision")
    } else if asks {
        Some("delayed trigger body with a decision or payment")
    } else if !vizier_content_magic::delayed_arrivals::payload(&program) {
        Some("delayed trigger of arrivals with this body")
    } else {
        None
    };
    if let Some(refusal) = refusal {
        return Err(lowering.refuse("Program", body, NodeCapability::Engine(refusal)));
    }
    lowering.field("body", |lowering| {
        super::super::frame::ordered(lowering, body, &program)
    })?;
    if !scope.emitter.capture_available(SCHEDULED_SET_CAPTURE) {
        return Err(invalid(lowering, "second delayed capture"));
    }
    scope.emitter.capture(CaptureSpec {
        tag: SCHEDULED_SET_CAPTURE,
        kind: CaptureKind::ChosenValue,
        value_type: ValueType::ObjectSet,
    });
    scope.emitter.push(Operation::Capture {
        capture_tag: SCHEDULED_SET_CAPTURE,
        value: set,
    });
    if let Some(player) = turn_player(operation) {
        if !scope
            .emitter
            .capture_available(SCHEDULED_TURN_PLAYER_CAPTURE)
        {
            return Err(invalid(lowering, "second delayed turn player"));
        }
        let player = super::super::players::lower_player(lowering, scope, player)?;
        // Preserve a target even when the target is the controller. A bare
        // controller parameter belongs to the resolving program alone.
        let target = scope.emitter.register(ValueType::Target);
        scope.emitter.push(Operation::AsTarget {
            out: target,
            input: player,
        });
        scope.emitter.capture(CaptureSpec {
            tag: SCHEDULED_TURN_PLAYER_CAPTURE,
            kind: CaptureKind::ChosenValue,
            value_type: ValueType::Target,
        });
        scope.emitter.push(Operation::Capture {
            capture_tag: SCHEDULED_TURN_PLAYER_CAPTURE,
            value: target,
        });
    }
    let condition = super::super::delayed_presence::attach(
        lowering,
        scope,
        |result| matches!(held, Held::Arrivals(held) if held == result),
    )?;
    let step = crate::TriggerStep::from(boundary.step);
    let mut scheduled = super::super::group::scheduled_part(step, program);
    if let super::super::frame::NodeAbility::Triggered(child) = &mut scheduled.ability {
        child.body.tokens = tokens;
        child.condition = condition;
    }
    scope.scheduled = Some(Box::new(scheduled));
    super::general::register(scope, boundary);
    Ok(())
}

/// The set that one earlier move reports, and the zone that it reached.
fn arrivals(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    result: u32,
) -> Lowered<(Register, RegionKind)> {
    // The note of the instruction states where it put the objects. A single
    // target that moved without a note went where its producer records.
    let region = super::super::receipt::destination(scope, result).or_else(|| {
        if scope.battlefield_transition_producers.contains_key(&result) {
            Some(RegionKind::Battlefield)
        } else {
            scope
                .transition_producers
                .contains(&result)
                .then_some(RegionKind::Exile)
        }
    });
    // Exile face down is no public zone, but the set names its new objects
    // there and the trigger takes all of them (rules 406.3 and 603.7c).
    let region = region.or_else(|| {
        scope
            .face_down_moves
            .contains_key(&result)
            .then_some(RegionKind::Exile)
    });
    let invalid = |lowering: &mut Lowering, gap: &'static str| {
        lowering.refuse("Operation", operation, NodeCapability::Engine(gap))
    };
    // A graveyard belongs to one player, and a view holds no card of a hand.
    let Some(region @ (RegionKind::Battlefield | RegionKind::Exile)) = region else {
        return Err(invalid(
            lowering,
            "delayed trigger of arrivals in this zone",
        ));
    };
    let moved = ir::ObjectSet::Transition {
        result: ir::ResultId(result),
        phase: ir::ObjectPhase::After,
    };
    let Objects::Set(set, _) = super::super::objects::lower_objects(lowering, scope, &moved)?
    else {
        return Err(invalid(lowering, "delayed trigger of one moved object"));
    };
    Ok((set, region))
}

#[test]
fn next_turn_player_requires_matching_target_and_step() {
    use serde_json::json;
    let target = json!({"kind":"Target","args":{"slot":0,"index":0}});
    let mut value = json!({
        "kind": "CreateDelayedTrigger",
        "args": {
            "body": {"instructions":[]},
            "start": {"PlayersNextTurn": target},
            "event": {"Turn": {
                "players": {"kind":"One","args":target},
                "point": "EndStepBegins"
            }},
            "expires": null,
            "intervening_if": null
        }
    });
    let recognizes = |input: &serde_json::Value| {
        let operation: ir::Operation = serde_json::from_value(input.clone()).unwrap();
        turn_player(&operation).is_some()
    };
    assert!(recognizes(&value));
    value["args"]["event"]["Turn"]["players"]["args"]["args"]["slot"] = 1.into();
    assert!(!recognizes(&value));
    value["args"]["event"]["Turn"]["players"]["args"] = target;
    value["args"]["event"]["Turn"]["point"] = "UpkeepBegins".into();
    assert!(!recognizes(&value));
}
