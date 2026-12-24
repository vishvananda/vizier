//! Damage attributed to the object an ability's source is attached to.
//!
//! The attachment is read at resolution and supplies an object reference,
//! including last-known information. It must be the damage capture, not the
//! Aura which owns the ability (rules 113.7a, 120.2b and 608.2h).

use oracle_ir_grammar::model::ir;
use vizier_rules::{
    Capability, CaptureKind, CaptureSpec, DAMAGE_SOURCE_CAPTURE, Operation, ProposalKind,
    QueryKind, ValueType,
};

use super::bindings::{DamageSource, Scope};
use super::context::{Lowered, Lowering, NodeCapability};
use super::{objects, operation, players, values};

/// Handle the attached-source form of `DealDamage`. `None` leaves other source
/// references with the operation owner. Once selected, unsupported operands
/// are refused rather than attributed to the ability's source.
pub(super) fn lower(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation_node: &ir::Operation,
) -> Option<Lowered<()>> {
    let ir::Operation::DealDamage {
        source: source @ ir::ObjectRef::AttachedToCurrentOrLastKnown(attachment),
        recipients,
        amount,
        rider,
        additional,
        preventable,
    } = operation_node
    else {
        return None;
    };
    Some((|| {
        if !matches!(attachment.as_ref(), ir::ObjectRef::Source) {
            return Err(lowering.refuse("ObjectRef", source, NodeCapability::Slot("attachment")));
        }
        if rider.is_some() || !additional.is_empty() || !preventable {
            return Err(lowering.refuse(
                "Operation",
                operation_node,
                NodeCapability::Slot("attached damage modifiers"),
            ));
        }
        if scope.source_entry
            && let Some(aura) = scope.bindings.bound_source_object()
            && scope.final_step
            && scope.extent == super::bindings::Extent::Step
            && matches!(
                recipients,
                ir::Recipients::Players(ir::PlayerSet::One(ir::PlayerRef::AbilityController))
            )
            && matches!(amount, ir::Expr::ObjectProperty { object, property: ir::Property::Power, information: ir::Information::CurrentOrLastKnown } if matches!(object,ir::ObjectRef::AttachedToCurrentOrLastKnown(host) if matches!(host.as_ref(),ir::ObjectRef::Source)))
        {
            if !scope.emitter.entry_host_damage(aura) {
                return Err(lowering.refuse(
                    "Operation",
                    operation_node,
                    NodeCapability::Slot("entry attachment damage program"),
                ));
            }
            scope.uses_attached_object = true;
            return Ok(());
        }
        // The entry trigger's host must be bound at the event, including if
        // it subsequently leaves. The generic source parameter is the Aura.
        if scope.source_entry || scope.attachment_source_entry {
            return Err(lowering.refuse(
                "ObjectRef",
                source,
                NodeCapability::Engine("record of the attachment as the source entered"),
            ));
        }
        let aura = scope.source_object().ok_or_else(|| {
            lowering.refuse(
                "ObjectRef",
                source,
                NodeCapability::Engine("the source as an object in this frame"),
            )
        })?;
        if scope.damage_source == DamageSource::Implicit {
            scope.emitter.push_prelude(Operation::Capture {
                capture_tag: DAMAGE_SOURCE_CAPTURE,
                value: aura,
            });
        }
        scope.emitter.require(Capability::StateQuery);
        let host = scope.emitter.register(ValueType::Object);
        scope.emitter.push(Operation::Query {
            out: host,
            kind: QueryKind::AttachedObject,
            inputs: vec![aura],
        });
        scope.emitter.capture(CaptureSpec {
            tag: DAMAGE_SOURCE_CAPTURE,
            kind: CaptureKind::SourceAtCreation,
            value_type: ValueType::Object,
        });
        scope.emitter.push(Operation::Capture {
            capture_tag: DAMAGE_SOURCE_CAPTURE,
            value: host,
        });
        scope.damage_source = DamageSource::Explicit;

        if let ir::Recipients::Players(ir::PlayerSet::One(player)) = recipients {
            let recipient = lowering.field("recipients", |lowering| {
                players::lower_player(lowering, scope, player)
            })?;
            let amount = lowering.field("amount", |lowering| {
                values::nonnegative(lowering, scope, amount)
            })?;
            operation::propose(
                scope,
                ProposalKind::Damage,
                Capability::DamageProposal,
                &[recipient, amount],
            );
            return Ok(());
        }
        objects::each_recipient(
            lowering,
            scope,
            recipients,
            |lowering, scope| {
                lowering.field("amount", |lowering| {
                    values::nonnegative(lowering, scope, amount)
                })
            },
            |scope, recipient, amount| {
                operation::propose(
                    scope,
                    ProposalKind::Damage,
                    Capability::DamageProposal,
                    &[recipient, amount],
                );
            },
        )
    })())
}

#[cfg(test)]
#[path = "attached_damage_tests.rs"]
mod tests;
