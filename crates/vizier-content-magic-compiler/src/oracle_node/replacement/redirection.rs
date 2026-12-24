//! The created replacements that redirect damage to another recipient
//! (rule 614.9).

use oracle_ir_grammar::model::ir;
use vizier_rules::{
    ActionKind, Capability, CaptureKind, CaptureSpec, DurationKind, Operation, ValueType,
};

use super::super::bindings::Scope;
use super::unblocked_creatures;

/// The replacement contract offers its controller the choice separately for
/// each creature damage event; the choice is not made at spell resolution.
pub(super) fn creature_redirection(
    scope: &mut Scope,
    damage: &ir::DamageEvent,
    limit: &ir::ReplacementLimit,
    duration: &ir::Duration,
    body: &ir::Program,
) -> bool {
    if !scope.emitter.body_is_empty()
        || !scope.emitter.has_no_captures()
        || scope.created_replacement_frame.is_none()
        || !scope.final_step
        || scope.extent != super::super::bindings::Extent::Whole
        || scope.bindings.announces()
        || !super::covers_each_damage(&damage.grouping)
        || !matches!(damage.subject, ir::DamageSubject::Recipient)
        || !matches!(damage.kind, ir::DamageKind::Any)
        || !matches!(damage.source_kind, ir::ObjectKind::Any)
        || !matches!(damage.sources, ir::ObjectFilter::Any)
        || !matches!(
            damage.recipients,
            ir::DamageRecipients::Objects(ir::ObjectFilter::CardType(
                oracle_ir_grammar::model::mtg_types::CardType::Creature
            ))
        )
        || !matches!(limit, ir::ReplacementLimit::UntilExpired)
        || !matches!(duration, ir::Duration::EndOfTurn)
        || !matches!(body.instructions.as_slice(), [ir::Instruction::Optional {
            decider: ir::PlayerRef::AbilityController, body,
        }] if matches!(body.instructions.as_slice(), [ir::Instruction::Effect {
            operation: ir::Operation::ModifyEvent { change: ir::EventChange::RedirectDamage {
                amount: ir::DamageRedirectAmount::All,
                recipients: ir::Recipients::Players(ir::PlayerSet::One(ir::PlayerRef::AbilityController)),
            } }, ..
        }]))
    {
        return false;
    }
    let _player = scope.controller();
    let ability = scope.ability();
    // This discriminator is part of the existing created-replacement program
    // contract consumed by decode_created_replacement.
    scope.emitter.constant(18);
    let duration = scope.emitter.register(ValueType::Duration);
    scope.emitter.push(Operation::ConstDuration {
        out: duration,
        value: DurationKind::UntilEndOfTurn,
    });
    scope
        .emitter
        .require(Capability::CoreAction(ActionKind::CreateReplacementEffect));
    scope.emitter.push(Operation::ApplyAction {
        kind: ActionKind::CreateReplacementEffect,
        inputs: vec![ability, duration],
        continuation_slot: None,
        item_bound: 1,
    });
    true
}

/// The existing created-replacement contracts retain either the locked dealer
/// or the unblocked combat dealer predicate, and redirect to the source.
pub(super) fn source_redirection(
    scope: &mut Scope,
    damage: &ir::DamageEvent,
    limit: &ir::ReplacementLimit,
    duration: &ir::Duration,
    body: &ir::Program,
) -> bool {
    if !scope.emitter.body_is_empty()
        || !scope.emitter.has_no_captures()
        || scope.created_replacement_frame != Some(true)
        || !scope.final_step
        || scope.extent != super::super::bindings::Extent::Whole
        || !super::covers_each_damage(&damage.grouping)
        || !matches!(damage.subject, ir::DamageSubject::Recipient)
        || !matches!(damage.source_kind, ir::ObjectKind::Permanent)
        || !matches!(
            damage.recipients,
            ir::DamageRecipients::Players(ir::PlayerSet::One(ir::PlayerRef::AbilityController))
        )
        || !matches!(limit, ir::ReplacementLimit::UntilExpired)
        || !matches!(duration, ir::Duration::EndOfTurn)
        || !matches!(
            body.instructions.as_slice(),
            [ir::Instruction::Effect {
                operation: ir::Operation::ModifyEvent {
                    change: ir::EventChange::RedirectDamage {
                        amount: ir::DamageRedirectAmount::All,
                        recipients: ir::Recipients::Objects(ir::ObjectSet::One(
                            ir::ObjectRef::Source
                        )),
                    }
                },
                ..
            }]
        )
    {
        return false;
    }
    let target = if matches!(damage.kind, ir::DamageKind::Any)
        && let ir::ObjectFilter::SameObject(ir::ObjectRef::Target { slot, index: 0 }) =
            &damage.sources
        && slot.0 == 0
        && scope.bindings.single_permanent_target()
    {
        scope.bindings.target(0, 0).map(|binding| binding.register)
    } else if matches!(damage.kind, ir::DamageKind::Combat)
        && !scope.bindings.announces()
        && unblocked_creatures(&damage.sources)
    {
        None
    } else {
        return false;
    };
    if let Some(target) = target {
        if target.value_type != ValueType::Target {
            return false;
        }
        let tag = vizier_content_magic::TARGET_DAMAGE_REDIRECTION_CAPTURE;
        scope.emitter.capture(CaptureSpec {
            tag,
            kind: CaptureKind::LockedTarget,
            value_type: ValueType::Target,
        });
        scope.emitter.push(Operation::Capture {
            capture_tag: tag,
            value: target,
        });
    }
    let ability = scope.ability();
    let duration = scope.emitter.register(ValueType::Duration);
    scope.emitter.push(Operation::ConstDuration {
        out: duration,
        value: DurationKind::UntilEndOfTurn,
    });
    scope
        .emitter
        .require(Capability::CoreAction(ActionKind::CreateReplacementEffect));
    scope.emitter.push(Operation::ApplyAction {
        kind: ActionKind::CreateReplacementEffect,
        inputs: vec![ability, duration],
        continuation_slot: None,
        item_bound: 1,
    });
    true
}

/// The existing action captures the attached object at resolution, the one
/// announced destination, and exactly one damage through end of turn.
pub(super) fn attached_redirection(
    scope: &mut Scope,
    damage: &ir::DamageEvent,
    limit: &ir::ReplacementLimit,
    duration: &ir::Duration,
    body: &ir::Program,
) -> bool {
    if !super::covers_each_damage(&damage.grouping)
        || !matches!(damage.subject, ir::DamageSubject::Recipient)
        || !matches!(damage.kind, ir::DamageKind::Any)
        || !matches!(damage.source_kind, ir::ObjectKind::Any)
        || !matches!(damage.sources, ir::ObjectFilter::Any)
        || !matches!(&damage.recipients, ir::DamageRecipients::Objects(ir::ObjectFilter::SameObject(ir::ObjectRef::AttachedToCurrentOrLastKnown(object))) if matches!(object.as_ref(), ir::ObjectRef::Source))
        || !matches!(
            limit,
            ir::ReplacementLimit::TotalDamage(ir::Expr::Constant(1))
        )
        || !matches!(duration, ir::Duration::EndOfTurn)
        || !scope.emitter.body_is_empty()
        || !scope.final_step
        || scope.extent != super::super::bindings::Extent::Whole
    {
        return false;
    }
    let [
        ir::Instruction::Effect {
            operation:
                ir::Operation::ModifyEvent {
                    change:
                        ir::EventChange::RedirectDamage {
                            amount: ir::DamageRedirectAmount::All,
                            recipients: ir::Recipients::Targets(slot),
                        },
                },
            ..
        },
    ] = body.instructions.as_slice()
    else {
        return false;
    };
    let Some(target) = scope.bindings.sole_target(slot.0) else {
        return false;
    };
    if target.register.value_type != ValueType::Target {
        return false;
    }
    scope.uses_attached_object = true;
    scope.emitter.require(Capability::CoreAction(
        ActionKind::RedirectAttachedDamageToTarget,
    ));
    scope.emitter.push(Operation::ApplyAction {
        kind: ActionKind::RedirectAttachedDamageToTarget,
        inputs: vec![target.register],
        continuation_slot: None,
        item_bound: 1,
    });
    true
}
