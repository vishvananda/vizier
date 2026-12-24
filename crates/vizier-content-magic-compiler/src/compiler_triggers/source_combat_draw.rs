//! Source combat damage draws for the trigger controller, not the damaged player.
use crate::{
    AbilityKind, AbilitySpec, EffectSpec, TargetSpecPredicate, TriggerEventKind, TriggerPlayer,
    TriggerSubject,
};
use vizier_rules::{Operation, Program, Register, ValueType};

pub(crate) fn lower(spec: &AbilitySpec) -> Option<Program> {
    (spec.kind == AbilityKind::Triggered && spec.targets.is_empty()).then_some(())?;
    let trigger = spec.trigger.as_ref()?;
    (trigger.event == TriggerEventKind::Damage
        && (matches!(
            trigger.subject,
            TriggerSubject::SourceCombatDamage
                | TriggerSubject::ControlledEnchantedCreatureCombatDamage
                | TriggerSubject::ControlledCreatureSubtypeCombatDamage(_)
                | TriggerSubject::ControlledCreatureCombatDamage
        ) || (trigger.subject == TriggerSubject::Any
            && matches!(
                &trigger.observation_condition,
                Some(crate::TriggerObservationCondition::ControlledCombatDamageSourceSubtype(_))
            )))
        && trigger.object_filter == Some(TargetSpecPredicate::Player))
    .then_some(())?;
    let [
        EffectSpec::TriggerPlayerDraw {
            player: TriggerPlayer::AbilityController,
            count,
        },
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    let mut program = crate::compiler_numeric::player_draw_trigger(*count);
    // The first player input consumes the damage observation. The second
    // therefore binds to the controller captured when the trigger was stacked.
    let controller = Register::new(2, ValueType::Player);
    program.parameters.push(controller);
    for operation in &mut program.operations {
        if let Operation::ProposeEvent { inputs, .. } = operation {
            inputs[0] = controller;
        }
    }
    Some(program)
}

#[cfg(test)]
#[path = "source_combat_draw_tests.rs"]
pub(crate) mod tests;
