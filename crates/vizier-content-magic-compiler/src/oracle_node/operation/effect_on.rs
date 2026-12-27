//! Effects that a resolution puts on an object or a player outside the
//! continuous effect owner. The only form that the engine holds here taps a
//! permanent as it phases in. Every other family names the part it needs.
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;

use super::{
    ActionKind, Lowered, Lowering, NodeCapability, Operation, Scope, ValueType, apply, objects,
    protected_damage,
};

pub(super) fn effect_on(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    subject: &ir::EffectSubject,
    effects: &[ir::Operand],
    until: Option<&ir::Duration>,
) -> Lowered<()> {
    if protected_damage::bind(scope, subject, effects, until) {
        return Ok(());
    }
    if let Some(lowered) = crate::oracle_node::next_spell::effect_on(
        lowering, scope, operation, subject, effects, until,
    ) {
        return lowered;
    }
    if let Some(lowered) = crate::oracle_node::spell_rule_effect::each_spell(
        lowering, scope, operation, subject, effects, until,
    ) {
        return lowered;
    }
    if until.is_none()
        && let Some(lowered) =
            crate::oracle_node::spell_terms::effect_on(lowering, scope, operation, subject, effects)
    {
        return lowered;
    }
    if until.is_none()
        && let Some(lowered) = crate::oracle_node::resolves_instead::effect_on(
            lowering, scope, operation, subject, effects,
        )
    {
        return lowered;
    }
    if until.is_none()
        && let Some(lowered) =
            crate::oracle_node::perpetual::primitive(lowering, scope, subject, effects)
    {
        return lowered;
    }
    if let Some(lowered) = crate::oracle_node::exiled_card::effect_on(
        lowering, scope, operation, subject, effects, until,
    ) {
        return lowered;
    }
    let tap_on_return = matches!(effects, [ir::Operand::Vocabulary { family, form }]
        if family == "PhasedOutEffect" && form == "TapAsPhasesIn");
    if !tap_on_return {
        let missing = lowering.field("effects", |_| missing_part(effects));
        return Err(gap(lowering, operation, missing));
    }
    if !matches!(
        until,
        Some(ir::Duration::WhileOnBattlefield(ir::ObjectRef::Source))
    ) {
        return Err(gap(lowering, operation, "another phasing duration"));
    }
    if !matches!(
        scope.resolution,
        super::super::bindings::Resolution::Activated
            | super::super::bindings::Resolution::Triggered
    ) {
        return Err(gap(
            lowering,
            operation,
            "phasing without a permanent source",
        ));
    }
    let announced = if let ir::EffectSubject::Objects(ir::ObjectSet::One(
        object @ ir::ObjectRef::Target { slot, index: 0 },
    )) = subject
        && scope
            .bindings
            .sole_target(slot.0)
            .is_some_and(|binding| binding.permanent)
    {
        Some(object)
    } else {
        None
    };
    let Some(object) = announced else {
        return Err(gap(lowering, operation, "phasing other than one target"));
    };
    let target = objects::lower_object(lowering, scope, object)?;
    let tapped = scope.emitter.register(ValueType::Bool);
    scope.emitter.push(Operation::ConstBool {
        out: tapped,
        value: tap_on_return,
    });
    apply(
        scope,
        ActionKind::PhaseOutUntilSourceLeaves,
        vec![target, tapped],
        1,
    );
    Ok(())
}

fn gap(
    lowering: &mut Lowering,
    operation: &ir::Operation,
    missing: &'static str,
) -> crate::oracle_node::context::Refused {
    lowering.refuse("Operation", operation, NodeCapability::Engine(missing))
}

/// The engine part that the first effect needs. Its family is a name in the
/// primitive registry, not an enum.
fn missing_part(effects: &[ir::Operand]) -> &'static str {
    let Some(ir::Operand::Term { family, .. } | ir::Operand::Vocabulary { family, .. }) =
        effects.first()
    else {
        return "this effect on an object";
    };
    match family.as_str() {
        "ExiledCardEffect" | "GroupExiledEffect" => "an ability or a permission for an exiled card",
        "CardEffect" => "an ability for a card outside the battlefield",
        "PerpetualEffect" => "a perpetual change",
        "FuturePlayerEffect" | "CostReductionSymbolX" => "an effect on a spell that is cast later",
        "SpellEffect" => "a change to how a spell is cast or resolves",
        "SpellOrPermanentEffect" => "one change for a spell or a permanent",
        "PermanentRule" => "a permanent rule for a counted window",
        "PlayerEffect" => "a player rule from a resolution",
        _ => "this effect on an object",
    }
}
