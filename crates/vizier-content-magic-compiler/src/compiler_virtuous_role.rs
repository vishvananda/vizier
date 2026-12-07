//! Virtuous composes the ordinary attached-token action and live count scaling.
use crate::CharacteristicCount;
use crate::{AbilityAst, EffectSpec, TargetSpecPredicate, TriggerControllerScope, TriggerSubject};
use vizier_content_text::effect::CountBasis;

type Parsed = (AbilityAst, &'static str, &'static str);

pub(crate) fn body() -> AbilityAst {
    crate::compiler_count_scaled::power_toughness_ast(
        crate::compiler_static::attached_creature_selector(vec![]),
        CountBasis::Measure(CharacteristicCount::SourceControllerEnchantments),
        1,
        1,
    )
}

pub(crate) fn entry_or_attack(target: crate::TargetSpec, effect: EffectSpec) -> Option<Parsed> {
    let mut ast = crate::compiler_triggers::source_entry_trigger_ast(None, None, vec![effect]);
    let AbilityAst::TriggeredEffects {
        trigger, targets, ..
    } = &mut ast
    else {
        return None;
    };
    trigger.additional_events = vec![crate::TriggerEventKind::AttackersDeclared];
    targets.push(target);
    Some((
        ast,
        "trigger.source_entry_or_attack_role",
        "object.create_attached_token",
    ))
}

pub(crate) fn controlled_enchanted_draw() -> Option<Parsed> {
    let mut ast = crate::compiler_triggers::damage_trigger_ast(
        TriggerSubject::ControlledEnchantedCreatureCombatDamage,
        Some(TargetSpecPredicate::Player),
        EffectSpec::TriggerPlayerDraw {
            player: crate::TriggerPlayer::AbilityController,
            count: 1,
        },
    );
    let AbilityAst::TriggeredEffects { trigger, .. } = &mut ast else {
        return None;
    };
    trigger.controller_scope = TriggerControllerScope::SourceController;
    Some((
        ast,
        "trigger.controlled_enchanted_combat_draw",
        "trigger.source_combat_damage_controller_draw",
    ))
}

#[cfg(test)]
pub(crate) mod tests;
