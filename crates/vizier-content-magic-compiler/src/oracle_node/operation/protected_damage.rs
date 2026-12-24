//! Bind a source's damage restriction to its later damage operation.
use super::{
    ActionKind, Damage, DamageSource, Lowered, Lowering, NodeCapability, Scope, ValueType, apply,
    ir, values,
};
pub(super) fn bind(
    scope: &mut Scope,
    subject: &ir::EffectSubject,
    effects: &[ir::Operand],
    until: Option<&ir::Duration>,
) -> bool {
    if let [
        ir::Operand::Term {
            family,
            form,
            operands,
        },
    ] = effects
        && family == "SpellEffect"
        && form == "DamageToPermanentsCantBePreventedOrRedirected"
        && matches!(
            operands.as_slice(),
            [ir::Operand::Objects(ir::ObjectSet::Zone {
                scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
                kind: ir::ObjectKind::Permanent,
                filter: ir::ObjectFilter::CardType(
                    oracle_ir_grammar::model::mtg_types::CardType::Creature
                ),
            })]
        )
        && matches!(
            subject,
            ir::EffectSubject::Objects(ir::ObjectSet::One(ir::ObjectRef::Source))
        )
        && until.is_none()
        && scope.resolution == super::super::bindings::Resolution::Spell
        && !scope.creature_damage_protection
    {
        scope.creature_damage_protection = true;
        return true;
    }
    false
}
pub(super) fn consume(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    damage: &Damage<'_>,
) -> Lowered<()> {
    let Damage {
        source,
        recipients,
        amount,
        preventable,
        rider,
        additional,
    } = *damage;
    let ir::Recipients::Targets(slot) = recipients else {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Slot("protected damage recipient"),
        ));
    };
    let target = scope
        .bindings
        .sole_target(slot.0)
        .filter(|binding| binding.register.value_type == ValueType::Target)
        .ok_or_else(|| {
            lowering.refuse(
                "Operation",
                operation,
                NodeCapability::Binding("protected damage target"),
            )
        })?;
    if !matches!(source, ir::ObjectRef::Source)
        || !matches!(amount, ir::Expr::AnnouncedX)
        || !preventable
        || rider.is_some()
        || !additional.is_empty()
        || scope.damage_source != DamageSource::default()
        || !scope.final_step
    {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Slot("protected damage operands"),
        ));
    }
    let amount = values::nonnegative(lowering, scope, amount)?;
    apply(
        scope,
        ActionKind::DealTargetDamageUnpreventableIfCreature,
        vec![target.register, amount],
        1,
    );
    Ok(())
}
