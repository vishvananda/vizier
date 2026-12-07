//! Suspect's Oracle action and ordinary compositions, independent of card identity.
use crate::{
    AbilityAst, EffectCondition, EffectRecipient, EffectSpec, PermanentType, TargetSpecPredicate,
};
const SYNTAX: &str = "object.suspect";
const MECHANIC: &str = "object.suspect";
fn action(recipient: EffectRecipient, optional: bool) -> EffectSpec {
    EffectSpec::Primitive(crate::EffectPrimitive::AssignDesignation {
        designation: crate::ObjectDesignation::Suspected,
        recipient,
        optional,
    })
}

pub(crate) fn source_activation(
    activation: crate::ActivationSpec,
    additional: Option<crate::AdditionalCostSpec>,
) -> (AbilityAst, &'static str, &'static str) {
    (
        AbilityAst::ActivatedEffects {
            activation,
            additional_costs: additional.into_iter().collect(),
            targets: Vec::new(),
            mode_choice: None,
            effects: vec![action(EffectRecipient::Source, false)],
            duration: None,
        },
        SYNTAX,
        MECHANIC,
    )
}
pub(crate) fn suspect_creature(minimum: u16) -> (AbilityAst, &'static str, &'static str) {
    targeted_designation(minimum, action(EffectRecipient::Target, false))
}

/// An untargeted designation removal over a resolution-time selected set.
pub(crate) fn unsuspect_set(selector: crate::ObjectSetSelector) -> EffectSpec {
    EffectSpec::ForEachObjectSet {
        selector: crate::ability_spec::ObjectSetOperand::Region(Box::new(selector)),
        effect: Box::new(EffectSpec::Primitive(
            crate::EffectPrimitive::RemoveDesignation {
                designation: crate::ObjectDesignation::Suspected,
                recipient: EffectRecipient::Target,
            },
        )),
    }
}

pub(crate) fn unsuspect_creature() -> (AbilityAst, &'static str, &'static str) {
    targeted_designation(
        1,
        EffectSpec::Primitive(crate::EffectPrimitive::RemoveDesignation {
            designation: crate::ObjectDesignation::Suspected,
            recipient: EffectRecipient::Target,
        }),
    )
}

fn targeted_designation(
    minimum: u16,
    effect: EffectSpec,
) -> (AbilityAst, &'static str, &'static str) {
    let mut target = crate::ability_spec::one(TargetSpecPredicate::PermanentTypes(vec![
        PermanentType::Creature,
    ]));
    target.minimum = minimum;
    (
        crate::ability_spec::spell_effects(vec![target], vec![effect], None),
        SYNTAX,
        MECHANIC,
    )
}

pub(crate) fn suspect_returned_target(
    ast: AbilityAst,
) -> Option<(AbilityAst, &'static str, &'static str)> {
    append(ast, action(EffectRecipient::Target, false), None).map(|ast| (ast, SYNTAX, MECHANIC))
}

pub(crate) fn suspect_after_counter(
    ast: AbilityAst,
) -> Option<(AbilityAst, &'static str, &'static str)> {
    let mut target = crate::ability_spec::one(TargetSpecPredicate::PermanentTypes(vec![
        PermanentType::Creature,
    ]));
    target.minimum = 0;
    append(ast, action(EffectRecipient::Target, false), Some(target))
        .map(|ast| (ast, SYNTAX, MECHANIC))
}
pub(crate) fn optional_attack() -> AbilityAst {
    let mut trigger = crate::ability_spec::step_trigger_spec(
        crate::TriggerStep::Upkeep,
        crate::TriggerControllerScope::Any,
        crate::SourceTapCondition::Any,
    );
    trigger.event = crate::TriggerEventKind::AttackersDeclared;
    trigger.step = None;
    trigger.subject = crate::TriggerSubject::Source;
    trigger.intervening_condition = Some(crate::TriggerConditionSpec::All(vec![
        EffectCondition::Not(Box::new(EffectCondition::ObjectIsSuspected)),
    ]));
    crate::ability_spec::trigger_ast(trigger, vec![action(EffectRecipient::Source, true)])
}
fn append(
    ast: AbilityAst,
    rider: EffectSpec,
    target: Option<crate::TargetSpec>,
) -> Option<AbilityAst> {
    let AbilityAst::SpellEffects(mut spell) = ast else {
        return None;
    };
    if spell.mode_choice.is_some() || spell.duration.is_some() {
        return None;
    }
    match spell.effects.as_slice() {
        [EffectSpec::Primitive(crate::EffectPrimitive::MoveTarget(movement))]
            if movement.destination == crate::ZoneMoveDestination::SourceControllerBattlefield
                && target.is_none() => {}
        [EffectSpec::CounterTargetUnlessControllerPays(_)] if target.is_some() => {}
        _ => return None,
    }
    if let Some(target) = target {
        spell.targets.push(target);
    }
    spell.effects.push(rider);
    Some(AbilityAst::SpellEffects(spell))
}
