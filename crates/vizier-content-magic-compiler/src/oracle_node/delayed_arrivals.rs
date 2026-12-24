//! A delayed trigger over the cards that an earlier move of its creator put
//! into exile or onto the battlefield, such as "return those cards at the
//! beginning of the next end step" (rules 603.7 and 603.7c).
//!
//! The creator captures the set that the move reports. The body is lowered by
//! the ordinary operation owners, with that set as the result of the move; a
//! card that left its zone before the trigger resolves is dropped first (rule
//! 400.7). Work: one walk of the body and of its program.
#![forbid(clippy::wildcard_enum_match_arm)]

use std::collections::BTreeSet;

use oracle_ir_grammar::model::ir;
use oracle_ir_grammar::model::visit::{Visitor, Walk};
use vizier_rules::{
    Capability, CaptureKind, CaptureSpec, MAXIMUM_BOUNDED_ITEMS, Operation, ProgramKind,
    RegionKind, SCHEDULED_SET_CAPTURE, ScheduleBoundaryKind, ScheduleStep, SelectorKind, ValueType,
};

use super::super::bindings::{Extent, Resolution, Scope};
use super::super::context::{Lowered, Lowering, NodeCapability};
use super::super::objects::Objects;

/// The results whose objects a body names as a set.
#[derive(Default)]
struct Moved(BTreeSet<u32>);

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
        true
    }
}

/// `None` when the body does not read the set of one move of its creator.
pub(super) fn register(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    body: &ir::Program,
    boundary: ScheduleBoundaryKind,
) -> Option<Lowered<()>> {
    let mut moved = Moved::default();
    body.walk(&mut moved);
    moved.0.retain(|result| {
        scope.receipts.contains_key(result)
            || scope.transition_producers.contains(result)
            || scope.transitions_after.contains_key(result)
            || scope.battlefield_transition_producers.contains_key(result)
            || scope.batch_moves.contains_key(result)
    });
    let result = moved.0.pop_first()?;
    let refusal = if !moved.0.is_empty() {
        Some("delayed trigger of the cards of two moves")
    } else if scope.scheduled.is_some() {
        Some("second linked payload")
    } else if scope.loop_player.is_some() {
        Some("delayed trigger for each player")
    } else if scope.resolution == Resolution::Other && !(scope.spell_mode || scope.triggered_mode) {
        Some("delayed trigger of a mode")
    } else if !matches!(boundary.step, ScheduleStep::End | ScheduleStep::Upkeep) {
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
    Some(schedule(lowering, scope, operation, body, boundary, result))
}

fn schedule(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    body: &ir::Program,
    boundary: ScheduleBoundaryKind,
    result: u32,
) -> Lowered<()> {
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
    later
        .transitions_after
        .insert(result, (present, MAXIMUM_BOUNDED_ITEMS));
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
    let step = crate::TriggerStep::from(boundary.step);
    let mut scheduled = super::super::group::scheduled_part(step, program);
    if let super::super::frame::NodeAbility::Triggered(child) = &mut scheduled.ability {
        child.body.tokens = tokens;
    }
    scope.scheduled = Some(Box::new(scheduled));
    super::general::register(scope, boundary);
    Ok(())
}
