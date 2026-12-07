//! Optional Aura sacrifice followed by destroying a permanent after combat damage.

use crate::{
    AbilityAst, AbilityZone, EffectRecipient, EffectSpec, ResolutionSacrificeChooser,
    ResolutionSacrificeOutcome, ResolutionSacrificeSpec, SourceTapCondition, TargetSpecPredicate,
    TriggerControllerScope, TriggerEventKind, TriggerSpec, TriggerSubject,
};

pub(crate) fn destroy(target: TargetSpecPredicate) -> (AbilityAst, &'static str, &'static str) {
    let mut trigger = TriggerSpec {
        event: TriggerEventKind::Damage,
        additional_events: Vec::new(),
        step: None,
        source_tap_condition: SourceTapCondition::Any,
        activation_cost_filter: crate::TriggerActivationCostFilter::Any,
        activation_kind_filter: crate::TriggerActivationKindFilter::Any,
        observation_condition: None,
        intervening_condition: None,
        from_zone: None,
        to_zone: None,
        zone_change_reason: crate::ZoneChangeReasonFilter::Any,
        object_filter: Some(TargetSpecPredicate::Player),
        controller_scope: TriggerControllerScope::Any,
        exclude_source: false,
        subject: TriggerSubject::AttachedObjectCombatDamage,
        resolution_payment: None,
        resolution_sacrifice: None,
    };
    trigger.resolution_sacrifice = Some(ResolutionSacrificeSpec {
        unless_opponent_counters: None,
        // "This Aura" names the source even if its types have changed.
        predicate: TargetSpecPredicate::Permanent,
        controller: crate::TriggerPlayer::AbilityController,
        chooser: ResolutionSacrificeChooser::Controller,
        exclude_source: false,
        source_only: true,
        minimum: 0,
        effect_on: ResolutionSacrificeOutcome::Sacrificed,
    });

    (
        AbilityAst::TriggeredEffects {
            trigger: Box::new(trigger),
            active_zones: vec![AbilityZone::Battlefield],
            targets: vec![crate::ability_spec::one(target)],
            mode_choice: None,
            effects: vec![EffectSpec::DestroyObject {
                recipient: EffectRecipient::Target,
                regeneration_allowed: true,
            }],
            duration: None,
        },
        "trigger.enchanted_combat_damage_optional_aura_sacrifice_destroy",
        "trigger.attached_combat_sacrifice_destroy",
    )
}

#[cfg(test)]
pub(crate) mod tests {
    use crate::{
        AbilityAst, EffectRecipient, EffectSpec, PermanentType, ResolutionSacrificeOutcome,
        TargetSpecPredicate, TriggerControllerScope, TriggerEventKind, TriggerSubject,
    };

    pub(crate) fn optional_aura_sacrifice_gates_destroy_of_the_named_target_type() {
        for (clause, expected_type) in [
            (
                "Whenever enchanted creature deals combat damage to a player, you may sacrifice this Aura. If you do, destroy target artifact.",
                PermanentType::Artifact,
            ),
            (
                "Whenever enchanted creature deals combat damage to a player, you may sacrifice this Aura. If you do, destroy target enchantment.",
                PermanentType::Enchantment,
            ),
        ] {
            let ability = crate::compiler_aura::compile_attached_fixture("creature", clause);
            let syntax = ability.syntax_form;
            let mechanic = ability.mechanic_id;
            let ast = ability.ast;
            assert_eq!(
                syntax,
                "trigger.enchanted_combat_damage_optional_aura_sacrifice_destroy"
            );
            assert_eq!(mechanic, "trigger.attached_combat_sacrifice_destroy");
            assert!(matches!(
                ast,
                AbilityAst::TriggeredEffects { trigger, targets, effects, .. }
                    if trigger.event == TriggerEventKind::Damage
                        && trigger.object_filter == Some(TargetSpecPredicate::Player)
                        && trigger.controller_scope == TriggerControllerScope::Any
                        && trigger.subject == TriggerSubject::AttachedObjectCombatDamage
                        && targets.len() == 1
                        && targets[0].predicate == TargetSpecPredicate::PermanentTypes(vec![expected_type])
                        && matches!(
                            trigger.resolution_sacrifice.as_ref(),
                            Some(sacrifice)
                                if sacrifice.minimum == 0
                                    && sacrifice.source_only
                                    && sacrifice.predicate == TargetSpecPredicate::Permanent
                                    && sacrifice.effect_on == ResolutionSacrificeOutcome::Sacrificed
                        )
                        && effects == [EffectSpec::DestroyObject {
                            recipient: EffectRecipient::Target,
                            regeneration_allowed: true,
                        }]
            ));
        }
    }
}
