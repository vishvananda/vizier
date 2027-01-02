//! Owner of `ir::Change::CopyOf` in a resolving continuous effect (CR 611.2c,
//! 613.2a, 707.2).
//!
//! One `BecomeCopy` action takes the affected permanents, the copied object,
//! the duration and the copiable exceptions. The engine reads the copied
//! values once, as the effect starts. The exceptions of 707.9 are the typed
//! changes that token copies and entry copies already use.

use oracle_ir_grammar::model::ir;
use vizier_rules::{ActionKind, DurationKind, Operation, Register, ValueType};

use super::super::bindings::{Resolution, Scope};
use super::super::context::{Lowered, Lowering, NodeCapability};
use super::super::objects::{self, Objects};
use super::super::{attachment, choose, emit, operation, players, tokens};
use super::{Effect, lower_duration};

/// Whether this owner lowers the effect: one of its changes is a copy.
pub(super) fn is_copy(changes: &[ir::Change]) -> bool {
    changes
        .iter()
        .any(|change| matches!(change, ir::Change::CopyOf { .. }))
}

pub(super) fn create(
    lowering: &mut Lowering,
    scope: &mut Scope,
    node: &ir::Operation,
    effect: &Effect<'_>,
) -> Lowered<()> {
    // A copy and a change in a later layer are two contributions. This owner
    // lowers one.
    let [ir::Change::CopyOf { object, exceptions }] = effect.changes else {
        return Err(lowering.refuse(
            "Operation",
            node,
            NodeCapability::Engine("copy beside another change"),
        ));
    };
    if !matches!(effect.source, ir::ObjectRef::Source)
        || !matches!(effect.evaluation, ir::EffectEvaluation::Snapshot)
    {
        return Err(lowering.refuse(
            "Operation",
            node,
            NodeCapability::Engine("copy by another object than the source, or one that changes"),
        ));
    }
    let ir::EffectSubjects::Objects(affected) = effect.affected else {
        return Err(lowering.refuse(
            "Operation",
            node,
            NodeCapability::Engine("copy recipients that are no set of objects"),
        ));
    };
    let duration = duration(lowering, effect.duration)?;
    let (affected, maximum) = affected_set(lowering, scope, affected)?;
    let copied = lowering.field("object", |lowering| copied_set(lowering, scope, object))?;

    // 707.9a. "This ability" is the ability that resolves. A scheduled,
    // created or reflexive body resolves as a different ability.
    let retain = exceptions
        .iter()
        .any(|exception| matches!(exception, ir::CopyException::AddCurrentAbility));
    let resolves_as_printed = !lowering.created_ability
        && scope.owns_program
        && matches!(
            scope.resolution,
            Resolution::Activated | Resolution::Triggered
        );
    if retain && !resolves_as_printed {
        return Err(lowering.refuse(
            "CopyException",
            &ir::CopyException::AddCurrentAbility,
            NodeCapability::Binding("current ability"),
        ));
    }
    let listed = exceptions
        .iter()
        .filter(|exception| !matches!(exception, ir::CopyException::AddCurrentAbility))
        .cloned()
        .collect::<Vec<_>>();
    let definition = if listed.is_empty() {
        None
    } else {
        Some(lowering.field("exceptions", |lowering| {
            tokens::copy::exception_definition(lowering, "Operation", node, &listed)
        })?)
    };

    let length = scope.emitter.register(ValueType::Duration);
    scope.emitter.push(Operation::ConstDuration {
        out: length,
        value: duration,
    });
    let retains = scope.emitter.register(ValueType::Bool);
    scope.emitter.push(Operation::ConstBool {
        out: retains,
        value: retain,
    });
    let mut inputs = vec![affected, copied, length, retains];
    if let Some(definition) = definition {
        inputs.push(scope.emitter.parameter(ValueType::Definition));
        scope.tokens.push(definition);
    }
    operation::apply(scope, ActionKind::BecomeCopy, inputs, maximum);
    Ok(())
}

/// A copy effect lasts for the game or ends at a turn boundary. An interval
/// that a condition ends does not remove its copy layer yet.
fn duration(lowering: &mut Lowering, printed: &ir::Duration) -> Lowered<DurationKind> {
    let duration = lowering.field("duration", |lowering| {
        lower_duration(lowering, printed, None)
    })?;
    match &duration {
        DurationKind::Permanent
        | DurationKind::UntilEndOfTurn
        | DurationKind::UntilEndOfCombat
        | DurationKind::UntilNextTurn { .. }
        | DurationKind::UntilNextStep { .. } => Ok(duration),
        DurationKind::WhileSource
        | DurationKind::WhileSourceRemainsTapped
        | DurationKind::WhileConditions(_)
        | DurationKind::DuringNextTurn { .. }
        | DurationKind::UntilOccurrence(_) => Err(lowering.refuse(
            "Duration",
            printed,
            NodeCapability::Engine("conditional copy duration"),
        )),
    }
}

/// The permanents that become copies, fixed as the effect starts (611.2c),
/// with the most members that the set can hold.
fn affected_set(
    lowering: &mut Lowering,
    scope: &mut Scope,
    affected: &ir::ObjectSet,
) -> Lowered<(Register, u16)> {
    let objects = lowering.field("affected", |lowering| {
        objects::lower_objects(lowering, scope, affected)
    })?;
    match objects {
        Objects::Set(set, maximum) => Ok((set, maximum)),
        Objects::One(object) => {
            let Some(set) = objects::singleton(scope, object) else {
                return Err(lowering.refuse(
                    "ObjectSet",
                    affected,
                    NodeCapability::Engine("copy recipients that are no set of objects"),
                ));
            };
            Ok((set, 1))
        }
    }
}

/// The copied object as a set of at most one. An absent "up to one" target
/// gives an empty set, and then nothing happens.
fn copied_set(
    lowering: &mut Lowering,
    scope: &mut Scope,
    object: &ir::ObjectRef,
) -> Lowered<Register> {
    let refuse =
        |lowering: &mut Lowering, capability| lowering.refuse("ObjectRef", object, capability);
    let unsupported = NodeCapability::Engine("copy of an object that this reference does not give");
    // "The exiled card" of a linked ability. When the record holds several,
    // the controller copies one of them (rule 607.3).
    if let ir::ObjectRef::Query { objects, index: 0 } = object
        && let Some(members) = super::super::exile_record::read(lowering, scope, objects)
    {
        let members = members?;
        if !scope
            .emitter
            .capture_available(vizier_rules::SELECTED_OBJECTS_CAPTURE)
        {
            return Err(refuse(
                lowering,
                NodeCapability::Engine("second object choice in one resolution"),
            ));
        }
        let controller = ir::PlayerSet::One(ir::PlayerRef::AbilityController);
        let chooser = players::lower_single_player(lowering, scope, &controller)?;
        return Ok(choose::select(scope, chooser, members, 1, true));
    }
    let found = if objects::is_source(scope, object) {
        let Some(source) = scope.bindings.source_characteristics(&mut scope.emitter) else {
            return Err(refuse(
                lowering,
                NodeCapability::Engine("the source as an object in this frame"),
            ));
        };
        if scope.bindings.source_departed()
            && scope.emitter.capture_available(emit::EXPLICIT_SOURCE.tag)
        {
            scope.emitter.capture_source(source);
        }
        source
    } else if let Some(paid) = super::super::payment_input::object(scope, object) {
        // The object that a cost took is read as it last existed (rule
        // 608.2h). It is no target, so nothing tests it again.
        paid
    } else if let ir::ObjectRef::Target { slot, .. } = object {
        if let Some(group) = scope.bindings.group(slot.0) {
            if group.maximum != 1 {
                return Err(refuse(lowering, unsupported));
            }
            return Ok(group.objects);
        }
        objects::lower_object(lowering, scope, object)?
    } else if matches!(object, ir::ObjectRef::EventSubject) {
        let Some(subject) = super::super::object_refs::event_object(scope, object) else {
            return Err(refuse(
                lowering,
                NodeCapability::Engine("no record of the event's object in this frame"),
            ));
        };
        subject
    } else if let ir::ObjectRef::AttachedTo(attached)
    | ir::ObjectRef::AttachedToCurrentOrLastKnown(attached) = object
    {
        attachment::attached_host_object(lowering, scope, object, attached)?
    } else if let ir::ObjectRef::Result {
        result,
        index: 0,
        phase: ir::ObjectPhase::After,
    } = object
    {
        return match produced_object(scope, result.0)
            .or_else(|| super::super::result_objects::one(scope, object))
        {
            Some(set) => Ok(set),
            None => Err(refuse(
                lowering,
                NodeCapability::Engine("no record of the object that an earlier step acted on"),
            )),
        };
    } else {
        // Its owner names what a frame lacks for another reference.
        objects::lower_object(lowering, scope, object)?
    };
    objects::singleton(scope, found).ok_or_else(|| refuse(lowering, unsupported))
}

/// The one object that an earlier choice or move of this program produced.
fn produced_object(scope: &mut Scope, result: u32) -> Option<Register> {
    if let Some((chosen, 1)) = scope.selections.get(&result).copied() {
        return Some(chosen);
    }
    if !scope.transition_producers.contains(&result)
        || scope.transitions_after.contains_key(&result)
    {
        return None;
    }
    // A move of one object puts at most one new object into its new zone.
    let arrived = scope.emitter.bind_move_arrivals(result)?;
    scope.transitions_after.insert(result, (arrived, 1));
    Some(arrived)
}
