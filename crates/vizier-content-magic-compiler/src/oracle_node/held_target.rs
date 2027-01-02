//! A permanent that the creator of a created triggered ability targets and
//! its body names, as "that creature" does in "At the beginning of the next
//! end step, target land deals 3 damage to that creature". The created
//! ability does not announce that target again. Its creator keeps the object
//! and the engine gives it to the body when it triggers. A new object is not
//! that permanent (rules 400.7, 603.7c and 608.2h).
//!
//! Work: one walk of the created body.
#![forbid(clippy::wildcard_enum_match_arm)]

use std::collections::BTreeSet;

use oracle_ir_grammar::model::ir;
use oracle_ir_grammar::model::visit::{Visitor, Walk};
use vizier_rules::{CaptureKind, CaptureSpec, Operation, Register, ValueType};

use super::bindings::Scope;
use super::context::{Lowered, Lowering, NodeCapability};
use super::delayed::created_trigger::Watched;
use super::frame::NodeTriggered;

/// The one target of the creator that the created body names.
#[derive(Clone, Copy)]
pub(super) struct Held {
    /// The slot and index by which the body names it.
    pub(super) named: (u16, u16),
    /// The watcher observes one object. No observer of such a watcher of an
    /// attack hands the kept permanent to its body.
    watches_object: bool,
    /// The register of the creator that holds it.
    register: Register,
}

#[derive(Default)]
struct Targets(BTreeSet<(u16, u16)>);

impl Visitor for Targets {
    fn object_ref(&mut self, object: &ir::ObjectRef) -> bool {
        if let ir::ObjectRef::Target { slot, index } = object {
            self.0.insert((slot.0, *index));
        }
        true
    }
}

/// The permanent to keep for `created`, when its body names exactly one
/// target that it does not announce. A watcher of one object records that
/// object, so the kept one must be the same.
pub(super) fn of_creator(
    scope: &Scope,
    created: &ir::Ability,
    watched: Option<Watched>,
    kept_number: Option<super::kept_number::Kept>,
) -> Option<Held> {
    let ir::Ability::Triggered {
        announcement, body, ..
    } = created
    else {
        return None;
    };
    if kept_number.is_some() {
        return None;
    }
    let mut targets = Targets::default();
    body.walk(&mut targets);
    let mut outer = targets.0.into_iter().filter(|(slot, _)| {
        announcement
            .targets
            .iter()
            .all(|declared| declared.slot.0 != *slot)
    });
    let named = outer.next()?;
    let same = match watched {
        None => true,
        Some(Watched::Target(slot, index)) => (slot, index) == named,
        Some(Watched::Source) => false,
    };
    if outer.next().is_some() || !same {
        return None;
    }
    let target = scope
        .bindings
        .target(named.0, named.1)
        .filter(|target| target.permanent)?;
    Some(Held {
        named,
        watches_object: watched.is_some(),
        register: target.register,
    })
}

/// Keep the permanent with the registration, once the created ability is
/// lowered and reads it. Only the observers of steps and of whole
/// declarations of attackers hand it to the body.
pub(super) fn capture(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    watcher: &NodeTriggered,
    held: Held,
) -> Lowered<()> {
    let event = watcher.trigger.spec.event;
    let observed = event == crate::TriggerEventKind::StepOrPhase
        || event == crate::TriggerEventKind::AttackersDeclared && !held.watches_object;
    let tag = vizier_rules::SCHEDULED_REFERENCE_CAPTURE;
    if !observed || !scope.emitter.capture_available(tag) {
        let gap = NodeCapability::Engine("created trigger of a kept target beside this event");
        return Err(lowering.refuse("Operation", operation, gap));
    }
    scope.emitter.capture(CaptureSpec {
        tag,
        kind: CaptureKind::LockedTarget,
        value_type: ValueType::Target,
    });
    scope.emitter.push(Operation::Capture {
        capture_tag: tag,
        value: held.register,
    });
    Ok(())
}

/// The parameter for the kept permanent, in the body of the created ability.
pub(super) fn object(
    lowering: &Lowering,
    scope: &mut Scope,
    slot: u16,
    index: u16,
) -> Option<Register> {
    if lowering.held_target != Some((slot, index)) {
        return None;
    }
    Some(
        *scope
            .held_object
            .get_or_insert_with(|| scope.emitter.parameter(ValueType::Object)),
    )
}
