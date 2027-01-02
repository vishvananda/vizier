//! Effects that a resolution puts on an object or a player outside the
//! continuous effect owner. Color terms delegate to that owner; phasing and
//! the other supported families use their respective shared owners.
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
    if let Some(result) = color_change(lowering, scope, operation, subject, effects, until) {
        return result;
    }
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
    if let Some(lowered) =
        crate::oracle_node::play_grant::one_of_exiled(lowering, scope, subject, effects, until)
    {
        return lowered;
    }
    if until.is_none() && crate::oracle_node::movement::face_down::foretell(scope, subject, effects)
    {
        return Ok(());
    }
    if let Some(lowered) = crate::oracle_node::exiled_card::effect_on(
        lowering, scope, operation, subject, effects, until,
    ) {
        return lowered;
    }
    if let [ir::Operand::Vocabulary { family, form }] = effects
        && family == "PermanentRule"
        && form == "AttacksEachCombatIfAble"
        && let ir::EffectSubject::Objects(ir::ObjectSet::One(object)) = subject
        && let Some(
            until @ ir::Duration::UntilNext {
                point: ir::TurnPoint::CombatEnds,
                players: ir::PlayerSet::One(ir::PlayerRef::ControllerOf(named)),
            },
        ) = until
        && crate::oracle_node::context::same_ir(named.as_ref(), object)
    {
        return crate::oracle_node::continuous::live::create_next_combat_attack(
            lowering, scope, operation, object, until,
        );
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

/// Lower the grammar's color term to the existing continuous color-layer
/// owner. The announced target must guarantee an object in the named domain;
/// a generic target could otherwise be a player, ability, or hidden card.
fn color_change(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    subject: &ir::EffectSubject,
    effects: &[ir::Operand],
    until: Option<&ir::Duration>,
) -> Option<Lowered<()>> {
    let [
        ir::Operand::Term {
            family,
            form,
            operands,
        },
    ] = effects
    else {
        return None;
    };
    if !matches!(family.as_str(), "SpellOrPermanentEffect" | "SpellEffect") || form != "SetColor" {
        return None;
    }
    let refuse = |lowering: &mut Lowering| {
        gap(
            lowering,
            operation,
            "color change on the announced spell or permanent",
        )
    };
    let ir::EffectSubject::Objects(
        objects @ ir::ObjectSet::One(ir::ObjectRef::Target { slot, index: 0 }),
    ) = subject
    else {
        return Some(Err(refuse(lowering)));
    };
    let Some(binding) = scope.bindings.sole_target(slot.0) else {
        return Some(Err(refuse(lowering)));
    };
    let valid_domain = match family.as_str() {
        "SpellOrPermanentEffect" => scope
            .bindings
            .spell_or_permanent_targets
            .contains(&binding.register),
        "SpellEffect" => scope.bindings.spell_targets.contains(&binding.register),
        _ => false,
    };
    if !valid_domain
        || scope.bindings.optional_groups.contains(&slot.0)
        || !matches!(until, Some(ir::Duration::EndOfTurn))
    {
        return Some(Err(refuse(lowering)));
    }
    let [
        ir::Operand::Term {
            family: color_family,
            form: color_form,
            operands: color_operands,
        },
    ] = operands.as_slice()
    else {
        return Some(Err(refuse(lowering)));
    };
    if color_family != "SettableColor" {
        return Some(Err(refuse(lowering)));
    }
    let change = match (color_form.as_str(), color_operands.as_slice()) {
        ("SimpleColorList", [ir::Operand::Vocabulary { family, form }])
            if family == "SimpleColor" =>
        {
            let color = match form.as_str() {
                "White" => ir::ManaColor::White,
                "Blue" => ir::ManaColor::Blue,
                "Black" => ir::ManaColor::Black,
                "Red" => ir::ManaColor::Red,
                "Green" => ir::ManaColor::Green,
                _ => return Some(Err(refuse(lowering))),
            };
            ir::Change::Colors {
                mode: ir::ChangeMode::Set,
                colors: vec![color],
            }
        }
        ("TheChosenColor", [])
            if matches!(
                scope.choice,
                Some(crate::oracle_node::chosen::Choice::Color)
            ) =>
        {
            ir::Change::ChosenColor {
                mode: ir::ChangeMode::Set,
            }
        }
        _ => return Some(Err(refuse(lowering))),
    };
    let source = ir::ObjectRef::Source;
    let affected = ir::EffectSubjects::Objects(objects.clone());
    let changes = [change];
    let duration = ir::Duration::EndOfTurn;
    let evaluation = ir::EffectEvaluation::Snapshot;
    Some(crate::oracle_node::continuous::create(
        lowering,
        scope,
        operation,
        &crate::oracle_node::continuous::Effect {
            source: &source,
            affected: &affected,
            changes: &changes,
            duration: &duration,
            evaluation: &evaluation,
        },
    ))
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
