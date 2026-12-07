//! An attached-object destruction mode paired with a one-use destruction replacement.

use oracle_ir_grammar::model::ir;

use super::super::{first_target, single_operation, single_target, target_domain, target_move};
use crate::TargetSpecPredicate;
use ir::{
    EventZone::Battlefield, Instruction::Effect, ObjectFilter as Filter, ObjectKind, ObjectRef,
    ObjectSet, Operation, TargetSlot,
};

pub(super) fn target_pair(
    options: &[ir::Mode],
) -> Option<(TargetSpecPredicate, TargetSpecPredicate)> {
    let [destroy, replace] = options else {
        return None;
    };
    Some((destroy_attached(destroy)?, replace_destruction(replace)?))
}

fn destroy_attached(mode: &ir::Mode) -> Option<TargetSpecPredicate> {
    let target = single_target(&mode.announcement)?;
    if !target_domain(target, &ObjectKind::Permanent, Battlefield) {
        return None;
    }
    let Operation::Destroy {
        objects,
        regeneration: true,
    } = single_operation(&mode.body)?
    else {
        return None;
    };
    if !first_target(objects) {
        return None;
    }
    let Filter::AllOf(filters) = &target.filter else {
        return None;
    };
    let [Filter::Subtype(subtype), Filter::AttachedTo(hosts)] = filters.as_slice() else {
        return None;
    };
    let Filter::InSet(hosts) = hosts.as_ref() else {
        return None;
    };
    let ObjectSet::Zone {
        scope: ir::ZoneScope::Shared(Battlefield),
        kind: ObjectKind::Permanent,
        filter,
    } = hosts.as_ref()
    else {
        return None;
    };
    let subtype = target_move::permanent_subtype_label(subtype)?.to_owned();
    let attached_to = target_move::type_filter(filter)?;
    Some(TargetSpecPredicate::PermanentAttachedToTypes {
        required_subtypes: vec![subtype],
        attached_to_types: vec![attached_to],
    })
}

fn replace_destruction(mode: &ir::Mode) -> Option<TargetSpecPredicate> {
    let target = single_target(&mode.announcement)?;
    if !target_domain(target, &ObjectKind::Permanent, Battlefield) {
        return None;
    }
    let Operation::CreateReplacement {
        event:
            ir::ReplacementEvent::Object {
                event: ir::ReplacedObjectEvent::Destroyed,
                objects:
                    Filter::SameObject(ObjectRef::Target {
                        slot: TargetSlot(0),
                        index: 0,
                    }),
            },
        duration: ir::Duration::EndOfTurn,
        limit: ir::ReplacementLimit::NextOccurrence,
        body,
    } = single_operation(&mode.body)?
    else {
        return None;
    };
    let [
        Effect {
            operation:
                Operation::ModifyEvent {
                    change: ir::EventChange::Cancel,
                },
            ..
        },
        Effect {
            operation:
                Operation::Keyword {
                    actor: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                    action:
                        ir::KeywordAction::RemoveAllDamage {
                            object: ObjectRef::EventSubject,
                        },
                },
            ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    Some(TargetSpecPredicate::PermanentTypes(vec![
        target_move::type_filter(&target.filter)?,
    ]))
}
